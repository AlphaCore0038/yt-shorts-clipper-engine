#!/usr/bin/env python3
"""Clipper transcription worker skeleton.

Communicates with the Rust backend via JSON-over-stdio IPC.

Stdout is reserved exclusively for structured IPC messages.
Stderr is used for all diagnostics and logging.
"""

import json
import sys


def log(message: str) -> None:
    """Write a diagnostic message to stderr (never stdout)."""
    print(message, file=sys.stderr, flush=True)


def send_ipc(message: dict) -> None:
    """Send a structured IPC message to stdout as a single JSON line."""
    print(json.dumps(message), file=sys.stdout, flush=True)


def handle_echo(payload: dict) -> dict:
    """Handle an echo request."""
    return {
        "kind": "echo",
        "data": {
            "message": payload.get("message", ""),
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


def process_line(line: str) -> dict:
    """Process a single input line and return an IPC response dict."""
    line = line.strip()
    if not line:
        return {
            "kind": "error",
            "data": {
                "code": "empty_input",
                "message": "Empty input line",
            },
        }

    try:
        message = json.loads(line)
    except json.JSONDecodeError as e:
        return {
            "kind": "error",
            "data": {
                "code": "malformed_json",
                "message": f"Failed to parse JSON: {e}",
            },
        }

    msg_type = message.get("type", "")
    if msg_type != "request":
        return {
            "kind": "error",
            "data": {
                "code": "invalid_message_type",
                "message": f"Expected 'request', got '{msg_type}'",
            },
        }

    payload = message.get("payload", {})
    if not isinstance(payload, dict):
        return {
            "kind": "error",
            "data": {
                "code": "invalid_payload",
                "message": "Payload must be an object",
            },
        }

    kind = payload.get("kind", "")
    data = payload.get("data", {})

    if kind == "echo":
        return {
            "type": "response",
            "payload": handle_echo(data),
        }
    else:
        return {
            "type": "response",
            "payload": handle_unknown(kind),
        }


def main() -> None:
    """Main worker loop: read lines from stdin, process, write responses to stdout."""
    log("Clipper transcription worker starting")

    for line in sys.stdin:
        response = process_line(line)
        send_ipc(response)

    log("Clipper transcription worker shutting down")


if __name__ == "__main__":
    main()
