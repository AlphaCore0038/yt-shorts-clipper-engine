#!/usr/bin/env python3
"""Clipper transcription worker.

Communicates with the Rust backend via JSON-over-stdio IPC.

Stdout is reserved exclusively for structured IPC messages.
Stderr is used for all diagnostics and logging.

The worker:
1. Reads IPC requests from stdin (Transcribe, Diarise, Echo)
2. Runs faster-whisper inference on the audio file (transcribe)
3. Sends progress events back to Rust
4. Sends the final transcription result
5. On CUDA failure, sends an ExecutionModeChange request and waits for
   Rust acknowledgement before retrying on CPU
6. Diarise requests are accepted but return a not-implemented error
   until a diarisation model is selected
"""

import json
import logging
import os
import sys
import time
from typing import Optional

# Ensure the worker's own directory is on sys.path so absolute imports work
# when the script is executed directly (python3 transcribe_worker.py).
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from config import WorkerConfig
from ipc import log, process_line, read_lines, send_ipc, send_request, send_response
from transcriber import TranscriptionResult, Transcriber, WordSegment

logger = logging.getLogger("clipper.transcription")

# Module-level cache for the diarization pipeline.
# Tuple of (pipeline, device_str) or None.
_diarization_pipeline_cache: Optional[tuple] = None


def _get_diarization_pipeline(device: str, hf_token: str):
    """Get or create the diarization pipeline, caching it by device.

    The pipeline is cached at module level so that consecutive diarisation
    jobs reuse the same loaded model. The pipeline is reloaded only when the
    execution device changes (e.g., switching from CPU to GPU).

    Returns a WhisperModel-like pipeline object.
    """
    global _diarization_pipeline_cache

    if _diarization_pipeline_cache is not None:
        cached_pipeline, cached_device = _diarization_pipeline_cache
        if cached_device == device:
            return cached_pipeline

    # Lazy import — torch and pyannote.audio are only needed when
    # diarisation is actually used.
    from pyannote.audio import Pipeline

    # Lazy import — torch and pyannote.audio are only needed when
    # diarisation is actually used.
    from pyannote.audio import Pipeline

    # Lazy import — torch and pyannote.audio are only needed when
    # diarisation is actually used.
    from pyannote.audio import Pipeline

    pipeline = Pipeline.from_pretrained(
        "pyannote/speaker-diarization-community-1",
        token=hf_token,
    )
    pipeline.to(device)
    _diarization_pipeline_cache = (pipeline, device)
    return pipeline


def setup_logging() -> None:
    """Configure logging to stderr only."""
    logging.basicConfig(
        level=logging.INFO,
        format="%(asctime)s [%(levelname)s] %(name)s: %(message)s",
        stream=sys.stderr,
    )


def handle_echo(data: dict) -> dict:
    """Handle an echo request."""
    return {
        "kind": "echo",
        "data": {
            "message": data.get("message", ""),
            "echoed": True,
        },
    }


def handle_unknown(kind: str) -> dict:
    """Handle an unknown request kind with an error response."""
    return {
        "kind": "error",
        "data": {
            "code": "unknown_request",
            "message": f"Unknown request kind: {kind}",
        },
    }


def run_transcription(
    job_id: str,
    audio_path: str,
    language: Optional[str],
    model: Optional[str],
    execution_mode: str,
    request_id_counter: list[int],
) -> None:
    """Run a transcription job and stream results via IPC.

    Args:
        job_id: The job identifier.
        audio_path: Path to the audio file to transcribe.
        language: Language code (None for auto-detect).
        model: Whisper model name (None for default).
        execution_mode: "cuda" or "cpu".
        request_id_counter: Mutable list with a single int counter for
            generating unique request IDs.
    """
    config = WorkerConfig.from_env()
    if model:
        config.model_name = model
    if language:
        config.language = language
    # Override device based on execution mode
    if execution_mode == "cpu":
        config.device = "cpu"
    elif execution_mode == "cuda":
        config.device = "cuda"

    try:
        transcriber = Transcriber(config)
    except RuntimeError as e:
        # Model load failed — if we were on CUDA, try CPU fallback
        if execution_mode == "cuda":
            logger.warning("CUDA model load failed: %s", e)
            accepted = _request_cpu_fallback(job_id, request_id_counter)
            if not accepted:
                send_response(
                    {
                        "kind": "error",
                        "data": {
                            "code": "cpu_fallback_rejected",
                            "message": "CPU fallback rejected or unavailable",
                        },
                    }
                )
                return
            # After fallback accepted, retry with CPU mode
            config.device = "cpu"
            try:
                transcriber = Transcriber(config)
            except RuntimeError as e2:
                send_response(
                    {
                        "kind": "error",
                        "data": {
                            "code": "model_load_failed",
                            "message": str(e2),
                        },
                    }
                )
                return
        else:
            send_response(
                {
                    "kind": "error",
                    "data": {
                        "code": "model_load_failed",
                        "message": str(e),
                    },
                }
            )
            return

    try:
        result = transcriber.transcribe(audio_path, job_id)
    except Exception as e:
        logger.exception("Transcription failed for job %s", job_id)
        send_response(
            {
                "kind": "error",
                "data": {
                    "code": "transcription_failed",
                    "message": str(e),
                },
            }
        )
        return

    # Send the final result
    segments_data = []
    for seg in result.segments:
        words_data = []
        for w in seg.words:
            words_data.append(
                {
                    "start": w.start,
                    "end": w.end,
                    "word": w.word,
                    "probability": w.probability,
                }
            )
        segments_data.append(
            {
                "id": seg.id,
                "start": seg.start,
                "end": seg.end,
                "text": seg.text,
                "words": words_data,
            }
        )

    send_response(
        {
            "kind": "result",
            "data": {
                "job_id": result.job_id,
                "status": result.status,
                "execution_mode": result.execution_mode,
                "language": result.language,
                "language_probability": result.language_probability,
                "duration": result.duration,
                "segments": segments_data,
            },
        }
    )


