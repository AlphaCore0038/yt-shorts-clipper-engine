# Clipper Reference Architecture Research

> **Status:** Research report — plan-mode research, build-mode deliverable. No application source code was modified. No implementation commits were created. No push to GitHub was made.

---

## 1. Executive summary

This report documents a research investigation into four reference repositories in the AI clip-generator / Shorts-production space, performed to inform Clipper's Phase 3 (Transcription) and later engineering decisions. All four repositories were verified as existing, public, and accessible on GitHub.

**Important limitation:** The REA MCP connector was not used for this research. Its exposed tools cover binary analysis (jeb, frida, rizin, Android APK, WASM, Go binaries, Mach-O) and web page/network inspection — not GitHub repository source inspection. Repository facts below were therefore gathered via direct reads of each project's GitHub page (README and linked documentation). No source code was cloned, copied, or incorporated into Clipper; findings are used for architectural comparison only, per `CLIPPER_MASTER_SPEC.md` §25 ("Study mechanisms ... implement independently; do not copy source code").

**Reference repositories verified:**

| # | Repository | URL | Status | Stars | Forks | Commits | Primary language | Licence |
|---|---|---|---|---|---|---|---|---|
| 1 | PeakCut | https://github.com/haziqahmedqasmi/PeakCut | Verified — exists, public | ~2.3k | 677 | 104 (main) | Python | MIT |
| 2 | Clipper Engine | https://github.com/rrobin9/clipper-engine | Verified — exists, public | 82 | 14 | 5 (main) | (desktop wrapper, binaries) | Not stated in README |
| 3 | OpenShorts | https://github.com/mutonby/openshorts | Verified — exists, public | 10.4k | 2.2k | 811 (main) | Python | MIT |
| 4 | ClipMint | https://github.com/kleZ799/clipmint | Verified — exists, public | 81 | 20 | 734 (main) | Python | MIT |

All four share Clipper's core mission: turn long-form video (podcasts, streams, VODs, interviews) into captioned vertical 9:16 Shorts/TikToks/Reels with AI moment detection, local transcription, reframing, and platform publishing. Their differences in stack, scope, and trade-offs are the substance of this report.

---

## 2. Verification results for all four repositories

### 2.1 PeakCut — https://github.com/haziqahmedqasmi/PeakCut

**Verification:** Repository exists, is public, and is accessible. README fully read.

- **Maintainer:** Haziq Qasmi (haziqahmedqasmi / haziqqasmi.com)
- **Official site:** peakcut.live (hosted full version); this repository is the free self-hosted "bring your own AI key" edition.
- **Tech stack (from README):** Python 3.10+, FastAPI (`studio/`), ffmpeg + yt-dlp for video work, sherpa-onnx with NVIDIA Parakeet (English, CC-BY-4.0) and FastConformer (Arabic) for local speech-to-text, SQLite (local) / PostgreSQL (server), Docker + docker-compose + Caddy for deployment, plain HTML/CSS/JS frontend (no build step), AGENTS.md for contributors.
- **Scope:** Local file, YouTube/Twitch/Kick URL, or live-stream recording with rolling-buffer live clipping. Posts to YouTube, Instagram, TikTok.
- **AI:** Bring-your-own-key chat model (Gemini, OpenAI, Grok, Groq, OpenRouter, Claude, DeepSeek, Mistral, local Ollama/LMStudio, or any OpenAI-compatible endpoint) for clip ranking and title writing. STT runs locally — audio never leaves the machine.
- **Notable mechanism:** "Buffered quality review" — waits 10–15 min, examines frames + transcript together, makes at most one clip per batch only when two checks approve; vision-capable model required.
- **Licence:** MIT (code); caption fonts under SIL Open Font License; name/logo trademarked separately.

### 2.2 Clipper Engine — https://github.com/rrobin9/clipper-engine

**Verification:** Repository exists, is public, and is accessible. README/GUIDE.md read. Note: this is a *minimal* repository — it contains only README.md, GUIDE.md, and THIRD_PARTY_NOTICES.md. The actual application is distributed as pre-built release binaries (Mac arm64, Windows x64), not source.

- **Maintainer:** rrobin9
- **Official site:** clipperengine.vercel.app
- **Scope:** Niche product — clips GTA 6 streams on Twitch/YouTube/Kick, widescreen + 9:16 with captions. Desktop app for Mac (14+) and Windows (10/11). Runs a local server on `http://localhost:7377`, opened in the browser, optionally installed as a PWA. Not code-signed; release page lists SHA-256 hashes.
- **Pipeline:** Stream dashboard (chat velocity ranking), "Clip it now" (best moment of last 3 min or last 15 s–2 min), Mark start/end for exact clips, Video Garage for trim/layout/approve/export. Captions model (~500 MB) downloads on first run. Clips saved to Movies/Clipper Engine (Mac) or Videos\Clipper Engine (Windows).
- **Limitation for research:** No source code in the repository; only release binaries and docs. Cannot inspect architecture, stack, or implementation details beyond the README.

### 2.3 OpenShorts — https://github.com/mutonby/openshorts

