# IMP-035: Schedule overlay (up to 5 matches)

## Context
Need schedule overlay. No existing backlog item/overlay. Related existing: timer overlay (`IMP-023`), flythrough mentions intermission layer (`IDE-029`, different).

## Requested scope (confirmed 2026-12-15)
- Schedule overlay shows up to 5 matches at a time.
- Per match: time, with option to show date.
- Per match: home and away teams.
- Score display:
  - no score added => show `VS`
  - score added => show score line like `0-0`
- Completed match can be marked to indicate winner.

## Design notes
- Define structured match data model (time/date, teams, score state, completed/winner state).
- Keep UI/manual entry path clear; future import/tournament source possible but not required now.
- 5-match cap is display constraint; data model should not hard-break if fewer/more entries exist.

## Acceptance criteria
- [ ] Schedule overlay exists and renders in overlay system.
- [ ] Operator can configure up to 5 visible matches.
- [ ] Match row shows time and optional date.
- [ ] Match row shows home/away teams.
- [ ] No-score match shows `VS`.
- [ ] Scored match shows numeric score line (e.g. `0-0`).
- [ ] Completed match can be marked and winner is visually indicated.