def run_diarisation(
    job_id: str,
    audio_path: str,
    word_timestamps: list[dict],
    execution_mode: str,
    request_id_counter: list[int],
) -> None:
    """Run diarisation on an audio file and stream results via IPC.

    Implements pyannote/speaker-diarization-community-1 inference.

    Args:
        job_id: The job identifier.
        audio_path: Path to the audio file to diarise.
        word_timestamps: Word-level timestamps from transcription result.
        execution_mode: "cuda" or "cpu". Only "gpu" is supported in this
            phase; "cpu" is rejected because GPU scheduling is deferred.
        request_id_counter: Mutable list with a single int counter for
            generating unique request IDs.
    """
    # Lazy import — torch and pyannote.audio are only needed when diarisation
    # is actually used. Transcription must remain operational without them.
    try:
        import torch
        from pyannote.audio import Pipeline
    except ImportError as e:
        send_response(
            {
                "kind": "error",
                "data": {
                    "code": "diarise_not_available",
                    "message": f"Diarisation dependencies not installed: {e}. "
                               "Install pyannote.audio>=4.0.0,<5.0 to enable diarisation.",
                },
            }
        )
        return

    # Map Rust execution_mode string to PyTorch device.
    if execution_mode == "gpu":
        device = torch.device("cuda")
    elif execution_mode == "cpu":
        send_response(
            {
                "kind": "error",
                "data": {
                    "code": "diarise_cpu_not_supported",
                    "message": "CPU execution for diarisation is not yet supported. "
                               "Use execution_mode='gpu'.",
                },
            }
        )
        return
    else:
        send_response(
            {
                "kind": "error",
                "data": {
                    "code": "diarise_invalid_mode",
                    "message": f"Invalid execution mode: {execution_mode}. Expected 'gpu'.",
                },
            }
        )
        return

    hf_token = os.getenv("CLIPPER_HF_TOKEN")
    if not hf_token:
        send_response(
            {
                "kind": "error",
                "data": {
                    "code": "diarise_missing_token",
                    "message": "CLIPPER_HF_TOKEN not set. "
                               "Create a Hugging Face read token at huggingface.co/settings/tokens, "
                               "accept conditions at huggingface.co/pyannote/speaker-diarization-community-1, "
                               "and set CLIPPER_HF_TOKEN.",
                },
            }
        )
        return

    try:
        pipeline = _get_diarization_pipeline(device, hf_token)
    except Exception as e:
        msg = str(e)
        if any(kw in msg.lower() for kw in ("401", "authentication", "token")):
            code = "diarise_model_load_failed"
            msg = f"Hugging Face authentication failed: {msg}. "
            "Ensure CLIPPER_HF_TOKEN is valid and you have accepted the model conditions "
            "at huggingface.co/pyannote/speaker-diarization-community-1."
        elif any(kw in msg.lower() for kw in ("out of memory", "oom", "cuda")):
            code = "diarise_gpu_oom"
        else:
            code = "diarise_model_load_failed"
        send_response(
            {
                "kind": "error",
                "data": {"code": code, "message": msg},
            }
        )
        return

    try:
        diarization = pipeline(audio_path)
    except Exception as e:
        msg = str(e)
        if any(kw in msg.lower() for kw in ("out of memory", "oom", "cuda")):
            code = "diarise_gpu_oom"
        else:
            code = "diarise_inference_failed"
        send_response(
            {
                "kind": "error",
                "data": {"code": code, "message": msg},
            }
        )
        return

    # Convert regular (overlapping) segments.
    segments_data = []
    for i, (turn, _, speaker) in enumerate(diarization.speaker_diarization.itertracks(yield_label=True)):
        segments_data.append({
            "id": i,
            "start": turn.start,
            "end": turn.end,
            "speaker_id": speaker,
            "confidence": None,
        })

    # Convert exclusive segments (at most one speaker per time point).
    exclusive_segments_data = []
    for i, (turn, _, speaker) in enumerate(diarization.exclusive_speaker_diarization.itertracks(yield_label=True)):
        exclusive_segments_data.append({
            "id": i,
            "start": turn.start,
            "end": turn.end,
            "speaker_id": speaker,
            "confidence": None,
        })

    # Count unique speakers from exclusive segments for num_speakers_detected.
    num_speakers = len(set(s["speaker_id"] for s in exclusive_segments_data))

    send_response(
        {
            "kind": "diarise",
            "data": {
                "job_id": job_id,
                "status": "completed",
                "execution_mode": execution_mode,
                "segments": segments_data,
                "exclusive_segments": exclusive_segments_data,
                "num_speakers_detected": num_speakers,
            },
        }
    )


