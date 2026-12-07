---
name: media-pipeline
description: Implement ingestion, analysis, clipping, captions, and rendering for Clipper.
metadata:
  origin: project
---

# Media Pipeline Skill

## Purpose

Ensure media operations preserve source integrity, are observable and resumable, and validate output rigorously.

## Rules

- Preserve source media; never destructively modify originals.
- Track source identity, duration, stream properties, and selected quality.
- Prefer 1080p when available; fall back to best available.
- Use timestamps on the original source timeline.
- Keep analysis artefacts separate from final renders.
- Make every pipeline stage observable, retryable where safe, and resumable.
- Validate output duration, dimensions, frame rate, audio/video streams, and file integrity.
- Detect available NVENC support at runtime; fall back to CPU encoding.
- Never assume a particular FFmpeg build has NVENC enabled.
- Re-render from the original source after edits, not from a previously rendered clip.

## Output specification

- Vertical: 1080x1920.
- FPS selectable: 30 or 60.
- Facecam: 60% gameplay / 40% facecam when available.
- Audio preserved and synchronised.
- Caption overlay configurable.

## When to activate

- Adding media ingestion, probing, clipping, or rendering code.
- Integrating FFmpeg.
- Choosing an encoder (NVENC vs CPU).
- Validating rendered output.

## Check

- Source media preserved?
- Output dimensions/FPS validated?
- NVENC detected at runtime with CPU fallback?
- Analysis artefacts separate from renders?
