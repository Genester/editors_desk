# editors_desk

Turn scattered notes into polished writing without losing provenance or your voice.
A **Rust (axum)** API and a **React + TypeScript** frontend built with **Bun**.

> **Product docs:** [vision](docs/00-vision.md), [functional](docs/01-functional-requirements.md),
> [non-functional](docs/02-non-functional-requirements.md), [architecture](docs/03-architecture.md),
> [roadmap](docs/04-roadmap.md), [handover](docs/05-handover.md).

## Status

Phase 1 (ingestion) and Phase 2 (media) are implemented:

- [x] SQLite schema + migrations, local tenant/user seeded
- [x] Document create/list/rename/delete
- [x] Upload with drag-and-drop, size/type validation, SHA-256, stable source numbers
- [x] Async extraction for text, Markdown, DOCX, and PDF
- [x] Image OCR through a configured vision-capable model
- [x] Audio transcription with local Whisper (remote audio API pluggable)
- [x] Provider settings, API-key storage, cloud-processing consent
- [x] Source previews (text/image/audio), retry, delete, original download
- [x] Provenance-aware draft editor (Tiptap): headings, lists, quotes, code, links
- [x] Autosave, undo/redo, word count, source insertion and citation chips
- [x] Per-block origin/source overrides and unresolved-citation handling
- [x] Markdown export and copy-to-clipboard
- [x] AI actions: organize notes, generate a cited draft, grammar/style rewrites
- [x] Diff preview with accept/reject, draft snapshots, and snapshot restore
- [x] Citation validation (unknown source numbers are dropped and reported)
- [x] DOCX and PDF export with an optional sources appendix
- [x] Single-binary packaging (`make package`) and a one-container Docker image
- [x] Backup/restore commands
- [ ] Pilot with real documents (in progress)

## Layout

```
editors_desk/
├── backend/               # Rust crate (axum + sqlx/SQLite)
│   ├── migrations/        # SQL schema
│   ├── src/               # config, db, routes, jobs, extraction
│   ├── tests/             # integration tests
│   └── Dockerfile
├── frontend/              # React + TypeScript + Vite (Bun)
│   └── src/
├── docs/                  # product and architecture docs
├── compose.yaml           # single-container app
└── Makefile
```

## Prerequisites