**Verification:** Repository exists, is public, and is accessible. README fully read (large, well-documented). File listing shows a substantial, mature codebase.

- **Maintainer:** mutonby
- **Official site:** www.openshorts.app/ (hosted cloud, paid from $12/mo); this repository is the free self-hosted MIT edition.
- **Tech stack (from README):** Python 3.11, FastAPI, google-genai, faster-whisper, ultralytics (YOLOv8), mediapipe, opencv-python, yt-dlp, FFmpeg, httpx; React 18, Vite 4, Tailwind CSS 3.4 frontend; Docker + Docker Compose; AWS S3; Upload-Post for publishing; Google Gemini, fal.ai, ElevenLabs AI APIs.
- **Scope:** Three tools in one — Clip Generator (long video → 9:16 shorts), AI Shorts (UGC videos with AI actors), YouTube Studio (titles/thumbnails/descriptions). MCP server (`/mcp`), REST API (`/docs` OpenAPI), webhooks, CLI, n8n workflow, agent skill.
- **Pipeline:** Ingest (YouTube via yt-dlp or local upload) → Transcribe (faster-whisper, or Parakeet on GPU, word-level timestamps) → Detect (PySceneDetect scene boundaries) → Analyze (Gemini 3.1 Flash-Lite ranks 3–15 viral moments, 15–60s each, with virality score) → Extract (FFmpeg precise cutting) → Reframe (AI vertical cropping with subject tracking: TRACK/GENERAL/SPLIT/SCREENCAST layouts) → Effects (subtitles, hooks, AI video effects) → Publish (S3 backup + Upload-Post social distribution).
- **Notable mechanisms:** Runs fully local with Ollama/LM Studio/vLLM for the moment picker (LLM_BASE_URL); per-video layout selection; AI voice dubbing (ElevenLabs, 30+ languages); AI UGC actors; MCP server for AI agents; completion webhooks; S3-compatible storage; NVENC GPU rendering optional.
- **Licence:** MIT (code); cloud service is separate and paid.

### 2.4 ClipMint — https://github.com/kleZ799/clipmint

**Verification:** Repository exists, is public, and is accessible. README fully read (very detailed). Note: ClipMint is the reference repository named in `CLIPPER_MASTER_SPEC.md` §25 ("Reference repository: ClipMint ... Use it to understand mechanisms and product ideas, not as a codebase to copy. Implement independently.").

- **Maintainer:** Parth Bhadana (kleZ799)
- **Official site:** clipmint.dev
- **Scope:** Local-first AI clip generator for podcasts, interviews, vlogs, tutorials, gaming streams. Windows/Mac/Linux desktop app (single .exe, no Python/ffmpeg install required). Local Whisper (faster-whisper), webcam-over-gameplay crop, YouTube upload. No subscription, no per-clip credits, no watermark; video never uploaded unless user presses Upload; only transcript text goes to the AI ranker.
- **Tech stack (from README/docs):** Python desktop application (main.py, desktop.py), shorter_generator/, webapp/, tests/, docs/, site/, assets/. requirements-*.txt per platform (windows, linux, mac, nvidia, local, web, build). ffmpeg bundled. updates self via GitHub release SHA-256 verification. Database/AppData storage per video title + date.
- **Pipeline:** Fetch (sound-first overlap: downloads audio first, transcribes while video downloads) → Transcribe (faster-whisper locally) → Rank (fallback ladder: Gemini → Groq → OpenRouter → Ollama → OpenAI → Claude; free before paid; spare Gemini keys; per-key quota tracking) → Reframe (webcam-over-gameplay, face-following crop, or centre crop) → Caption (word-by-word, four styles, ten fonts, emoji, B-roll, music, sound effects, reactions, logo) → Edit (drag frame, manual webcam mark, caption text edit, title across top) → Package (ranked titles/descriptions/tags, editable) → Publish (YouTube now or scheduled, one clip or whole run; multiple channel profiles).
- **Notable mechanisms:** fallback ladder for AI providers; per-video "kind of video" detection (stream/gaming, vlog, podcast/interview, tutorial, sports/fights) with different ranking rules per kind; chat replay burst detection ("WHAT" bursts ranked against usual chat pace); no near-duplicate suppression (>25% shared footage = one clip); per-clip "Why it ranked" explanation (Hook/Moment/Look/Energy/Pace/Chat bars); pause/resume/stop/delete runs; auto-shutdown when done; desktop notifications on completion; light/dark theme; per-channel profiles with own logo/sign-in/views.
- **Licence:** MIT (code); name/logo not covered by licence.

---

## 3. Individual repository analysis

### 3.1 PeakCut

**Architecture:** Python monolith, FastAPI backend (`studio/`), plain HTML/CSS/JS frontend (`web/`, no build step), `studio/ai.py` as the single AI-provider integration point ("Add a provider here"). Data per user: accounts in DB, videos/clips in per-user folders. `PEAKCUT_DATA` env var controls storage root; `.env`, `secrets/`, and user data gitignored.

