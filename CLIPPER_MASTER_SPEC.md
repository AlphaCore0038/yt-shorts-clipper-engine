# CLIPPER_MASTER_SPEC.md
# Clipper — Complete Product Vision, Requirements, Architecture & Build Plan

**Status:** agreed product direction / implementation specification  
**Initial target:** local-first desktop application for Windows 11 and Fedora 44  
**Primary use case:** turn recorded gaming videos and archived livestream VODs into reviewed, captioned YouTube Shorts  
**Initial publishing platform:** YouTube only

---

# 1. Product vision

Clipper is a desktop production studio for gaming creators. A user supplies a local recording or a YouTube video/VOD. Clipper analyses the content, identifies potentially interesting moments, creates candidate clips, detects and positions facecam where possible, transcribes speech, identifies speakers, prepares captions, renders vertical videos, generates YouTube packaging, and presents the result for human review.

The product should reduce repetitive editing and packaging work without taking creative control away from the user. It must be transparent about uncertainty, preserve source media, and require human approval before publishing.

Clipper is not initially a live-stream monitoring service. A livestream that has ended and is available as a VOD is treated as a normal recorded video.

## 1.1 Product principles

1. **Local-first:** keep source media and processing local where practical.
2. **Human-in-control:** no public upload or publication without explicit approval.
3. **Evidence over hallucination:** do not invent game names, people, events, dialogue, or clip context.
4. **Recoverability:** jobs should survive app restarts and resume from completed stages where possible.
5. **Cross-platform by design:** Windows 11 and Fedora 44 are first-class targets.
6. **Replaceable engines:** inference models and providers should be swappable behind stable interfaces.
7. **Observable processing:** show progress, warnings, resource use, and failure reasons.
8. **Incremental delivery:** build tested vertical slices, not a giant unverified code dump.

# 2. Users and core workflow

The primary user is a gaming creator/editor who wants to transform long-form recordings and archived streams into Shorts.

## 2.1 Main workflow

1. Create or open a project.
2. Add a local file or YouTube URL.
3. Confirm source rights/permission and source details.
4. Inspect the source and select preferred quality.
5. Run analysis.
6. Review ranked candidate moments.
7. Adjust clip boundaries or reject candidates.
8. Correct facecam region and speaker labels if needed.
9. Choose caption language/style and correct transcript text.
10. Preview the vertical composition.
11. Render selected clips.
12. Review the final video and generated metadata.
13. Approve one or more uploads.
14. Publish immediately or schedule.
15. Track upload/processing status and retain project history.

# 3. Scope boundaries

## 3.1 In scope for initial product

- Local video files.
- Uploaded YouTube videos accessible through supported, permitted methods.
- Completed livestreams available as VODs.
- 1080p preference with best-available fallback.
- One intelligent mixed-profile moment detection system.
- Configurable candidate limit, including unlimited subject to safeguards.
- Audio transcription with word-level timestamps.
- Speaker diarisation and manual correction.
- Facecam overlay detection with manual correction.
- Gameplay-only fallback.
- Vertical video rendering.
- Romanised Hindi default captions; English and original language options.
- 30/60 FPS output.
- NVENC preferred; CPU fallback.
- Review/edit/approve/reject workflow.
- AI-generated metadata with deterministic validation.
- YouTube upload and scheduling to one connected channel.
- Persistent project history and processing queue.
- Storage management and source retention.
- Local diagnostics with redaction.
- User-controlled adaptive learning from review decisions.
- Portable and installable packaging for Windows and Fedora.

## 3.2 Explicitly out of scope initially

- Live stream monitoring.
- OBS replay buffer integration as the primary ingestion method.
- Live chat spike detection or live chat synchronisation.
- Real-time clip detection.
- Multi-platform publishing.
- Multiple connected YouTube channels.
- Autonomous public publishing without user approval.
- Unbounded automatic deletion of source files.
- Automatic adaptive learning unless the user explicitly enables it.

A future version may revisit excluded features, but they must not be smuggled into the initial implementation.

# 4. Supported platforms and distribution

## 4.1 First-class operating systems

- Windows 11.
- Fedora 44.

Use a shared codebase with platform-specific packaging and runtime checks. Build and test both targets throughout development.

## 4.2 Intended distribution

- Portable build.
- Installable package for each supported OS, subject to platform tooling and compatibility.
- Windows packaging may include installer and/or portable archive.
- Fedora packaging may include RPM and/or AppImage where technically viable.

