# Repository Guidelines

## UI & Styling — Light Mode Only (Non-Negotiable)

- **Never use dark mode.** Do not add dark themes, light/dark theme toggles, or `@media (prefers-color-scheme: dark)` rules anywhere in this repository.
- Every HTML surface (static files in `web/` and any Worker-rendered HTML such as `/oauth/authorize`) **must** declare:
  - `<meta name="color-scheme" content="light only" />`
  - `:root { color-scheme: light; }`
- This policy is enforced by unit tests in `crates/worker/src/oauth.rs` (`light_mode_only_policy_enforced_across_html_surfaces`) and runs in CI on every push and pull request.

## Core Architecture Invariants

- **Single source of truth:** Keep shared DTOs, `ErrorCategory`, FSRS-6 inference, deterministic flag-to-grade mapping, and daily planner logic exclusively in `crates/core` (`tutor_core`).
- **Thin Cloudflare Worker (< 10 ms CPU):** Keep `crates/worker` an I/O shell using native Web Crypto (`SubtleCrypto`), pre-staged D1 rows, and zero-CPU R2 streaming. Heavy compute (RSS parsing, WhisperX/spaCy, ffmpeg, native `fsrs-rs` optimization) stays in `crates/cli` + `ml/analyze.py`.
- **Secrets:** Never commit `.dev.vars`, `.env*`, API keys, passphrases, or real D1/R2 credentials.