def _request_cpu_fallback(job_id: str, request_id_counter: list[int]) -> bool:
    """Send an ExecutionModeChange request to Rust and wait for acknowledgement.

    Returns True if Rust accepted the fallback, False if rejected or if the
    connection was lost.
    """
    request_id_counter[0] += 1
    request_id = request_id_counter[0]

    send_request(
        {
            "kind": "execution_mode_change",
            "data": {
                "job_id": job_id,
                "request_id": request_id,
                "requested_mode": "cpu",
            },
        }
    )
    logger.info(
        "Sent ExecutionModeChange request (id=%d) for job %s, waiting for acknowledgement",
        request_id,
        job_id,
    )

    # Wait for Rust's acknowledgement
    while True:
        line = read_lines()
        if line is None:
            logger.error("Rust closed connection while waiting for mode change acknowledgement")
            return False

        # The acknowledgement is a RESPONSE envelope from Rust, not a REQUEST.
        # Parse it directly instead of via process_line (which only handles requests).
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            logger.warning("Received non-JSON acknowledgement line: %s", line[:80])
            continue

        if message.get("type") != "response":
            logger.warning(
                "Unexpected message type while waiting for mode change acknowledgement: %s",
                message.get("type"),
            )
            continue

        payload = message.get("payload", {})
        if payload.get("kind") != "execution_mode_changed":
            logger.warning(
                "Unexpected payload kind while waiting for mode change acknowledgement: %s",
                payload.get("kind"),
            )
            continue

        data = payload.get("data", {})
        if data.get("request_id") != request_id:
            logger.warning(
                "Received execution_mode_changed with mismatched request_id "
                "(expected %d, got %s); ignoring",
                request_id,
                data.get("request_id"),
            )
            continue
        accepted = data.get("accepted", False)
        error = data.get("error")
        if accepted:
            logger.info("CPU fallback acknowledged by Rust for job %s", job_id)
        else:
            logger.error(
                "CPU fallback rejected by Rust for job %s: %s", job_id, error
            )
        return accepted


def main() -> None:
    """Main worker loop: read lines from stdin, process, write responses to stdout."""
    setup_logging()
    log("Clipper transcription worker starting")

    request_id_counter = [0]  # Mutable counter for unique request IDs

    while True:
        line = read_lines()
        if line is None:
            break  # EOF

        response = process_line(line)

        payload = response.get("payload", {})
        kind = payload.get("kind", "")

        if kind == "echo":
            data = payload.get("data", {})
            send_response({"kind": "echo", "data": handle_echo(data)})
        elif kind == "transcribe":
            data = payload.get("data", {})
            job_id = data.get("job_id", "")
            audio_path = data.get("audio_path", "")
            language = data.get("language")
            model = data.get("model")
            execution_mode = data.get("execution_mode", "cpu")

            log(f"Starting transcription for job {job_id} on {execution_mode}")
            run_transcription(
                job_id=job_id,
                audio_path=audio_path,
                language=language,
                model=model,
                execution_mode=execution_mode,
                request_id_counter=request_id_counter,
            )
        elif kind == "diarise":
            data = payload.get("data", {})
            job_id = data.get("job_id", "")
            audio_path = data.get("audio_path", "")
            word_timestamps = data.get("word_timestamps", [])
            execution_mode = data.get("execution_mode", "cpu")

            log(f"Starting diarisation for job {job_id} on {execution_mode}")
            run_diarisation(
                job_id=job_id,
                audio_path=audio_path,
                word_timestamps=word_timestamps,
                execution_mode=execution_mode,
                request_id_counter=request_id_counter,
            )
        else:
            send_response(handle_unknown(kind))

    log("Clipper transcription worker shutting down")


if __name__ == "__main__":
    main()
