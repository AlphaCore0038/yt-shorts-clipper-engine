---
name: ui-ux-design-review
description: Review every meaningful UI milestone for Clipper's dark gaming/editor production-studio interface.
metadata:
  origin: project
---

# UI/UX Design Review Skill

## Purpose

Review every meaningful UI milestone to ensure a distinctive dark gaming/editor production-studio interface, not a generic admin dashboard.

## Design direction

- Dark, focused, high-contrast editing environment.
- Clear information hierarchy; avoid visual clutter and generic dashboard templates.
- English-only interface.
- Keyboard-friendly workflows and accessible contrast/focus states.
- Consistent spacing, typography, colour tokens, component states, and iconography.
- Responsive layouts for the supported desktop window sizes.
- Prioritise project queue, timeline/clip review, preview, metadata editor, and publishing state.
- Show progress, uncertainty, warnings, and destructive-action consequences clearly.
- Do not invent decorative controls that do nothing.

## Review checklist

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

## Core screens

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

## When to activate

- Implementing or modifying a UI screen.
- Before declaring a UI milestone complete.
- Reviewing UI pull requests.

## Check

- Primary action obvious?
- Loading, empty, error, disabled, success states designed?
- Keyboard navigation works?
- No non-functional decorative controls?
