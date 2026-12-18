# Editors Desk — Architecture

**Status:** Draft v0.1 · 2026-12-15
**Basis:** current repo (Rust/axum backend, React/TS/Bun frontend, Docker Compose).
Choices marked **proposed** are decisions to confirm during implementation.

## 1. Goals and constraints

- Local-first, single-user web app; no accounts in v1.
- Every draft block traceable to numbered, immutable sources.
- AI is pluggable: any OpenAI-compatible chat/vision/audio endpoint, cloud or local.
- Document-scoped sources in v1, but schema and storage are tenant-ready.
- Explicit, reversible AI actions; failures never corrupt drafts.
- Async processing for uploads, OCR, transcription, and AI work.

## 2. System context

```mermaid
flowchart LR
    U[Author] -->|browser| SPA[React SPA]
    SPA -->|/api JSON| API[axum API]
    API --> DB[(SQLite)]
    API --> FS[(Local file store)]
    API --> Q[[Job worker]]
    Q --> DB
    Q --> FS
    Q -->|OpenAI-compatible HTTP| P[AI provider<br/>cloud or local]
    API -->|export| E[MD / DOCX / PDF]
```

Single process in v1: the axum server embeds the API and a tokio worker; the SPA
is served statically (Vite dev server in development, embedded assets in the
release binary). External dependencies are limited to the configured AI provider.

## 3. Components

| Component | Responsibility |
| --- | --- |
| **SPA** (`frontend/`) | Upload UI, document list, source panel, block editor with provenance, AI action dialogs, export. |
| **API** (`backend/`) | REST endpoints, validation, orchestration, static asset serving, provider config. |
| **Job worker** | In-process tokio tasks claiming rows from the `jobs` table; extraction, OCR, transcription, AI calls. |
| **Storage** | SQLite for metadata/draft; filesystem for originals and generated exports. |
| **AI gateway** | Provider-agnostic traits for chat, vision, and transcription; OpenAI-compatible adapter for chat/vision; local Whisper adapter for audio; prompt templates and validation. |
| **Exporters** | Markdown (trivial), DOCX, PDF; run server-side to keep one implementation. |

## 4. Data model (v1)

```mermaid
erDiagram
    tenants ||--o{ users : has
    tenants ||--o{ documents : owns
    users ||--o{ documents : authors
    documents ||--o{ sources : contains
    sources ||--o| extractions : yields
    sources ||--o{ segments : has
    documents ||--o{ draft_versions : versions
    draft_versions ||--o{ blocks : contains
    blocks ||--o{ block_sources : cites
    sources ||--o{ block_sources : referenced_by
    documents ||--o{ jobs : queues
    tenants ||--o{ provider_profiles : configures
    provider_profiles ||--o{ consents : requires
```

| Table | Key columns | Notes |
| --- | --- | --- |
| `tenants` | `id`, `name`, `created_at` | v1 seeds one row (`local`). |
| `users` | `id`, `tenant_id`, `display_name`, `created_at` | v1 seeds one row; no auth. |
| `documents` | `id`, `tenant_id`, `owner_id`, `title`, `status`, `created_at`, `updated_at`, `deleted_at` | `deleted_at` for soft delete if adopted. |
| `sources` | `id`, `document_id`, `seq_no`, `kind`, `original_name`, `storage_path`, `mime`, `size_bytes`, `sha256`, `status`, `error`, `include_in_ai`, `duration_ms`, `page_count` | `seq_no` unique per document and never reused. |
| `extractions` | `id`, `source_id`, `method` (`text`/`docx`/`pdf`/`ocr`/`asr`), `text`, `language`, `model`, `created_at` | Latest extraction is canonical; history optional. |
| `segments` | `id`, `source_id`, `seq`, `start_ms`, `end_ms`, `text`, `page_no`, `confidence` | Timestamps/pages enable future sentence-level provenance. |
| `jobs` | `id`, `document_id`, `source_id`, `kind`, `status`, `attempts`, `error`, `created_at`, `started_at`, `finished_at` | Claimed with `UPDATE … WHERE status='queued'` for safe concurrency. |
| `draft_versions` | `id`, `document_id`, `reason`, `created_at` | Snapshot on AI actions (S) or full history later. |
| `blocks` | `id`, `version_id`, `position`, `block_type`, `content_json`, `origin` (`new`/`source`/`ai`) | Paragraph-level units; rich-text JSON (e.g. ProseMirror). |
| `block_sources` | `block_id`, `source_id`, `confidence` | Provenance links; cascade handling on source delete. |
| `provider_profiles` | `id`, `tenant_id`, `name`, `base_url`, `model`, `capabilities`, `api_key_ref`, `is_default` | Secrets stored outside the DB (env/keyring/file `0600`). |
| `consents` | `id`, `provider_profile_id`, `scope`, `granted_at`, `revoked_at` | Cloud-processing consent per provider. |
| `settings` | `key`, `value_json` | App-level preferences and limits. |

