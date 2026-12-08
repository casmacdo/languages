# Language Learning ($0/mo Optimal Architecture)

Single-user adaptive French (`fr-QC` / standard French) learning system built for **$0/month cloud cost** on Cloudflare Free Tier (Workers, D1, R2, Static Assets) with a pure-Rust shared contract core, a stateless local WhisperX + spaCy sidecar, and a native Rust CLI.

## Architecture

| Component | Path | Responsibility |
| --- | --- | --- |
| **Shared Core** | `crates/core` (`tutor_core`) | Single source of truth for DTOs, 24-category canonical `ErrorCategory` taxonomy, pure-Rust FSRS-6 inference + deterministic behavioral flag mapper, budgeted 60/20/20 + `i+1` planner, `blake3` clip IDs, and `AnalysisResult` contract. |
| **Thin Worker** | `crates/worker` (`french-worker`) | Ultra-thin Cloudflare Worker (< 10 ms CPU): OAuth 2.1 + PKCE + DCR (native Web Crypto HMAC-SHA256), Streamable HTTP Remote MCP (`/mcp`), Bearer-authed Ingest API (`/api/ingest/*`), zero-CPU R2 Opus streaming (`/api/player/audio/:clip_id`), and `/player` static asset serving. |
| **Native CLI** | `crates/cli` (`french-cli`) | Local RSS polling, episode download, cached `uv run ml/analyze.py` invocation, `ffmpeg` 32 kbps mono Opus slicing, POS-disambiguated lemma/chunk matching, native `fsrs-rs` weight fitting, R2 pruning (< 8.5 GB), and pre-staging `daily_plans` into D1. |
| **ML Sidecar** | `ml/analyze.py` | Stateless PEP 723 script (`audio_path -> AnalysisResult JSON` on stdout) running WhisperX (`faster-whisper` `int8` + French wav2vec2 forced alignment) and spaCy (`fr_core_news_sm`). |
| **Shadowing PWA** | `web/index.html` | Zero-build single-file player served at `/player` with A-B looping, speed control, blurred word-synced transcripts, `MediaRecorder` back-to-back game-tape playback, Web Audio RMS + autocorrelation pitch contour overlays, and listening FSRS logging. |

## Prerequisites

- Rust (`rustup target add wasm32-unknown-unknown`) + `cargo install worker-build`
- Node.js 22+ & Wrangler v4 (`npm i -g wrangler`)
- `uv` (Python runner for PEP 723 `ml/analyze.py`)
- `ffmpeg` with `libopus`

## Local Development

1. Copy `.dev.vars.example` to `.dev.vars` and set strong local values for `USER_PASSPHRASE`, `TOKEN_SIGNING_SECRET`, and `INGEST_API_KEY`.
2. Apply D1 migrations locally:
   ```bash
   wrangler d1 migrations apply language-learning-db --local
   ```
3. Start the local Worker:
   ```bash
   wrangler dev --local --port 8787
   ```
4. Seed the starter curriculum (~205 words/chunks including `fr-QC` forms + 35 A1–B2 grammar milestones + *Les marchés en mouvement*):
   ```bash
   export FRENCH_API_URL=http://127.0.0.1:8787
   export INGEST_API_KEY=your-local-ingest-key
   cargo run -p french-cli -- seed
   ```
5. Sync 1 podcast episode and stage daily plans:
   ```bash
   cargo run -p french-cli -- sync --max-episodes 1
   ```
6. Open `http://127.0.0.1:8787/player` and unlock with `USER_PASSPHRASE`.

## Production Deployment (Cloudflare Free Tier)

1. Create D1 database and R2 bucket, then copy `wrangler.toml` to gitignored `wrangler.local.toml` and set the real `database_id` there:
   ```bash
   wrangler d1 create language-learning-db
   wrangler r2 bucket create language-learning-clips
   cp wrangler.toml wrangler.local.toml
   # Edit wrangler.local.toml with the real database_id from `wrangler d1 create`
   wrangler d1 migrations apply language-learning-db --remote -c wrangler.local.toml
   ```
2. Deploy the Worker and static assets:
   ```bash
   wrangler deploy -c wrangler.local.toml
   ```
3. Set Worker secrets (never commit secrets):
   ```bash
   wrangler secret put USER_PASSPHRASE -c wrangler.local.toml
   wrangler secret put TOKEN_SIGNING_SECRET -c wrangler.local.toml
   wrangler secret put INGEST_API_KEY -c wrangler.local.toml
   ```

## Remote MCP Client Setup (OAuth 2.1 + PKCE)

Point any OAuth 2.1-capable MCP client (Claude, ChatGPT, Cursor, etc.) at:
- **MCP Endpoint:** `https://<your-worker>.workers.dev/mcp`
- **Discovery:** `/.well-known/oauth-protected-resource` and `/.well-known/oauth-authorization-server`
- **Registration:** Dynamic Client Registration (`POST /oauth/register`) with PKCE `S256`.
- When prompted at `/oauth/authorize`, enter your `USER_PASSPHRASE`.

Exposed MCP tools: `get_daily_plan`, `start_session`, `log_turn`, `end_session`, `log_mistake`, `update_profile`, `manage_feeds`.

## Automated Local Sync (Linux systemd Timer or Cron)

Build the release CLI once:
```bash
cargo build --release -p french-cli
```

### Option A: `systemd` User Timer (`~/.config/systemd/user/`)

`french-sync.service`:
```ini
[Unit]
Description=Language Learning RSS Sync & Plan Staging

[Service]
Type=oneshot
WorkingDirectory=/path/to/language-learning
EnvironmentFile=%h/.config/language-learning/secrets.env
ExecStart=/path/to/language-learning/target/release/french-cli sync --max-episodes 2
```

`french-sync.timer`:
```ini
[Unit]
Description=Run Language Learning sync daily

[Timer]
OnCalendar=*-*-* 06:30:00
Persistent=true

[Install]
WantedBy=timers.target
```

Enable with `systemctl --user enable --now french-sync.timer`.

### Option B: `cron`

```cron
# Daily podcast ingest, Opus slicing, daily plan staging, and R2 pruning
30 6 * * * set -a && . ~/.config/language-learning/secrets.env && set +a && cd /path/to/language-learning && ./target/release/french-cli sync --max-episodes 2 >> ~/.local/log/french-sync.log 2>&1

# Weekly FSRS-6 weight optimization (runs automatically once >= 500 reviews exist)
0 7 * * 0 set -a && . ~/.config/language-learning/secrets.env && set +a && cd /path/to/language-learning && ./target/release/french-cli optimize-fsrs >> ~/.local/log/french-fsrs.log 2>&1
```

`~/.config/language-learning/secrets.env` (`chmod 600`, systemd-compatible `KEY=VALUE` format):
```env
FRENCH_API_URL=https://<your-worker>.workers.dev
INGEST_API_KEY=your-production-ingest-key
FRENCH_CACHE_DIR=/home/<user>/.cache/language-learning
```