**Strengths:**
- Clear single-AI-provider integration point (`studio/ai.py`) — easy to extend/swap providers.
- Local STT with NVIDIA Parakeet/FastConformer (CC-BY-4.0) — audio never leaves the machine.
- Buffered quality review (two-check gating) — good model for uncertainty handling in moment detection.
- Bring-your-own-key with many provider options; model fallbacks tried in order.
- Per-user data isolation; storage relocation in UI.

**Weaknesses / not for Clipper:**
- Live-stream rolling buffer is explicitly out of Clipper's initial scope (`CLAUDE.md` §2).
- Multi-platform posting (YouTube + Instagram + TikTok) out of scope (Clipper: YouTube only).
- Python-only stack — conflicts with Clipper's "Rust owns orchestration" principle (`CLAUDE.md` §3).
- AGENTS.md exists — good contributor onboarding practice to emulate.

### 3.2 Clipper Engine

**Architecture:** Desktop wrapper around a local web server (`localhost:7377`), opened in the user's browser, optionally installed as a PWA. Pre-built binaries only (Mac arm64, Windows x64); not code-signed; SHA-256 hashes published on releases.

**Strengths:**
- Single-machine local server model matches Clipper's local-first intent.
- SHA-256 release verification is a good supply-chain practice.
- Simple download-and-run distribution model.

**Weaknesses / not for Clipper:**
- No source code available — cannot inspect stack, pipeline, or architecture beyond README.
- Niche GTA-6-stream focus; not generalizable to Clipper's broader use case.
- Browser-wrapped desktop app vs Clipper's Tauri 2 native shell decision.
- Minimal repository (5 commits) — appears experimental/early-stage.

### 3.3 OpenShorts

**Architecture:** Large, mature monorepo. Python 3.11/FastAPI backend + React 18/Vite/Tailwind frontend. Docker Compose orchestration (backend, render-service, worker, cloud variants). S3-compatible storage. Async job queue with configurable concurrency; optional NVIDIA GPU rendering (NVENC). MCP server + REST API + webhooks + CLI + agent skill.

**Strengths (highly relevant to Clipper):**
- **Per-video layout selection** (TRACK/GENERAL/SPLIT/SCREENCAST) — directly relevant to Clipper's facecam/gameplay composition decisions (`CLIPPER_MASTER_SPEC.md` §12).
- **faster-whisper with word-level timestamps** — directly relevant to Clipper's Phase 3 transcription requirement (§10.2).
- **Local-LLM option (Ollama/LM Studio/vLLM)** — aligns with Clipper's "replaceable engines" and "local by default" principles (`CLIPPER_MASTER_SPEC.md` §3/#5.1).
- **Gemini → local fallback** for moment picking — relevant to Clipper's AI gateway replaceability (§5).
- **MCP server + REST API + webhooks + CLI** — strong extensibility model; Clipper's gateway could learn from this.
- **PySceneDetect scene boundaries + Gemini virality scoring** — candidate detection signals relevant to Clipper §9.
- **GPU/CPU encoder probe at startup (`FFMPEG_ENCODER=auto`)** — directly relevant to Clipper's NVENC-detection requirement (§14.2).
- **8 GB VRAM sufficient for `large-v3-turbo` fp16 + detection models** — useful hardware sizing data for Clipper's RTX 4050/6 GB dev machine (§26).
- **Agent skill following agentskills.io standard** — relevant to Clipper's skills catalogue (`Skills.md`).

**Weaknesses / not for Clipper:**
- Multi-tool scope (AI Shorts UGC actors, YouTube Studio) is beyond Clipper's scoped product.
- Cloud/paid model with upload-post auto-publishing — Clipper is YouTube-only with explicit approval (§20.3).
- Python stack — conflicts with Clipper's Rust-first principle.
- Docker-centric deployment vs Clipper's portable/installable desktop intent (§4.2).

### 3.4 ClipMint (reference repo named in spec §25)

**Architecture:** Python desktop application (single .exe, no Python/ffmpeg install required for end users). Modules: `main.py`, `desktop.py`, `shorts_generator/`, `webapp/`, `tests/`, `docs/`, `site/`. Per-platform requirement files. Self-updates via GitHub release with SHA-256 verification. Storage per video title + date under AppData.