The agent must investigate and document:
- Tauri 2 platform prerequisites.
- WebView2 on Windows.
- WebKitGTK and system libraries on Fedora.
- FFmpeg packaging/licensing implications.
- NVIDIA driver and NVENC availability.
- Code signing and trust prompts.
- Update delivery and rollback.
- Bundled versus system-provided dependencies.

Do not promise that one binary will run unchanged on both operating systems.

# 5. Technology direction

Current proposed stack:

| Area | Direction |
|---|---|
| Core/orchestration | Rust |
| Desktop shell | Tauri 2 |
| UI | React + TypeScript |
| Database | SQLite |
| Rust database access | SQLx candidate |
| Media processing | FFmpeg |
| Speech transcription | Local Whisper runtime by default |
| Diarisation | Dedicated evaluated diarisation runtime |
| Face detection | Evaluated detector, possibly OpenCV/YuNet |
| AI metadata | Nemotron via central gateway |
| GPU encoding | NVIDIA NVENC when available |
| Fallback encoding | CPU |
| Browser testing | Playwright if connector/tool is available |
| Desktop setup | agent-desktop if connector/tool is available |

These are architectural directions, not a claim that every dependency has been finalised. Evaluate current versions, licences, platform support, model access, performance, and security before locking a dependency.

## 5.1 Rust-first does not mean rewriting every model

Rust owns:
- Application lifecycle.
- Project and job state.
- Scheduling.
- Resource/GPU coordination.
- Persistence.
- Provider gateway.
- Security boundaries.
- Inter-process communication.
- User-facing commands and events.

Specialised ML may run in external processes/services. Python is acceptable for an isolated model worker when it materially reduces risk or development time, but the core app must not become dependent on a monolithic Python application.

Use stable, versioned interfaces such as JSON over stdin/stdout or local IPC. Define request IDs, progress events, cancellation, timeouts, structured errors, and worker lifecycle.

# 6. Repository structure direction

Start with a modular monolith and introduce crates/modules when justified by real boundaries. Suggested initial structure:

```text
clipper/
├── apps/
│   └── desktop/
├── crates/
│   ├── app_core/
│   ├── config/
│   ├── database/
│   ├── projects/
│   ├── jobs/
│   ├── media/
│   ├── ingestion/
│   ├── ai_gateway/
│   ├── transcription/
│   ├── diarization/
│   ├── detection/
│   ├── facecam/
│   ├── captions/
│   ├── rendering/
│   ├── metadata/
│   ├── youtube/
│   └── diagnostics/
├── frontend/
├── workers/
├── migrations/
├── assets/
├── configs/
├── scripts/
├── tests/
├── docs/
├── .github/workflows/
├── Cargo.toml
├── README.md
├── CLAUDE.md
├── Skills.md
├── CLIPPER_MASTER_SPEC.md
├── CONTRIBUTING.md
└── .gitignore
```

This is a starting point, not a requirement to create every directory immediately. Avoid empty modules and speculative abstractions. Build only what the next working vertical slice needs.

# 7. Source ingestion

## 7.1 Inputs

- Local video file.
- YouTube URL for an uploaded video.
- YouTube URL for a completed livestream/VOD.

A completed livestream is treated as recorded media. Do not implement live ingest, rolling buffers, or live chat analysis in the initial product.

## 7.2 Source quality

- Prefer 1080p when available.
- Fall back to the best available quality when 1080p is unavailable.
- Record the selected resolution, frame rate, duration, codecs, audio streams, and source identity.
- Explain when a source is unavailable due to deletion, privacy, age/region restrictions, access limitations, or other platform restrictions.
- Do not bypass access restrictions.

## 7.3 Rights and consent

Apply both:
- Channel-level policy.
- Per-source confirmation.

A public URL does not automatically establish permission for every intended reuse. Keep a clear confirmation record in the project. Do not provide legal conclusions; make the user responsible for confirming they have the rights/permission needed.

# 8. Project library and persistence

The application has a central project library. Each source video belongs to a project with:
- Source metadata and local path/URL.
- Rights confirmation.
- Analysis configuration.
- Candidate clips.
- Transcript and word timestamps.
- Speaker segments and corrections.
- Facecam detection result and manual adjustments.
- Caption settings and corrections.
- Render profiles and output files.
- Metadata suggestions and user edits.
- Upload approvals and publishing records.
- Job history and diagnostics.

