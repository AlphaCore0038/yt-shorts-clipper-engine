"""Python unit tests for the Clipper transcription worker.

Mocks Faster-Whisper so no models are downloaded. Tests cover:
- IPC message routing (echo, transcribe, unknown request)
- CPU fallback request/acknowledgement correlation
- Transcript serialization with mocked WhisperModel
"""

import sys
import os
import json
import io
from unittest.mock import patch, MagicMock

# Ensure the worker's own directory is on sys.path.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from ipc import process_line, send_response, send_request, send_ipc
from config import WorkerConfig


# ---------------------------------------------------------------------------
# IPC tests
# ---------------------------------------------------------------------------

def test_ipc_echo_request():
    """Echo requests should round-trip with echoed=True."""
    result = process_line(
        '{"type":"request","payload":{"kind":"echo","data":{"message":"hello"}}}'
    )
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "echo"
    assert result["payload"]["data"]["message"] == "hello"
    assert result["payload"]["data"]["echoed"] is True


def test_ipc_transcribe_request():
    """Transcribe requests should be passed through with data intact."""
    result = process_line(
        '{"type":"request","payload":{"kind":"transcribe","data":{'
        '"job_id":"job-1","audio_path":"/tmp/a.wav","execution_mode":"cpu"}}}'
    )
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "transcribe"
    assert result["payload"]["data"]["job_id"] == "job-1"
    assert result["payload"]["data"]["audio_path"] == "/tmp/a.wav"


def test_ipc_unknown_request():
    """Unknown request kinds should return an error (cancel not handled)."""
    result = process_line(
        '{"type":"request","payload":{"kind":"cancel","data":{"job_id":"x"}}}'
    )
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "error"
    assert result["payload"]["data"]["code"] == "unknown_request"


def test_ipc_malformed_json():
    """Malformed JSON should return a malformed_json error."""
    result = process_line("not valid json")
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "error"
    assert result["payload"]["data"]["code"] == "malformed_json"


def test_ipc_empty_input():
    """Empty input should return an empty_input error."""
    result = process_line("")
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "error"
    assert result["payload"]["data"]["code"] == "empty_input"


def test_ipc_invalid_message_type():
    """Non-request message types should be rejected."""
    result = process_line('{"type":"response","payload":{"kind":"echo"}}')
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "error"
    assert result["payload"]["data"]["code"] == "invalid_message_type"


def test_send_response_format():
    """send_response should wrap payload in a response envelope."""
    captured = []
    orig_write = sys.stdout.write
    try:
        sys.stdout.write = lambda s: captured.append(s)
        send_response({"kind": "echo", "data": {"message": "hi"}})
    finally:
        sys.stdout.write = orig_write
    line = "".join(captured).strip()
    msg = json.loads(line)
    assert msg["type"] == "response"
    assert msg["payload"]["kind"] == "echo"
    assert msg["payload"]["data"]["message"] == "hi"


def test_ipc_diarise_request():
    """Diarise requests should be passed through with data intact."""
    result = process_line(
        '{"type":"request","payload":{"kind":"diarise","data":{'
        '"job_id":"job-1","audio_path":"/tmp/a.wav","word_timestamps":[]}}}'
    )
    assert result["type"] == "response"
    assert result["payload"]["kind"] == "diarise"
    assert result["payload"]["data"]["job_id"] == "job-1"
    assert result["payload"]["data"]["audio_path"] == "/tmp/a.wav"


# ---------------------------------------------------------------------------
# WorkerConfig tests
# ---------------------------------------------------------------------------

def test_worker_config_defaults():
    """Default config should have sensible values."""
    c = WorkerConfig()
    assert c.model_name == "base"
    assert c.device == "auto"
    assert c.compute_type == "int8"
    assert c.word_timestamps is True
    assert c.vad_filter is True


def test_worker_config_from_env():
    """Config should read from environment variables."""
    import os
    old_env = dict(os.environ)
    try:
        os.environ["CLIPPER_WHISPER_MODEL"] = "large-v3"
        os.environ["CLIPPER_WHISPER_DEVICE"] = "cpu"
        os.environ["CLIPPER_WHISPER_COMPUTE_TYPE"] = "float16"
        os.environ["CLIPPER_WHISPER_LANGUAGE"] = "en"
        os.environ["CLIPPER_WHISPER_WORD_TIMESTAMPS"] = "false"
        c = WorkerConfig.from_env()
        assert c.model_name == "large-v3"
        assert c.device == "cpu"
        assert c.compute_type == "float16"
        assert c.language == "en"
        assert c.word_timestamps is False
    finally:
        os.environ.clear()
        os.environ.update(old_env)


# ---------------------------------------------------------------------------
# Helper factories for mock faster-whisper objects
# ---------------------------------------------------------------------------

def _make_mock_segment(seg_id, start, end, text, words=None):
    """Create a mock faster-whisper segment object."""
    mock = MagicMock()
    mock.id = seg_id
    mock.start = start
    mock.end = end
    mock.text = text
    mock.words = words or []
    return mock


def _make_mock_word(start, end, word, probability=0.99):
    """Create a mock faster-whisper word object."""
    mock = MagicMock()
    mock.start = start
    mock.end = end
    mock.word = word
    mock.probability = probability
    return mock


def _make_mock_info(language="en", language_probability=0.99, duration=10.0):
    """Create a mock faster-whisper info object."""
    mock = MagicMock()
    mock.language = language
    mock.language_probability = language_probability
    mock.duration = duration
    return mock


# ---------------------------------------------------------------------------
# Transcriber serialization tests (mocked WhisperModel)
# ---------------------------------------------------------------------------

