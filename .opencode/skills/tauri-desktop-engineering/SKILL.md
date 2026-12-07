---
name: tauri-desktop-engineering
description: Build a reliable cross-platform Tauri 2 desktop application for Clipper.
metadata:
  origin: project
---

# Tauri Desktop Engineering Skill

## Purpose

Ensure the Tauri 2 desktop shell is reliable, secure, and tested on both Windows 11 and Fedora 44.

## Rules

- Use Tauri 2 with React and TypeScript unless a documented blocker justifies a change.
- Keep privileged operations in the Rust backend.
- Define narrow Tauri commands and validate every argument.
- Apply least privilege to capabilities and filesystem access.
- Handle app lifecycle, shutdown, cancellation, and background jobs safely.
- Test Windows and Fedora separately; do not assume WebView, path, process, or permission parity.
- Make missing runtime dependencies visible with actionable diagnostics.

## Windows prerequisites

- Microsoft C++ Build Tools (MSVC toolchain).
- Windows SDK.
- WebView2 Runtime.
- Rust Windows target (x86_64-pc-windows-msvc).

## Fedora prerequisites (documented, not yet installed)

- WebKitGTK and system libraries.
- FFmpeg system package.
- Rust Linux target (x86_64-unknown-linux-gnu).

## When to activate

- Adding or modifying Tauri commands.
- Changing capabilities or filesystem access.
- Touching app lifecycle, shutdown, or background jobs.
- Packaging for Windows or Fedora.

## Check

- Every Tauri command validates its arguments?
- Capabilities follow least privilege?
- Windows and Fedora both considered?
