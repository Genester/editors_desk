# Editors Desk — Handover (2026-12-15)

**Repository:** <https://github.com/Genester/editors_desk> (public)
**Branch:** `main` · **Latest feature commit:** `b43ee7f`
**Status:** v1 feature set implemented (Phases 0–5); Docker, Playwright, and
Whisper-in-Docker verified on arm64; CI workflow added and first GitHub run
green; pilot not yet run.

This document summarizes the work completed in this session, the decisions that
are now locked in, everything that was deliberately deferred, and a prioritized
plan for the next session.

---

## 1. What the product is

A local-first web app that turns scattered notes (text, Markdown, DOCX, PDF,
images, audio) into polished articles while keeping every draft block traceable
to numbered sources and preserving the author's voice. AI is explicit,
provider-agnostic (BYO key), and every destructive AI action is snapshotted.

## 2. What was built (by phase)

### Phase 0 — Foundation
- Rust (axum 0.8) backend, React 19 + TypeScript + Vite 8 frontend, Bun tooling.
- SQLite + `sqlx` migrations, health endpoint, Makefile, Docker setup.
- Product docs: vision, functional/non-functional requirements, architecture,
  roadmap (`docs/00`–`docs/04`).

### Phase 1 — Ingestion
- Documents: create/list/rename/delete.
- Upload (picker + drag-and-drop) for `.txt`, `.md`, `.docx`, `.pdf`, images,
  audio; content sniffing, 20 MB limit, SHA-256, atomic writes.
- Stable per-document source numbers; async DB-backed job queue.
- Extraction for text/Markdown, DOCX, PDF (text layer), with retry/delete,
  original download, and extracted-text previews.
- Source UI with status polling, previews, original link.

### Phase 2 — Media
- Image OCR via any OpenAI-compatible **vision** model (resize ≤2048 px, JPEG,
  data URL); consent required for non-loopback providers.
- Audio transcription with **local whisper.cpp** by default (WAV/MP3/M4A/OGG/FLAC
  decoded/resampled to 16 kHz in Rust); OpenAI-compatible remote audio adapter.
- Provider profiles + consents in SQLite; API keys in `secrets.json` (`0600`).
- Settings dialog (vision provider, key, consent, test, Whisper status).
- Real Whisper check: JFK sample transcribed correctly; duration stored.

### Phase 3 — Provenance editor
- Tiptap block editor: headings, lists, quotes, code, links, undo/redo.
- Per-block `origin` (`new`/`source`/`ai`) and source links; automatic block IDs
  (including after paragraph splits), duplicate-ID protection.
- Insert source text with one click; inline `[n]` citation chips; provenance bar
  with source toggles and “Mark as new”; click-to-reveal in source panel.
- Debounced autosave, save-on-unmount, word count, unresolved citations after
  source deletion.
- Markdown export from ProseMirror JSON; copy-to-clipboard.

### Phase 4 — AI actions
- **Organize notes** → outline + duplicate proposal with source numbers.
- **Generate draft** → Markdown → blocks, validated `[n]` citations, automatic
  snapshot before replacement, warnings for dropped citations, and a final
  Editors Desk attribution footer with the percentage of words matching notes or
  user edits (recalculated on save).
- **Fix grammar / Style…** → block rewrite with word-level diff, accept/reject,
  snapshot before applying.
- **Questions** sidebar tab → up to 10 follow-up questions based on the combined
  article text, to guide additional notes.
- **History** → list/restore snapshots (current draft snapshotted first).
- Chat provider resolution: `chat` profile → vision profile → `CHAT_*`/`OPENAI_*`
  env; consent enforced; cancellation aborts the request.
- Prompt-injection stance: sources fenced as data, no tools, output validated.

### Phase 5 — Exports, packaging, ops
- **DOCX** via `docx-rs` and **PDF** via `printpdf` (built-in fonts, pagination,
  wrapping), server-side.
- Optional **Sources appendix** on Markdown, DOCX, and PDF
  (`?append_sources=true`); editor checkbox + `.md`/`.docx`/`.pdf` buttons.
- **Single binary** via `rust-embed` (`embed-ui` feature, `make package`), serving
  the SPA, hashed assets, and SPA fallback from axum.
- **Single-container** Docker image (Bun UI stage + Rust build + slim runtime),
  data volume, health check; nginx/frontend container removed.