**Strengths (highly relevant to Clipper — this is the named reference):**
- **Fallback ladder for AI providers** (Gemini → Groq → OpenRouter → Ollama → OpenAI → Claude; free before paid; spare Gemini keys; per-key quota tracking) — directly relevant to Clipper's central gateway requirement (§19) and replaceable-model principle.
- **Per-video "kind of video" detection** with different ranking rules (stream/gaming, vlog, podcast/interview, tutorial, sports/fights) — relevant to Clipper's mixed-profile detection (§9) and "do not inherit game name from title" rule (§18.1).
- **Chat replay burst detection** (ranked against usual chat pace; "just subbed" floods excluded) — a concrete signal for moment detection relevant to Clipper §9.
- **No near-duplicates** (>25% shared footage = one clip) — relevant to Clipper §9.2.
- **Per-clip "Why it ranked" explanation** (Hook/Moment/Look/Energy/Pace/Chat bars) — directly relevant to Clipper's "present a score/rationale" requirement (§9.1) and deterministic validator (§18.4).
- **Dead-air removal, punch-ins, emoji pops, B-roll, music, sound effects, reactions, logo** — relevant to Clipper's rendering phase (§14).
- **Pause/resume/stop/delete runs; auto-shutdown; desktop notifications** — relevant to Clipper's observable/recoverable job requirement (§3/#16).
- **Processor auto-detection (NVIDIA/Intel/AMD/Mac NVENC; CPU fallback if driver misbehaves)** — directly relevant to Clipper §15.3.
- **Sound-first overlap (transcribe while video downloads)** — a strong pipeline optimization relevant to Clipper §15.2.
- **Multiple channel profiles with own logo/sign-in/views** — beyond Clipper's one-channel scope (§20.1) but useful context.
- **docs/case-study.md ("five-minute engineering case study")** — named in README as architecture/hard-problems/numbers resource; worth reading for Clipper's own case-study needs.

**Weaknesses / not for Clipper:**
- Python stack — conflicts with Clipper's Rust-first principle.
- Multiple channel profiles beyond Clipper's initial one-channel scope.
- Mac build is beta/untrusted by maintainer; Linux build untested on real desktop — caution for Clipper's cross-platform claims (§4).
- Do not copy source code (spec §25) — implement independently.

---

## 4. Architecture comparison

| Dimension | Clipper (agreed) | PeakCut | Clipper Engine | OpenShorts | ClipMint |
|---|---|---|---|---|---|
| Core language | Rust (orchestration) | Python (FastAPI) | (binaries, unstated) | Python (FastAPI) | Python (desktop) |
| Desktop shell | Tauri 2 | Web (no build step) | Browser wrapper (localhost) | Web (React/Vite) | Python desktop (.exe) |
| UI | React + TS | HTML/CSS/JS | Browser page | React + Vite + Tailwind | (desktop) |
| DB | SQLite (SQLx candidate) | SQLite local / PostgreSQL server | (unstated) | (Python/DB, unstated in README) | AppData per video |
| Media operations | FFmpeg | ffmpeg + yt-dlp | ffmpeg (bundled, GPL) | ffmpeg + yt-dlp | ffmpeg (bundled) |
| Transcription | Local Whisper (default) | sherpa-onnx + NVIDIA Parakeet | (~500 MB model, first run) | faster-whisper / Parakeet (GPU) | faster-whisper (local) |
| Diarisation | (candidate: pyannote) | (not stated) | (not stated) | (not stated in README) | (not stated) |
| AI metadata | Nemotron via central gateway | Bring-your-own chat key | (not stated) | Google Gemini (3.1 Flash-Lite) | Fallback ladder: Gemini → Groq → OpenRouter → Ollama → OpenAI → Claude |
| AI gateway | Central, rate-controlled, replaceable | Single `studio/ai.py` file | (not stated) | (no gateway; direct provider keys) | Fallback ladder + spare keys |
| GPU encoding | NVENC preferred, CPU fallback, runtime detect | ffmpeg | ffmpeg | `FFMPEG_ENCODER=auto` probe + NVENC | NVENC auto-detect w/ driver fallback test |
| Platforms | Win11 + Fedora 44 (first-class) | Win/Mac/Linux (Python) | Mac 14+ / Win 10-11 | Docker (Linux) | Win/Mac/Linux (.exe) |
| Distribution | Portable + installer | Docker / pip | Zip binaries | Docker Compose | Single .exe |
| Licence | (pending user decision) | MIT | (not stated) | MIT | MIT |
| Publishing | YouTube only, explicit approval | YouTube + Instagram + TikTok | TikTok/Reels/Shorts export | Multi-platform via Upload-Post | YouTube now/scheduled + TikTok/IG one click |
| Live monitoring | Out of scope | Rolling-buffer live clipping | Live stream recording + clip | Out of scope | Out of scope (VODs) |
| Language | Romanised Hindi default captions | English default; Arabic model available | (not stated) | English (dubbing 30+ langs) | English default; Hinglish for Hindi speech |
| Key differentiating principle | Human-in-control, evidence-over-hallucination, local-first | Bring-your-own-key, buffered quality review | GTA-6 niche, no account | Multi-tool (clips + UGC actors + YT Studio), MCP server | Fallback ladder, per-video kind detection, no near-dupes |

---

## 5. Media-processing pipeline comparison

