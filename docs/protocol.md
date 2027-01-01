# Overlay protocol — Phase 2 contract

Status: **approved**. Implements Phase 2 Q3 (shape parity, transport cleanups bounded by the subscription contract), with the Phase 5 content-addressed asset URLs applied.

This document is the compatibility contract. Existing overlay HTML must render against it unchanged. Any deviation is a bug.

---

## 1. Transport

| Item | Value |
|---|---|
| HTTP | `GET /overlays/<file>.html`, `GET /assets/<hash>.<ext>`, `GET /assets/fonts/<name>.woff2`, `GET /health`, `GET /state` |
| WebSocket | Same origin/port, root path (`ws(s)://<host>[:<port>]/`); app-served pages use `location.host`, third-party pages may pass `?host=`/`?port=` |
| Encoding | UTF-8 JSON, one object per frame |
| Server → client | `{ "type": <string>, "data": <object> }` |
| Client → server | `{ "type": "requestInit" }` (optional) |
| Reconnect | Client-side; all bundled overlays, including the standalone timer, retry every 2 s |
| Port | `?port=` on the overlay URL, default 3001; `?host=` may override the host |

`/state` returns the current keyed state map (same object sent in `init`). `/health` returns `{ "status": "ok", "port": <port>, "overlays": <connected count>, "version": "<app version>" }`.

---

## 2. Envelope and `init`

On connect the server sends:

```json
{ "type": "init", "data": { "<last type>": "<last payload>", … } }
```

- `data` is a **keyed map**, not a snapshot object. Keys are message types.
- Keys appear only after that section has been broadcast at least once. In practice, once a match is loaded the map contains `scoreboard`, `gameOverlay`, `mapSelect`, `heroBans`, `teamRoster`, `casters` and (if the timer has run) `matchTimer`.
- The five scoreboard-bearing keys hold the **same** scoreboard payload object. This duplication is deliberate: each overlay reads a different key.
- `casters` holds `{ "castersData": [...], "interviewee": { ... } }` — **not** the scoreboard payload.
- `matchTimer` holds the timer payload.
- `theme` holds the overlay theme, described in §3.5. It is present as soon as
  the overlay server starts, even with no match loaded.
- `endingOverlay` holds the ending text, described in §3.7. It is also present
  as soon as the overlay server starts, even with no match loaded.
- `scheduleOverlay` holds the upcoming match list, described in §3.8.
- `downtimeOverlay` holds both downtime screen configurations, described in §3.9.
  All three are present as soon as the overlay server starts, even with no
  match loaded.
- `downtimeChrome` holds the shared heading for the four downtime screens,
  described in §3.10. It is present as soon as the overlay server starts, even
  with no match loaded.
- When the app's auto-overlay controller is active, `autoOverlay` holds the
  session-only scene selection described in §3.6.
- `requestInit` triggers the same message again at any time.

**Compatibility rules**

| Overlay | Reads on `init` |
|---|---|
| `game-overlay.html` | `data.scoreboard` |
| `map-select.html` | `data.scoreboard` |
| `hero-bans.html` | `data.scoreboard` |
| `map-pool.html` | `data.scoreboard.mapPoolData` (falls back to `data.mapPoolData`) |
| `team-roster-home.html` | `data.teamRoster` |
| `team-roster-away.html` | `data.teamRoster` |
| `row-casters.html` | `data.casters.castersData` |
| `row-hosts.html` | `data.casters.castersData` |
| `row-interviews.html` | `data.casters.castersData` and `data.casters.interviewee` |
| `timer.html` | `data.matchTimer` (if the timer has run) and `data.theme` |
| `ending.html` | `data.endingOverlay`, `data.downtimeChrome` and `data.theme` |
| `schedule.html` | `data.scheduleOverlay`, `data.downtimeChrome` and `data.theme` |
| `starting.html` | `data.downtimeOverlay`, `data.downtimeChrome`, `data.matchTimer`, `data.scheduleOverlay`, `data.scoreboard` and `data.theme` |
| `intermission.html` | `data.downtimeOverlay`, `data.downtimeChrome`, `data.matchTimer`, `data.scheduleOverlay`, `data.scoreboard` and `data.theme` |

