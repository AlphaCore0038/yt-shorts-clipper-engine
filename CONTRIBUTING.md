# Contributing to Clipper

Clipper is a local-first desktop production studio for turning gaming recordings and VODs into YouTube Shorts.

## How we work

- Inspect the repository before modifying it.
- Read `CLAUDE.md`, `CLIPPER_MASTER_SPEC.md`, and `Skills.md` first.
- Plan before implementing; build small, coherent, tested vertical slices.
- Run formatting, linting, and tests before declaring a milestone complete.
- Make small, meaningful commits — never empty or cosmetic ones.
- Push only to the confirmed remote and branch; never force-push without approval.

## Protected files

Never commit `.env`, OAuth files, tokens, local databases containing private data, source media, model weights, caches, or build artefacts. See `.gitignore`.

## Platforms

Windows 11 and Fedora 44 are first-class targets. Test on both where a change touches OS-specific behaviour (paths, process launching, WebView, FFmpeg, GPU drivers).

## Licence

No licence selected yet. Check before reusing or distributing.