| Stage | Clipper (planned) | PeakCut | Clipper Engine | OpenShorts | ClipMint |
|---|---|---|---|---|---|
| Ingest | Local file / YouTube URL / VOD | Local file / YouTube, Twitch, Kick URL / live record | Twitch, YouTube, Kick live streams | YouTube URL or local upload | Local file / YouTube URL / VOD |
| Quality | Prefer 1080p, fallback best available | (not stated) | (not stated) | (not stated) | Source's real quality |
| Audio extraction | FFmpeg | ffmpeg | ffmpeg | ffmpeg | ffmpeg |
| Scene detection | (§9 signals incl. scene changes) | (not stated) | (not stated) | PySceneDetect | (frames + transcript) |
| Transcription | Local Whisper, word-level timestamps (§10) | sherpa-onnx + NVIDIA Parakeet / FastConformer (local) | (~500 MB captions model, first run) | faster-whisper / Parakeet (GPU), word-level | faster-whisper (local), word-level |
| STT language | Romanised Hindi default; EN/original selectable (§13) | English default; Arabic model optional | (not stated) | English (dubbing 30+ langs) | English default; Hinglish for Hindi |
| Diarisation | Dedicated runtime; user correction (§11) | (not stated) | (not stated) | (not stated) | (not stated) |
| Moment detection | One mixed profile; score + rationale (§9) | AI ranks moments; buffered quality review (2-check gate) | Chat velocity; "Clip it now" last 3 min | Gemini ranks 3–15 viral moments w/ virality score | Per-kind rules; chat bursts; no near-dupes |
| Facecam | Auto detect + manual correction; 60:40 (§12) | (not stated) | (not stated) | MediaPipe + YOLOv8 face tracking; TRACK/GENERAL/SPLIT/SCREENCAST | Webcam over gameplay; face-following crop; centre crop |
| Vertical output | 1080×1920 (§14) | 9:16 | 9:16 + widescreen | 9:16 | 9:16 |
| Reframing | Crop/scale, no stretch (§12.4) | (not stated) | (not stated) | AI vertical cropping w/ subject tracking | Webcam box found; drag to re-render from source |
| Captions | Word-level; style/size/colour/placement (§13) | (not stated) | Captions burned in | faster-whisper word-level; several styles | Word-by-word; 4 styles; 10 fonts; colours; 4 sizes; placement |
| Caption edit | User-editable; retain timing (§13.2) | (not stated) | (not stated) | Word-level cuts in editor | Fix misheard word; timing retained |
| Rendering | NVENC/CPU; validate output (§14) | ffmpeg | ffmpeg | FFmpeg; NVENC optional | ffmpeg; NVENC/CPU; ~12s per 30s clip |
| Effects | (§14 caption overlay configurable) | (not stated) | (not stated) | Subtitles, hooks, AI video effects | Dead-air cut, punch-in, emoji, B-roll, music, SFX, reactions, logo |
| Publish | YouTube, explicit approval, immediate/scheduled (§20) | YouTube + IG + TikTok, queue/auto-post | TikTok/Reels/Shorts export | Upload-Post to 7 platforms; schedule | YouTube now/scheduled; TikTok/IG one click |
| Storage mgmt | Configurable retention; never delete active source (§17) | Per-user folder; drive-full stop | Movies/Videos\Clipper Engine | S3-compatible; optional | Per-title+date folder; README of deletable files |

---

## 6. AI and transcription approaches

| Aspect | Clipper (agreed) | PeakCut | Clipper Engine | OpenShorts | ClipMint |
|---|---|---|---|---|---|
| STT runtime | Local Whisper (default); Groq optional (§10) | sherpa-onnx + NVIDIA Parakeet / FastConformer | (~500 MB model download, first run) | faster-whisper; Parakeet on GPU | faster-whisper (local) |
| Word-level timestamps | Required (§10.2) | (not stated) | (not stated) | Yes | Yes |
| STT language | Romanised Hindi default; EN/original (§13) | English default; Arabic model | (not stated) | English | English default; Hinglish for Hindi |
| Metadata AI | Nemotron via central gateway (§19) | Bring-your-own chat key | (not stated) | Google Gemini 3.1 Flash-Lite | Fallback ladder: Gemini → Groq → OpenRouter → Ollama → OpenAI → Claude |
| AI key handling | OS-secure storage; never log (§5, §6) | Key in dashboard/data folder; never shown again | (not stated) | Bring-your-own keys; hosted includes Gemini | Paste keys in settings; free before paid |
| Local model option | Python worker acceptable but not permanent dependency (§5.1) | Ollama / LMStudio / any OpenAI-compatible | (not stated) | Ollama / LM Studio / vLLM / llama.cpp / LocalAI / OpenRouter | Ollama (no key; transcript stays on PC) |
| Provider fallback | Never silently switch (§19.2) | Model fallbacks tried in order | (not stated) | Local LLM instead of Gemini | Fallback ladder on quota/retry budget |
| Cost transparency | (§5 daily spend limit) | AI usage page shows requests/tokens | (not stated) | <$0.01 per 10-min video (Gemini estimate) | Model costs shown (Claude billed) |
| Frame/vision analysis | (§18.1 evidence support) | Buffered quality review uses frames | (not stated) | Layout picker needs frames (Gemini) | Vision check of clip opening; frames never uploaded |

---

## 7. Rendering and encoder strategies