If any of those keys is missing on connect, the corresponding overlay renders blank until the next live broadcast. Our `init` is therefore built from current state and always includes every key the current match can populate.

Every bundled overlay also reads `data.theme`, and the `theme` message itself, to apply the active theme. See §3.5.

---

## 3. Message catalogue

### 3.1 `scoreboard`, `gameOverlay`, `mapSelect`, `heroBans`, `teamRoster`

All five carry **the identical scoreboard payload**. The type name selects the subscriber, not the content.

```jsonc
{
  "type": "scoreboard",
  "data": {
    "teamA": {
      "name": "Team Name",
      "tag": "TAG",
      "record": "0-0",
      "color": "#ff0000",
      "logoBgColor": "#090909",
      "logoUrl": "http://host:3001/assets/3fa1c9d2e4b5a6978877665544332211ffeeddccbbaa99887766554433221100.png"
    },
    "teamB": { /* same shape */ },
    "scoreA": 0,
    "scoreB": 0,
    "title": "Grand Final",
    "subtitle": "Upper Bracket",
    "currentMap": "Ilios",
    "currentMapIndex": 0,
    "firstTo": 3,
    "mapType": "Control",
    "status": "live",
    "side": 1,
    "swapSides": false,
    "loserPicks": false,
    "gameModeIcons": { "control": "<url>", "push": "<url>" },
    "heroIcons": { "Ana": "<url>" },
    "heroPortraits": { "Ana": "<url>" },
    "heroTransparent": { "Ana": "<url>" },
    "heroRoles": { "Ana": "support" },
    "heroBadges": { "Ana": "<url>" },
    "sideIcons": { "attack": "<url>", "defend": "<url>" },
    "roleIcons": { "tank": "<url>", "Tank": "<url>" },
    "teamAPlayers": [
      {
        "name": "Player",
        "role": "tank",
        "position": "core",
        "pronouns": "they/them",
        "portraitUrl": "<url>",
        "heroImageUrl": "<url>"
      }
    ],
    "teamBPlayers": [ /* same shape */ ],
    "maps": [
      {
        "name": "Ilios",
        "type": "Control",
        "completed": false,
        "scoreA": 0,
        "scoreB": 0,
        "mapImageUrl": "<url>",
        "chosenBy": "A",
        "chosenByName": "TAG"
      }
    ],
    "heroBans": [
      { "firstBanTeam": "A", "teamA": ["Ana"], "teamB": ["Kiriko"] }
    ],
    "mapPool": ["Ilios", "Nepal"],
    "mapPoolData": [
      {
        "modeName": "Control",
        "modeIcons": ["<url>"],
        "maps": [
          {
            "name": "Ilios",
            "imageUrl": "<url>",
            "chosenBy": "A",
            "chosenByLogo": "<url>"
          }
        ]
      }
    ],
    "castersData": [ /* same as 3.2 castersData */ ],
    "tournamentLogoUrl": "<url>",
    "watermarkLogoUrl": "<url>",
    "teamColorsEnabled": false,
    "teamAbbreviations": false,
    "showPlayerPortraits": true
  }
}
```

**Nullability, exactly as consumed:**

- `teamA` / `teamB` may be `null`; overlays guard for it.
- `logoUrl`, `mapImageUrl`, `chosenByLogo`, `portraitUrl`, `heroImageUrl`, icon map values may be `null`.
- `currentMapIndex` is `null` when no map is selected. `game-overlay` adds 1 for display (`MAP ${index + 1}`); the server sends the raw 0-based index (C2).
- `currentMap` / `mapType` are `""` when no map is selected.
- `record` defaults to `"0-0"`. It is resolved from the current match: a manual
  Team A/B record override wins, then the selected tournament's played group
  win-loss record or entrant seed, then `"0-0"`. The old `Team.record` field no
  longer participates, but the DTO shape is unchanged.
