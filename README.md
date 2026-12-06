# Clipper

Clipper is a local-first desktop production studio that turns recorded gaming videos and archived livestream VODs into reviewed, captioned vertical YouTube Shorts — with optional human-approved publishing to one connected YouTube channel.

## Product

- **Inputs:** local video files, uploaded YouTube videos, archived livestream VODs.
- **Output:** vertical 1080×1920 Shorts (60% gameplay / 40% facecam when available), 30 or 60 FPS.
- **Analysis:** moment detection, transcription with word-level timestamps, speaker diarisation, facecam detection.
- **Captions:** Romanised Hindi default; English and original language selectable.
- **Encoding:** NVIDIA NVENC preferred, CPU fallback.
- **Publishing:** YouTube only, one connected channel, explicit upload approval, immediate or scheduled.

The full product requirements, architecture, and build plan live in [`CLIPPER_MASTER_SPEC.md`](CLIPPER_MASTER_SPEC.md).

## Stack

| Area | Direction |
|---|---|
| Core / orchestration | Rust |
| Desktop shell | Tauri 2 |
| UI | React + TypeScript |
| Database | SQLite |
| Media processing | FFmpeg |
| Transcription | Local Whisper runtime (default) |
| AI metadata | Nemotron via central gateway |
| Platforms | Windows 11, Fedora 44 |

## Repository status

This is the repository foundation stage. Rust, Tauri, and the frontend are not yet scaffolded. The first engineering milestone begins after repository initialisation and build-prerequisite verification.

See [`Skills.md`](Skills.md) for the engineering skill catalogue and workflow, and [`CLAUDE.md`](CLAUDE.md) for the persistent operating contract.

## License

No licence has been selected yet. A licence must be chosen before release.