- `make backup` / `make restore BACKUP=...` for the data directory.
- Accessibility pass: skip link, focus-visible rings, `aria-live` save state,
  dialog Escape/autofocus, audio labels, reduced-motion support.

### Testing added
- Backend: **25 tests** (14 unit + 11 integration) — uploads/extraction, OCR with
  mock vision, local/remote audio, consent, draft autosave/export, AI
  organize/generate/rewrite, snapshots, Markdown appendix, DOCX/PDF endpoints.
- Frontend: **17 Vitest tests** (API client, Settings dialog, DraftEditor
  provenance/autosave, organize→generate flow, diff accept, word diff).
- Browser E2E: **3 Playwright tests** (`frontend/e2e/smoke.spec.ts`) — app loads
  with backend health, upload → insert source → citation provenance → autosave →
  reload, Markdown/DOCX/PDF downloads, settings dialog Escape. Run with
  `make e2e` (official Playwright image, no host Chromium needed) or
  `E2E_BASE_URL=... bun run test:e2e` against a running server.
- Docker: image built and container verified end-to-end on arm64 — health, UI,
  hashed assets, SPA fallback, 404s, upload/extraction, draft + citation,
  MD/DOCX/PDF exports, snapshots, restart persistence, volume ownership. Fixed
  a builder/runtime glibc mismatch (runtime moved to `debian:trixie-slim` to
  match `rust:1.100-slim`). The opt-in `runtime-whisper` image bundles
  whisper.cpp v1.9.6 + `ggml-base.en.bin`; the JFK sample transcribed correctly
  (11 s audio → 20 s wall time on this arm64 CPU, `duration_ms` stored).
- CI: `.github/workflows/ci.yml` runs backend fmt/clippy/tests, frontend
  typecheck/lint/Vitest/build, Playwright on `ubuntu-latest` (disposable data
  directory, artifacts on failure), and a Docker build + health smoke test. The
  Whisper image builds on `main` and via `workflow_dispatch`. Validated locally
  with actionlint and the same backend+Vite E2E stack; the first GitHub run
  passed all five jobs (including the Whisper image).
- Verified manually: packaged binary (UI/assets/SPA fallback/404), backup/restore
  round-trip, real Whisper transcription, Vite proxy, `make check/test/lint`.
- `cargo fmt --check`, clippy (`-D warnings`, also with `embed-ui`) clean.

## 3. Decisions locked in

| Decision | Choice |
| --- | --- |
| AI credentials | BYO key; no bundled proxy/credits |
| OCR | Configured vision-capable LLM (no local OCR engine) |
| Audio | Local Whisper default; remote API optional |
| Limits | 20 MB/file, 1 h audio, 50 sources/doc, 300-page PDFs (env-configurable) |
| Storage | OS data dir (`~/.local/share/editors-desk`), CLI backup |
| Editor | Tiptap rich text; Markdown export |
| Provenance | Source-level now; automatic “new” + override |
| Source scope | Document-scoped now; schema tenant-ready |
| AI UX | Explicit actions, diff preview, snapshots |
| Deployment | Single binary / single container, loopback by default |

## 4. Repository map

```text
backend/
  migrations/           0001 init, 0002 providers, 0003 draft, 0004 snapshots
  src/ai/               prompts, Markdown→blocks, organize/generate/rewrite
  src/audio.rs          symphonia decode + resample, whisper.cpp invocation
  src/extract/          text from TXT, Markdown, DOCX and PDF
  src/providers/        chat/vision/audio config, consent, OCR, remote ASR
  src/draft_store.rs    draft replace/fetch, snapshots, validation
  src/docx_export.rs    DOCX renderer
  src/pdf_export.rs     PDF renderer
  src/routes/           health, documents, sources, draft, export, ai, settings, ui
  src/ui.rs             embedded asset serving (feature `embed-ui`)
  tests/api/            integration tests, one file per area
frontend/
  src/api.ts            typed API client
  src/components/       DocumentView, DraftEditor, AIDialogs, SettingsDialog
                        (parts of the first two in document/ and draft/)
  src/lib/wordDiff.ts   word-level diff
  src/styles/           stylesheet, one file per area, imported by App.css
  src/**/*.test.*       Vitest suite
  e2e/                  Playwright smoke tests
  playwright.config.ts  E2E config (E2E_BASE_URL or `make dev-backend`)
docs/                   00 vision … 04 roadmap (this handover = 05)
compose.yaml            single app container
Makefile                dev/check/test/e2e/package/backup/restore/docker
.github/workflows/      CI: backend, frontend, Playwright, Docker
```

