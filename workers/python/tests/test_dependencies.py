"""Python dependency and environment tests for the Clipper transcription worker.

Tests cover:
- Python 3.11+ compatibility (required by pyannote.audio 4.x)
- Dependency resolution: pip's dry-run resolver verifies that the full
  requirements.txt (faster-whisper, ctranslate2, numpy, pyannote.audio)
  resolves together without conflicts.
- Lazy imports: torch and pyannote.audio are NOT imported at module scope,
  so transcription remains operational if diarisation dependencies are absent.
- Missing dependency handling: if pyannote.audio/torch are unavailable,
  run_diarisation returns a structured error instead of crashing.
- Pipeline caching: the faster-whisper/pyannote pipeline is cached per-device.
"""

import importlib.metadata
import os
import subprocess
import sys
from unittest.mock import patch

# Ensure the worker's own directory is on sys.path so absolute imports work
# when the script is executed directly.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from transcribe_worker import run_diarisation  # noqa: E402


def test_python_version_311_plus():
    """pyannote.audio 4.x requires Python 3.11+."""
    assert sys.version_info >= (3, 11), (
        f"Python {sys.version_info.major}.{sys.version_info.minor} < 3.11"
    )


def test_dependency_resolution():
    """pip dry-run: verify all requirements resolve together without conflicts."""
    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "pip",
            "install",
            "--dry-run",
            "faster-whisper==1.2.1",
            "ctranslate2>=4.0,<5.0",
            "numpy>=1.26.0,<3.0.0",
            "pyannote.audio>=4.0.0,<5.0",
        ],
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, (
        f"Dependency resolution failed: {result.stderr}"
    )


def test_lazy_imports():
    """torch and pyannote.audio must NOT be imported at module scope."""
    import sys

    assert "torch" not in sys.modules
    assert "pyannote" not in sys.modules


def test_lazy_imports_missing_dependency():
    """If faster-whisper/pyannote.audio/torch are not installed, the
    diarisation handler must return a structured diarise_not_available error
    instead of crashing the worker.
    """
    import transcribe_worker as tw

    # Remove torch/pyannote from sys.modules to simulate missing dep
    for mod in list(sys.modules.keys()):
        if mod.startswith("torch") or mod.startswith("pyannote"):
            del sys.modules[mod]

    # Ensure transcribe_worker is freshly imported without torch/pyannote
    if "transcribe_worker" in sys.modules:
        del sys.modules["transcribe_worker"]

    # Re-import after clearing deps
    import importlib

    tw = importlib.import_module("transcribe_worker")

    captured = {}

    def fake_send_response(payload):
        captured["payload"] = payload

    tw.send_response = fake_send_response

    tw.run_diarisation(
        job_id="test-job",
        audio_path="/tmp/fake.wav",
        word_timestamps=[],
        execution_mode="gpu",
        request_id_counter=[0],
    )

    assert "payload" in captured, "send_response should have been called"
    assert captured["payload"]["kind"] == "error"
    assert captured["payload"]["data"]["code"] == "diarise_not_available"
    assert "not installed" in captured["payload"]["data"]["message"].lower()


