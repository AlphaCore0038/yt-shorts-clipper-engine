# Skills.md — Clipper Engineering Skills & Tooling Playbook

> Purpose: define the reusable skills, workflows, and tool-use expectations for the Clipper coding agent.
> This file is a project instruction catalogue. It does not claim that a skill, connector, model, or permission is installed merely because it is described here.

## 1. Tooling reference from the supplied screenshots

The screenshots show a Claude Desktop-style **Customize** area with three tabs: Skills, Connectors, and Plugins.

### 1.1 Skills visible in the screenshots

The screenshots show these user-created skills:
- `ui-ux-design-review` — design and review polished, accessible, responsive user interfaces with consistent design systems.
- `superpowers-workflows` — structured software-engineering workflows: clarify, plan, test, debug, verify, and review.
- `ecc-engineering-practices` — practical coding-agent practices for codebase exploration, architecture, security, testing, and context management.

The screenshots also show partner/Anthropic skills including:
- `consolidate-memory`
- `context`
- `docx`
- `explain-usage`
- `frontend-design`

These names are reference information from the screenshots, not proof that every skill is enabled in every future session. The agent must inspect the actual environment and use only skills that are available.

### 1.2 Connectors visible in the screenshots

The Connectors tab shows three local-development connectors with a connected/check status:
- `agent-desktop`
- `playwright`
- `rea`

The screenshots identify their type as Desktop / Local dev. They do not document the exact tools, permissions, or action schemas exposed by each connector. Before use, inspect the connector's actual capabilities and permission prompts.

Expected usage, subject to verified capabilities:
- **agent-desktop:** interact with desktop applications and assist with local setup workflows.
- **playwright:** browser automation for testing the local application and web flows.
- **rea:** use only after inspecting its exposed tools and understanding what actions it can perform.

Never infer that a connector can perform an action just from its name. Never bypass an approval prompt or perform a sensitive action without the user's authorisation.

### 1.3 Built-in tools shown

The screenshots show:
- Web search
- Web fetch

Both show permission choices: `Default`, `Always ask`, and `Blocked`. The UI notes that Default follows organisation/session rules and that changes may not affect an already-running task until a new task/session starts.

Use web search/fetch when current external facts matter: API documentation, model availability, licensing, platform requirements, package compatibility, YouTube policies, and security advisories. Prefer official documentation for technical contracts. Cite or record important external references in project docs.

### 1.4 Plugins

A Plugins tab is visible, but the screenshots do not show which plugins are installed. Do not assume a plugin is available. Inspect before use.

---

## 2. Required project skill set

Create or maintain these reusable skills in the coding agent's supported skill system. If the agent supports folder-based skills, use `.claude/skills/<skill-name>/SKILL.md`. If it supports only UI-managed skills, create equivalent skills there and keep this catalogue as the source of truth. Avoid duplicating conflicting instructions.

### 2.1 `clipper-architecture`
**Purpose:** preserve the agreed architecture and prevent accidental scope drift.

Responsibilities:
- Keep Rust as the application orchestration/core layer.
- Keep model inference engines replaceable behind stable process or IPC interfaces.
- Keep the desktop UI separate from business logic.
- Preserve Windows 11 and Fedora 44 as first-class targets.
- Keep YouTube as the initial publishing platform.
- Keep recorded videos and archived VODs as the only initial ingestion scope.
- Record architecture decisions and their rationale.
- Prefer incremental modularity over premature micro-crates or speculative abstractions.

Required output when changing architecture:
- Context/problem
- Options considered
- Decision
- Consequences/trade-offs
- Migration/testing plan

### 2.2 `rust-engineering`
**Purpose:** produce safe, idiomatic, maintainable Rust.

Rules:
- Use explicit error types and actionable error messages.
- Avoid `unwrap()`/`expect()` in production paths unless an invariant is documented and genuinely guaranteed.
- Keep async tasks bounded and cancellation-aware.
- Avoid blocking the async runtime with long CPU/GPU work.
- Use structured logging; redact secrets and personal data.
- Use ownership and lifetimes deliberately; avoid unnecessary cloning.
- Validate all external input and IPC payloads.
- Add unit/integration tests for meaningful behavior.
- Run formatting, linting, and tests before declaring a milestone complete.
- Keep public APIs small and documented.

### 2.3 `tauri-desktop-engineering`
**Purpose:** build a reliable cross-platform desktop application.

Rules:
- Use Tauri 2 with React and TypeScript unless a documented blocker justifies a change.
- Keep privileged operations in the Rust backend.
- Define narrow Tauri commands and validate every argument.
- Apply least privilege to capabilities and filesystem access.
- Handle app lifecycle, shutdown, cancellation, and background jobs safely.
- Test Windows and Fedora separately; do not assume WebView, path, process, or permission parity.
- Make missing runtime dependencies visible with actionable diagnostics.

### 2.4 `frontend-design`
**Purpose:** create a distinctive dark gaming/editor production-studio UI.

Design direction:
- Dark, focused, high-contrast editing environment.
- Clear information hierarchy; avoid visual clutter and generic dashboard templates.
- English-only interface.
- Keyboard-friendly workflows and accessible contrast/focus states.
- Consistent spacing, typography, colour tokens, component states, and iconography.
- Responsive layouts for the supported desktop window sizes.
- Prioritise project queue, timeline/clip review, preview, metadata editor, and publishing state.
- Show progress, uncertainty, warnings, and destructive-action consequences clearly.
- Do not invent decorative controls that do nothing.