## 5. Known gaps and omissions

### A. Product / functional requirements not yet done

- **Pilot with real documents** — not started (the main remaining Phase 5 item).
- **Multi-user / auth / real tenancy** — schema has `tenant_id`/`owner_id` and
  storage paths, but no login, roles, or isolation enforcement.
- **Cross-document source library** — sources are document-scoped only.
- **Sentence/time-level provenance UI** — transcript segments/timestamps and PDF
  page numbers are stored, but the UI only links at block level.
- **Draft version history** — snapshots exist, but no diff between snapshots,
  naming, retention policy, or branching.
- **Organize acceptance** — proposal can only be used to generate a draft; the
  outline is not editable, and duplicates cannot be resolved manually.
- **AI section-level regeneration** — generation replaces the whole draft;
  per-section regenerate/edit-outline is not implemented.
- **Selection-level rewrites** — grammar checks the whole document (block by
  block); style works on a single paragraph, heading, or code block. No
  arbitrary selection or saved custom style profiles.
- **Factual-consistency warnings** — “claims not supported by sources” not built.
- **Source UX gaps** — duplicate-upload detection, source reordering, paste-as-
  source, editing extracted text/corrections, include/exclude toggle in UI
  (API exists), PDF preview (images/audio only), transcript segment display.
- **Document UX gaps** — duplicate document, search, soft delete/trash,
  pagination for large document lists.
- **Scanned PDFs** — no OCR fallback when a PDF has no text layer (clear error
  instead).
- **Audio gaps** — no diarization, no remote duration enforcement, no automatic
  conversion fallback if decoding fails, base.en is now validated in Docker but
  multilingual models/model selection are not exposed in the UI.
- **Export gaps** — citations are omitted from exports (provenance lives in
  attributes); no templates; no image/table export; no inline source markers.
- **Publishing integrations** — WordPress/Ghost/CMS export not implemented.
- **i18n** — English UI/prompts only.
- **Desktop/mobile** — no Tauri/native/mobile app.

### B. AI quality and safety

- No streaming; long actions show a spinner and can be cancelled by aborting the
  HTTP request.
- No token/cost estimate before expensive actions, no usage accounting, no rate
  limiting, no retry/backoff for 429/5xx.
- Prompt-injection defenses are basic (fenced data, no tools, output validation);
  no adversarial test suite.
- No evaluation harness for voice preservation, outline quality, or citation
  accuracy; no golden prompts/outputs.
- Only mock-provider tests — no live cloud provider was exercised (no key here).
- Chat/audio provider configuration is API/env-only; Settings UI only covers
  vision (chat falls back to vision; audio remote uses env/API).
- Provider errors are surfaced as raw upstream messages (may be long/opaque).

### C. Exports

- PDF uses built-in Helvetica/Courier and approximate character-width wrapping;
  non-Latin characters become `?`; no embedded fonts, images, tables, links, or
  proper typographic templates.
- DOCX uses basic styles; bullets are text markers rather than real numbering;
  links are rendered as text + URL; no images/tables.
- Tests assert magic bytes/content types, not golden layout or text fidelity.
- Exports run synchronously in the request; very large drafts may be slow.

### D. Security, privacy, legal

- No TLS/reverse-proxy guidance for exposing beyond loopback; startup warning for
  non-loopback binding is documented but not implemented.
- No auth because the app assumes loopback. Requests with an unknown `Host` or a
  foreign `Origin` are refused (`ALLOWED_HOSTS` adds names); CORS is a fixed
  allowlist.
- No security headers (CSP, HSTS, etc.) on the embedded UI.
- Secrets live in a `0600` JSON file; no OS keyring or encryption at rest.
- AGPL-3.0 `LICENSE` added; still no privacy policy, terms, or third-party
  notices (Whisper model, fonts, crates).
- No data export/delete-all UI beyond deleting documents; no retention policy.
- Logs may include upstream provider error bodies (content redaction is partial).

### E. Testing and CI

