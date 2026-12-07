---
name: github-milestone-workflow
description: Maintain a real, reviewable contribution history for Clipper.
metadata:
  origin: project
---

# GitHub Milestone Workflow Skill

## Purpose

Ensure genuine, meaningful commits and pushes to the confirmed Clipper repository, never empty or cosmetic commits.

## Rules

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

## Git state

- Account: AlphaCore0038
- Repository: yt-shorts-clipper-engine
- Remote: https://github.com/AlphaCore0038/yt-shorts-clipper-engine.git
- Branch: main
- Author: AlphaCore0038 / chaitu0022334499@gmail.com

## When to activate

- Before committing any change.
- Before pushing to GitHub.
- After completing a tested milestone.

## Check

- git status clean before starting?
- No secrets in the diff?
- Tests pass?
- Commit message follows conventional format?
- Push verified?