Use stable project, source, clip, job, and render IDs. Track revisions so edits do not silently overwrite prior results.

Persist state in SQLite. Use migrations and transactional updates. Store large media separately from the database; the database should reference paths and metadata rather than contain video blobs.

# 9. Moment detection and candidate generation

## 9.1 Detection profile

Use one intelligent mixed profile combining available signals, rather than exposing multiple confusing profiles initially.

Potential signals include:
- Speech intensity and vocal emphasis.
- Laughter, shouting, surprise, excitement, and emotional changes.
- Audio energy and sudden changes.
- Game sound events.
- Scene changes and visual activity.
- Transcript semantics and contextual changes.
- Repeated or unusual events.
- Model-generated moment relevance.

Do not claim that a moment is objectively funny or exciting. Present a score/rationale and let the user decide.

## 9.2 Candidate controls

- User-configurable candidate limit.
- Support an unlimited setting, but guard against excessive processing and disk use.
- Configurable clip duration/boundaries.
- Avoid excessive overlap and near-duplicate candidates.
- Preserve source timestamps.
- Merge related signals into coherent candidate moments.
- Rank candidates and explain the main reasons for ranking.

## 9.3 Detection validation

Create test media or fixtures representing:
- Quiet gameplay.
- Excited speech.
- Laughter.
- Sudden sound effects.
- Multiple speakers.
- Long silence.
- Scene transitions.
- False positives from loud game audio.
- Moments with no facecam.

Candidate detection is a heuristic system. Expose uncertainty instead of pretending scores are ground truth.

# 10. Audio transcription

## 10.1 Default strategy

Use local Whisper inference by default to keep audio local and avoid depending on cloud request limits. A cloud transcription provider such as Groq may be offered as an optional provider, subject to current API limits, pricing, privacy implications, and availability.

Do not hardcode old provider limits. Verify official documentation during implementation.

## 10.2 Word-level timestamps

Word-level timing is a required feature, not an optional enhancement.

- Store each word with start and end timestamps on the original video timeline.
- Preserve punctuation and confidence where available.
- When processing audio chunks, rebase timestamps to the original timeline.
- Reconcile overlap between chunks to avoid duplicate or missing words.
- Validate timestamp monotonicity and ensure words remain within source duration.
- Preserve timing for unchanged words after text corrections.
- When a word is replaced, inherit the replaced span's timing where appropriate.
- Major transcript rewrites may require manual timing adjustment.

## 10.3 Runtime evaluation

Evaluate whisper.cpp and other suitable local runtimes against:
- Word timestamp quality.
- Hindi and code-switching performance.
- English performance.
- GPU and CPU support.
- VRAM/RAM usage.
- Windows and Fedora compatibility.
- Model licence and redistribution terms.
- Real processing speed on the user's hardware.

Do not select a runtime based only on popularity.

# 11. Speaker diarisation

Diarisation answers **who spoke when**; ASR answers **what was said**. These are separate tasks.

Proposed flow:
1. Transcribe audio and produce word-level timestamps.
2. Run a dedicated diarisation model to produce speaker segments.
3. Align words to speaker segments.
4. Assign provisional labels such as Speaker 1, Speaker 2, and Unknown.
5. Allow user to rename labels, e.g. Streamer or Friend.
6. Allow manual correction when diarisation is uncertain.

`pyannote.audio` is a candidate to evaluate, not a final dependency. Check current model access requirements, licence, language performance, overlapping speech behaviour, GPU/RAM needs, and Windows/Fedora compatibility.

Handle:
- Overlapping speakers.
- Voice chat.
- Game audio/music.
- Short utterances.
- Similar-sounding voices.
- Uncertain speaker boundaries.

Expose confidence/uncertainty. Never claim a real-world identity from a voice. Speaker labels are project-local labels supplied or confirmed by the user.

# 12. Facecam detection and composition

## 12.1 Goal

Detect a persistent webcam overlay in gaming footage, estimate its rectangle, and use it in the vertical output. The user can manually correct the result.

## 12.2 Proposed independent approach

Study mechanisms in the ClipMint reference repository, but implement independently; do not copy source code.