- **Playwright is wired into CI (issue #1)** — 3 smoke tests run on
  `ubuntu-latest` against the real backend and Vite with a disposable data
  directory. Coverage is still thin: no consent/OCR/ASR mocks, no drag-and-drop,
  no provenance toggles, no keyboard-only toolbar pass.
- No accessibility automated tests or screen-reader manual audit (the Playwright
  suite only checks that the settings dialog closes on Escape).
- No load/performance tests against NFR targets.
- No fuzzing/property tests for parsers (Markdown, DOCX/PDF, uploads).
- No migration up/down or corrupted-DB tests; migrations are forward-only.
- No concurrency tests for autosave/snapshot races.
- No Windows/macOS testing; CI is Ubuntu-only.
- Repo is now public and hardened: `main` requires pull requests, up-to-date
  branches, and the Backend/Frontend/Playwright/Docker checks (admins enforced);
  tags are protected against deletion/force updates. Secret scanning + push
  protection, Dependabot alerts/security updates/version updates (Cargo, Bun,
  GitHub Actions, Docker), and CodeQL (Rust + JavaScript/TypeScript) are
  enabled. No release/publish workflow yet.
- Frontend coverage is thin (17 tests); much of DocumentView/Settings UI is only
  type-checked. Browser coverage is 3 smoke tests, not a full regression suite.
- Docker image verified manually on arm64 and built in CI (amd64); amd64 runtime
  behaviour and registry publishing are still untested.

### F. Performance, data, observability

- Full-draft replace on every autosave (delete + reinsert blocks); N+1 queries
  when loading draft sources and snapshot block counts.
- No pagination/virtualization for large drafts or source lists.
- No measured performance budgets; PDF/DOCX generation and AI calls are
  synchronous from the request's perspective.
- No metrics endpoint, request IDs, structured JSON logs, or job metrics; health
  only reports DB/storage/active job count.
- Backup requires stopping the server; no online backup, integrity verification,
  retention, or scheduled backups. Docker volume backup is not scripted.
- No upgrade/migration runbook for existing data.

### G. UX and accessibility

- WCAG pass is basic: no formal audit, contrast check, focus trap, or focus
  restore after dialogs close.
- Destructive confirmations and style instructions use `window.confirm`/`prompt`
  (not styled or fully accessible).
- No unsaved-changes navigation warning (mitigated by autosave).
- AI busy state has no progress/streaming or step feedback.
- No keyboard-shortcut help; toolbar/tooltips are minimal.
- No empty/error-state design pass beyond basic messages.

### H. Deployment and operations

- Docker image verified manually on arm64 and built/health-checked in CI (amd64);
  amd64 runtime behaviour and registry publishing are untested.
- Local Whisper is opt-in (`DOCKER_TARGET=runtime-whisper` / `make
  docker-up-whisper`): it bundles whisper.cpp v1.9.6 + `ggml-base.en.bin`, adds
  roughly 280 MB to the image and several build minutes. Only base.en is baked
  in; other models need a rebuild or mounted `WHISPER_BIN`/`WHISPER_MODEL`.
- No systemd service, TLS termination, reverse proxy, or upgrade procedure.
- CI runs checks/builds, but there is no CD: no image registry, versioning, or
  release artifacts.
- `make package` requires `cmake`/model only for audio; the binary itself is
  self-contained for UI.
- On low-memory machines, parallel debug linking can OOM; use
  `CARGO_BUILD_JOBS=1` (documented).
- `printpdf` pulls `azul-layout`, making debug binaries heavy.

### I. Documentation and process

- Docs are draft v0.1 and need a sync pass after implementation (some future
  behavior described as current).
- No ADR entries for `docx-rs`/`printpdf`, single-container deployment, or the
  snapshot table.
- No API reference/OpenAPI schema; frontend types are hand-written.
- No CONTRIBUTING, CODE_OF_CONDUCT, security policy, or issue/PR templates.
- No pilot plan (participants, tasks, metrics, consent for AI providers).

## 6. Recommended next-session plan

### P0 — Pilot readiness (1–2 sessions)
1. ~~Build and test the Docker image (`make docker-up`), including data volume
   permissions and health check~~ **Done** (arm64; glibc mismatch fixed).
   ~~Add a whisper mount/profile and verify audio inside the container~~ **Done**
   via the `runtime-whisper` target (`make docker-up-whisper`), validated with
   the JFK sample.
2. ~~**Add CI**: GitHub Actions for `make check`, `make test`, clippy/fmt, frontend
   build, Docker build, and Playwright (issue #1)~~ **Done** in
   `.github/workflows/ci.yml` (Docker/Whisper built in CI; first GitHub run
   green). ~~Branch protection, dependency/security scans, secret scanning, and
   Dependabot~~ **Done** after making the repo public. Remaining: release
   workflow.
3. ~~Playwright smoke suite (issue #1)~~ **Done** — 3 tests, `make e2e`. Still to
   do: wire into CI and extend with settings/consent and mocked OCR/ASR.
4. **Real-provider validation** with one cloud vision/chat key and one local
   Whisper base.en run; record quality/cost notes.
5. **Pilot runbook**: install paths, backup/restore, provider consent text,
   known limitations, feedback form; ~~add `LICENSE`~~ **Done** (AGPL-3.0);
   still add third-party notices.
6. **Accessibility audit** (keyboard-only pass, contrast, focus trap/restore).

### P1 — Close high-value functional gaps
- Source editing/corrections, include/exclude toggle, duplicate detection,
  scanned-PDF OCR fallback, remote audio duration limits.
- Settings UI for chat/audio providers, multiple profiles, consent revocation.
- AI: token/cost estimate, retries/backoff, streaming or progress, section-level
  regeneration, editable outline, saved style instructions.
- Export golden-file tests and richer DOCX/PDF (real numbering, links, fonts).
- Snapshot diffs/version naming; autosave conflict warning.
- Performance pass: batch draft source queries, avoid full replace, pagination.

### P2 — Architecture and later roadmap
- Auth/tenancy enforcement, source library, sentence-level provenance, comments/
  collaboration, publishing integrations, desktop packaging, i18n.
- Observability: metrics, request IDs, job stats, online backup.
- OpenAPI/shared types.

## 7. Environment notes (this machine)

- Rust via rustup (`~/.cargo/bin`, also added to fish config); Bun 1.4.5; Node 26.
- **Docker daemon is running and the user is in the `docker` group** (verified).
  `make docker-up` works; the runtime image is `debian:trixie-slim` to match the
  `rust:1.100-slim` builder's glibc.
- **Playwright runs in Docker** via `make e2e` (official
  `mcr.microsoft.com/playwright:v1.66.1-noble`, which has arm64 images), so the
  host still does not need Chromium libraries. Keep the image tag in sync with
  `@playwright/test` in `frontend/package.json`.
- `cmake` is not installed system-wide, so host Whisper setup
  (`make setup-whisper`) still needs it. Whisper-in-Docker avoids that: build
  the opt-in image with `make docker-up-whisper` (bundled whisper.cpp v1.9.6 +
  `ggml-base.en.bin`, verified with the JFK sample).
- Debug linking is memory-hungry; use `CARGO_BUILD_JOBS=1 make test-backend` if
  the linker is OOM-killed.
- Data dir: `~/.local/share/editors-desk` (SQLite + originals + `secrets.json`).
  In Docker it is the `editors-desk_editors_data` volume mounted at `/data`.
- GitHub repo is public: `main` requires pull requests and the four PR-eligible
  CI checks (strict/up-to-date branches, admins enforced); tags are protected;
  secret scanning, push protection, Dependabot, and CodeQL are enabled.
- Useful commands:

```sh
make dev                 # backend :8080 + Vite :5173
make check && make test  # typecheck + 25 backend + 17 frontend tests
make e2e                 # Playwright smoke suite in Docker (needs app container)
make package             # single binary with embedded UI
make docker-up           # slim single container on :8080
make docker-up-whisper   # single container with local Whisper bundled
make setup-whisper       # whisper.cpp + base.en model (host, needs cmake)
make backup              # tar of the data directory
```

## 8. Open product questions

1. Who are the first 3–5 pilot users, and what documents will they bring?
2. Which cloud provider/model should be the documented default for OCR/chat?
3. Is `base.en` acceptable, or do we need multilingual Whisper and UI?
4. Should exports include inline source markers by default?
5. Do we need auth before any non-loopback deployment, or is pilot single-user?
6. What is the acceptable AI cost per document, and do we need estimates/limits?
7. ~~Is the project open source? Which license?~~ **Resolved: public repo, AGPL-3.0.**
8. Which is more urgent: collaboration/tenancy or publishing integrations?

## 9. Quick resume checklist

- [x] Pull `main` and run `make check && make test`.
- [x] Confirm the Docker daemon and build the image.
- [x] Run the Playwright smoke suite (`make e2e`).
- [x] Open GitHub issue #1 and wire Playwright into CI.
- [x] Add whisper-in-Docker and verify audio (`make docker-up-whisper`).
- [x] Push the CI commits and confirm the first GitHub Actions run is green.
- [ ] Run one real AI provider through organize → generate → rewrite.
- [ ] Schedule the pilot and prepare the runbook/consent text.
