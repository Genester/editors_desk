# Editors Desk — Functional Requirements

**Status:** Draft v0.1 · 2026-12-15
**Scope:** v1 (local, single user). Priorities use MoSCoW: **M**ust, **S**hould,
**C**ould, **W**on't (v1).

## Actors

- **Author (v1):** the single local user. Uploads sources, edits drafts, runs AI
  actions, exports.
- **Future:** editor/reviewer, organization admin, external contributor. Not in
  v1, but permissions and tenancy fields exist in the schema.

## Core user journeys

1. **Capture:** create a document, upload text/Markdown/DOCX/PDF/images/audio,
   watch each source get a number and processing status.
2. **Understand:** review extracted text and original files side by side; include
   or exclude sources from the draft.
3. **Organize:** ask AI to group notes, propose an outline, and flag duplication;
   accept or reject the proposal.
4. **Draft:** generate a first draft from included sources with citations, then
   edit manually or with explicit grammar/style actions.
5. **Export:** produce Markdown, DOCX, PDF, or clipboard text.

## Requirements

### FR-DOC — Document management

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-DOC-1 | M | Create a new empty document with a title (default: "Untitled document"). |
| FR-DOC-2 | M | List documents ordered by last modified, with title and source count. |
| FR-DOC-3 | M | Rename and delete a document; deletion requires confirmation and removes its files and DB rows. |
| FR-DOC-4 | M | Open a document and restore its sources, extracted text, and draft. |
| FR-DOC-5 | S | Duplicate a document (sources and draft) as a starting point. |
| FR-DOC-6 | C | Search documents by title. |

**Acceptance:** after creating a document, uploading a source, editing, and
reloading the page, all content and source numbering are unchanged.

### FR-SRC — Source ingestion

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-SRC-1 | M | Upload via file picker and drag-and-drop; multiple files per action. |
| FR-SRC-2 | M | Supported types: `.txt`, `.md`, `.docx`, `.pdf`, images (`.png`, `.jpg`, `.jpeg`, `.webp`), audio (`.mp3`, `.m4a`, `.wav`, `.ogg`). |
| FR-SRC-3 | M | Each source receives a stable, sequential number within its document (`1`, `2`, …), never reused after deletion. |
| FR-SRC-4 | M | Store the original file unmodified; compute and retain a SHA-256 checksum. |
| FR-SRC-5 | M | Show per-source status: `uploaded → processing → ready` or `failed`, with an error reason and retry action. |
| FR-SRC-6 | M | Show source metadata: filename, type, size, upload time, duration (audio) or page count (PDF). |
| FR-SRC-7 | M | Preview extracted text; for audio, play the original and show transcript segments; for images/PDF, view the original. |
| FR-SRC-8 | M | Include/exclude a source from AI organization and draft generation without deleting it. |
| FR-SRC-9 | M | Delete a source with confirmation; its citations in the draft become visibly "unresolved". |
| FR-SRC-10 | S | Reorder sources for display; numbers stay stable. |
| FR-SRC-11 | S | Detect duplicate uploads by checksum and offer to reuse the existing source. |
| FR-SRC-12 | C | Paste plain text directly as a source. |

**Limits (v1 defaults, configurable):** 20 MB per file, 1 hour of audio, 50
sources per document, 300-page PDFs. Oversized uploads fail with a clear message.

### FR-EXT — Extraction, OCR, and transcription

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-EXT-1 | M | Text/Markdown: decode as UTF-8 (fallback: detect encoding) and store as extracted text. |
| FR-EXT-2 | M | DOCX: extract paragraph text, preserving paragraph breaks; ignore unsupported embeds. |
| FR-EXT-3 | M | PDF: extract embedded text; if a page has no text layer, flag it as needing OCR. |
| FR-EXT-4 | M | Images: OCR via the configured vision-capable model; retain the image for verification. |
| FR-EXT-5 | M | Audio: transcribe locally with Whisper by default, storing segment timestamps; a remote audio API is pluggable later. |
| FR-EXT-6 | M | Extraction runs asynchronously; the UI stays responsive and shows progress. |
| FR-EXT-7 | M | Extraction failures do not lose the original; user can retry or delete. |
| FR-EXT-8 | S | Let the user edit extracted text and mark edits as "corrected"; the original extraction is retained. |
| FR-EXT-9 | C | Flag illegible or low-confidence regions returned by the vision model. |
| FR-EXT-10 | C | Speaker separation for multi-speaker audio. |

**Acceptance:** uploading one file of each supported type produces numbered
sources with readable text; a corrupt file fails cleanly with a retry option and
its original remains downloadable.

### FR-EDT — Draft editor and provenance

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-EDT-1 | M | Rich-text editor supporting headings, paragraphs, bold/italic, lists, blockquotes, and links. |
| FR-EDT-2 | M | A source panel shows numbered sources with type, status, and extracted text. |
| FR-EDT-3 | M | Insert source text into the draft; the inserted block is automatically linked to that source. |
| FR-EDT-4 | M | Every draft block carries provenance: zero or more source numbers, or an explicit "new" marker. User-typed text is marked "new" automatically; the user can override a block's origin. |
| FR-EDT-5 | M | Clicking a citation/block highlights the corresponding source(s) and can reveal the original passage. |
| FR-EDT-6 | M | Autosave draft changes (debounced) with visible save state; recover unsaved edits after reload. |
| FR-EDT-7 | M | Undo/redo for manual edits. |
| FR-EDT-8 | M | Word/character count for the draft. |
| FR-EDT-9 | M | Warn before destructive actions (delete source/document, replace draft). |
| FR-EDT-10 | S | Draft version snapshots on major AI actions, with restore. |
| FR-EDT-11 | S | Side-by-side view: draft and a selected source. |
| FR-EDT-12 | C | Comments/annotations on blocks. |
| FR-EDT-13 | C | Focus mode (hide panels). |