Potential pipeline:
1. Sample frames at intervals throughout the source.
2. Run a lightweight face detector.
3. Record face bounding boxes and positions.
4. Look for recurring faces in a stable screen region.
5. Inspect persistent edges/borders and overlay geometry.
6. Estimate candidate webcam rectangle(s).
7. Distinguish a persistent overlay from transient in-game cutscenes or menus.
8. Show the proposed region in a preview.
9. Let the user resize/reposition/correct it.
10. Save a source/game layout profile where useful.

The exact sampling interval and detector must be benchmarked; a prior reference approach described sampling roughly 20 frames, but that is not a fixed requirement.

## 12.3 Fallbacks

- Automatically detected webcam overlay.
- Manual webcam rectangle correction.
- Gameplay-only output when no facecam is found.
- Full-screen facecam as a separate crop mode if detected/selected.
- If multiple plausible webcam regions exist, ask the user to choose.

Do not confuse persistent webcam-panel detection with face tracking. Face tracking may be a later optional capability; it is not required to solve initial panel detection.

## 12.4 Vertical composition

Target output: 1080×1920.

When facecam is available:
- Gameplay occupies 60% of the vertical composition.
- Facecam occupies 40%.
- Maintain a stable, intentional split.
- Avoid stretching; use crop/scale rules.
- Preview the composition before rendering.

When no facecam is available, provide gameplay-only composition. The user must be able to correct the crop and panel geometry.

# 13. Captions and language handling

## 13.1 Language choices

- Default: Romanised Hindi (Hindi written using Latin characters).
- Selectable: English.
- Selectable: original spoken language.
- UI language: English only.

Do not transliterate every token indiscriminately. Preserve English words and code-switched phrases where appropriate.

## 13.2 Caption editing

- Word-level timing.
- Speaker labels where available.
- User-editable text.
- Style, size, colour, placement, and safe-area controls.
- Preview before rendering.
- Corrected text must retain timing when the underlying word/span is unchanged.
- Re-render from original media after edits.

## 13.3 Caption quality

Validate:
- No captions outside the clip duration.
- No negative or reversed timestamps.
- No unintended duplicate words from chunk boundaries.
- No unreadable text against the background.
- Safe margins for vertical video.
- Correct handling of punctuation and code-switching.
- Consistent line wrapping and timing.

# 14. Rendering and media engine

## 14.1 Output settings

- Vertical: 1080×1920.
- FPS selectable: 30 or 60.
- Audio preserved and synchronised.
- Gameplay/facecam split 60:40 where facecam exists.
- Caption overlay configurable.
- User-selectable output location and retention.

## 14.2 Encoding

- Prefer NVIDIA NVENC when supported by the installed GPU driver and FFmpeg build.
- Detect encoder availability at runtime.
- Fall back to CPU encoding when NVENC is unavailable or fails.
- Do not assume a particular FFmpeg build contains `h264_nvenc`.
- Show which encoder was selected and why.

## 14.3 Render validation

Check:
- File exists and is readable.
- Correct dimensions.
- Correct FPS.
- Duration within expected clip boundaries.
- Audio stream present when source has audio.
- Audio/video synchronisation.
- No accidental black frames or blank output.
- Correct caption and facecam placement.
- Render failure leaves the source and project intact.

# 15. GPU and resource scheduling

The user's current development hardware is an ASUS TUF F15 with Intel Core i7-13620H, NVIDIA RTX 4050 6GB VRAM, and 16GB system RAM. Treat this as a development test machine, not a universal minimum system requirement.

## 15.1 Scheduler

Implement a central resource-aware scheduler:
- Detect available GPU, VRAM, RAM, CPU threads, and encoders at runtime.
- Estimate task resource requirements where possible.
- Maintain a configurable safety reserve.
- Start conservatively with one heavy GPU task at a time.
- Permit safe concurrency only after measurement and testing.
- Prevent competing inference jobs from exhausting VRAM.
- Allow CPU/lightweight tasks to run in parallel where safe.
- Provide queue, pause, resume, cancellation, and failure states.

## 15.2 Suggested processing order

A conservative initial pipeline:
1. Extract audio.
2. Run transcription.
3. Release model/GPU resources.
4. Run diarisation.
5. Release resources.
6. Run visual analysis and facecam detection.
7. Render using NVENC if available.

This is a starting schedule, not a rule that every CPU operation must be serial. Benchmark and adjust based on measured resource use.

## 15.3 CPU fallback

The application must remain usable without a compatible NVIDIA GPU. CPU processing may be slower; communicate that honestly.

# 16. Job queue, caching, and recovery

A persistent job queue is required.

