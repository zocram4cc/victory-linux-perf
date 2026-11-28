# RAZDA4A XEN — README & Documentation Governance Rules

This document defines mandatory rules for maintaining `README.md`, `README.ru.md`, and `docs/` across **`main`** and **`dev`**.

## 1. Strictly Two Languages (EN + RU)

- Maintain **only** English (`README.md`, `docs/en/`) and Russian (`README.ru.md`, `docs/ru/`).
- Do **not** add or maintain additional locale trees (`zh`, `es`, `pt-BR`, etc.).
- EN and RU must be updated together in the same commit so they never drift apart.

## 2. Two Distinct Audiences (`main` vs `dev`)

- **`main` README = End-User Release Landing Page.** Written for regular players who want to download `main.zip`, verify safety, and play.
  - Required top-to-bottom block order:
    1. Hero + Wave badge + `Download main.zip` + `Source on dev` + EN/RU switch
    2. **About & Branch Guide (`main` vs `dev`)** right at the top (prebuilt release on `main`; 100% open source on `dev` for developers and skeptics who want to compile themselves)
    3. **Quick Start** (3 short steps + controls)
    4. **What's New in Wave N** (plain player language, no internal Rust symbol names) + compact **Honest Native vs FG FPS** table
    5. **Requirements** (concise 4-bullet list + Defender / `SHA256SUMS.txt` note)
    6. **Documentation links** (`docs/en/` or `docs/ru/`) + Credits & License
  - Keep root `main` README compact (~65–85 lines). Move deep preset tables, full benchmark history, FAQ, troubleshooting, Linux guides, technical changelogs, and build guides into `docs/{en,ru}/`.
- **`dev` README = Developer & Self-Builder Manual.** Written for contributors and users building from source.
  - Starts with a clear top redirect banner pointing regular players to `main` (`main.zip`).
  - Covers repository layout (`apps/`, `crates/`, `tools/launcher/`, `xtask/`, `docs/`), exact Rust + `.NET 8 WPF` build commands, mandatory `xtask` verification, and contribution/benchmark rules.
- **Never overwrite `main` README with `dev` README or vice-versa.**

## 3. Mandatory Sync Gate on Every Push to `main`

Every release or update pushed to `main` **MUST** update in the same push:

1. `README.md` and `README.ru.md` on `main` (Wave number & badge, What's New highlights, honest Native vs FG FPS table, launcher/preset notes).
2. `WAVE.json` and `SHA256SUMS.txt` (every `.exe` and `.dll`).
3. Affected user docs in `docs/en/` and `docs/ru/` (`running.md`, `performance.md`, `faq-and-troubleshooting.md`, `changelog.md`, `security-and-build.md`).

## 4. Anti-Drift & Integrity Rules

- **Never hardcode SHA-256 hashes inside README or `docs/` prose.** Always link to `SHA256SUMS.txt` as the single source of truth.
- **Always separate Native FPS (FG OFF) from Displayed FPS (FSR FG 2x).** Never present Frame Generation FPS as native.
- **Keep `xtask` green on `dev`:**
  - Never invent or write nonexistent env var names with the `VICTORY_` prefix inside any `.md` on `dev` (breaks `documented_switches_are_read`).
  - Never include game assets, SDK headers, personal paths, or trademarked game/studio names (`docs/asset-policy.md`, `cargo xtask policy`).
