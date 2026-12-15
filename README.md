# editors_desk

Turn scattered notes into polished writing without losing provenance or your voice.
A **Rust (axum)** API and a **React + TypeScript** frontend built with **Bun**.

> **Product docs:** [vision](docs/00-vision.md), [functional](docs/01-functional-requirements.md),
> [non-functional](docs/02-non-functional-requirements.md), [architecture](docs/03-architecture.md),
> [roadmap](docs/04-roadmap.md).

## Status

Phase 1 (ingestion and storage) is in progress:

- [x] SQLite schema + migrations, local tenant/user seeded
- [x] Document create/list/rename/delete
- [x] Upload with drag-and-drop, size/type validation, SHA-256, stable source numbers
- [x] Async extraction for text, Markdown, DOCX, and PDF
- [x] Source previews, retry, delete, original download
- [ ] Image OCR and audio transcription (Phase 2)
- [ ] Draft editor, AI actions, exports (Phases 3–5)

## Layout

```
editors_desk/
├── backend/               # Rust crate (axum + sqlx/SQLite)
│   ├── migrations/        # SQL schema
│   ├── src/               # config, db, routes, jobs, extraction
│   ├── tests/             # integration tests
│   └── Dockerfile
├── frontend/              # React + TypeScript + Vite (Bun)
│   ├── src/
│   └── Dockerfile
├── docs/                  # product and architecture docs
├── compose.yaml
└── Makefile
```

## Prerequisites

- [Rust](https://rustup.rs/) (stable, 2024 edition)
- [Bun](https://bun.sh/) 1.4+
- Docker + Compose (optional)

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
| `EDITORS_DESK_DATA_DIR` | `~/.local/share/editors-desk` (OS data dir) | backend |
| `MAX_FILE_BYTES` | `20971520` (20 MB) | backend |
| `MAX_SOURCES_PER_DOCUMENT` | `50` | backend |
| `MAX_PDF_PAGES` | `300` | backend |
| `MAX_AUDIO_SECONDS` | `3600` | backend |
| `RUST_LOG` | `info,...` | backend |

Data (SQLite database and originals) lives under `EDITORS_DESK_DATA_DIR`; back it
up by copying that directory while the server is stopped.

## API (Phase 1)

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

Supported uploads: `.txt`, `.md`, `.docx`, `.pdf` (images and audio are accepted by
the UI's roadmap but return `501` until Phase 2).

## Checks and builds

```sh
make check      # cargo check + TypeScript type-check
make test       # backend integration + unit tests
make lint       # clippy (-D warnings) + oxlint
make build      # release binary + production frontend bundle
make docker-up  # compose stack (frontend :3000, backend :8080)
```
