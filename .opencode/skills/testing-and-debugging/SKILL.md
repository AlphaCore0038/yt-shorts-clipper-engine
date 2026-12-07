---
name: testing-and-debugging
description: Make quality a continuous part of Clipper development.
metadata:
  origin: project
---

# Testing and Debugging Skill

## Purpose

Ensure every feature has tests, failures are reproduced before fixing, and regressions are captured.

## Rules

- Reproduce before changing code.
- Inspect logs and establish a failing test or clear reproduction.
- Fix the root cause rather than masking symptoms.
- Add a regression test.
- Run focused tests, then the relevant full suite.
- Test failure, cancellation, retry, restart, and low-resource paths.
- Test Windows and Fedora behaviour.
- Never claim a test passed unless it was actually run.
- Report skipped tests and environmental limitations.

## Test categories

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

## When to activate

- Writing a new feature or bugfix.
- Before declaring a milestone complete.
- Investigating any bug or test failure.

## Check

- Reproduction established before fix?
- Root cause fixed, not symptom?
- Regression test added?
- Tests actually run and passed?