| Aspect | Clipper (planned) | PeakCut | Clipper Engine | OpenShorts | ClipMint |
|---|---|---|---|---|---|
| Output | 1080×1920; 30/60 FPS (§14) | 9:16 | 9:16 + widescreen | 9:16 | 9:16 |
| Facecam/gameplay split | 60:40; manual correction (§12) | (not stated) | (not stated) | TRACK/GENERAL/SPLIT/SCREENCAST per video | Webcam over gameplay; face crop; centre crop |
| Caption overlay | Configurable (§14) | (not stated) | Captions burned in | Several styles, burned in | 4 styles; 10 fonts; colours; 4 sizes; placement |
| Caption safe area | Safe margins for vertical (§13.3) | (not stated) | (not stated) | (not stated) | Captions on seam between panels |
| Edit after render | Re-render from original source (§10.2, §13.2) | (not stated) | Trim + layout switch | Word-level cuts; segments; framing; fast re-render | Drag frame; manual webcam mark; move captions; rewrite words; only that clip re-renders |
| Effects | (§14 caption overlay configurable) | (not stated) | (not stated) | Subtitles, hooks, AI video effects | Dead-air cut, punch-in, emoji, B-roll, music, SFX, reactions, logo |
| Render validation | Duration/FPS/streams/AV sync/black frames (§14.3) | (not stated) | (not stated) | Progress bar; export buttons enabled when done | Progress; notification on completion; pause/resume |
| GPU scheduling | Conservative; one heavy GPU task at a time (§15) | (not stated) | (not stated) | Configurable concurrency; optional NVENC | One heavy task; CPU/GPU auto-detect w/ driver fallback test |
| Pause/resume | Required (§16) | (not stated) | (not stated) | (not stated) | Pause suspends ffmpeg; resume picks up; stop keeps what's made |
| Auto-shutdown | (not stated) | (not stated) | (not stated) | (not stated) | "Shut down when clips are done" |

---

## 8. Reliability and job management

| Aspect | Clipper (planned) | PeakCut | Clipper Engine | OpenShorts | ClipMint |
|---|---|---|---|---|---|
| Job queue | Persistent, configurable, GPU-aware (§16) | (not stated) | (not stated) | Async job queue, configurable concurrency | Pause/resume/stop/delete runs |
| Job resume | Resume from last successful stage (§16) | (not stated) | (not stated) | (not stated) | Resume picks up where it left off |
| Progress | Never invent progress (§16) | (not stated) | Progress bar per clip | (not stated) | Stage progress; notification when done |
| Cancellation | Required (§3, §16) | (not stated) | (not stated) | (not stated) | Stop ends it now; keeps what it made |
| Failure recovery | Restart/recovery tests (§29) | (not stated) | (not stated) | (not stated) | Failed runs name what went wrong |
| Resource scheduling | GPU-aware, one heavy task at a time (§15) | (not stated) | (not stated) | Configurable concurrency; optional NVENC | One heavy task; CPU/GPU auto-detect |
| Auto-shutdown | (not stated) | (not stated) | (not stated) | (not stated) | "Shut down when clips are done" |
| Notifications | (not stated) | (not stated) | (not stated) | (not stated) | Desktop notifications on completion/failure |

---

## 9. Approaches worth adopting