Before implementing a major screen:
1. Identify its user task and primary action.
2. Sketch the layout and state transitions.
3. Define loading, empty, error, disabled, and success states.
4. Implement reusable components.
5. Verify keyboard/accessibility behaviour.
6. Capture a screenshot and review it at realistic desktop sizes.

### 2.5 `ui-ux-design-review`
**Purpose:** review every meaningful UI milestone.

Review checklist:
- Can a first-time user understand what to do next?
- Is the primary action obvious?
- Are status and errors understandable?
- Are dangerous actions confirmed?
- Are long-running jobs cancellable and recoverable?
- Are empty/loading/error states designed?
- Are labels consistent?
- Is keyboard navigation practical?
- Is the screen usable at the minimum supported window size?
- Are progress indicators honest rather than fabricated?

### 2.6 `media-pipeline`
**Purpose:** implement ingestion, analysis, clipping, captions, and rendering.

Rules:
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

### 2.7 `ai-provider-and-gateway`
**Purpose:** keep all model calls safe, rate-controlled, observable, and replaceable.

Rules:
- Route every AI API call through one central backend Gateway Manager.
- Enforce provider/account-level limits centrally; per-project model overrides do not create separate provider quotas.
- Store keys in OS-secure storage where possible; never commit or log them.
- Respect Retry-After and provider-specific rate-limit responses.
- Distinguish authentication, billing, rate-limit, timeout, and permanent request errors.
- Use bounded retries with exponential backoff and jitter.
- Persist queued work and usage records.
- Provide daily request/spend limits and a pause/resume control.
- Do not silently switch to a different provider/model without recording it and making the behaviour visible.
- Keep model/provider configuration separate from prompt templates and business logic.

### 2.8 `youtube-integration`
**Purpose:** implement safe YouTube OAuth, uploads, and scheduling.

Rules:
- Use official YouTube Data API documentation and OAuth 2.0.
- One connected channel in the initial release.
- Never request or store the user's Google password.
- Protect OAuth client secrets and access/refresh tokens.
- Require explicit user approval before upload and before public publication.
- Support private/unlisted/public settings only as explicitly selected.
- Support immediate or scheduled publishing.
- Persist upload lifecycle and YouTube video IDs.
- Use resumable upload and safe retry/idempotency handling.
- Handle quota exhaustion and processing delays.
- Verify current API requirements during implementation; do not hardcode assumptions from old tutorials.

### 2.9 `testing-and-debugging`
**Purpose:** make quality a continuous part of development.

Rules:
- Reproduce before changing code.
- Inspect logs and establish a failing test or clear reproduction.
- Fix the root cause rather than masking symptoms.
- Add a regression test.
- Run focused tests, then the relevant full suite.
- Test failure, cancellation, retry, restart, and low-resource paths.
- Test Windows and Fedora behaviour.
- Never claim a test passed unless it was actually run.
- Report skipped tests and environmental limitations.

### 2.10 `security-and-privacy`
**Purpose:** protect the user's media, accounts, and machine.

Rules:
- Keep source media local by default.
- Clearly disclose when audio, frames, transcripts, or metadata are sent to external AI services.
- Make cloud processing an explicit provider choice.
- Redact API keys, OAuth tokens, personal data, and sensitive paths from logs/diagnostics.
- Validate downloaded files and external URLs.
- Use least privilege for desktop/browser automation.
- Do not execute untrusted scripts or repository install hooks without inspection and user approval.
- Do not commit `.env`, credentials, tokens, local databases containing private data, media, or model weights.
- Provide a privacy-aware diagnostics export.

### 2.11 `github-milestone-workflow`
**Purpose:** maintain a real, reviewable contribution history.

Rules:
- Explore the repository before modifying it.
- Check Git status before and after work.
- Make small, meaningful commits after tested milestones.
- Push only to the confirmed user-owned Clipper remote and intended branch.
- Never guess a repository URL.
- Never force-push or rewrite history without explicit approval.
- Verify the commit hash, branch, and push result.
- Do not create empty, fake, or cosmetic commits to inflate the contribution graph.
- Confirm Git author name/email and whether the email is verified on GitHub.
- Keep secrets, media, build outputs, caches, and model files out of Git.

---

## 3. Required agent workflow

For each milestone, follow this sequence:

1. **Inspect:** repository tree, Git status, current branch, existing docs, tool availability, OS and installed dependencies.
2. **Understand:** read `CLAUDE.md` and `CLIPPER_MASTER_SPEC.md`; identify constraints relevant to the task.
3. **Plan:** propose a small implementation plan with files, tests, and risks.
4. **Implement:** make the smallest coherent change.
5. **Test:** run formatting, linting, unit/integration tests, and a manual check where appropriate.
6. **Review:** inspect the diff for correctness, security, scope creep, and regressions.
7. **Document:** update README/architecture/decision docs when behaviour or interfaces change.
8. **Commit:** create a meaningful commit only after tests pass.
9. **Push:** only if the correct remote and branch have been confirmed and push is authorised.
10. **Report:** state what changed, files touched, tests actually run, known limitations, commit hash, and next milestone.

Do not dump a massive plan and stop. Do not build the entire product in one unreviewed generation. Work in vertical slices that can be run and verified.

---

## 4. Skill governance

- A skill is guidance, not a substitute for inspecting the actual codebase.
- Skills must not contradict `CLAUDE.md` or the master specification.
- If a skill becomes stale, update it and note the reason.
- Prefer a small number of useful, maintained skills over dozens of overlapping ones.
- The agent must report when a requested skill or connector is unavailable.
- Do not claim that a connector action succeeded until the connector reports success.
