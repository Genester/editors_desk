# Security Policy

## Supported versions

Editors' Desk is under active development. Security fixes are made against the
latest commit on `main`; there are no long-term support branches yet.

## Reporting a vulnerability

Please **do not open a public issue** for security problems.

Report vulnerabilities privately through GitHub's private vulnerability
reporting:

1. Open the repository's **Security** tab.
2. Select **Advisories → Report a vulnerability**.
3. Include:
   - A clear description of the issue and its impact
   - Steps to reproduce, or a proof of concept
   - Affected commit/version and environment
   - Any suggested fix or mitigation

Please do not include real API keys, personal documents, or other sensitive
data in your report.

If private vulnerability reporting is unavailable, contact the maintainer
privately through GitHub rather than filing a public issue.

## What to expect

This is a small project maintained on a best-effort basis. I aim to:

- Acknowledge reports within **7 days**
- Confirm whether the issue is in scope and provide a rough triage
- Keep you updated while a fix is developed
- Credit reporters in the fix/release notes unless you prefer otherwise

Please allow reasonable time for a fix before publicly disclosing the issue.

## Scope

In scope:

- The Rust backend and HTTP API
- The React frontend and embedded UI
- Upload handling and text extraction (text, Markdown, DOCX, PDF, image OCR,
  audio transcription)
- Export generation (Markdown, DOCX, PDF)
- AI provider integration, prompt construction, and citation parsing
- Local secret storage and provider consent handling
- Docker images and build/release configuration

Known limitations that are generally **out of scope** unless they demonstrate
a concrete security bypass:

- Editors' Desk assumes a trusted, single-user, loopback deployment. There is
  no authentication, authorization, or TLS termination built in. Requests with
  an unknown `Host` or a foreign `Origin` are refused; bypasses are in scope. Exposing the app directly to an untrusted network is not supported.
- Vulnerabilities solely in third-party AI/vision/audio providers should be
  reported to those providers, unless our integration leaks data or credentials.
- Test fixtures containing values such as `test-key` or `secret` are not real
  credentials.
- Reports requiring physical access to the machine or its local data directory.

## Safe harbor

Good-faith security research is welcome. Please:

- Only test against instances and data you own or have permission to use
- Do not access, modify, or exfiltrate other users' data
- Avoid denial-of-service testing, spam, and destructive actions
- Give a reasonable amount of time to fix the issue before public disclosure

I will not pursue legal action for good-faith research conducted under these
guidelines.

## Security measures

The repository uses secret scanning with push protection, Dependabot alerts and
security updates, CodeQL analysis, required CI checks, and protected branches
and tags.