def test_transcriber_serialization_with_mock():
    """Transcriber.transcribe() should serialize segments with word timestamps."""
    from transcriber import Transcriber
    from model_cache import ModelCache

    # Reset the module-level cache so each test starts fresh
    import model_cache as mc_mod
    mc_mod._model_cache = None

    # Build a mock model
    mock_model = MagicMock()
    mock_model.device = "cpu"

    seg1 = _make_mock_segment(
        0, 0.0, 2.0, "Hello world",
        [_make_mock_word(0.0, 0.5, "Hello"), _make_mock_word(0.6, 1.0, "world")],
    )
    seg2 = _make_mock_segment(2, 2.0, 4.0, "Goodbye", [])

    mock_model.transcribe.return_value = (
        [seg1, seg2],
        _make_mock_info(language="en", language_probability=0.99, duration=4.0),
    )

    # Patch WhisperModel in model_cache (where it's actually imported)
    with patch("model_cache.WhisperModel", return_value=mock_model):
        transcriber = Transcriber(WorkerConfig(device="cpu"))
        result = transcriber.transcribe("/tmp/fake.wav", "job-1")

    assert result.job_id == "job-1"
    assert result.status == "completed"
    assert result.execution_mode == "cpu"
    assert result.language == "en"
    assert result.language_probability == 0.99
    assert result.duration == 4.0
    assert len(result.segments) == 2

    # First segment with words
    s1 = result.segments[0]
    assert s1.id == 0
    assert s1.start == 0.0
    assert s1.end == 2.0
    assert s1.text == "Hello world"
    assert len(s1.words) == 2
    assert s1.words[0].start == 0.0
    assert s1.words[0].end == 0.5
    assert s1.words[0].word == "Hello"
    assert s1.words[0].probability == 0.99

    # Second segment without words
    s2 = result.segments[1]
    assert s2.id == 1
    assert s2.start == 2.0
    assert s2.end == 4.0
    assert s2.text == "Goodbye"
    assert len(s2.words) == 0


def test_transcriber_model_load_failure():
    """Transcriber should propagate RuntimeError when model load fails."""
    from transcriber import Transcriber
    import model_cache as mc_mod
    mc_mod._model_cache = None

    with patch(
        "model_cache.WhisperModel",
        side_effect=RuntimeError("CUDA out of memory"),
    ):
        try:
            Transcriber(WorkerConfig(device="cuda"))
            assert False, "Expected RuntimeError"
        except RuntimeError as e:
            assert "CUDA out of memory" in str(e)


# ---------------------------------------------------------------------------
# CPU fallback tests
# ---------------------------------------------------------------------------

def _make_execution_mode_changed_response(request_id, accepted, error=None):
    """Create an ExecutionModeChanged response envelope."""
    data = {
        "job_id": "job-1",
        "request_id": request_id,
        "accepted": accepted,
    }
    if error is not None:
        data["error"] = error
    return {"type": "response", "payload": {"kind": "execution_mode_changed", "data": data}}


def test_cpu_fallback_accepted():
    """CPU fallback should return True when Rust accepts."""
    import transcribe_worker as tw

    lines = iter([
        json.dumps(_make_execution_mode_changed_response(1, True)),
    ])

    with patch("transcribe_worker.read_lines", side_effect=lambda: next(lines, None)):
        accepted = tw._request_cpu_fallback("job-1", [0])

    assert accepted is True


def test_cpu_fallback_rejected():
    """CPU fallback should return False when Rust rejects."""
    import transcribe_worker as tw

    lines = iter([
        json.dumps(_make_execution_mode_changed_response(1, False, error="CPU full")),
    ])

    with patch("transcribe_worker.read_lines", side_effect=lambda: next(lines, None)):
        accepted = tw._request_cpu_fallback("job-1", [0])

    assert accepted is False


def test_cpu_fallback_request_id_correlation():
    """Mismatched request_id should be ignored and continue waiting."""
    import transcribe_worker as tw

    # First line has wrong request_id, second has correct one
    lines = iter([
        json.dumps(_make_execution_mode_changed_response(99, True)),  # wrong id
        json.dumps(_make_execution_mode_changed_response(1, True)),   # correct id
    ])

    with patch("transcribe_worker.read_lines", side_effect=lambda: next(lines, None)):
        accepted = tw._request_cpu_fallback("job-1", [0])

    assert accepted is True


def test_cpu_fallback_connection_lost():
    """CPU fallback should return False when Rust closes the connection."""
    import transcribe_worker as tw

    with patch("transcribe_worker.read_lines", return_value=None):
        accepted = tw._request_cpu_fallback("job-1", [0])

    assert accepted is False


if __name__ == "__main__":
    import traceback

    tests = [
        test_ipc_echo_request,
        test_ipc_transcribe_request,
        test_ipc_unknown_request,
        test_ipc_malformed_json,
        test_ipc_empty_input,
        test_ipc_invalid_message_type,
        test_send_response_format,
        test_ipc_diarise_request,
        test_worker_config_defaults,
        test_worker_config_from_env,
        test_transcriber_serialization_with_mock,
        test_transcriber_model_load_failure,
        test_cpu_fallback_accepted,
        test_cpu_fallback_rejected,
        test_cpu_fallback_request_id_correlation,
        test_cpu_fallback_connection_lost,
    ]

    passed = 0
    failed = 0
    for t in tests:
        try:
            t()
            print(f"PASS: {t.__name__}")
            passed += 1
        except Exception as e:
            print(f"FAIL: {t.__name__}: {e}")
            traceback.print_exc()
            failed += 1

    print(f"\n{passed} passed, {failed} failed")
    sys.exit(0 if failed == 0 else 1)
