---
name: rust-engineering
description: Produce safe, idiomatic, maintainable Rust for Clipper.
metadata:
  origin: project
---

# Rust Engineering Skill

## Purpose

Ensure all Rust code in Clipper is safe, idiomatic, maintainable, and follows the project's error-handling and async conventions.

## Rules

- Use explicit error types and actionable error messages.
- Avoid unwrap()/expect() in production paths unless an invariant is documented and genuinely guaranteed.
- Keep async tasks bounded and cancellation-aware.
- Avoid blocking the async runtime with long CPU/GPU work.
- Use structured logging; redact secrets and personal data.
- Use ownership and lifetimes deliberately; avoid unnecessary cloning.
- Validate all external input and IPC payloads.
- Add unit/integration tests for meaningful behavior.
- Run cargo fmt, cargo clippy, and cargo test before declaring a milestone complete.
- Keep public APIs small and documented.

## When to activate

- Writing or modifying any Rust code.
- Reviewing Rust pull requests or commits.
- Adding a new dependency to Cargo.toml.

## Check

- No unwrapped panics in production paths?
- Errors carry context?
- Logging redacts secrets?
- Tests pass at 80%+ coverage?
