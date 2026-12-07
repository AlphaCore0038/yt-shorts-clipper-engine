---
name: youtube-integration
description: Implement safe YouTube OAuth, uploads, and scheduling for Clipper.
metadata:
  origin: project
---

# YouTube Integration Skill

## Purpose

Implement safe YouTube OAuth 2.0, uploads, and scheduling using the official YouTube Data API.

## Rules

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

## When to activate

- Adding YouTube OAuth connection.
- Implementing upload or scheduling.
- Handling YouTube API errors or quotas.
- Storing or refreshing OAuth tokens.

## Check

- No Google password requested or stored?
- Explicit user approval before upload?
- OAuth secrets protected?
- Resumable upload with retry/idempotency?
- Current YouTube API docs verified?
