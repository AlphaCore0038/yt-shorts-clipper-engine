---
name: security-and-privacy
description: Protect the user's media, accounts, and machine in Clipper.
metadata:
  origin: project
---

# Security and Privacy Skill

## Purpose

Keep source media local, disclose cloud processing, redact secrets from logs/diagnostics, and enforce least privilege.

## Rules

- Keep source media local by default.
- Clearly disclose when audio, frames, transcripts, or metadata are sent to external AI services.
- Make cloud processing an explicit provider choice.
- Redact API keys, OAuth tokens, personal data, and sensitive paths from logs/diagnostics.
- Validate downloaded files and external URLs.
- Use least privilege for desktop/browser automation.
- Do not execute untrusted scripts or repository install hooks without inspection and user approval.
- Do not commit .env, credentials, tokens, local databases containing private data, media, or model weights.
- Provide a privacy-aware diagnostics export.

## Secrets checklist

- No hardcoded API keys, tokens, or passwords.
- All secrets in environment variables or OS-secure storage.
- .env in .gitignore.
- No secrets in git history.

## When to activate

- Adding file upload or media handling.
- Configuring API keys or OAuth.
- Writing logs or diagnostics export.
- Adding IPC between Rust and workers.

## Check

- Secrets never logged?
- Cloud processing explicitly disclosed and configured?
- .gitignore protects secrets and media?
- Diagnostics export redacts personal data?
