# Editors Desk — Roadmap and Open Questions

**Status:** Draft v0.1 · 2026-12-15

## Current state

- Phase 0 complete: repo, toolchain, docs, health endpoint, Docker/Make workflow.
- Phase 1 implemented:
  - SQLite schema + migrations with seeded local tenant/user.
  - Document create/list/rename/delete.
  - Upload (picker + drag-and-drop) for text, Markdown, DOCX, and PDF, with
    content checks, size limits, SHA-256 checksums, and atomic writes.
  - Stable per-document source numbering, async extraction jobs, retry/delete,
    original download, and extracted-text previews.
  - React UI: document list, upload dropzone, source panel with status polling.
- Verified: 7 backend tests pass; live smoke test extracted TXT, DOCX, and PDF;
  Vite proxy and UI shell work.
- Phase 2 implemented:
  - Provider profiles (vision/audio/chat) with a `0600` secrets file and explicit
    cloud-processing consent.
  - Image OCR via any OpenAI-compatible vision model; images are resized and
    JPEG-encoded before upload.
  - Audio transcription with local whisper.cpp by default (WAV/MP3/M4A/OGG/FLAC
    decoded and resampled to 16 kHz in Rust), plus an OpenAI-compatible remote
    audio adapter.
  - Settings dialog, image/audio previews, and actionable extraction errors.
- Phase 3 implemented:
  - Tiptap block editor with headings, lists, quotes, code, links, undo/redo.
  - Per-block provenance attributes (origin + source numbers), citation chips,
    source insertion, click-to-reveal, and origin/source overrides.
  - Debounced autosave with save state, word count, and flush on unmount.
  - Server-side Markdown export from ProseMirror JSON; copy-to-clipboard.
  - Draft storage (`draft_versions`, `blocks`, `block_sources`) with unresolved
    citations preserved when a source is deleted.
- Frontend test harness: Vitest + happy-dom + Testing Library, covering the API
  client, settings dialog, and the Tiptap provenance/autosave pipeline.
- Phase 4 implemented:
  - Organize: outline/duplicate proposal with source references.
  - Generate draft: Markdown → ProseMirror blocks, validated `[n]` citations,
    automatic snapshot before replacement.
  - Grammar/style rewrites on a block with word-level diff preview and
    accept/reject; snapshot before applying.
  - Draft snapshots (create/list/restore) and a History dialog.
  - Chat provider resolution (`chat` → vision → env) with consent enforcement.
- Phase 5 implemented:
  - DOCX and PDF export (server-side, `docx-rs` / `printpdf` with built-in
    fonts, simple pagination and wrapping) and optional sources appendix on
    every export format.
  - Single-binary packaging (`make package`, `embed-ui` feature) and a
    single-container compose stack that serves UI + API on :8080.
  - `make backup` / `make restore` for the data directory.
  - Accessibility pass: skip link, focus-visible styles, `aria-live` save state,
    dialog Escape/autofocus, audio labels, reduced-motion support.
- Remaining: run the pilot with real documents and collect feedback.

## Delivery phases

Each phase ends with a demoable result and passing checks (`make check`,
`make test`, `make lint`). Phases are ordered by dependency and risk.

### Phase 0 — Foundation (done)

Repo, toolchain, docs, health endpoint, Docker/Make workflow.

**Exit:** `make check` and the compose health check pass.

### Phase 1 — Ingestion and storage

- SQLite schema + migrations (`tenants`, `users`, `documents`, `sources`,
  `extractions`, `jobs`) and seeded local tenant/user.
- Document list/create/rename/delete.
- Upload (picker + drag-and-drop) for text, Markdown, DOCX, PDF; content sniffing,
  size limits, checksums, atomic writes.
- Stable source numbering; statuses; retry.
- Synchronous extraction for text/MD; async jobs for DOCX/PDF.
- Source panel: list, metadata, extracted-text preview, original download.

**Exit:** upload one file of each Phase-1 type; text is extracted; restarting the
server preserves everything; originals are byte-identical (checksum test).

### Phase 2 — Media: OCR and transcription

- Provider abstraction for audio (OpenAI-compatible `/audio/transcriptions` and a
  local Whisper option).
- Image OCR (local Tesseract baseline; optional vision-model path).
- Transcript segments with timestamps; PDFs without a text layer fall back to OCR.
- Progress, cancellation, retries, per-source error states.

**Exit:** a photo of notes and a voice memo both become readable, numbered
sources; failed processing never loses the original; a local-only configuration
works without external calls.

### Phase 3 — Draft editor with provenance

- Block-based rich-text editor (Tiptap/ProseMirror proposed) with headings,
  paragraphs, lists, emphasis, links.
- Source panel ↔ editor interaction: insert source text, automatic block links,
  citation chips, click-to-reveal original.
- Autosave, undo/redo, word count, unresolved-citation handling.
- Markdown export and clipboard copy.

**Exit:** every block is linked or marked "new"; deleting a source flags its
citations without changing draft text; reload preserves the draft exactly.

### Phase 4 — AI assistance

- Provider settings, connection test, consent flow, secret storage.
- Organize: outline/grouping/dedup proposal with accept/reject.
- Draft generation with validated `[n]` citations.
- Grammar/spelling and style/tone rewrites on selection or block, with diff
  preview and cancel.