- `heroBans` is always an array; entries may be missing for maps that have none. When **Hero bans** is off, `heroBans` is `[]` and `heroIcons` is `{}` so no ban icons remain on any overlay.
- `mapPoolData` is `[]` when the pool is empty.
- `teamAbbreviations` mirrors the **Team abbreviations** switch in Match Controller. When it is `true`, the bundled game overlay shows the team's short `tag` instead of the full `name`. It defaults to `false`, and an overlay that does not recognise the field keeps showing the full name.

**Key-name quirks preserved:**

| Field | Quirk |
|---|---|
| `roleIcons` | Keyed by both lower-case and original-case role name. |
| `gameModeIcons` | Keyed by lower-case mode name. |
| `heroIcons` / `heroPortraits` | Keyed by hero **name**, case-sensitive. |
| `heroTransparent` / `heroRoles` / `heroBadges` | Keyed by hero **name**, case-sensitive. `heroTransparent` holds a transparent cut-out and is empty for a hero without one. `heroRoles` holds the role slug (`tank`, `damage`, `support`) and is empty for a hero without a role. `heroBadges` holds a small hexagonal emblem and is empty for a hero without one. |
| `maps[].type` | Game mode display string, not the map name. |
| `mapPoolData[].modeIcons` | Always an array (0 or 1 entries), never a string. |
| `mapPoolData` ordering | Alphabetical, except `Flashpoint` and `Push` last. |

### 3.2 `casters`

```json
{
  "type": "casters",
  "data": {
    "castersData": [
      {
        "role": "caster",
        "displayName": "Caster",
        "pronouns": "he/him",
        "socialMedia": { "platform": "twitter", "handle": "@caster" },
        "portraitUrl": "<url>"
      }
    ],
    "interviewee": {
      "displayName": "Guest",
      "subtext": "she/her",
      "portraitUrl": "<url>"
    }
  }
}
```

- Order: `caster1`, `caster2`, `panel1`, `panel2`, `panel3`, `interviewer`.
- `role` is the on-air role of the assignment, not of the person: `caster`, `host`, `analyst`, `interviewer` or `other`. The same talent can be a host in one match and a caster in the next.
- `interviewee` is the interview subject. It is present only when the match has an interviewee, and `subtext` and `portraitUrl` are omitted when they are unknown. The wire shape is unchanged, but the server composes it from three mutually exclusive saved sources: a talent, a player on one of the current match teams, or a custom entry. A talent supplies its portrait and pronoun subtext. A player supplies the team name, role label, position label and pronouns joined with ` · `, and uses the player's portrait first with the featured hero's art as the fallback. A custom entry supplies its own name, subtext and uploaded portrait. The controller writes only the fields for the selected source.
- `row-casters.html`, `row-hosts.html` and `row-interviews.html` also accept `castersData` at the top level and inside the scoreboard payload, so the same array is embedded in `scoreboard` as well. The bundled overlays split the array by `role`: `row-casters.html` shows `caster`, `row-hosts.html` shows `host` and `analyst`, and `row-interviews.html` shows `interviewer` plus `interviewee`. Third-party overlays can use every entry.

### 3.3 `matchTimer`

Two shapes, exactly as the original sends them:

```json
{ "type": "matchTimer", "data": { "hours": 0, "minutes": 12, "seconds": 34,
  "settings": { "alignment": "center", "leadingZeroes": true, "showHours": true, "standalone": false } } }
```

```json
{ "type": "matchTimer", "data": { "action": "start" } }
{ "type": "matchTimer", "data": { "action": "pause" } }
{ "type": "matchTimer", "data": { "action": "reset", "hours": 0, "minutes": 0, "seconds": 0 } }
```

