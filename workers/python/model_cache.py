"""Model cache for faster-whisper models.

Loads and caches WhisperModel instances so they are not reloaded for every
transcription job. Supports GPU/CPU device selection and automatic fallback
from CUDA to CPU when CUDA initialization fails.
"""

import logging
from typing import Optional

from faster_whisper import WhisperModel

from config import WorkerConfig

logger = logging.getLogger("clipper.transcription")


class ModelCache:
    """Cache for WhisperModel instances.

    Keeps at most one model loaded at a time (the most recently requested
    configuration). If a different configuration is requested, the previous
    model is dropped and the new one is loaded.
    """

    def __init__(self) -> None:
        self._model: Optional[WhisperModel] = None
        self._config: Optional[WorkerConfig] = None

    def get_model(self, config: WorkerConfig) -> WhisperModel:
        """Return a model matching the given config, loading it if necessary.

        If the cached model matches the config, it is returned directly.
        Otherwise, the cached model is released and a new one is loaded.

        Raises:
            RuntimeError: If model loading fails on both CUDA and CPU.
        """
        if self._model is not None and self._config == config:
            return self._model

        # Different config — release the old model and load a new one
        self._model = None
        self._config = None

        model = self._load_model(config)
        self._model = model
        self._config = config
        return model

    def _load_model(self, config: WorkerConfig) -> WhisperModel:
        """Load a WhisperModel, trying the requested device first with CPU fallback."""
        device = config.device
        compute_type = config.compute_type

        # If auto, try CUDA first then CPU
        if device == "auto":
            try:
                logger.info("Attempting to load Whisper model on CUDA")
                model = WhisperModel(
                    config.model_name,
                    device="cuda",
                    compute_type=compute_type,
                    download_root=config.model_dir,
                )
                logger.info("Whisper model loaded on CUDA")
                return model
            except Exception as e:
                logger.warning("CUDA model load failed, falling back to CPU: %s", e)

        # Try the explicitly requested device (or CPU after CUDA fallback)
        try:
            logger.info(
                "Loading Whisper model on device=%s compute_type=%s",
                device if device != "auto" else "cpu",
                compute_type,
            )
            model = WhisperModel(
                config.model_name,
                device=device if device != "auto" else "cpu",
                compute_type=compute_type,
                download_root=config.model_dir,
            )
            logger.info("Whisper model loaded")
            return model
        except Exception as e:
            logger.error("Failed to load Whisper model: %s", e)
            raise RuntimeError(f"Failed to load Whisper model: {e}") from e

    def release(self) -> None:
        """Release the cached model."""
        self._model = None
        self._config = None


# Module-level cache instance
_model_cache: Optional[ModelCache] = None


def get_model_cache() -> ModelCache:
    """Return the module-level model cache, creating it if necessary."""
    global _model_cache
    if _model_cache is None:
        _model_cache = ModelCache()
    return _model_cache
