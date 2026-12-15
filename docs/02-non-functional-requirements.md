# Editors Desk — Non-Functional Requirements

**Status:** Draft v0.1 · 2026-12-15
**Scope:** v1 local, single-user deployment, designed to become multi-tenant.

Targets are budgets, not aspirations: exceeding one requires an explicit decision
recorded in the architecture doc.

## NFR-P — Performance

| ID | Requirement | Target |
| --- | --- | --- |
| NFR-P-1 | Editor keystroke latency on a 10k-word document | p95 < 50 ms |
| NFR-P-2 | Document open (sources + draft, 100 sources) | < 1.5 s |
| NFR-P-3 | Upload acknowledgement (file stored, job queued) | < 1 s per 10 MB |
| NFR-P-4 | Text/Markdown/DOCX extraction | < 5 s per MB of text |
| NFR-P-5 | OCR (vision model) | < 20 s per image p95 with a healthy provider; batch-friendly |
| NFR-P-6 | Transcription (local Whisper) | ≤ 0.5× realtime on a modern laptop; remote API pluggable later |
| NFR-P-7 | Draft generation (5k words of source) | < 60 s p95 with a healthy cloud provider |
| NFR-P-8 | API p95 latency for non-AI endpoints | < 200 ms |
| NFR-P-9 | Memory ceiling for backend during normal use | < 512 MB (excluding model processes) |
| NFR-P-10 | UI remains interactive during all long-running jobs | No blocking modal > 100 ms |

Long operations must be asynchronous, cancellable, and report progress. The UI
must never wait synchronously on AI or media processing.

## NFR-S — Scalability (single user)

| ID | Requirement |
| --- | --- |
| NFR-S-1 | Support at least 200 documents, 100 sources per document, and 10k-word drafts without degradation beyond the targets above. |
| NFR-S-2 | Support source files up to 20 MB, audio up to 1 hour, PDFs up to 300 pages, and 50 sources per document (configurable). |
| NFR-S-3 | Job queue survives restarts; interrupted jobs resume or fail cleanly. |
| NFR-S-4 | Storage grows linearly with uploads; no full-file copies in the database. |
| NFR-S-5 | Schema and storage paths carry `tenant_id` so multi-tenant scaling does not require a data migration rewrite. |

## NFR-SEC — Security

| ID | Requirement |
| --- | --- |
| NFR-SEC-1 | Bind to `127.0.0.1` by default. Exposing on a network requires an explicit `HOST` change and a startup warning. |
| NFR-SEC-2 | Validate uploads by content sniffing (magic bytes), not extension; reject executables and unexpected MIME types. |
| NFR-SEC-3 | Store uploads outside the web root with generated filenames; prevent path traversal and symlink escapes. |
| NFR-SEC-4 | Never render user or model output as raw HTML; sanitize any rich-text HTML on input and output. |
| NFR-SEC-5 | Secrets (API keys) stored with `0600` permissions in a user-only location or OS keyring; never returned by APIs or written to logs. |
| NFR-SEC-6 | Redact content, prompts, transcripts, and keys from logs and error messages by default. |
| NFR-SEC-7 | Treat all source content as untrusted input to models: delimited data sections, no tool use, strict output validation (see prompt injection). |
| NFR-SEC-8 | Restrict CORS to the known frontend origin(s); no wildcard in production builds. |
| NFR-SEC-9 | Dependency and container image scanning in CI; no known critical vulnerabilities at release. |
| NFR-SEC-10 | Rate-limit AI and upload endpoints to prevent accidental cost blowups. |

## NFR-PRIV — Privacy and data handling

| ID | Requirement |
| --- | --- |
| NFR-PRIV-1 | All originals, extractions, drafts, and settings stay on the user's machine unless an AI action sends specific content to a configured provider. |
| NFR-PRIV-2 | Before the first cloud request to a provider, show exactly what is sent and obtain explicit consent; store consent and allow revocation. |
| NFR-PRIV-3 | Support fully local providers (OpenAI-compatible local server) so the app can run with no external network calls. |
| NFR-PRIV-4 | No telemetry or analytics by default; any future telemetry is opt-in and documented. |
| NFR-PRIV-5 | Deleting a document deletes its files and rows; provide a clear "delete everything" path. |
| NFR-PRIV-6 | Do not send unrelated sources, document titles, or metadata to providers — only the minimum content required for the action. |
| NFR-PRIV-7 | Document which provider receives which data, and warn when a provider's retention/training terms are unknown. |
| NFR-PRIV-8 | Audio is transcribed locally by default and never leaves the device unless the user configures a remote audio provider. Images sent for OCR are covered by the vision provider's consent. |