- v1 was control-only (C13): no bundled overlay consumed `matchTimer`. Post-v1, the standalone `timer.html` renders the last tick and the `reset` payload. The only post-v1 tick field is `showHours`; when `false`, the bundled overlay folds hours into the minutes (`01:12:00` → `72:00`). The wire still carries the true hour/minute components, so third-party timer overlays that ignore the field keep working.
- The timer overlay retains the last tick settings for `reset` frames, which carry no `settings` object. The app rebroadcasts a tick when `showHours` changes so a paused overlay updates immediately.
- `action` messages do **not** include `hours`/`minutes`/`seconds` except `reset`. The timer overlay ignores `start` and `pause` frames: a pause is represented by the absence of further ticks.

### 3.4 `show`

```json
{ "type": "show", "visible": true }
```

- `visible` sits at the **top level** of the frame, beside `type`. There is no `data` object; every bundled overlay reads `data.visible` where `data` is the whole frame.
- Implemented by all seven overlays; A86 uses it to hide and show the controller's Browser Sources without a page reload.
- The three row overlays replay their card load-in reveal when `visible` changes from `false` to `true`. A duplicate `visible: true` frame does not replay it, and a late data frame arriving before the opening settles still honours the same startup delay.
- Must remain supported server-side; no schema change.

### 3.5 `theme`

Post-v1 section carrying the active overlay theme:

```json
{
  "type": "theme",
  "data": {
    "preset": "light",
    "tokens": {
      "--fgc-surface": "#f4f6fb",
      "--fgc-text": "#11151d"
    }
  }
}
```

- `preset` is the built-in theme name: `hexNight`, the only preset. Older
  `nightBroadcast` and `light` values in saved state load as `hexNight`.
- `tokens` is the **complete** set of CSS custom properties to override, not a
  patch. A property that is absent is removed, so an empty `tokens` map
  restores each overlay's stylesheet defaults. The Hex Night values live in
  the overlays' own `:root` blocks and the built-in preset sends no overrides;
  only imported theme tokens are sent.
- The app broadcasts this section on server start and whenever the theme or
  the imported tokens change, so switching repaints every connected overlay at
  once without a reload. It is present in `init` even with no match loaded.
- Every bundled overlay applies the tokens as inline custom properties on the
  document element, and a third-party overlay may ignore the section entirely.

### 3.6 `autoOverlay`

Post-v1 section used only by `auto.html` and the app's auto-overlay controller:

```json
{
  "type": "autoOverlay",
  "data": {
    "included": ["game-overlay.html", "map-select.html"],
    "active": "map-select.html"
  }
}
```

- `included` contains zero or more bundled overlay filenames in fixed bundled
  order: the nine match overlays first, then `ending.html`, `starting.html`,
  `intermission.html` and `schedule.html`. It is session-only and is never read
  from or written to `/state` or `app.json`. In the app switcher, keys `1`-`9`
  select the first nine scenes and key `0` the tenth (`ending.html`); the last
  three scenes have no number key and are reached with the arrow keys.
- `active` is either a filename present in `included` or `null` when nothing is
  included.
- The app broadcasts this section on server start/restart and on every
  inclusion or active-scene change, so it is also present in `init` while the
  server is running. Clients that do not implement `auto.html` ignore the key.
- `show` still applies to every iframe loaded by the auto page.

### 3.7 `endingOverlay`

Display setting for the `ending.html` stream ending overlay. Projected even when
no match is loaded.

```jsonc
{
  "type": "endingOverlay",
  "data": {
    "text": "Thanks for watching!",
    "showCredits": true,
    "credits": "# Casters\n- Host One\n",
    "showReplays": true,
    "replays": ["http://127.0.0.1:3001/media/ending/replay.mp4"],
    "replayAudio": true
  }
}
```

- `text` is the operator-editable ending text from
  `settings.display.endingText`. It is the closing headline shown after the
  credits finish, or immediately when there are no credits. It can be empty for
  a blank ending screen.