**Acceptance:** text typed by the user is marked "new"; text inserted from source
2 is marked `[2]`; a block's origin can be overridden; reloading preserves both;
deleting source 2 marks its citations as unresolved without altering the draft
text.

### FR-AI — AI assistance

All AI actions are **explicit**, show a preview/diff before applying, and can be
rejected. All outputs are stored as draft content, never as source content.

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-AI-1 | M | Organize: given included sources, propose an outline (sections/order) and grouping of related notes; show duplicates. |
| FR-AI-2 | M | Generate draft: produce a full draft from included sources, with `[n]` citations on blocks. |
| FR-AI-3 | M | Grammar & spelling: fix a selection or block, preserving meaning and voice; show changes as a diff. |
| FR-AI-4 | M | Style & tone: adjust a selection/block per a user instruction (e.g. "more concise", "less formal"); show diff. |
| FR-AI-5 | M | Validate citations returned by the model; unknown source numbers are dropped or flagged. |
| FR-AI-6 | M | Stream progress for long actions; allow cancel. |
| FR-AI-7 | M | On provider error, keep the current draft intact and offer retry/settings. |
| FR-AI-8 | S | Regenerate a single section or block. |
| FR-AI-9 | S | Save reusable custom style instructions (e.g. "house voice"). |
| FR-AI-10 | C | Per-block "why did you change this?" explanation. |
| FR-AI-11 | C | Factual-consistency warnings where draft text is not supported by any cited source. |

**Prompt-injection stance:** source text is untrusted input. Models receive it in
a clearly delimited data section, have no tool access, and outputs are treated as
untrusted text (rendered as plain text, never HTML/scripts).

**Acceptance:** generating a draft from 3 sources yields blocks whose citations
all point to existing included sources; grammar/style actions never modify text
outside the selected range; cancelling a request leaves the draft unchanged.

### FR-EXP — Export

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-EXP-1 | M | Export Markdown (`.md`) preserving headings, lists, emphasis, and links. |
| FR-EXP-2 | M | Export DOCX with a clean default style. |
| FR-EXP-3 | M | Export PDF. |
| FR-EXP-4 | M | Copy full draft as plain text to the clipboard. |
| FR-EXP-5 | S | Optionally append a "Sources" appendix listing source numbers and filenames. |
| FR-EXP-6 | C | Include inline source markers in exported files. |
| FR-EXP-7 | C | Custom DOCX/PDF templates. |

**Acceptance:** a draft containing headings, lists, and links exports to Markdown
and DOCX that re-open with the same structure; PDF is readable and paginated.

### FR-SET — Settings and configuration

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-SET-1 | M | Configure an AI provider: base URL, model name, API key, and capability flags (chat/vision/audio). |
| FR-SET-2 | M | "Test connection" action reporting success/failure without exposing the key. |
| FR-SET-3 | M | Explicit consent before the first cloud request per provider, with a plain-language explanation of what is sent. |
| FR-SET-4 | M | Store secrets locally with restrictive file permissions; never log them. |
| FR-SET-5 | S | Multiple named provider profiles and a default per capability. |
| FR-SET-6 | S | Configure data directory and upload limits. |
| FR-SET-7 | C | Export/import app settings (without secrets by default). |

### FR-OPS — Operational features

| ID | Priority | Requirement |
| --- | --- | --- |
| FR-OPS-1 | M | Health endpoint reporting DB and storage readiness. |
| FR-OPS-2 | M | Structured logs with request IDs; no content or secrets in logs by default. |
| FR-OPS-3 | S | Job queue view for stuck/failed jobs with retry. |
| FR-OPS-4 | S | Backup/restore instructions and a one-command data export. |
| FR-OPS-5 | C | In-app diagnostics bundle (versions, config redacted). |

## Edge cases and error handling

- **Unsupported or mislabeled file:** reject at upload with the detected type;
  never attempt to parse by extension alone.
- **Encrypted/corrupt PDF or DOCX:** fail extraction, keep original, explain.
- **Silent audio / blank scan:** extraction returns empty text; source is marked
  "needs attention" rather than "ready".
- **Provider unavailable / wrong key:** AI action fails gracefully; no partial
  draft overwrite.
- **Concurrent edits in two tabs:** last-write-wins with a conflict warning on
  save; no silent data loss.
- **Disk full:** upload/autosave fail with actionable error; originals already
  written remain consistent.
- **Deleted source referenced by draft:** citations flagged unresolved; user can
  relink, remove the citation, or restore from trash (S).
- **Huge paste / long document:** editor remains responsive; virtualization or
  chunking if needed (see NFR-P).

## Out of scope for v1 (tracked for later)

- Multi-user collaboration, comments, review/approval workflows.
- Accounts, organizations, billing, multi-tenancy.
- Cross-document source library.
- Publishing integrations (WordPress, Ghost, CMS APIs).
- Mobile/desktop native apps.
- Non-English UI and language-specific grammar rules.
- Live inline AI suggestions.
