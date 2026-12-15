# Editors Desk — Vision

**Status:** Draft v0.1 · 2026-12-15
**Owners:** Project owner (product), engineering

## One-liner

Editors Desk turns scattered notes — text files, scans, photos, voice memos — into
polished articles, essays, and blog posts while keeping every claim traceable to
the author's original material and preserving their authentic voice.

## The problem

People who write short-form non-fiction collect material in fragments: a text file
here, a notebook photo there, a voice memo on a walk. Turning that pile into a
coherent piece means transcribing, re-reading, reorganizing, and copy-editing —
work that is tedious, easy to postpone, and easy to get wrong.

Existing AI writing tools solve the blank-page problem but introduce a new one:
they rewrite in a generic voice and blur the line between what the author actually
said and what the model invented. Authors lose trust in their own draft, and
readers lose the distinctive voice that made the writing worth reading.

## The vision

A single, calm workspace where the author:

1. **Drops in raw material** in whatever form it exists — text, Markdown, DOCX,
   PDF, photos of handwriting, audio recordings.
2. **Sees it organized** — numbered, transcribed, OCR'd, deduplicated, and grouped
   by theme.
3. **Shapes a draft** with AI assistance that is explicit, reversible, and always
   anchored to the numbered sources.
4. **Exports a finished piece** (Markdown, DOCX, PDF, clipboard) knowing they can
   always show what came from where.

The long-term ambition is to let anyone produce polished writing **in their own
voice**, with AI handling conversion, organization, and copy-editing — never
authorship of the person's perspective.

## Who it is for

Primary v1 user: **an individual writer working alone on a document**, such as:

- freelance writers and journalists,
- students and researchers synthesizing notes into essays,
- knowledge workers turning meeting and reading notes into documents,
- content marketers drafting from research.

Secondary (later): small editorial teams with review/approval roles. The v1 data
model reserves tenancy and user fields so this does not require a rewrite.

## Product principles

1. **Human voice first.** AI improves clarity and mechanics; it does not replace
   the author's perspective, structure of thought, or phrasing personality.
2. **Provenance by default.** Every draft block can be traced to the source(s) it
   came from. Originals are immutable and always viewable.
3. **Local-first and privacy-respecting.** Data lives on the user's machine. Any
   cloud AI use is explicit, configurable, and disclosed before content leaves the
   device.
4. **AI as an explicit collaborator.** The user invokes actions (transcribe,
   organize, draft, fix grammar, restyle); nothing is silently rewritten.
5. **Modular AI.** Any OpenAI-compatible endpoint — cloud or local — can power
   chat, vision, and transcription, with no lock-in.
6. **Calm, focused UX.** The interface supports the writing task, not a dashboard
   of metrics.

## What v1 is

- A locally deployed web app for one user.
- Import of text, Markdown, DOCX, PDF, images, and audio.
- Numbered sources, extraction/transcription/OCR, and a draft editor with
  source-level references.
- Explicit AI actions: organize notes, generate a draft, grammar/spelling,
  style/tone.
- Export to Markdown, DOCX, PDF, and clipboard.
- Pluggable AI providers via configuration.

## What v1 is not

- Not a collaborative editor, CMS, or publishing platform.
- Not multi-tenant or account-based (schema is ready; auth is deferred).
- Not a reusable cross-document source library (document-scoped in v1).
- Not live inline AI suggestions (explicit actions only).
- Not multilingual (English UI and processing; UTF-8 content supported).
- Not a mobile or desktop-native app (browser UI; packaging later).

## Success criteria

| Metric | Target |
| --- | --- |
| End-to-end journey | A user can go from upload to exported document without leaving the app |
| Provenance coverage | 100% of draft blocks are linked to ≥1 source or explicitly marked "new" |
| Original integrity | Stored originals remain byte-identical; verified by checksum |
| Time to first draft | ≤ 5 minutes of user effort for 5 pre-existing sources (excluding transcription wait) |
| Voice preservation | Test users rate "sounds like me" ≥ 4/5 on generated/edited text |
| Adoption signal | ≥ 80% of pilot users complete a real document in the first two sessions |
| Privacy clarity | 100% of cloud-AI calls preceded by an explicit, remembered consent |

## Glossary

| Term | Meaning |
| --- | --- |
| **Document** | The working unit: one article/essay plus its sources and draft (a "project" in the UI). |
| **Source** | An uploaded original file, assigned a stable number within its document. |
| **Extraction** | Text derived from a source: parsed text, OCR output, or transcript. |
| **Draft** | The evolving polished document, composed of blocks. |
| **Block** | A paragraph-level unit of the draft with provenance links. |
| **Citation** | A reference from a draft block to a source number (e.g. `[2]`). |
| **Job** | An asynchronous processing task (extraction, OCR, transcription, AI action). |
| **Provider** | An OpenAI-compatible AI endpoint (chat, vision, audio) configured by the user. |

## Related documents

- [Functional requirements](01-functional-requirements.md)
- [Non-functional requirements](02-non-functional-requirements.md)
- [Architecture](03-architecture.md)
- [Roadmap and open questions](04-roadmap.md)