- `showCredits`, `credits`, `showReplays` and `replays` are omitted when their
  default value is in force. `showCredits` is only true when the switch is on
  and the credits text is not empty; `showReplays` is only true when the switch
  is on and at least one media URL resolved. `credits` is pure Markdown read by
  `ending.html` (headings, lists, bold, italic, inline code, block quotes and
  `---` rules). `ending.html` scrolls the credits upward, centred and sized
  large, keeping the editor's line breaks and blank lines (each blank line is a
  spacer row) and leaving extra space before and after headings, then shows the
  centred `text`.
- `replays` (labelled **Media** in the UI) holds either one http(s) video URL or
  sorted `.mp4`/`.webm` files from a local folder or single video file served at
  `/media/ending/{file}` by the local overlay server. When present, the media
  stage sits side by side with the credits (or with the ending text when credits
  are off) and cycles through the list as each video ends. Local files play only
  on the machine running the app; remote OBS machines need an http(s) URL.
- `replayAudio` is sent only when media is active. It mirrors the persisted
  `settings.display.endingReplayAudio` switch (labelled **Media sound** in the
  UI, default `true`); when omitted or `true` media plays with sound, and
  `false` mutes it.
- The key is also present in `init` as `data.endingOverlay` and is re-broadcast
  live on every edit.

### 3.8 `scheduleOverlay`

Upcoming-match rows for `schedule.html`, and the schedule block of
`starting.html` and `intermission.html`. Projected even when no match is loaded.

```jsonc
{
  "type": "scheduleOverlay",
  "data": {
    "showDate": true,
    "fullNames": true,
    "tournamentLogoUrl": "http://127.0.0.1:3001/assets/<hash>.png",
    "watermarkLogoUrl": "http://127.0.0.1:3001/assets/<hash>.png",
    "matches": [
      { "time": "19:00", "date": "Dec 24", "home": "Alpha", "away": "Beta", "homeAbbr": "ALP", "awayAbbr": "BET", "homeLogo": "http://127.0.0.1:3001/assets/<hash>.png", "homeColor": "#ff0000", "stage": "Upper Final", "scoreText": "VS", "winner": "none", "completed": false },
      { "time": "20:30", "date": "Dec 24", "home": "Gamma", "away": "Delta", "awayLogo": "http://127.0.0.1:3001/assets/<hash>.png", "awayColor": "#00ff00", "scoreText": "2-1", "winner": "home", "completed": true }
    ]
  }
}
```

- `matches` contains at most five rows.
- Rows come from exactly one source chosen in the Schedule tab. In **Auto
  bracket** mode (`settings.display.schedule.autoBracket`, default off) they are
  drawn only from the selected tournaments' bracket and group fixtures
  (`settings.display.schedule.tournamentIds`; empty means every tournament).
  Upcoming fixtures sort before completed ones, then follow the operator's
  custom `bracketOrder`. Hidden overrides are skipped and round labels are set.
  In **Manual** mode rows come only from the hand-entered Schedule tab.
- The Match Controller's current match and the saved match library are never
  used, and Auto mode has no manual fallback. Each row's `homeTeamId` /
  `awayTeamId` still resolves stored team names, tags, logos and colours.
- `home`, `away`, `homeLogo`, `awayLogo`, `homeColor` and `awayColor` resolve from
  the stored team library whenever a team is attached to the row; a manual row
  can attach stored teams through `homeTeamId` / `awayTeamId` while still keeping
  custom name overrides. Optional fields are omitted when unset.
- `homeAbbr` and `awayAbbr` carry the team's short tag, the same value the match
  overlays use when Team abbreviations is on. They are omitted when the team has
  no tag, so an overlay falls back to the full name.
- `roundLabel` carries the round or group name of a fixture - "UB FINALS", a
  group name - and is present only on Auto bracket and group rows. It is never
  the tournament name. Manual rows instead project their optional `label` field
  (edited as **Label** in the Schedule tab) into `stage` and omit `roundLabel`.
  Bundled overlays draw `roundLabel || stage` above the time on the right-hand
  side of the card.
