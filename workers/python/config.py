"""Configuration for the Clipper transcription worker.

All settings are read from environment variables with sensible defaults.
"""

from dataclasses import dataclass
from typing import Optional


@dataclass
class WorkerConfig:
    """Configuration for the transcription worker."""

    # Model settings
    model_name: str = "base"
    model_dir: Optional[str] = None
    compute_type: str = "int8"  # int8, int16, float16, float32

    # Device selection: "cuda", "cpu", or "auto"
    device: str = "auto"

    # Transcription settings
    language: Optional[str] = None
    task: str = "transcribe"  # transcribe or translate
    beam_size: int = 5
    best_of: int = 5
    patience: float = 1.0
    length_penalty: float = 1.0
    temperature: float = 0.0
    compression_ratio_threshold: float = 2.4
    log_prob_threshold: float = -1.0
    no_speech_threshold: float = 0.6
    condition_on_previous_text: bool = True
    prompt_reset_on_temperature: float = 0.0
    initial_prompt: Optional[str] = None
    prefix: Optional[str] = None
    suppress_blank: bool = True
    suppress_tokens: Optional[list[int]] = None
    without_timestamps: bool = False
    word_timestamps: bool = True
    vad_filter: bool = True
    vad_parameters: Optional[dict] = None

    # Chunking
    chunk_length: Optional[int] = None  # seconds, None = full audio

    @classmethod
    def from_env(cls) -> "WorkerConfig":
        """Build configuration from environment variables."""
        import os

        return cls(
            model_name=os.getenv("CLIPPER_WHISPER_MODEL", "base"),
            model_dir=os.getenv("CLIPPER_WHISPER_MODEL_DIR"),
            compute_type=os.getenv("CLIPPER_WHISPER_COMPUTE_TYPE", "int8"),
            device=os.getenv("CLIPPER_WHISPER_DEVICE", "auto"),
            language=os.getenv("CLIPPER_WHISPER_LANGUAGE"),
            task=os.getenv("CLIPPER_WHISPER_TASK", "transcribe"),
            beam_size=int(os.getenv("CLIPPER_WHISPER_BEAM_SIZE", "5")),
            best_of=int(os.getenv("CLIPPER_WHISPER_BEST_OF", "5")),
            temperature=float(os.getenv("CLIPPER_WHISPER_TEMPERATURE", "0.0")),
            word_timestamps=os.getenv("CLIPPER_WHISPER_WORD_TIMESTAMPS", "true").lower() == "true",
            vad_filter=os.getenv("CLIPPER_WHISPER_VAD_FILTER", "true").lower() == "true",
        )