- Draft version snapshots before AI writes; restore.

**Exit:** generating from three sources produces a fully cited draft; rejected or
cancelled actions leave the draft unchanged; no unknown citation numbers reach the
editor; cloud consent is enforced.

### Phase 5 — Export, packaging, pilot

- DOCX and PDF export with golden-file tests; optional sources appendix.
- Named Docker volume for data, backup/restore command and docs.
- Accessibility pass (keyboard, screen reader, contrast) and error-message review.
- Single-binary or compose-based install guide for pilot users.
- Pilot with real documents; collect voice-preservation and provenance feedback.

**Exit:** pilot users complete the full journey; no data-loss incidents; WCAG 2.1
AA spot-check passes; backups restore successfully.

## Later (post-v1)

- Reusable source library across documents.
- Sentence/time-level provenance UI (data already captured in `segments`).
- Multi-user collaboration, comments, review/approval.
- Accounts, organizations, billing (multi-tenant).
- Live inline suggestions; custom house-style profiles.
- Publishing integrations (WordPress, Ghost, CMS APIs).
- Desktop packaging (Tauri), mobile capture app.
- Additional languages and language-specific grammar rules.

## Critical path and dependencies

```text
Phase 1 (storage/ingestion)
   └─> Phase 2 (media) ──> Phase 4 (AI draft needs transcripts/OCR)
   └─> Phase 3 (editor/provenance) ──> Phase 4 (AI writes into blocks)
                                        └─> Phase 5 (export/pilot)
```

Phase 3 can start in parallel with Phase 2 once the source model is stable.
Phase 4 depends on both media extraction (for non-text sources) and the block
model (for citations).

## Risks to schedule

| Risk | Phase | Mitigation |
| --- | --- | --- |
| OCR/transcription quality varies | 2 | Show originals; allow corrections; provider choice. |
| Editor/provenance complexity | 3 | Start with paragraph-level links; defer sentence mapping. |
| Citation reliability of models | 4 | Validate server-side; repair/retry; flag unresolved. |
| DOCX/PDF fidelity | 5 | Golden files; simple default templates; preview. |
| Scope creep (collab, library) | all | Enforce non-goals; keep seams only. |

## Open questions

These need product decisions; defaults below are what the docs currently assume.

| # | Question | Current assumption | Impact if changed |
| --- | --- | --- | --- |
| Q1 | Do we ship with no AI provider configured (BYO key), or bundle a proxy/credits? | **Resolved (2026-12-15): BYO key.** No bundled proxy or credits; the app is fully functional without a provider except for AI actions. | — |
| Q2 | Default OCR: local Tesseract, or a vision LLM? | **Resolved (2026-12-15): OCR via the configured vision-capable LLM** (standard OpenAI-compatible image input). Tesseract is not a v1 default. | Consent covers images; needs a vision model |
| Q3 | Default transcription: local Whisper, or cloud? | **Resolved (2026-12-15): local Whisper by default**, with a pluggable remote audio API added later. | Larger install; audio stays on-device by default |
| Q4 | Which PDF export engine: Typst, headless Chromium, or Pandoc? | Evaluate Typst first | Dependency size, fidelity, CI complexity |
| Q5 | Are the proposed limits right (50 MB/file, 2 h audio, 100 sources, 500 pages)? | **Resolved (2026-12-15): smaller caps** — 20 MB/file, 1 h audio, 50 sources/document, 300-page PDFs; configurable. | UX, storage, processing time |
| Q6 | Where should data live by default, and is a built-in backup UI needed in v1? | **Resolved (2026-12-15): OS app-data dir** (e.g. `~/.local/share/editors-desk`), with a documented CLI backup command; no backup UI in v1. | Onboarding, support burden |
| Q7 | Should exports include a "Sources" appendix by default? | Off by default, opt-in | Editorial workflow expectations |
| Q8 | Is soft delete/trash required in v1? | Hard delete with confirmation | Data safety, schema |
| Q9 | Are draft version snapshots required in v1, or only before AI actions? | Snapshots before AI actions | Storage, editor complexity |
| Q10 | Is the project open source, and under what license? | Undecided; affects docs and provider defaults | Community, contributions, legal |
| Q11 | Who are the pilot users and what is the target date? | Not set | Phase 5 scheduling, acceptance |
| Q12 | Should the app mark user-typed text as "new" automatically or let the user tag it? | **Resolved (2026-12-15): automatic**, with a per-block override to change origin. | Provenance UX |
| Q13 | Is a rich-text editor (Tiptap) the right v1, or Markdown-first editing? | **Resolved (2026-12-15): Tiptap/ProseMirror rich text** with Markdown export. | Editor effort, export fidelity, user expectations |
| Q14 | One-shot draft generation or section-by-section? | One-shot with section regenerate (S) | Quality, cost, latency |
| Q15 | Should duplicate-source detection be v1 (checksum) or later? | v1 checksum dedupe prompt (S) | Storage, UX |

## Next step

Q1, Q2/Q3, Q5, Q6, Q12, and Q13 are resolved. Phase 1 starts with the schema,
migrations, document CRUD, and the upload/extraction pipeline.
