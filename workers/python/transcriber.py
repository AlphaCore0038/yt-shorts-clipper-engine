"""Transcription logic using faster-whisper.

Provides the Transcriber class that runs faster-whisper inference on an audio
file, yielding progress updates and producing a final result with word-level
timestamps and speaker diarisation placeholders.
"""

import logging
import os
import time
from dataclasses import dataclass, field
from typing import Optional

from faster_whisper import WhisperModel

from config import WorkerConfig
from model_cache import get_model_cache

logger = logging.getLogger("clipper.transcription")


@dataclass
class WordSegment:
    """A single word with timestamps."""

    start: float
    end: float
    word: str
    probability: Optional[float] = None


@dataclass
class TranscriptionSegment:
    """A single transcription segment."""

    id: int
    start: float
    end: float
    text: str
    words: list[WordSegment] = field(default_factory=list)


@dataclass
class TranscriptionResult:
    """Final transcription result."""

    job_id: str
    status: str
    execution_mode: str
    language: str
    language_probability: float
    duration: float
    segments: list[TranscriptionSegment]


class Transcriber:
    """Runs faster-whisper transcription on an audio file."""

    def __init__(self, config: WorkerConfig) -> None:
        self.config = config
        self._model = get_model_cache().get_model(config)
        self._start_time: Optional[float] = None

    def transcribe(self, audio_path: str, job_id: str) -> TranscriptionResult:
        """Transcribe an audio file and return the result.

        Yields progress via the `on_progress` callback if provided.
        """
        self._start_time = time.monotonic()

        # Determine execution mode from the model's device
        execution_mode = self._model.device  # "cuda" or "cpu"

        # Run transcription
        segments_iter, info = self._model.transcribe(
            audio_path,
            language=self.config.language,
            task=self.config.task,
            beam_size=self.config.beam_size,
            best_of=self.config.best_of,
            patience=self.config.patience,
            length_penalty=self.config.length_penalty,
            temperature=self.config.temperature,
            compression_ratio_threshold=self.config.compression_ratio_threshold,
            log_prob_threshold=self.config.log_prob_threshold,
            no_speech_threshold=self.config.no_speech_threshold,
            condition_on_previous_text=self.config.condition_on_previous_text,
            prompt_reset_on_temperature=self.config.prompt_reset_on_temperature,
            initial_prompt=self.config.initial_prompt,
            prefix=self.config.prefix,
            suppress_blank=self.config.suppress_blank,
            suppress_tokens=self.config.suppress_tokens,
            without_timestamps=self.config.without_timestamps,
            word_timestamps=self.config.word_timestamps,
            vad_filter=self.config.vad_filter,
            vad_parameters=self.config.vad_parameters,
            chunk_length=self.config.chunk_length,
        )

        # Collect segments
        segments: list[TranscriptionSegment] = []
        total_duration = info.duration
        processed_duration = 0.0

        for i, seg in enumerate(segments_iter):
            words: list[WordSegment] = []
            if self.config.word_timestamps and seg.words:
                for w in seg.words:
                    words.append(
                        WordSegment(
                            start=w.start,
                            end=w.end,
                            word=w.word,
                            probability=w.probability,
                        )
                    )

            segments.append(
                TranscriptionSegment(
                    id=i,
                    start=seg.start,
                    end=seg.end,
                    text=seg.text,
                    words=words,
                )
            )

            # Track progress
            processed_duration = seg.end
            if total_duration > 0:
                progress = int((processed_duration / total_duration) * 100)
                logger.info(
                    "Job %s progress: %d%% (%.1fs / %.1fs)",
                    job_id,
                    progress,
                    processed_duration,
                    total_duration,
                )

        duration = time.monotonic() - self._start_time if self._start_time else 0.0

        return TranscriptionResult(
            job_id=job_id,
            status="completed",
            execution_mode=execution_mode,
            language=info.language,
            language_probability=info.language_probability,
            duration=total_duration,
            segments=segments,
        )
