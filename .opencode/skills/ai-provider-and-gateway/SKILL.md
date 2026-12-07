---
name: ai-provider-and-gateway
description: Keep all model calls safe, rate-controlled, observable, and replaceable through a central gateway.
metadata:
  origin: project
---

# AI Provider and Gateway Skill

## Purpose

Route every AI API call through one central backend Gateway Manager. No feature may call an external model provider directly.

## Rules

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

## Gateway owns

- Provider and gateway configuration.
- Secure key retrieval.
- Provider/account-level request rate limits.
- Maximum concurrency and minimum request spacing.
- Retry policy, exponential backoff, jitter, and Retry-After handling.
- Daily request and spending limits.
- Usage history by provider and project.
- Queue persistence, pause/resume, and error classification.

## When to activate

- Adding any AI/ML feature.
- Calling Nemotron or any external model provider.
- Configuring API keys or rate limits.
- Changing prompt templates.

## Check

- All AI calls go through the gateway?
- No direct provider calls from features?
- Secrets never logged?
- Rate limits enforced centrally?