Each job should have:
- Stable ID.
- Project/source association.
- Stage and progress.
- Created/started/updated timestamps.
- Status: queued, running, paused, completed, failed, cancelled.
- Retry count and structured error.
- Resource requirements/usage where available.
- Cancellation support.
- Dependency relationships.

Requirements:
- Configurable concurrency.
- Safe GPU scheduling.
- Persist queue across restarts.
- Resume from last successful stage where safe.
- Cache transcription and analysis outputs.
- Reuse cached results when only caption style or render settings change.
- Invalidate only affected stages when inputs/configuration change.
- Avoid duplicate uploads after restart.
- Show progress and realistic estimates when measurable.
- Never invent progress percentages.

# 17. Storage and retention

Provide configurable controls for:
- Original source retention.
- Working cache.
- Transcripts and analysis data.
- Projects and metadata.
- Rendered exports.
- Diagnostics/logs.
- Maximum storage budget.
- Manual cleanup.

Safety rules:
- Never delete an original source while a project still depends on it.
- Warn before deleting files that cannot be recreated.
- Do not let unlimited candidate generation silently exhaust storage.
- Show storage usage by category.
- Support cleanup of regenerable caches.
- Keep project history and output references consistent after cleanup.

# 18. AI metadata generation and validation

## 18.1 Model role

Nemotron is the preferred metadata-generation model in the current design. Access it through the central gateway. Keep the model replaceable.

Metadata generation should be batched across clips where practical rather than making an unnecessarily large number of separate requests.

Each clip must receive its own subject/context analysis. Do not blindly inherit a game name from the source video's title if the recording changes games or contains unrelated material.

## 18.2 Expected output

For each clip, generate:
- Five ranked title options.
- Two description options.
- Ranked tags.
- Three to five hashtags.
- Separate hook text.
- Search phrase.
- Short explanation/rationale.

The user can edit all generated fields.

## 18.3 Packaging principles

- Title should identify the confirmed subject/moment and be concise.
- Description opening should communicate the hook/search phrase.
- Tags should be relevant and ranked by importance.
- Hashtags should be limited to a useful 3–5.
- Hook text is distinct from the title.
- Avoid repeated title openings across a batch.
- Avoid filler and generic claims.
- Do not promise something the clip does not deliver.

## 18.4 Deterministic validator

A deterministic validator ranks/checks model suggestions. It should evaluate:
- Evidence support for named games/people/events.
- Subject relevance.
- Title length and formatting.
- Duplicate title openings.
- Filler and generic wording.
- False promises or exaggerated claims.
- Tag and hashtag relevance.
- Required output structure.
- Unsupported claims.

A game/person name must not be presented as confirmed unless supported by reliable visual or other evidence. A source title alone is not sufficient proof when the clip's actual content differs.

Keep model judgement and deterministic checks separate. Record validator findings and explain why a suggestion was downgraded.

## 18.5 Caption text versus metadata

Caption transcript text and YouTube title/description/tags are separate data domains. Do not confuse transcript corrections with upload metadata edits.

# 19. Central AI Gateway Manager and rate controller

This is an explicit core requirement.

All AI requests from all application features must pass through one central backend controller. No feature may call an external model provider directly.

## 19.1 Configuration

Global/provider settings:
- Provider/gateway name.
- Gateway base URL.
- Secure API key reference.
- Requests per minute.
- Maximum concurrent requests.
- Minimum inter-request delay.
- Retry attempts.
- Backoff policy.
- Respect Retry-After.
- Daily request limit.
- Daily spending limit.
- Default model.
- Provider enable/pause state.

Project-level settings:
- Optional model override.
- Optional project-specific usage reporting/budget policy.
- Project-specific prompt/configuration where justified.

Important: project-level model overrides do **not** create separate provider rate limits. All projects share actual provider/account-level caps through the central controller.

## 19.2 Behaviour

- Central request queue.
- Persistent queued requests where appropriate.
- Usage history by provider and project.
- Rate-limit detection (429).
- Billing/payment error detection (402).
- Authentication error detection (401).
- Timeout and transient failure handling.
- Respect Retry-After.
- Exponential backoff with jitter.
- Bounded retries.
- Pause provider when blocked by rate limit/billing/configuration.
- Resume after cooldown or user action.
- User-visible pause/resume controls.
- Never retry permanent failures indefinitely.
- Never silently switch providers/models.
- Never log secrets.