**Multi-tenancy readiness:** every content table carries `tenant_id` (directly or
via `document_id`), storage paths are `tenants/{tenant}/documents/{doc}/…`, and
the API is stateless. Auth middleware and row-level scoping can be added without
schema changes.

## 5. Provenance model

- Sources are immutable and numbered per document (`seq_no`).
- Each draft block records `origin` and zero or more `block_sources` links.
- User-typed text gets `origin = new`; inserted/retained source text gets
  `origin = source` with links; AI output gets `origin = ai` with links the model
  cited (validated server-side).
- Citations are stored structurally, not only as `[n]` text. The editor renders
  them as chips; export can include or omit them.
- Deleting a source leaves its links dangling-but-flagged (unresolved) rather than
  silently deleting draft text.
- `segments` (transcript timestamps, PDF pages) are captured now so sentence- and
  time-level provenance can be added later without re-processing.

## 6. API sketch (REST, JSON)

```text
GET    /api/health

GET    /api/documents                 POST /api/documents
GET    /api/documents/{id}            PATCH/DELETE /api/documents/{id}

POST   /api/documents/{id}/sources    (multipart, multiple files)
GET    /api/documents/{id}/sources
GET    /api/sources/{sid}             DELETE /api/sources/{sid}
GET    /api/sources/{sid}/file        (original, streamed)
GET    /api/sources/{sid}/extraction
POST   /api/sources/{sid}/retry
PATCH  /api/sources/{sid}             (include_in_ai, display order)

GET    /api/documents/{id}/draft      PUT /api/documents/{id}/draft
GET    /api/documents/{id}/versions   POST /api/documents/{id}/versions/{vid}/restore

POST   /api/documents/{id}/ai/organize
POST   /api/documents/{id}/ai/draft
POST   /api/documents/{id}/ai/questions (draft text or body text → up to 10 questions)
POST   /api/documents/{id}/ai/rewrite   (block/selection, mode: grammar|style)
GET    /api/jobs/{jid}                 POST /api/jobs/{jid}/cancel
GET    /api/jobs/{jid}/events          (SSE progress/streaming)

POST   /api/documents/{id}/exports     (format: md|docx|pdf) → download URL
GET    /api/exports/{eid}

GET/PUT /api/settings/providers
POST   /api/settings/providers/{pid}/test
POST   /api/consents                   DELETE /api/consents/{cid}
```

Conventions: errors use `{ "error": { "code", "message", "details?" } }`; uploads
return immediately with `202` and job IDs; long AI actions return a job ID and
stream events over SSE.

## 7. AI gateway

```rust
// Illustrative, not final.
trait ChatProvider {
    async fn chat(&self, req: ChatRequest) -> Result<ChatResponse>;
    async fn chat_stream(&self, req: ChatRequest) -> Result<ChatStream>;
}
trait VisionProvider { async fn ocr(&self, image: &[u8]) -> Result<String>; }
trait AudioProvider  { async fn transcribe(&self, audio: &[u8]) -> Result<Transcript>; }
```

- **Protocol:** OpenAI-compatible HTTP (`/v1/chat/completions`,
  `/v1/audio/transcriptions`, vision via image content parts) for cloud and local
  servers (llama.cpp, Ollama, LM Studio, vLLM, faster-whisper wrappers).
- **OCR:** uses the configured vision-capable chat model (image content parts), not
  a bundled OCR engine. Requires a provider with vision support; consent covers
  sending the image.
- **Transcription:** local Whisper is the v1 default (audio stays on-device). The
  `AudioProvider` trait leaves room for an OpenAI-compatible remote adapter later.
- **Configuration:** per capability, a provider profile with base URL, model,
  key reference, and limits. Defaults: BYO key, no provider configured.
- **Tasks:** prompt templates live with the backend, versioned, and include
  delimited source data, the user's instruction, and a strict output contract
  (JSON for organize; Markdown + citation tokens for draft/rewrite).
- **Validation:** citations parsed and checked against included sources; unknown
  numbers dropped and reported; output length and schema validated before use.
- **Chunking:** long source sets are summarized/mapped then reduced, with token
  budgets configurable; never silently truncate without telling the user.
- **Resilience:** timeouts, bounded retries on 429/5xx, cancellation, and no
  partial draft writes.
- **Prompt injection:** sources are untrusted data, clearly fenced; system prompts
  forbid following instructions found inside sources; no tools; outputs sanitized.

## 8. Processing pipelines

**Upload → ready**

