# IMP-036: Starting and intermission overlays

## Context
Need stream starting and intermission overlays. No existing backlog items/overlays. `IDE-029` mentions intermission only as flythrough use case (different).

## Requested scope (confirmed 2026-12-15)
- Starting overlay.
- Intermission overlay.
- Both overlays support:
  - option to show/hide timer
  - option to show/hide schedule
  - option to show/hide advert media files (16:9)

## Design notes
- Shared config/pattern for both scene overlays where sensible; separate overlay identities/URLs.
- Timer integration should reuse existing timer overlay/state where possible.
- Schedule block should reuse schedule overlay/data model (`IMP-035`) where possible.
- Advert media slots: 16:9; define supported media types/rotation/empty behavior in design.

## Acceptance criteria
- [ ] Starting overlay exists and renders in overlay system.
- [ ] Intermission overlay exists and renders in overlay system.
- [ ] Each overlay has option to show/hide timer.
- [ ] Each overlay has option to show/hide schedule.
- [ ] Each overlay has option to show/hide advert media files (16:9).
- [ ] Hidden blocks leave layout clean (no broken placeholders).