Provider defaults are examples only. They must be configurable and should not be treated as universal quotas.

# 20. YouTube integration and publishing

## 20.1 Account scope

- One connected YouTube channel initially.
- OAuth 2.0 through the official YouTube Data API.
- Desktop application OAuth flow.
- Secure local storage for tokens and refresh tokens.
- Clear connected/disconnected/expired state.

The agent may assist with Google Cloud Console setup using an available desktop connector, but:
- The user performs sign-in and consent.
- Never ask the user to reveal a Google password.
- Never copy tokens/client secrets into chat or source control.
- Pause for user approval at sensitive steps.
- Verify actual connector capabilities before desktop automation.

## 20.2 Upload features

Support:
- Title.
- Description.
- Tags.
- Privacy selection.
- Category where supported.
- Thumbnail where supported.
- Immediate upload/publishing.
- Scheduled publishing.
- Individual approval.
- Batch approval.
- Upload progress and status.
- YouTube video ID persistence.
- Resumable uploads.
- Safe retry and duplicate prevention.
- Processing delays and quota errors.

## 20.3 Approval

No automatic public publishing without explicit approval. A batch workflow may allow the user to approve multiple clips, but the approval must be clear and deliberate.

## 20.4 API correctness

Verify current official YouTube API documentation during implementation. Quotas, verification requirements, upload restrictions, privacy defaults, and scheduling behaviour can change. Do not rely on old tutorials or assumed quota numbers.

# 21. Review and editing studio

The user must be able to:
- Browse candidate clips.
- Preview source and candidate.
- Adjust clip start/end.
- Accept/reject candidates.
- Correct webcam rectangle.
- Switch to gameplay-only.
- Correct speaker labels.
- Edit transcript/captions.
- Choose caption language and style.
- Preview final vertical layout.
- Select render FPS.
- Edit titles/descriptions/tags/hashtags.
- Approve or reject upload.
- Select immediate or scheduled publishing.

Edits should be versioned or otherwise recoverable. Re-render from the original source.

# 22. Adaptive learning from review decisions

The system may provide feedback insights based on accepted/rejected clips and user edits.

- Learning/adaptation must be explicitly opt-in.
- Default should be disabled until the user enables it.
- Explain what feedback is stored and how it influences future ranking.
- Provide controls to view/reset learned preferences.
- Do not silently train or transmit private content.
- Keep deterministic user preferences distinct from model training.

# 23. Project history and updates

## 23.1 Project history

Maintain a central library of projects and each project's processing history, clip revisions, renders, and publishing records.

## 23.2 Updates

- Notify the user when an update is available.
- The user chooses when to install.
- Do not automatically install updates without user consent.
- Investigate signed updates, integrity verification, rollback, and platform-specific update mechanisms.

# 24. Logging, diagnostics, and security

- Local structured logs.
- Exportable diagnostics bundle.
- Redact API keys, OAuth tokens, personal data, and sensitive paths.
- User can review what will be exported.
- Do not include source video/audio by default in diagnostics.
- Avoid logging transcript content unless necessary and clearly controlled.
- Secure IPC between Rust and workers.
- Validate worker output and external API responses.
- Avoid shell command construction from untrusted input.
- Keep dependency and model licences documented.
- Do not commit `.env`, OAuth files, tokens, databases with private data, source media, model weights, caches, or build artefacts.

# 25. Reference repository: ClipMint

Reference repository supplied for study: `https://github.com/kleZ799/clipmint`.

Use it to understand mechanisms and product ideas, not as a codebase to copy. Implement independently.

Mechanisms worth studying:
- Batch SEO/metadata generation across clips.
- Multiple ranked title/description suggestions.
- Ranked tags and a small hashtag set.
- A separate hook field and search phrase.
- Per-clip visual subject analysis.
- Deterministic validation of generated metadata.
- Word-level caption timing and editing.
- Webcam region detection and manual correction.
- YouTube publishing metadata and status persistence.

Important accuracy rules:
- Do not assume the source video title describes every clip.
- Do not name unconfirmed games or people.
- Do not promise events not present in the clip.
- Avoid repeated title openings and filler.
- Preserve timing when correcting words.
- Re-render from original media.

Do not copy ClipMint source code, assets, or proprietary material. Record any useful ideas and implement a clean independent design. Verify current YouTube recommendations against official sources rather than treating a repository playbook as authoritative policy.

# 26. Hardware and performance context

