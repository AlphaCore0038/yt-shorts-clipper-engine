# CLAUDE.md — Clipper Repository Instructions

This file is the persistent operating contract for any coding agent working in this repository. Read it before making changes. The detailed product requirements live in `CLIPPER_MASTER_SPEC.md`; reusable skill guidance lives in `Skills.md`.

## 1. Mission

Build **Clipper**, a local-first desktop production studio that turns recorded gaming videos and archived livestream VODs into reviewed, captioned, vertical YouTube Shorts, with optional human-approved publishing to one connected YouTube channel.

The goal is a usable, reliable product—not a demo, throwaway prototype, or a large scaffold with non-functional screens.

## 2. Non-negotiable scope

- Initial platform: YouTube only.
- Inputs: local video files, uploaded YouTube videos, and completed livestreams available as VODs.
- No live-stream monitoring, rolling replay buffer, live chat spike detection, or real-time clipping in the initial product.
- Prefer 1080p source quality; fall back when unavailable.
- One intelligent mixed-profile candidate detection system.
- Candidate count configurable, including an unlimited option subject to storage/resource safeguards.
- Facecam detection automatic with manual correction; gameplay-only fallback.
- Vertical output: 1080×1920, with 60% gameplay and 40% facecam when facecam is available.
- Caption language defaults to Romanised Hindi; English and original language are selectable.
- Word-level timestamps are required.
- Speaker diarisation is required, with user correction.
- Selectable 30 or 60 FPS.
- NVIDIA NVENC preferred when available; CPU fallback.
- User reviews and approves clips and metadata.
- Individual and batch upload approval; immediate or scheduled publishing.
- Dark gaming/editor aesthetic; English-only UI.
- First-class support: Windows 11 and Fedora 44.
- Portable and installable distributions are intended.
- Local logs and exportable diagnostics with secrets/personal-data redaction.

Do not silently reintroduce live ingestion or expand to other platforms.

## 3. Architecture principles

- Rust owns orchestration, project state, scheduling, resource management, security boundaries, persistence, and application services.
- Desktop shell: Tauri 2.
- UI: React + TypeScript.
- Persistence: SQLite, accessed through a well-defined Rust data layer (SQLx is the current candidate; verify suitability before locking).
- Media operations: FFmpeg.
- ML inference: replaceable external runtimes/processes behind stable interfaces. Python may be used for a specialised inference worker, but must not become an accidental permanent dependency of the core application.
- AI metadata: Nemotron through the configured gateway; model/provider must remain replaceable.
- Face detection, diarisation, and transcription engines are candidates until licensing, performance, platform support, and hardware tests confirm a choice.
- Use a modular monolith first. Do not create a crate for every noun before the code requires it.
- Keep UI, domain logic, persistence, provider adapters, and OS-specific integrations separated.
- All long-running jobs must be observable, cancellable, and recoverable where practical.

## 4. Cross-platform rule

Windows 11 and Fedora 44 are first-class targets from the beginning. Shared application logic should remain common; OS-specific process launching, paths, packaging, WebView dependencies, FFmpeg builds, and GPU drivers must be handled explicitly.

Do not declare Fedora support based only on Windows compilation, or vice versa. Add CI/build checks for both targets as soon as practical. Detect NVENC at runtime and fall back to CPU encoding.

## 5. AI and gateway rule

All AI API calls must pass through one central backend Gateway Manager. It owns:
- Provider and gateway configuration.
- Secure key retrieval.
- Provider/account-level request rate limits.
- Maximum concurrency and minimum request spacing.
- Retry policy, exponential backoff, jitter, and Retry-After handling.
- Daily request and spending limits.
- Usage history by provider and project.
- Queue persistence, pause/resume, and error classification.

A project may override the selected model, but it does not receive an independent provider quota. Do not let individual features call provider APIs directly.

Never log keys, tokens, or secrets. Never silently reroute a request to another provider.

## 6. Privacy and source rights

- Preserve original source files.
- Keep processing local by default where supported.
- Before sending audio, frames, transcripts, or other media-derived content to a cloud provider, make the data transfer clear and configurable.
- Apply channel policy and per-source rights confirmation.
- Do not assume a publicly accessible YouTube video is automatically authorised for every intended use.
- Do not bypass access restrictions or download private/unavailable media.
- Keep OAuth credentials and API keys out of source control, logs, screenshots, and diagnostics.

## 7. Development discipline

For every task:
1. Inspect current code and repository state.
2. Read the relevant sections of `CLIPPER_MASTER_SPEC.md`.
3. Make a concise plan.
4. Implement a small, coherent vertical slice.
5. Add or update tests.
6. Run relevant formatting, linting, and tests.
7. Review the diff and security implications.
8. Update documentation.
9. Commit a meaningful tested milestone.
10. Push only to a confirmed remote/branch when authorised.

Never claim tests, builds, uploads, or pushes succeeded unless they actually did.

Do not overwrite existing work blindly. Check `git status`, preserve user changes, and ask before destructive operations. Never force-push without explicit permission.

## 8. GitHub and contribution history

The user wants genuine progress reflected in GitHub. Make meaningful commits when working software or documentation milestones are complete. Do not manufacture empty commits or split trivial edits purely to inflate the contribution graph.

No Clipper remote URL is confirmed in the project context. Do not guess one. Before configuring a remote or pushing:
- Ask for or inspect the exact repository URL.
- Confirm the intended branch.
- Check Git author name and email.
- Avoid committing credentials, `.env`, media, model weights, caches, databases with private data, or build output.
- Verify push success and report the commit hash.

## 9. UI expectations

Build a distinctive dark gaming/editor production-studio interface, not a generic admin dashboard. Keep the UI English-only. Prioritise:
- Project library and source ingestion.
- Processing queue and resource status.
- Clip candidate review.
- Video preview and basic corrections.
- Caption and speaker correction.
- Metadata editing.
- Upload approval and scheduling.
- Settings for providers, storage, retention, and diagnostics.

Every visible control must work or be clearly marked as not yet implemented. Design loading, empty, error, warning, success, and disabled states.

## 10. Quality and reporting

A milestone is not complete because code was generated. It is complete when its behaviour is implemented, tests are run, limitations are stated, and the user can verify it.

At the end of each work session report:
- Implemented behaviour.
- Important files changed.
- Commands/tests actually run and their results.
- What remains incomplete.
- Known risks or decisions needed.
- Commit and push status (including hash/branch if successful).
- The single most useful next milestone.

Read `Skills.md` for the project skill catalogue and workflow details.