## NFR-R — Reliability and data integrity

| ID | Requirement |
| --- | --- |
| NFR-R-1 | Originals are immutable: never rewritten, transcoded, or moved after upload; checksum verified on read where practical. |
| NFR-R-2 | Writes are atomic (temp file + rename); a crash never leaves a half-written original or database row. |
| NFR-R-3 | Autosave is debounced and idempotent; reopening after a crash loses at most the last few seconds of typing. |
| NFR-R-4 | AI failures never destroy or partially overwrite existing draft content. |
| NFR-R-5 | Migrations are versioned, forward-only, and run automatically at startup with a backup of the database. |
| NFR-R-6 | Failed jobs retry with bounded backoff and remain visible with a manual retry. |
| NFR-R-7 | A corrupted database or missing file produces an actionable error, not a crash loop. |

## NFR-U — Usability and accessibility

| ID | Requirement |
| --- | --- |
| NFR-U-1 | A new user can upload a file and see extracted text without documentation. |
| NFR-U-2 | All primary flows are keyboard-operable; focus is visible and managed on dialogs and panels. |
| NFR-U-3 | Target WCAG 2.1 AA: contrast, labels, landmarks, error identification, and reduced-motion support. |
| NFR-U-4 | Screen-reader labels for upload, source list, editor, and AI action controls. |
| NFR-U-5 | Plain-language errors that say what happened and what to do next. |
| NFR-U-6 | Destructive actions require confirmation and are undoable where feasible. |
| NFR-U-7 | Light/dark theme with sufficient contrast in both. |
| NFR-U-8 | No dark patterns; AI actions are never pre-selected or auto-applied. |

## NFR-M — Maintainability and quality

| ID | Requirement |
| --- | --- |
| NFR-M-1 | Backend: `cargo fmt`, `cargo clippy -D warnings`, and tests pass in CI. |
| NFR-M-2 | Frontend: TypeScript strict mode, oxlint, and component tests pass in CI. |
| NFR-M-3 | API contracts are typed end to end; shared types or generated clients prevent drift. |
| NFR-M-4 | AI, OCR, transcription, and export engines sit behind traits/interfaces with at least one fake implementation for tests. |
| NFR-M-5 | Every new requirement maps to at least one automated test (unit, integration, or e2e). |
| NFR-M-6 | Migrations and API changes are documented in the architecture doc. |
| NFR-M-7 | No provider-specific logic outside the provider adapter layer. |

## NFR-C — Compatibility

| ID | Requirement |
| --- | --- |
| NFR-C-1 | Support current and previous major versions of Chrome, Firefox, Safari, and Edge. |
| NFR-C-2 | Run on Linux, macOS, and Windows via Docker; native installers are out of scope for v1. |
| NFR-C-3 | Accept UTF-8 content in any script even though the UI and AI prompts are English. |
| NFR-C-4 | Handle files produced by common tools: Word, Google Docs export, LibreOffice, iPhone/Android voice memos, phone photos. |

## NFR-O — Observability and operations

| ID | Requirement |
| --- | --- |
| NFR-O-1 | Structured JSON logs with request/job IDs, latency, and status; content excluded. |
| NFR-O-2 | `/api/health` reports database, storage, and worker status. |
| NFR-O-3 | Job metrics: queued, running, failed, average duration per kind. |
| NFR-O-4 | One-command backup/restore of the data directory and database, documented and tested. |
| NFR-O-5 | Version and build metadata exposed in the UI's about/diagnostics view. |

## NFR-COST — Cost control

| ID | Requirement |
| --- | --- |
| NFR-COST-1 | The app ships with no bundled provider credentials; the user supplies their own (BYO key). |
| NFR-COST-2 | Estimate and display token/character counts before expensive actions where feasible. |
| NFR-COST-3 | Enforce per-action input limits and chunk long sources rather than silently truncating. |
| NFR-COST-4 | Cache extraction results; never re-transcribe or re-OCR an unchanged source. |

## NFR-L — Legal and content ownership

| ID | Requirement |
| --- | --- |
| NFR-L-1 | The user owns their content; the app claims no license over uploads or drafts. |
| NFR-L-2 | Clearly disclose third-party processing and link to provider terms where known. |
| NFR-L-3 | Do not train models on user content; if a provider may, say so before consent. |
| NFR-L-4 | Respect licenses of bundled fonts, OCR/transcription models, and libraries. |
