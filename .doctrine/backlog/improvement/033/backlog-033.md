# IMP-033: Import team from JSON file (Sheets-compatible)

## Context
Operators want to import a team from JSON. Planned source: Google Sheet with custom script exports JSON, then app imports it. Google Sheet may be long-term master (re-imports expected). UI-only for now (CLI/control path deferred).

Related (not duplicate): `IDE-027` (legacy whole-app `app.json` importer).

## Requested scope (confirmed 2026-12-15)
- 1 team per JSON file.
- User can create a new team or upsert an existing team.
- All customizable team properties must be importable.
- Image fields must support import via image URL.
- Strict import: malformed/invalid data fails; no partial state mutation.

## Proposed design constraints (for implementation/design slice)
- Define versioned, documented JSON schema (Sheets-script contract).
- Deterministic upsert identity rule required (prefer stable team `id`; if missing, explicit user-confirmed target/create path).
- Validate field types/ranges/required values; fail with clear field-level errors.
- URL image import must be safe (HTTPS/allowed types/size limit/timeout) and atomic with import result.
- Re-import must be idempotent/safe for long-term master workflow.
- Keep import/export schema aligned (export recommended later for round-trip/testing).

## Acceptance criteria
- [x] Teams UI can import one team from one JSON file.
- [x] User can choose create or upsert.
- [x] All customizable team fields import correctly.
- [x] Image URL import works for supported image fields; failures are reported clearly.
- [x] Invalid/malformed JSON or invalid fields fail import with no partial writes.
- [x] Schema version is documented for Google Sheets exporter compatibility.