- `fullNames` is the operator's choice for the schedule board: `true` shows the
  full team name, `false` shows the short tag. It has no effect on the minimal
  table in the break screens, which always uses the short tag.
- `schedule.html` draws a horizontal `Schedule` title above a centred board of
  separate rounded match cards (with the tournament heading as an optional
  eyebrow above the title). Each card places home team, score, away team and a
  right-hand meta block: round or stage label first, then the time, then the
  optional date. Logos have an 18px gap from their names. A matching empty left
  column balances the right-hand meta column so the score and matchup stay
  centred in the card, and the board narrows from about 1520px to about 1120px
  when `fullNames` is false. Cards have no gridlines or logo frames, and names,
  labels, times and dates wrap instead of truncating.
- `tournamentLogoUrl` and `watermarkLogoUrl` carry the operator's branding
  images - the tournament logo and the sponsor logo set in Overlay →
  Appearance → Branding. `tournamentLogoUrl` is null when no tournament logo is
  set. `watermarkLogoUrl` falls back to the bundled sponsor image when none is
  set, and is null when that asset is not in the library either. Both are always
  present in the payload; a null means "draw nothing".
- `stage` carries the match title or the tournament round/group name when known,
  or a manual row's **Label** field when non-empty. The schedule board shows it
  above the time when `roundLabel` is absent; `roundLabel` takes precedence.
- `time` and `date` come from the match's scheduled date/time (`YYYY-MM-DDTHH:MM`
  is split into `HH:MM` and a short date such as `Dec 24`), or from a manual row.
  A bracket or group fixture carries no time or date unless the operator sets one.
- `scoreText` is `VS` when no score is entered, or a numeric score line such as `0-0`.
- `winner` is `home`, `away` or `none`. Overlays may use it to mark a completed winner.
- Bracket and group fixtures can be given a time and a date, hidden, and reordered
  by the operator in the Schedule tab (pointer-drag a row or use Up/Down arrows,
  applied on Save); manual matches reorder the same way. The projection applies
  those overrides before the rows are sent.
- The key is also present in `init` as `data.scheduleOverlay` and is re-broadcast live on every edit.

### 3.9 `downtimeOverlay`

Configuration for `starting.html` and `intermission.html`. Projected even when no
match is loaded. Both screens reuse the existing `matchTimer` and
`scheduleOverlay` messages for their optional timer and schedule blocks.

```jsonc
{
  "type": "downtimeOverlay",
  "data": {
    "starting": {
      "title": "Starting Soon",
      "showTimer": true,
      "showSchedule": true,
      "showAdverts": false,
      "adverts": [],
      "advertTransition": "crossfade",
      "mediaSound": false
    },
    "intermission": {
      "title": "Be Right Back",
      "showTimer": true,
      "showSchedule": true,
      "showAdverts": false,
      "adverts": [],
      "advertTransition": "crossfade",
      "mediaSound": false
    }
  }
}
```

- `adverts` holds either one http(s) URL from the operator's source box, or sorted
  URLs of allowed files (`png`, `jpg`, `jpeg`, `webp`, `gif`, `mp4`, `webm`) from
  a local folder served at `/media/{starting|intermission}/{file}` by the local
  overlay server. The overlays rotate media every 15 seconds.
- `advertTransition` is chosen per screen in **Overlay → Screens & scenes**
  (labelled **Media transition** in the UI). The next media item is preloaded
  while detached. `crossfade` (the default) fades the ready incoming media over
  the still opaque outgoing media so the two mix seamlessly with no grey frame;
  `cut` swaps straight to the ready media with nothing in between. With media
  off the break-screen title and countdown are centred on the full canvas.
- `mediaSound` (default `false`, labelled **Media sound** in the UI) controls
  video media audio: when true the overlay un-mutes video media and tries to
  play it with sound, falling back to muted playback if the browser refuses
  unmuted autoplay; when false media stays muted. Toggling it applies to the
  currently playing video immediately.
