---
name: clipper-architecture
description: Preserve the agreed Clipper architecture and prevent accidental scope drift.
metadata:
  origin: project
---

# Clipper Architecture Skill

## Purpose

Keep the agreed architecture intact across all implementation work. Prevent scope drift, premature micro-crates, and non-functional scaffolds.

## Architecture principles

- Rust owns orchestration: application lifecycle, project and job state, scheduling, resource/GPU coordination, persistence, security boundaries, IPC, user-facing commands and events.
- Desktop shell: Tauri 2.
- UI: React + TypeScript.
- Persistence: SQLite via a Rust data layer (SQLx candidate; verify before locking).
- Media operations: FFmpeg.
- ML inference: replaceable external runtimes/processes behind stable interfaces. Python may be used for an isolated inference worker, but must not become an accidental permanent dependency of the core application.
- AI metadata: Nemotron through the central AI gateway; model/provider replaceable.
- YouTube only: initial publishing platform is YouTube; one connected channel.
- Recorded media only: local files, uploaded YouTube videos, archived VODs. No live monitoring, replay buffer, or real-time clipping.
- Modular monolith first: do not create a crate for every noun before the code requires it.
- First-class platforms: Windows 11 and Fedora 44.

## Non-negotiable scope

Do not silently reintroduce live stream monitoring, replay buffer, live chat detection, real-time clipping, multi-platform publishing, multiple channels, or autonomous publishing.

## Required output when changing architecture

1. Context/problem
2. Options considered
3. Decision
4. Consequences/trade-offs
5. Migration/testing plan

## When to activate

- Before adding a new crate, module, or subsystem.
- Before changing the tech stack or a core dependency.
- Before introducing live ingestion, multi-platform, or autonomous publishing.

## Check

Does this change keep Rust as the core, UI separate from business logic, and all AI calls through the central gateway? If not, stop and revise.