Development test machine:
- ASUS TUF F15.
- Intel Core i7-13620H.
- NVIDIA RTX 4050 Laptop GPU, 6 GB VRAM.
- 16 GB system RAM.
- Windows 11 and Fedora 44 dual boot.

Implications:
- Avoid loading multiple large models into VRAM simultaneously.
- Measure actual memory use and performance.
- Provide CPU fallback.
- Make model choice/configuration adjustable.
- Do not hardcode this machine as the minimum requirement.
- Test GPU drivers and FFmpeg encoder availability separately on both operating systems.

# 27. UX and visual identity

Desired appearance: dark gaming/editor production studio.

Core screens:
1. Home/project library.
2. New project/source ingestion.
3. Processing queue.
4. Candidate review.
5. Clip editor/preview.
6. Captions and speaker editor.
7. Metadata editor.
8. Publishing queue/calendar.
9. Settings.
10. Diagnostics.

Design principles:
- Dark, clean, purposeful.
- Strong hierarchy and readable typography.
- Restrained accent colours.
- Clear state labels and progress.
- Keyboard accessibility.
- No fake controls.
- No cluttered generic admin-dashboard aesthetic.
- English only.

# 28. Build plan and milestones

Build incrementally. The phases below are a roadmap, not permission to generate all modules at once.

## Phase 0 — Repository and engineering foundation
- Confirm project directory and Git state.
- Confirm exact GitHub remote URL before configuring/pushing.
- Initialise Rust workspace and desktop shell only after inspecting existing files.
- Add README, `.gitignore`, contribution guidance, licence decision, CI skeleton, and these project instructions.
- Establish formatting/lint/test commands.
- Verify Windows and Fedora build prerequisites.
- First genuine milestone commit after tests.

## Phase 1 — Desktop shell and project persistence
- Tauri 2 + React/TypeScript shell.
- Dark application frame and navigation.
- SQLite schema/migrations.
- Create/open/list projects.
- Basic settings and diagnostics.
- Test app launch and persistence on both OS.

## Phase 2 — Local media ingestion
- Select local file.
- Probe media with FFmpeg.
- Store source metadata.
- Validate file and path handling.
- Show source details and errors.
- Add tests using small legal fixture files.

## Phase 3 — Persistent job system and resource manager
- Job state model.
- Queue persistence.
- Cancellation/retry.
- Resource detection.
- Conservative GPU concurrency.
- Restart/recovery tests.

## Phase 4 — Transcription
- Evaluate and select local Whisper runtime.
- Extract audio.
- Word-level timestamps.
- Chunk timestamp reconciliation.
- Transcript UI.
- CPU/GPU benchmarks.

## Phase 5 — Diarisation
- Evaluate model/toolkit.
- Speaker segments.
- Word alignment.
- Speaker correction UI.
- Uncertainty handling.

## Phase 6 — Candidate detection
- Mixed detection pipeline.
- Configurable candidate limit.
- Ranking/rationale.
- Candidate review and boundary correction.

## Phase 7 — Facecam detection and composition
- Frame sampling.
- Face/overlay detection.
- Manual correction.
- Gameplay-only fallback.
- 60:40 vertical composition preview.

## Phase 8 — Captions and rendering
- Romanised Hindi, English, original-language options.
- Caption timing/editing.
- 1080×1920 output.
- 30/60 FPS.
- NVENC/CPU fallback.
- Output validation.

## Phase 9 — Metadata generation
- Nemotron via gateway.
- Central rate controller.
- Batch generation.
- Deterministic validator.
- User editing and approval.

## Phase 10 — YouTube connection and publishing
- OAuth setup.
- One channel.
- Upload and resumable transfer.
- Privacy and scheduling.
- Approval flow.
- Persist upload state and IDs.

## Phase 11 — Storage, diagnostics, adaptive feedback
- Retention controls.
- Cache cleanup.
- Diagnostics export/redaction.
- Opt-in feedback insights/adaptation.

## Phase 12 — Packaging and hardening
- Windows portable/installer.
- Fedora packages where supported.
- CI and tests on both OS.
- Dependency checks.
- Update notification/consent.
- Security and performance review.

# 29. Testing strategy

Testing is part of each phase, not a final cleanup task.

