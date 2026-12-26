"""IPC communication for the Clipper transcription worker.

Handles sending and receiving JSON-over-stdio messages between the Rust
backend and the Python transcription worker.

Stdout is reserved exclusively for structured IPC messages. Stderr is used
for all diagnostics and logging.
"""

import json
import logging
import sys
from typing import Any, Dict, Optional

logger = logging.getLogger("clipper.transcription")


def log(message: str) -> None:
    """Write a diagnostic message to stderr (never stdout)."""
    print(message, file=sys.stderr, flush=True)


def send_ipc(message: Dict[str, Any]) -> None:
    """Send a structured IPC message to stdout as a single JSON line."""
    print(json.dumps(message), file=sys.stdout, flush=True)


def send_response(payload: Dict[str, Any]) -> None:
    """Send an IPC response message."""
    send_ipc({"type": "response", "payload": payload})


def send_request(payload: Dict[str, Any]) -> None:
    """Send an IPC request message (used for execution mode change requests)."""
    send_ipc({"type": "request", "payload": payload})


def process_line(line: str) -> Dict[str, Any]:
    """Process a single input line and return an IPC response dict.

    Returns a dict with "type" and "payload" keys. On error, the payload
    contains an error response.
    """
    line = line.strip()
    if not line:
        return {
            "type": "response",
            "payload": {
                "kind": "error",
                "data": {"code": "empty_input", "message": "Empty input line"},
            },
        }

    try:
        message = json.loads(line)
    except json.JSONDecodeError as e:
        return {
            "type": "response",
            "payload": {
                "kind": "error",
                "data": {"code": "malformed_json", "message": f"Failed to parse JSON: {e}"},
            },
        }

    msg_type = message.get("type", "")
    if msg_type != "request":
        return {
            "type": "response",
            "payload": {
                "kind": "error",
                "data": {
                    "code": "invalid_message_type",
                    "message": f"Expected 'request', got '{msg_type}'",
                },
            },
        }

    payload = message.get("payload", {})
    if not isinstance(payload, dict):
        return {
            "type": "response",
            "payload": {
                "kind": "error",
                "data": {"code": "invalid_payload", "message": "Payload must be an object"},
            },
        }

    kind = payload.get("kind", "")
    data = payload.get("data", {})

    if kind == "echo":
        return {
            "type": "response",
            "payload": {
                "kind": "echo",
                "data": {
                    "message": data.get("message", ""),
                    "echoed": True,
                },
            },
        }
    elif kind == "transcribe":
        return {
            "type": "response",
            "payload": {
                "kind": "transcribe",
                "data": data,
            },
        }
    elif kind == "diarise":
        return {
            "type": "response",
            "payload": {
                "kind": "diarise",
                "data": data,
            },
        }
    else:
        return {
            "type": "response",
            "payload": {
                "kind": "error",
                "data": {
                    "code": "unknown_request",
                    "message": f"Unknown request kind: {kind}",
                },
            },
        }


def read_lines() -> Optional[str]:
    """Read a single line from stdin. Returns None on EOF."""
    line = sys.stdin.readline()
    if not line:
        return None
    return line
