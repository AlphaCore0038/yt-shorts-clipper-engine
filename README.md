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

## Development setup (Windows)

The following prerequisites were verified on Windows 11 (build 26300.0) for Phase 0:

| Component | Version | Status |
|-----------|---------|--------|
| Rust (rustc/cargo) | 1.100.1 | Installed |
| rustfmt | 1.11.0-stable | Installed |
| Clippy | 0.1.100 | Installed |
| Node.js | v24.22.1 | Installed |
| npm | 11.18.0 | Installed |
| Git | 2.54.0 | Installed |
| CMake | 4.1.2 | Installed |
| FFmpeg / ffprobe | 9.1 | Installed |
| WebView2 Runtime | 158.0.4370.61 | Installed |
| NVIDIA driver | 610.62 (CUDA 13.3) | Installed |
| GPU | RTX 4050 Laptop, 6GB VRAM | Detected |
| NVENC encoders | h264_nvenc, hevc_nvenc, av1_nvenc | Available |
| MSVC Build Tools (cl.exe/link.exe) | — | **Pending** — required for Tauri on Windows; install requires administrator elevation |

### Pending Windows setup

Install Microsoft C++ Build Tools (workload Microsoft.VisualStudio.Workload.VCTools, component Microsoft.VisualStudio.Component.VC.Tools.x86.x64) with administrator approval before scaffolding the Tauri shell. This provides cl.exe and link.exe, which Cargo needs to compile Rust code targeting x86_64-pc-windows-msvc.

### Future Fedora 44 setup (not yet verified)

When configuring the Fedora 44 environment, the following will be needed:
- Rust target x86_64-unknown-linux-gnu
- WebKitGTK and system libraries
- FFmpeg system package (with NVENC where supported)
- Rust toolchain installed via rustup

Do not claim Fedora compatibility based on Windows setup alone.

No licence has been selected yet. A licence must be chosen before release.