Required categories:
- Rust unit tests.
- Database migration and persistence tests.
- IPC contract tests.
- Worker process lifecycle tests.
- Media fixture tests.
- Timestamp correctness tests.
- Queue restart/cancellation/retry tests.
- GPU unavailable and NVENC unavailable tests.
- AI gateway rate-limit/billing/auth error tests using mocked providers.
- YouTube upload state tests using mocks before real OAuth/upload.
- UI component and workflow tests.
- Playwright end-to-end tests if available.
- Windows and Fedora build/smoke tests.

Never upload real content to a test channel without the user's explicit approval. Use private/unlisted test settings only when the user authorises a real integration test.

# 30. GitHub workflow

The user wants a genuine, active contribution history.

- Initialise Git only after checking for an existing repository.
- Never overwrite existing user work.
- Confirm Git identity and verified GitHub email.
- No Clipper remote URL has been confirmed yet; do not invent one.
- Ask for the exact remote URL when remote setup is needed.
- Commit meaningful tested milestones.
- Push only to the confirmed repository and branch.
- Never force-push without explicit approval.
- Keep secrets, tokens, media, models, caches, build output, and private databases out of Git.
- Verify every push and report commit hash/branch.
- Do not make empty or artificial commits to inflate the contribution graph.

# 31. Agent collaboration and session reporting

The user wants an ultra-vibe coding workflow: the agent should actively inspect, plan, implement, test, and maintain the project rather than merely giving a tutorial.

Use available skills and connectors only after verifying them. The supplied Claude Desktop screenshots show `agent-desktop`, `playwright`, and `rea` local-dev connectors, and built-in Web search/Web fetch controls. Their exact tools and permissions must be inspected at runtime.

Use desktop automation for setup only when it is supported and safe. Pause for user sign-in, consent, credential entry, destructive operations, public publishing, and other sensitive approvals.

At the end of each milestone, report:
- What now works.
- What files/modules changed.
- Tests/builds actually run.
- Results and failures.
- What remains incomplete.
- Any decision needed from the user.
- Commit/push result with hash and branch.
- Next concrete milestone.

# 32. Definition of done

A feature is done only when:
- Its user-visible behaviour works.
- Inputs and failure cases are handled.
- Relevant tests exist and pass.
- It does not violate privacy/security constraints.
- It is documented where appropriate.
- It behaves consistently on supported OS targets, or limitations are explicitly stated.
- The UI does not misrepresent unsupported behaviour.
- The user can verify the result.

A generated file, mock screen, placeholder API, or untested code path is not a completed feature.

---

# Appendix A — Key decisions at a glance

| Topic | Agreed direction |
|---|---|
| Product | Local-first gaming Shorts production studio |
| Source | Local files, YouTube uploads, archived VODs |
| Live monitoring | Out of initial scope |
| Quality | Prefer 1080p; fallback |
| Detection | One intelligent mixed profile |
| Candidates | Configurable limit, unlimited option with safeguards |
| Facecam | Automatic detection + manual correction |
| Layout | 60% gameplay / 40% facecam |
| Captions | Romanised Hindi default; English/original selectable |
| Speakers | Diarisation + manual correction |
| Output | 1080×1920 |
| FPS | 30 or 60 |
| Encoding | NVENC preferred, CPU fallback |
| Review | Preview, approve/reject, basic corrections |
| Queue | Persistent, configurable, GPU-aware |
| Metadata | Nemotron + deterministic validator |
| YouTube | One channel; individual/batch approval |
| Scheduling | Immediate or scheduled |
| Adaptive learning | Opt-in only |
| OS | Windows 11 + Fedora 44 |
| UI | Dark gaming/editor, English |
| Distribution | Portable + installable |
| Logs | Local + exportable, redacted |
| GitHub | Genuine milestone commits; remote URL must be confirmed |

# Appendix B — Open implementation decisions

These are engineering choices to resolve with evidence during the relevant phase, not reasons to delay the initial repository foundation:
- Exact Whisper runtime/model.
- Exact diarisation model and licence/access requirements.
- Face detector and sampling strategy.
- SQLite access layer and migration tooling.
- Worker IPC protocol details.
- Minimum hardware requirements.
- Exact FFmpeg distribution strategy on each OS.
- Final packaging formats and code-signing approach.
- Current YouTube API verification/quota requirements.
- Exact Nemotron model identifier and provider route.
- Exact GitHub repository URL and branch.
- Final app name/icon/branding assets.

Do not reopen already-set product decisions unless implementation evidence reveals a genuine blocker. Explain the evidence and propose the smallest change needed.