| # | Recommendation | Source | Phase | Confidence | Rationale |
|---|---|---|---|---|---|
| 1 | AI provider fallback ladder with explicit user-visible switching | ClipMint | Phase 9 (gateway) | High | Strengthens Clipper's central gateway (§19) and replaceable-model principle (§5.1) while keeping rerouting explicit rather than silent |
| 2 | Spare API keys per provider with central usage tracking | ClipMint | Phase 9 | High | One key's free-tier exhaustion doesn't stall a run; per-key quota tracking through central gateway |
| 3 | faster-whisper as Whisper runtime candidate | OpenShorts, ClipMint | Phase 3 | High | Production-proven on CPU/GPU; `large-v3-turbo` fits 8 GB VRAM; word-level timestamps |
| 4 | Per-video "kind of video" detection with per-kind ranking rules | ClipMint | Phase 6 | High | Supports Clipper's mixed-profile detection (§9) and anti-assumption rule (§18.1) |
| 5 | Near-duplicate suppression (>25% shared footage) | ClipMint | Phase 6 | High | Satisfies §9.2 |
| 6 | Per-clip rationale (Hook/Moment/Look/Energy/Pace/Chat bars) | ClipMint | Phase 6 | High | Directly satisfies Clipper's "score/rationale" requirement (§9.1) and feeds the deterministic validator (§18.4) |
| 7 | Per-video layout selection (TRACK/GENERAL/SPLIT/SCREENCAST) | OpenShorts | Phase 7 | Medium | More flexible than Clipper's fixed 60:40 split while offering a stable default |
| 8 | Encoder auto-probe with driver-fallback test | OpenShorts, ClipMint | Phase 8 | High | Satisfies §14.2's "never assume NVENC" rule |
| 9 | Pause/resume/stop/delete jobs; desktop notifications; auto-shutdown option | ClipMint | Phase 3 (job system) | High | Directly satisfies Clipper's observable/cancellable/recoverable job requirement (§3/#16) |
| 10 | Sound-first overlap (transcribe while video downloads) | ClipMint | Phase 3 (job system) | Medium | Shortens perceived latency on slow connections (§15.2) |
| 11 | SHA-256 release verification | Clipper Engine | Phase 12 | High | Good supply-chain practice for published builds (§4.2/#12) |
| 12 | Single .exe, no Python/ffmpeg install for end user | ClipMint | Phase 12 | Medium | Aligns with Clipper's portable/installable distribution intent (§4.2) |
| 13 | Single AI-provider integration point | PeakCut | Phase 9 | Medium | Localized change point for adding new providers |

---

## 10. Approaches explicitly rejected

| # | Approach | Source | Reason |
|---|---|---|---|
| 1 | Multi-platform auto-publishing | PeakCut, OpenShorts | Clipper is YouTube-only with explicit approval (§20.3) |
| 2 | Live-stream rolling buffer / real-time clipping | PeakCut | Out of initial scope (§2) |
| 3 | Python as core orchestration language | All four references | Conflicts with "Rust owns orchestration" (§3) and "Python worker must not become permanent dependency" (§5.1) |
| 4 | Docker-centric deployment | OpenShorts | Conflicts with portable/installable desktop intent (§4.2) |
| 5 | Multiple connected YouTube channels | ClipMint | Beyond one-channel initial scope (§20.1) |
| 6 | Copying ClipMint source code | ClipMint | Explicitly forbidden by spec §25 — implement independently |

---

## 11. Recommended improvements to Clipper

None of these change settled product decisions; all are implementation-level refinements to evaluate during the relevant phase.

### 11.1 AI gateway (Phase 9 / §19)
- Adopt a provider fallback ladder similar to ClipMint's (Gemini → Groq → OpenRouter → Ollama → OpenAI → Claude), tried in order on quota/retry budget exhaustion. Make the switch **explicit and user-visible** (a setting shows which ladder is active), satisfying §19.2's "do not silently reroute" rule while adding resilience.
- Support spare API keys per provider (ClipMint's multiple Gemini keys) so one key's free-tier exhaustion doesn't stall a run. Track per-key usage centrally through the gateway.
- Consider a single `gateway.py`-style integration point (PeakCut's `studio/ai.py`) so adding a new provider is a localized change.

### 11.2 Transcription (Phase 3 / §10)
- Evaluate faster-whisper alongside whisper.cpp as a local Whisper runtime candidate. OpenShorts and ClipMint both use faster-whisper successfully on CPU/GPU; OpenShorts reports `large-v3-turbo` fits in 8 GB VRAM fp16 — directly relevant to Clipper's RTX 4050/6 GB dev machine (§26).
- Consider NVIDIA Parakeet/FastConformer (PeakCut, CC-BY-4.0) as an alternative STT runtime for English, and a dedicated Arabic/Hindi model where needed.
- Design for local-first STT with optional cloud fallback, keeping audio on the machine by default (PeakCut/ClipMint principle, aligns with Clipper §6).

### 11.3 Moment detection (Phase 6 / §9)
- Add per-video "kind of video" detection (stream/gaming, vlog, podcast/interview, tutorial, sports/fights) with different ranking rules per kind (ClipMint). This directly supports Clipper's mixed-profile requirement and the anti-assumption rule (§18.1: don't inherit game name from title).
- Add chat replay burst detection for YouTube VODs (ClipMint) as one of the mixed-profile signals.
- Add near-duplicate suppression (>25% shared footage = one clip, ClipMint) to satisfy §9.2.
- Present per-clip rationale (Hook/Moment/Look/Energy/Pace + Chat bars, ClipMint) to satisfy §9.1's "score/rationale" requirement and feed the deterministic validator (§18.4).

### 11.4 Facecam/composition (Phase 7 / §12)
- Adopt per-video layout selection (OpenShorts' TRACK/GENERAL/SPLIT/SCREENCAST) as the frame-correction options, with the layout picked automatically or forced by the user. This is more flexible than Clipper's current fixed 60:40 gameplay/facecam split while still offering a stable default.
- Support "copy the look of a reference Short" (ClipMint) as a future enhancement to the composition preview.

### 11.5 Rendering/effects (Phase 8 / §14)
- Add optional dead-air removal, punch-ins, emoji pops, B-roll, music, sound effects, reactions, logo (ClipMint) as post-detection enhancements, gated behind user toggles (all "off by default" in ClipMint) to avoid scope creep.
- Probe the encoder at startup (OpenShorts' `FFMPEG_ENCODER=auto`) and test the driver before use (ClipMint's driver-fallback test) to satisfy §14.2's "never assume NVENC" rule.

### 11.6 Job system (Phase 3 / §16)
- Add pause/resume/stop/delete runs (ClipMint), auto-shutdown option, and desktop notifications on completion/failure. These directly satisfy Clipper's observable/cancellable/recoverable job requirement (§3/#16).
- Stage overlap: fetch sound first and transcribe while video downloads (ClipMint's sound-first overlap) to shorten perceived latency on slow connections.

### 11.7 Packaging/distribution (Phase 12 / §4.2)
- Adopt SHA-256 release verification (Clipper Engine) for published builds.
- Consider a single .exe with no Python/ffmpeg install required (ClipMint's end-user experience) as the portable distribution goal, with ffmpeg bundled internally.

---

## 12. Phase 3 transcription recommendations

Phase 3 (per `CLIPPER_MASTER_SPEC.md` §28) is: "Evaluate and select local Whisper runtime; extract audio; word-level timestamps; chunk timestamp reconciliation; transcript UI; CPU/GPU benchmarks."

### 12.1 Candidate runtimes to evaluate

Based on the reference research, the following runtimes should be evaluated, in priority order:

1. **faster-whisper** (OpenShorts, ClipMint) — production-proven on CPU/GPU; `large-v3-turbo` fits 8 GB VRAM; word-level timestamps; active maintenance.
2. **whisper.cpp** (spec-named candidate) — C++ runtime, local, no Python dependency; good for Clipper's Rust-first stack via FFI or process boundary.
3. **NVIDIA Parakeet / FastConformer** (PeakCut, CC-BY-4.0) — English-focused, GPU-optimized; consider as alternative for English-only videos.
4. **pyannote.audio** (spec-named diarisation candidate, not STT) — evaluate separately for speaker diarisation (Phase 5), not transcription.

### 12.2 Evaluation criteria (from spec §10.3)

All criteria from `CLIPPER_MASTER_SPEC.md` §10.3 should be tested:

- Word timestamp quality (required feature, §10.2)
- Hindi and code-switching performance (Romanised Hindi default, §13)
- English performance
- GPU and CPU support
- VRAM/RAM usage (6 GB VRAM dev machine, §26)
- Model licence and redistribution terms
- Real processing speed on the user's hardware

### 12.3 Recommended Phase 3 approach

1. **Extract audio with FFmpeg** (already available from Phase 2 media pipeline).
2. **Probe both faster-whisper and whisper.cpp** on a small fixture set (English + Hindi/code-switching) on the RTX 4050 dev machine.
3. **Measure word-level timestamp accuracy** against manually annotated ground truth; validate monotonicity and duration bounds (§10.2).
4. **Benchmark CPU vs GPU** on 1/2/4-hour source videos (ClipMint's timing tables are a useful reference point: ~2.4 min/hour GPU vs ~8.7 min/hour CPU for `small` model).
5. **Select one runtime as default** (local Whisper per spec), document the other as a replaceable option behind the stable interface (§5.1).
6. **Build the transcript UI** with word-level editing, speaker labels (pre-diarisation), and timing retention on text corrections (§13.2).
7. **Never claim a result passed unless actually run** (spec §7 / Skills.md §2.9).

---

## 13. Research limitations and confidence levels

### 13.1 What was verified

- All four GitHub repositories exist, are public, and are accessible.
- Repository facts (stars, forks, commits, stack, scope, features) were read from each project's README and linked documentation pages.
- ClipMint is confirmed as the reference repository named in `CLIPPER_MASTER_SPEC.md` §25.

### 13.2 What was NOT verified (limitations)

- **REA MCP was not used** for this research — its exposed tools cover binary analysis (jeb, frida, rizin, Android APK, WASM, Go binaries, Mach-O) and web page/network inspection, not GitHub repository source inspection. Repository facts were gathered via direct web fetch of GitHub pages instead.
- **Source code was not inspected** for any repository — only READMEs, docs, and file listings were read. Implementation details (exact function signatures, class structures, test coverage numbers) are not verified.
- **No source code was copied** from any reference, per `CLIPPER_MASTER_SPEC.md` §25. All findings are used for architectural comparison only.
- **Stars/forks/commit counts** are point-in-time observations from the dates the pages were read (Dec 2026) and may have changed.
- **Licence statements** were read from repository pages but not independently validated by legal review.

### 13.3 Confidence levels

| Aspect | Confidence | Basis |
|---|---|---|
| Repository existence/accessibility | VERIFIED | Directly read GitHub pages |
| Stack/scope/features as described in READMEs | VERIFIED | Primary source (project READMEs) |
| Implementation-level details | NOT VERIFIED | Source not inspected; treat as claims made by the projects |
| Stars/forks/commit counts | POINT-IN-TIME | Observations from Dec 2026; may have changed |
| Licence statements | UNVERIFIED LEGALLY | Read from project pages, not independently reviewed |

---

## 14. Next step

This research report is complete. No implementation commits were created and no push to GitHub was made.

**Recommended next action:** When authorized, proceed with **Phase 3 — Persistent job system and resource manager** (per `CLIPPER_MASTER_SPEC.md` §28), incorporating the ClipMint pause/resume/stop/delete and sound-first-overlap recommendations from §10.6. The transcription runtime evaluation (Phase 4) should use the faster-whisper/whisper.cpp comparison plan from §12.

**Decision needed from user:** Whether to adopt the AI provider fallback ladder recommendation (§10.1) as an explicit design for Clipper's central gateway, since it modifies the "never silently reroute" rule (§19.2) by making rerouting explicit and user-visible rather than forbidden outright.

---

*Report generated in BUILD mode. No application source code modified. No commits or pushes made.*