- Local folders are reachable only on the machine running the app; remote OBS
  machines need an http(s) URL.
- The key is also present in `init` as `data.downtimeOverlay` and is re-broadcast
  live on every edit.

### 3.10 `downtimeChrome`

Shared chrome for the four downtime screens: `ending.html`, `schedule.html`,
`starting.html` and `intermission.html`. Projected even when no match is loaded.

```jsonc
{
  "type": "downtimeChrome",
  "data": {
    "heading": "Fruiterra Cup"
  }
}
```

- `heading` is present only when **Use the tournament name** is switched on.
  In Auto bracket mode with exactly one selected tournament its name is used.
  Otherwise the order is: the operator's combined / custom heading text, then
  the explicitly picked tournament, then the first Auto tournament, then the
  sole tournament when there is only one.
- The field is omitted when the switch is off or no heading resolves; each
  screen then shows its own fallback: `FRUITERRA` on `ending.html`, the
  `Schedule` title on `schedule.html` (the heading eyebrow sits above it when
  present), and the screen title on the two break screens.
- There is no sponsor field. The sponsor strip was removed from the protocol and
  all four downtime screens.
- The key is also present in `init` as `data.downtimeChrome` and is re-broadcast
  live on every edit, so changing the heading reaches the source without an OBS
  refresh.

---

## 4. Broadcast policy

1. A section is broadcast only when its content actually changes (serialised comparison, not object identity).
2. All five scoreboard type names are still sent together when the scoreboard changes — they are distinct subscriptions, not duplicates to collapse.
3. Timer tick: `matchTimer` is sent once per second while running (same as the original), and once on settings change while paused.
4. The original's 3 s polling debounce disappears. Dioxus state changes trigger projection + broadcast directly; there is no `pendingOverlayUpdate` flag.
5. New clients always get `init` first, then live messages.
6. Force Update resends every projected section even when unchanged. Timer frames are separate and are not replayed by Force Update, matching the original controller.

---

## 5. Asset URLs (transport cleanup)

| Original | v1 |
|---|---|
| base64 data URL in `logoUrl`, `portraitUrl`, `mapImageUrl`, icon maps, `tournamentLogoUrl`, `watermarkLogoUrl` | Absolute URL: `http://<host>:<port>/assets/<sha256>.<ext>` |
| `readImageAsDataUrl()` per asset per broadcast | Resolver returns a URL string; no file I/O during projection in `served` mode |
| Same base64 payload duplicated six times per broadcast | Small URL strings; duplication is cheap |
| Category paths (`/assets/logos/...`, `/user-assets/...`) | Content hash only; category is not part of the URL |

- Default: **served URLs**.
- Fallback: `asset_urls = data_url` regenerates the old behaviour for third-party overlays that need inline images. This is a setting, not a code branch scattered through the projection.
- **Verification requirement:** all seven bundled overlays must be tested against served URLs before the fallback can be considered optional. `background-image: url(...)` and `img.src` both accept absolute URLs, but this is confirmed by test, not assumption.
- URLs must be absolute (`http://host:port/...`) so an overlay opened from a different origin still resolves assets.
- A changed image produces a new hash and therefore a new URL, so OBS cannot show a stale asset after a replace (C3).

---

## 6. Compatibility tests (golden files)

Fixtures live in `protocol/tests/fixtures/`:

| Fixture | Asserts |
|---|---|
| `scoreboard_full.json` | Field-for-field equality with the original payload for the same input |
| `scoreboard_minimal.json` | Null teams, no map, empty bans/pool |
| `init_after_broadcast.json` | Keyed map shape and duplicate keys |
| `init_empty.json` | Empty map before any match |
| `casters.json` | `{ castersData }` wrapper and ordering |
| `timer_tick.json` | Timer tick shape |
| `timer_action_start.json`, `timer_action_pause.json`, `timer_action_reset.json` | All three timer control shapes |
| `show.json` | Top-level `visible` boolean, no `data` envelope |
| `auto_overlay.json` | `included` filenames and the active scene |