1. Stream file to a temp path; enforce size/type limits; compute SHA-256.
2. Move atomically to `tenants/{t}/documents/{d}/sources/{source_id}/original.ext`.
3. Insert `sources` row (status `processing`) and a `jobs` row in one transaction.
4. Worker claims job, selects extractor by sniffed type (text, DOCX, PDF, vision
   OCR, local Whisper), writes extraction and segments, sets `ready` (or `failed`
   + error, keeping the original).

**AI action**

1. Validate scope and provider consent; compute input estimate.
2. Create a job; stream progress via SSE.
3. Build prompt from included sources/blocks, call provider, validate output.
4. On success, write a new draft version and blocks in a transaction; on failure,
   leave the draft untouched and surface a retry.

**Export**

1. Load a draft version; render to the requested format server-side.
2. Write to `exports/` with a short-lived download token; return the URL.
3. Markdown and clipboard are cheap; DOCX/PDF are generated on demand and cached
   by version hash.

## 9. Storage layout

```text
data/                                  # default: OS data dir, e.g. ~/.local/share/editors-desk
├── editors-desk.db                    # SQLite (WAL)
├── tenants/local/documents/{doc_id}/
│   ├── sources/{source_id}/original.{ext}
│   ├── sources/{source_id}/extraction.json
│   └── exports/{version_id}.{md,docx,pdf}
└── secrets/                           # 0600; or OS keyring
```

## 10. Security and privacy architecture

- Default bind `127.0.0.1`; no auth in v1 because there is no network exposure.
  Any non-loopback bind logs a warning and should require an explicit flag.
- Content-type sniffing, generated filenames, and per-document directories prevent
  path traversal and cross-document access.
- Model output is untrusted: sanitize HTML, escape on render, validate citations.
- Secrets never cross the API boundary after write; redacted logs.
- Cloud consent is recorded per provider and checked before every call.
- Local-provider mode makes zero external requests (except explicitly configured
  endpoints).

## 11. Deployment

| Mode | Description |
| --- | --- |
| Dev | `make dev`: Vite (`:5173`) proxying `/api` to axum (`:8080`). |
| Single binary | `make package`: the frontend is embedded via `rust-embed` (`embed-ui` feature) and served by the axum process; SPA fallback to `index.html`. |
| Docker | `docker compose up -d --build`: one container serves UI + API on `:8080` with data in a named volume. |

Backups copy the data directory (`make backup` / `make restore`); stop the server
first so the SQLite file is quiescent.

## 12. Decisions (ADR log)

| ID | Decision | Rationale |
| --- | --- | --- |
| ADR-001 | Local-first, single user, tenant-ready schema | Ship value now without auth; avoid a rewrite for SaaS. |
| ADR-002 | SQLite + `sqlx` | Zero-ops, transactional, sufficient for single-user scale. |
| ADR-003 | Files on disk + DB metadata + checksums | Cheap, inspectable, preserves originals. |
| ADR-004 | OpenAI-compatible provider abstraction | Works with cloud and local servers; no lock-in. |
| ADR-005 | DB-backed job queue + in-process worker | No Redis/broker; survives restarts; adequate for one user. |
| ADR-006 | Block model with structural provenance (Tiptap/ProseMirror) | Rich editing plus reliable source links and future sentence mapping. |
| ADR-007 | Explicit AI actions with diff preview | Trust, cost control, and voice preservation. |
| ADR-008 | Server-side exports (DOCX/PDF) | One implementation; consistent output across clients. |
| ADR-013 | Embedded UI in the release binary (`rust-embed`) | Single-binary and single-container deployments without nginx. |
| ADR-009 | No auth, loopback bind in v1 | Matches deployment; auth deferred behind middleware seam. |
| ADR-010 | OCR via configured vision model | No bundled OCR engine; quality follows the chosen model; consent covers images. |
| ADR-011 | Local Whisper default for audio | Keeps recordings on-device; remote adapter is a later option. |
| ADR-012 | OS data dir + CLI backup | Standard location, simple operations; no backup UI in v1. |

## 13. Known risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Handwriting OCR quality | Poor extraction, user distrust | Show original alongside text; allow corrections; choose a stronger vision model. |
| Long audio cost/time | Slow or expensive onboarding | Local Whisper option, chunking, progress, caching by checksum. |
| Model citations unreliable | Broken provenance | Server-side validation, retry/repair prompt, UI flags unresolved links. |
| Prompt injection via notes | Misbehavior or data exfiltration | Fenced data, no tools, output validation, no secrets in prompts. |
| PDF text extraction gaps | Missing content | Detect empty text layer, offer OCR fallback. |
| DOCX/PDF fidelity | Export surprises | Golden-file tests, template control, preview before download. |
| Scope creep toward collaboration | Delays v1 | Explicit non-goals; tenancy seams only. |