- [Rust](https://rustup.rs/) (stable, 2024 edition)
- [Bun](https://bun.sh/) 1.4+
- Docker + Compose (optional)
- `cmake` + `git` (only for local Whisper audio transcription)

## Development

```sh
make dev            # backend on :8080 and frontend on :5173 together
```

Or separately:

```sh
cd backend && cargo run
cd frontend && bun install && bun run dev
```

Open <http://localhost:5173>. Vite proxies `/api` to the backend.

### Configuration

| Variable | Default | Used by |
| --- | --- | --- |
| `HOST` | `127.0.0.1` | backend |
| `PORT` | `8080` | backend |
| `ALLOWED_HOSTS` | unset | backend (extra host names to accept, comma-separated; `localhost` and IP addresses always work) |
| `BIND_ADDRESS` | `127.0.0.1` | Docker Compose (address the container port is published on; the app warns at startup if other devices can reach it) |
| `EDITORS_DESK_DATA_DIR` | OS data dir: `~/.local/share/editors-desk` (Linux), `~/Library/Application Support/editors-desk` (macOS) | backend |
| `MAX_FILE_BYTES` | `20971520` (20 MB) | backend (also passed through by Docker Compose) |
| `MAX_SOURCES_PER_DOCUMENT` | `50` | backend (also passed through by Docker Compose) |
| `MAX_PDF_PAGES` | `300` | backend (also passed through by Docker Compose) |
| `MAX_AUDIO_SECONDS` | `3600` | backend (also passed through by Docker Compose) |
| `CHAT_BASE_URL` / `CHAT_MODEL` / `CHAT_API_KEY` | unset | backend (AI writing; falls back to the vision provider or `OPENAI_*`) |
| `VISION_BASE_URL` / `OPENAI_BASE_URL` | unset | backend (env fallback for OCR) |
| `VISION_MODEL` / `OPENAI_MODEL` | `gpt-4o-mini` | backend |
| `VISION_API_KEY` / `OPENAI_API_KEY` | unset | backend |
| `AUDIO_BASE_URL` / `AUDIO_MODEL` / `AUDIO_API_KEY` | unset | backend (remote transcription fallback) |
| `WHISPER_BIN` | `<data>/tools/whisper/whisper-cli` | backend |
| `WHISPER_MODEL` | `<data>/tools/whisper/ggml-base.en.bin` | backend |
| `RUST_LOG` | `info,...` | backend |

Data (SQLite database, originals, and `secrets.json`) lives under
`EDITORS_DESK_DATA_DIR`; back it up by copying that directory while the server is
stopped.

### Media processing

- **Images** are OCR'd by the vision provider configured in **Settings** (base URL,
  model, API key). Images are resized to at most 2048 px and JPEG-encoded before
  upload to the provider. Cloud providers require the consent checkbox.
- **Audio** is transcribed locally by Whisper by default:

  ```sh
  make setup-whisper    # builds whisper.cpp + downloads ggml-base.en.bin
  ```

  Audio stays on the device. Set `WHISPER_BIN`/`WHISPER_MODEL` to use an existing
  install, or set `AUDIO_BASE_URL` / `AUDIO_MODEL` / `AUDIO_API_KEY` to use an
  OpenAI-compatible remote transcription API instead.

### AI writing actions

The editor exposes **Organize notes**, **Generate draft**, **Fix grammar**
(applies across the whole document), **Style…** (applies to the selected
block), and **History**. The right sidebar also has a **Questions** tab that
suggests up to 10 follow-up questions from the combined article text, to guide
notes the author may want to upload next. Generated drafts end with a one-line
Editors Desk attribution footer showing the percentage of words that match the
notes or user edits versus AI-generated text; it is recalculated on save. Text actions use the `chat` provider profile when
configured, otherwise the configured vision provider, otherwise `CHAT_*` /
`OPENAI_*` environment variables. Every generation snapshots the current draft
first; accepted rewrites also snapshot before applying. Unknown `[n]` citations
returned by the model are dropped and reported.

## API

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/health` | DB/storage/worker status |
| `GET/POST` | `/api/documents` | List / create documents |
| `GET/PATCH/DELETE` | `/api/documents/{id}` | Open (with sources) / rename / delete |
| `GET/POST` | `/api/documents/{id}/sources` | List / upload (multipart field `file`) |
| `GET/PATCH/DELETE` | `/api/sources/{id}` | Source metadata / include flag / delete |
| `GET` | `/api/sources/{id}/file` | Original file |
| `GET` | `/api/sources/{id}/extraction` | Extracted text |
| `POST` | `/api/sources/{id}/retry` | Retry failed extraction |
| `GET/PUT` | `/api/documents/{id}/draft` | Load / autosave the draft |
| `GET` | `/api/documents/{id}/export/{markdown\|docx\|pdf}?append_sources=` | Export the draft |
| `POST` | `/api/documents/{id}/ai/organize` | Proposed outline and duplicates |
| `POST` | `/api/documents/{id}/ai/draft` | Generate a cited draft (snapshots first) |
| `POST` | `/api/documents/{id}/ai/questions` | Up to 10 follow-up questions (draft text, or `text` in the body) |
| `POST` | `/api/documents/{id}/ai/rewrite` | Grammar/style suggestion for a block |
| `GET/POST` | `/api/documents/{id}/snapshots` | List / create snapshots |
| `POST` | `/api/documents/{id}/snapshots/{sid}/restore` | Restore a snapshot |
| `GET` | `/api/settings/providers` | Provider profiles (keys redacted) |
| `PUT/DELETE` | `/api/settings/providers/{capability}` | Configure/remove a provider |
| `POST` | `/api/settings/providers/{capability}/test` | Test provider / Whisper status |
| `GET` | `/api/settings/media` | Local Whisper availability |

Supported uploads: `.txt`, `.md`, `.docx`, `.pdf`, `.png`, `.jpg`, `.jpeg`,
`.webp`, `.mp3`, `.m4a`, `.wav`, `.ogg`, `.flac` (20 MB/file, 50 sources per
document).

## Packaging, Docker, and backup

- `make package` builds the frontend, embeds it in the release binary, and
  produces a single executable (serve with `HOST=0.0.0.0`).
- `docker compose up -d --build` runs one container that serves the UI and the
  API on `127.0.0.1:8080` with data in a named volume (`editors_data`).
- **Opening it from other devices:** the app has no login, so anyone who can
  reach it can read and change everything. Prefer a private network such as
  Tailscale:

  ```sh
  ALLOWED_HOSTS=my-machine.my-tailnet.ts.net docker compose up -d
  tailscale serve --bg 8080
  ```

  To open it to every network the machine is on instead, use
  `BIND_ADDRESS=0.0.0.0 docker compose up -d` and browse to its IP address. Add
  any host name you use to `ALLOWED_HOSTS`; other names are refused so that
  websites cannot reach the app through your browser. Put these variables in a
  `.env` file next to `compose.yaml` to keep them.
- Local audio transcription is not in the default (slim) image. Use
  `make docker-up-whisper` to build the `runtime-whisper` target, which bundles
  whisper.cpp v1.9.6 and the `ggml-base.en.bin` model (about 280 MB and several
  extra build minutes). The image sets `WHISPER_BIN`/`WHISPER_MODEL`; override
  them to mount your own binary/model instead.
- Back up the data directory while the server is stopped:

  ```sh
  make backup                          # writes to ~/.local/share/editors-desk-backups
  make restore BACKUP=path/to/backup.tar.gz
  ```

- Override paths with `DATA_DIR` / `BACKUP_DIR`.

## Checks and builds

```sh
make check      # cargo check + TypeScript type-check
make test       # backend tests + frontend Vitest suite
make lint       # clippy (-D warnings) + oxlint
make build      # release binary + production frontend bundle
make package    # single binary with the embedded UI
make docker-up  # build and start the single-container app on :8080
make docker-up-whisper  # same, with local Whisper bundled
make e2e        # Playwright smoke suite in Docker against the app container
```

On low-memory machines, parallel linking can be killed by the OOM killer; use
`CARGO_BUILD_JOBS=1 make test-backend` (or `cargo test -j1`).

### Browser end-to-end tests

`make e2e` installs frontend dependencies, starts the Docker container on
`:8080`, and runs the Playwright suite in the official Playwright image, so no
Chromium libraries are needed on the host. The suite covers loading the app,
upload → insert source → autosave → reload, citation provenance, Markdown/DOCX/
PDF downloads, and the settings dialog.

To run the suite against an already-running server instead:

```sh
cd frontend
E2E_BASE_URL=http://127.0.0.1:8080 bun run test:e2e
```

That path requires browsers to be installed (`bunx playwright install
--with-deps chromium`). Without `E2E_BASE_URL`, Playwright starts the Rust
backend and the Vite dev server itself, using a disposable `.e2e-data/` SQLite
directory that is removed afterwards. Test artifacts land in
`frontend/test-results/` and `frontend/playwright-report/` (git-ignored).

CI (`.github/workflows/ci.yml`) runs backend fmt/clippy/tests, frontend
typecheck/lint/Vitest/build, Playwright on `ubuntu-latest` (with a disposable
data directory), and a Docker build + health smoke test. The larger Whisper
image is built and checked on `main` and via manual dispatch.