Fixture provenance: the fixtures were derived field-by-field from the original
Electron projection (`src/views/MatchController.tsx`, `electron/main.ts` and the
seven overlay HTML files) and are regenerated only when the wire contract
intentionally changes. They are **not** a snapshot of the original app's runtime
output; every field was checked against the source listed above. `asset_urls.rs`,
`init.rs` and `quirks.rs` cover the URL, cache and quirk rules that a single
fixture cannot express.

Test rules:

1. Compare **parsed JSON**, not raw text (key order is irrelevant to overlays).
2. Every field present in the fixture must be present in the output; extra fields are a failure unless the fixture is explicitly marked `allow_extra`.
3. Any intentional difference is documented in the test name and in this file.
4. A separate render smoke test loads each overlay HTML in a headless browser, feeds it the fixture, and asserts the expected DOM text (team names, scores, map number). This is the closest thing to automated OBS compatibility we can get (risk E3).

### 6.1 Implementation notes (M2)

These behaviours are locked by tests and are not wire changes:

- **Hero art convention.** A `Hero` asset's own file is its large portrait art. `Asset.icon` links the small icon asset, and an optional `Asset.portrait` link overrides the large art. `heroPortraits` and a player's `heroImageUrl` read the override if present, else the asset itself. This preserves the original's `hero.path || hero.portraitPath` preference and fixes the original's `heroImageUrl` always being `null` (hero entries had no `path`).
- **Hero icon fallback.** `heroIcons` prefers the linked `icon`, then falls back to the hero's own art (or its `portrait` link) so imported heroes with no icon link still render. An asset that is already linked as another hero's icon is skipped, which keeps one hero's icon from leaking onto another. Locked by `crates/protocol/tests/quirks.rs`.
- **Watermark fallback.** When no watermark is configured, or the configured asset id is not in the catalogue, the bundled `Peach` logo is used. A configured asset whose bytes are unavailable in `data_url` mode resolves to `null` rather than silently switching to `Peach`, matching the original.
- **Empty auxiliary colour.** An empty `auxColor` serialises as `#090909`, mirroring the original's `auxColor || '#090909'`.
- **Map-pool ordering.** Mode groups are ordered with `Flashpoint` and `Push` last and the rest alphabetically. Rust compares mode names bytewise; all bundled mode names are ASCII, so this matches the original's `localeCompare` for the supported data set.
- **`data_url` mode.** Projection never reads the filesystem. The caller supplies a byte loader to `DataUrlResolver`; a missing file yields a `null` URL, exactly like the original's `readImageAsDataUrl` failure path.
- **`show` is not cached.** `SectionCache` only stores broadcast sections. `show` is a direct frame and never appears in `init`, matching the original `overlayState` behaviour.

---

## 7. What is explicitly *not* changing

- Type names, envelope shape, `init` keyed map.
- Field names, casing, nesting, nullability, and the quirks in §3.1.
- The origin-aware `ws(s)://location.host` connection (D8-1) and the
  `?port=` / `?host=` overrides for third-party pages. `?port=` still means
  `localhost:<port>`.
- Overlay HTML file names and paths under `/overlays/`.
- `show` semantics (`display: block/none`).

## 8. What *is* changing (and why)

| Change | Reason | Risk |
|---|---|---|
| Served asset URLs instead of base64 | Frame size, CPU, no repeated disk reads | Third-party overlays expecting data URLs → fallback toggle |
| No 3 s polling; event-driven broadcast | Latency and CPU | None expected; same message shapes |
| `currentMapIndex` always raw 0-based | C2 off-by-one | A third-party overlay that compensated for the old bug would now be off by one |
| Unchanged sections not re-sent | Bandwidth | A third-party overlay that relied on periodic re-sends must use `requestInit` |
| `init` built from live state | New clients render immediately | Key set must be complete; covered by fixtures |