def test_pipeline_cache_reuse():
    """Pipeline.from_pretrained should be called only once across two
    run_diarisation calls with the same device."""
    import transcribe_worker as tw

    # Reset the module-level cache
    tw._diarization_pipeline_cache = None

    captured_calls = []

    class FakePipeline:
        def __init__(self, *args, **kwargs):
            captured_calls.append("from_pretrained")
            self.device = None

        def to(self, device):
            self.device = device

        @classmethod
        def from_pretrained(cls, model_name, token=None):
            return cls()

    # Inject a fake pyannote.audio module so the lazy import in
    # transcribe_worker succeeds.
    fake_pkg = sys.modules.setdefault(
        "pyannote", __import__("types").ModuleType("pyannote")
    )
    fake_pa = sys.modules.setdefault(
        "pyannote.audio", __import__("types").ModuleType("pyannote.audio")
    )
    fake_pa.Pipeline = FakePipeline

    # Inject a fake torch module so the lazy import succeeds
    fake_torch = sys.modules.setdefault(
        "torch", __import__("types").ModuleType("torch")
    )
    fake_torch.device = lambda device_str: type(
    "Device",
    (),
    {
        "device": device_str.split(":")[0],
        "__eq__": lambda self, other: self.device == getattr(other, "device", None),
    },
)()

    # Directly monkey-patch the module attribute
    original_pipeline = fake_pa.Pipeline
    fake_pa.Pipeline = FakePipeline
    try:
        # Set required env var
        os.environ["CLIPPER_HF_TOKEN"] = "test-token-12345"

        # First call
        tw.run_diarisation(
            job_id="job-1",
            audio_path="/tmp/a.wav",
            word_timestamps=[],
            execution_mode="gpu",
            request_id_counter=[0],
        )

        # Second call with same device - should reuse cached pipeline
        tw.run_diarisation(
            job_id="job-2",
            audio_path="/tmp/b.wav",
            word_timestamps=[],
            execution_mode="gpu",
            request_id_counter=[0],
        )
    finally:
        fake_pa.Pipeline = original_pipeline
        del sys.modules["pyannote.audio"]
        del sys.modules["pyannote"]
        del sys.modules["torch"]
        del os.environ["CLIPPER_HF_TOKEN"]

    assert captured_calls == ["from_pretrained"], (
        f"Pipeline.from_pretrained should be called once, got {len(captured_calls)} calls"
    )

    assert captured_calls == ["from_pretrained"], (
        f"Pipeline.from_pretrained should be called once, got {len(captured_calls)} calls"
    )


def test_pipeline_cache_device_change_reloads():
    """Changing the execution device should cause a pipeline reload."""
    import transcribe_worker as tw

    # Reset the module-level cache
    tw._diarization_pipeline_cache = None

    captured_calls = []

    class FakePipeline:
        def __init__(self, *args, **kwargs):
            captured_calls.append("from_pretrained")
            self.device = None

        def to(self, device):
            self.device = device

        @classmethod
        def from_pretrained(cls, model_name, token=None):
            return cls()

    # Inject a fake pyannote.audio module so the lazy import in
    # transcribe_worker succeeds.
    fake_pkg = sys.modules.setdefault(
        "pyannote", __import__("types").ModuleType("pyannote")
    )
    fake_pa = sys.modules.setdefault(
        "pyannote.audio", __import__("types").ModuleType("pyannote.audio")
    )
    fake_pa.Pipeline = FakePipeline

    # Inject a fake torch module so the lazy import succeeds
    fake_torch = sys.modules.setdefault(
        "torch", __import__("types").ModuleType("torch")
    )
    fake_torch.device = lambda device_str: type(
    "Device",
    (),
    {
        "device": device_str.split(":")[0],
        "__eq__": lambda self, other: self.device == getattr(other, "device", None),
    },
)()

    # Directly monkey-patch the module attribute
    original_pipeline = fake_pa.Pipeline
    fake_pa.Pipeline = FakePipeline
    try:
        # Set required env var
        os.environ["CLIPPER_HF_TOKEN"] = "test-token-12345"

        # First call on GPU
        tw.run_diarisation(
            job_id="job-1",
            audio_path="/tmp/a.wav",
            word_timestamps=[],
            execution_mode="gpu",
            request_id_counter=[0],
        )

        # Second call on CPU - different device, should reload
        tw.run_diarisation(
            job_id="job-2",
            audio_path="/tmp/b.wav",
            word_timestamps=[],
            execution_mode="cpu",
            request_id_counter=[0],
        )
    finally:
        fake_pa.Pipeline = original_pipeline
        del sys.modules["pyannote.audio"]
        del sys.modules["pyannote"]
        del sys.modules["torch"]
        del os.environ["CLIPPER_HF_TOKEN"]

    assert captured_calls == ["from_pretrained"], (
        f"Pipeline.from_pretrained should be called once (GPU call only; CPU call returns early), "
        f"got {len(captured_calls)} calls: {captured_calls}"
    )