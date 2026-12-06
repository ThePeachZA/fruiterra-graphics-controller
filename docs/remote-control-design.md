# Remote browser control

Status: implemented on `main`. The owner approved the page and its behaviour on
2026-12-06 after a full loopback review. The second-device case, A94, has not
been run, so LAN and tailnet control are not yet release-verified.

This design extends the authenticated control API shipped in IMP-003. It adds a
standalone page at `/remote`, a read-only snapshot at `/remote/data`, and HMAC
authentication for non-loopback clients. It does not add a second control API,
a new schema, or a new overlay wire message.

---

## 1. Purpose

The Match Controller is desktop-only. An operator running a show wants a phone
or second laptop on the same LAN or tailnet to change the values that matter
during a match without walking back to the host machine.

The page covers the Match Controller, not the whole app. Config and Talent stay
on the desktop. Show visibility, scene cycling, the tournament link, saved
matches, the timer, and the map pool were deliberately left out of the browser
surface.

---

## 2. Scope and non-goals

The page can change:

- the active auto-overlay scene, limited to the scenes included in the app;
- match identity, status, side, format, teams, records, and side swap;
- the scoring mode, manual series scores, and one-point score adjustments;
- every map slot: name, mode, picker, scores, current slot, completion, order,
  inclusion, and hero bans.

It cannot change:

- overlay appearance, branding, theme, team colours, portraits, loser-picks, or
  ban visibility, all of which live in the Config tab;
- talent assignments or interview data, which live in the Talent tab;
- overlay visibility or scene order outside the included auto-overlay set;
- the timer, saved match library, tournament link, or map pool;
- any persisted project or asset data outside the current match.

No Funnel or public exposure is part of this work. D8-5 remains a separate,
unapproved item. No v1 payload, schema, protocol, or frozen overlay file is
changed by the browser page.

---

## 3. Fixed contracts

These are not design choices:

- `POST /control` keeps its JSON request shape: `action`, `timestamp`, `nonce`,
  plus the fields for that action. Loopback clients keep using
  `Authorization: Bearer <token>`.
- Replay rules stay as shipped: timestamps within 60 seconds, nonces retained
  for five minutes, 30 requests per minute per observed peer, `no-store` on
  every control response, and no permissive CORS on the control surface.
- The token stays at `<app data root>\data\control-token`. Regenerating it
  revokes every client at once.
- The **Local network** and **Tailscale** switches keep their current meaning.
  They decide which addresses and URLs can reach the app. They do not gain a
  separate control switch.
- Tailscale Serve keeps its two paths: `/fgc` for prefixed traffic and `/` for
  the overlays' WebSocket connection.
- The seven frozen overlay HTML files are untouched.

---

## 4. Architecture

```text
Hardware buttons (loopback)          Browser on another device (LAN / tailnet)
  bearer token                         operator types token once; page signs with HMAC
        |                                             |
        +------------> POST /control <----------------+
                            |
                  auth mode chosen by peer and switch state
                            |
                  replay and rate-limit guards
                            |
                  ControlAction -> UI task -> existing app primitives
                            |
                  existing overlay connection repaints OBS Browser Sources
```

The page is a static HTML document served by the overlay server. It is not a
Dioxus view inside the desktop app. That keeps it usable on a phone without
shipping the app UI, and it lets the same file work on a LAN address and behind
Tailscale Serve.

The app pushes a read-only snapshot into the server whenever the current match,
scene set, or relevant catalog changes. The page reads that snapshot from
`/remote/data` and renders its controls from it, so teams, maps, modes, heroes,
and included scenes match the desktop app instead of a hard-coded list.

The page posts to the relative path `control`. On a LAN address that resolves to
`/control`. Behind the `/fgc` Tailscale mount it resolves through the same
prefix, which Serve strips before proxying to the local listener.

---

## 5. Authentication and gating

### 5.1 One secret, two modes

The control token is the only credential. The page never sends it. The operator
types it into the page, and the page keeps it in a JavaScript variable for the
lifetime of the tab. Reloading or selecting **Forget token** clears it. It is
never written to the URL, a cookie, `localStorage`, or a request body.

- **Bearer** is accepted only from a loopback peer. The server stores a SHA-256
  digest of the token and compares in constant time.
- **HMAC-SHA256** is accepted only while remote control is enabled. The token is
  the signing key. The server holds the raw token in memory for the lifetime of
  the bridge, as it already does to display it in Settings.

Regenerating the token invalidates bearer clients and open browser pages alike.
An already-open page keeps signing with the old value until it is reloaded or
the token is re-entered.

### 5.2 Canonical message

The client signs the exact bytes it sends. For a POST to `/control`:

```text
FGC-CONTROL-V1
<timestamp>
<nonce>
POST
/control
<lowercase hex SHA-256 of the exact JSON body bytes>
```

Each line ends with `\n`, including the last one. The signature is lowercase hex
`HMAC-SHA256(key = <token bytes>, message = <the lines above>)`, sent as:

```http
Authorization: HMAC-SHA256 <signature>
```

The body already contains `timestamp` and `nonce`. Repeating them in the signed
message stops a client from changing either value after signing. The server
rebuilds the message from the raw request bytes, the parsed timestamp and nonce,
the method, and the path, then compares the signature in constant time.

`FGC-CONTROL-V1` is a domain separator, so a signature from another protocol
cannot be replayed here.

### 5.3 Switch gating

Remote control is enabled when either remote-access switch is on:

```text
remote_control_enabled = local_network_on || tailscale_on
```

| State | `/remote` and `/remote/data` | HMAC auth | Loopback bearer |
|---|---|---|---|
| Both switches off | 404 | Refused | Works as shipped |
| Local network on | Served on the LAN listener | Accepted | Works |
| Tailscale on | Served through Serve | Accepted | Works |
| Both on | Served on both paths | Accepted | Works |

With both switches off the listener is loopback-only and the Serve paths are
removed, so there is no remote route to the page at all. The explicit
`remote_control_enabled` check is defence in depth.

A request that arrives through Tailscale Serve can look like a loopback peer
because Serve connects to `127.0.0.1`. The page therefore always uses HMAC. The
docs should not claim that bearer is impossible through Serve; bearer is simply
intended for same-machine clients.

### 5.4 Replay and rate limits

Both auth modes share the existing guards:

- timestamp within 60 seconds of the server clock;
- nonce 8 to 128 characters, alphanumeric plus `-` and `_`;
- nonce retained for five minutes, keyed by peer and nonce;
- 30 requests per minute per observed peer;
- `Cache-Control: no-store` on every response.

Tailnet clients share one rate-limit bucket because they arrive through the
proxy. That is acceptable for a single-operator tool and is recorded here as a
known limitation rather than silently raised.

### 5.5 Why HMAC

A bearer token travels with every request. On plain LAN HTTP a passive observer
could capture it and gain write access. On Tailscale HTTPS the transport is
protected, but the secret would still appear in browser tooling and proxy logs.
HMAC keeps the secret on the device where the operator typed it and sends only a
single-use signature. The replay window is short, and the nonce cannot be reused
after it expires.

### 5.6 Snapshot exposure

`/remote/data` is behind the same remote-enabled gate as the page. It carries
display data such as team names, records, map names, scores, bans, and the
included scene list. It never carries the token. Anyone who can reach the app
while remote access is on can read that snapshot, but writes still require the
token.

---

## 6. Browser page

The page is served at `/remote` while remote control is enabled. It uses the
app's Night Broadcast palette and the bundled Archivo fonts loaded relatively
from `assets/fonts/`. It adds no fonts, images, or CDN dependencies.

The header carries the product name, the title **Match control**, and a
connection pill. A session card holds the token field, **Unlock controls**, and
**Forget token** once unlocked. One status line inside the toolbar reports the
last result and the current state. The page is inert until a token is entered:
every control is disabled while locked, offline, or while a request is pending.

The controls are grouped into four tabs.

### 6.1 Scenes

The Scenes tab renders one button for each scene included in **Auto-overlay
scenes** in the desktop app. The active scene is pressed. Scenes that are not
included are not shown, because activating them would fail. If no scene is
included, the tab says so instead of offering dead buttons.

There is no show or hide control, no next or previous scene control, and no
scene dropdown. Scene changes are session-only and do not produce undo tokens.

### 6.2 Match

The Match tab has two collapsible groups.

**Identity** holds the title, subtitle, scheduled start, format (First to 1
through First to 4), status (Upcoming, Live, Complete), and the side indicator
(Neutral, Attack / Defend, Defend / Attack).

**Teams** holds Team A and Team B dropdowns populated from the app's team list,
the two record fields, and the **Swap sides** toggle. An empty team option
clears the team.

### 6.3 Score

The Score tab shows the scoring mode. Under **Manual score override** the page
explains that when the switch is off, the series score follows completed maps.

- In **Derived** mode the manual score fields and **Quick adjust** are hidden.
- In **Manual** mode the two score fields appear, plus the four one-point
  adjustment buttons for Team A and Team B.

Score adjustments clamp at zero and switch the match to manual scoring, matching
the desktop controller.

### 6.4 Maps and bans

The Maps tab renders one card per map slot. Each card carries:

- map name, chosen from the app's map catalog; choosing a name derives its mode;
- game mode, with a blank value meaning **From map**;
- chosen-by picker, disabled when the desktop-only loser-picks setting is on;
- current-map switch and complete switch;
- Team A and Team B map scores;
- a **Hero bans** group with the first-ban team and one ban per team, shown only
  when hero bans are enabled in the app;
- move up, move down, and remove.

The toolbar offers **Add map** and **Reset maps**. **Reset bans** appears only
when hero bans are enabled. Bans are merged into the map cards on the remote page
instead of getting a separate screen.

### 6.5 Confirmation and undo

Actions that replace, remove, insert, reorder, or reset match records open a
confirmation panel naming the change. Confirm sends the request with
`confirm: true`; Cancel discards it. Focus moves to Confirm on open and returns
to the originating control afterwards.

Every accepted write returns a single-use undo token valid for five minutes. The
toolbar exposes **Undo last change** for that window. Undo restores the snapshot
captured before the write. It is in-memory only and is lost on restart. Scene
changes are not writes and have no undo.

The server also requires `confirm: true` for its own destructive action set, so
a prepared request cannot be completed by a client that omits the field. The
field is part of the signed body.

### 6.6 States and accessibility

The page handles locked, offline, wrong token, stale request, replayed nonce,
rate limit, confirmation, pending, success, failure, and no-snapshot states in
plain language. Controls are real buttons, inputs, selects, and switches with
labels or accessible names. Tabs use the standard tab roles and arrow-key
behaviour, the status region is announced, focus is visible, and the layout
fits a phone with no horizontal overflow. The page respects reduced motion.

---

## 7. Actions

All actions remain variants of the existing `ControlAction` enum. Indices are
zero-based and numeric. Scores are 0 to 999. Unknown fields, wrong types,
out-of-range values, and malformed identifiers are rejected as
`invalid_request`.

### 7.1 Scenes

| Action | Fields | Effect |
|---|---|---|
| `set_scene` | `scene: string` | Includes the scene if needed, then makes it active. |

### 7.2 Match

| Action | Fields | Effect |
|---|---|---|
| `set_match_title` | `value: string` | Sets or clears the title. |
| `set_match_subtitle` | `value: string` | Sets or clears the subtitle. |
| `set_match_scheduled_at` | `value: string` | Sets or clears a `YYYY-MM-DDTHH:MM` value. |
| `set_match_first_to` | `score: 1..4` | Sets the format and resizes empty slots. |
| `set_match_status` | `status: "pre" \| "live" \| "post"` | Sets match status. |
| `set_match_side` | `side: "neutral" \| "home_attacks" \| "home_defends"` | Sets the side indicator. |
| `set_match_team` | `team: "a" \| "b"`, `value: id \| ""` | Sets or clears one team. |
| `set_match_record` | `team: "a" \| "b"`, `value: string \| ""` | Sets or clears a record, maximum 24 characters. |
| `set_swap_sides` | `enabled: bool` | Flips the teams on the overlay. |

### 7.3 Score

| Action | Fields | Effect |
|---|---|---|
| `set_manual_scoring` | `enabled: bool` | Switches between derived and manual scoring. |
| `set_manual_score` | `team: "a" \| "b"`, `score: 0..999` | Sets one manual series score. |
| `score_adjust` | `team: "a" \| "b"`, `delta: 1 \| -1` | Clamps at zero, switches to manual scoring, and applies one point. |

### 7.4 Maps

| Action | Fields | Effect |
|---|---|---|
| `set_map_name` | `index`, `value: string` | Sets a map name and derives its mode. |
| `set_map_mode` | `index`, `mode: string` | Sets a mode; blank re-derives it from the map. |
| `set_map_pick` | `index`, `team: "a" \| "b" \| "none"` | Sets the chosen-by team. Refused while loser-picks is on. |
| `set_map_scores` | `index`, `score_a`, `score_b` | Replaces both map scores. |
| `set_map_completed` | `index`, `enabled: bool` | Marks a map complete or incomplete. |
| `set_current_map` | `index` | Highlights one map slot as current. |
| `clear_current_map` | none | Clears the current map. |
| `insert_map` | `index` | Inserts a map slot at the index. |
| `remove_map` | `index` | Removes a map slot. |
| `move_map` | `index`, `direction: 1 \| -1` | Moves one slot. |
| `reset_maps` | none | Clears every map slot. |
| `set_first_ban_team` | `index`, `team: "a" \| "b" \| "none"` | Sets the first-ban team. |
| `set_hero_ban` | `index`, `team: "a" \| "b"`, `hero: string` | Sets one hero ban; empty clears it. |
| `reset_hero_bans` | none | Clears every hero ban. |

### 7.5 Undo

| Action | Fields | Effect |
|---|---|---|
| `undo` | `undo: <token>` | Restores the inverse captured for a previous write. |

The desktop controller still exposes its own full action set. The control API
also accepts actions the browser page does not show, such as show, hide, timer,
tournament, saved matches, and map pool edits. Those remain available to
hardware clients and future surfaces; they are not part of the browser page.

---

## 8. Remote data endpoint

`GET /remote/data` returns the snapshot the page renders from. It is gated by
the same remote-enabled check as `/remote` and returns 404 when control is off.
When no snapshot has been pushed yet it returns 204. Otherwise it returns
`application/json` with `Cache-Control: no-store`.

The snapshot contains:

- `teams`: `id`, `tag`, and `name` for every team;
- `mapNames`, `modeNames`, and `heroes`: sorted, de-duplicated catalog values;
- `showHeroBans`: whether the app currently shows hero bans;
- `scenes`: `file` and display `label` for every bundled scene;
- `includedScenes` and `activeScene`;
- `match`: title, subtitle, `scheduledAt`, `firstTo`, `status`, `side`, team ids,
  records, `swapSides`, `loserPicks`, `manualScoring`, series scores,
  `currentMap`, and a `maps` array with index, name, mode, completion, scores,
  chosen-by, first-ban team, and the two current bans.

The page polls the endpoint every five seconds while the tab is open, skips a
poll while the operator is typing, and refreshes immediately after a write. A
second refresh follows shortly after the write because the control response can
arrive before the app has pushed the new snapshot.

---

## 9. Entry points and Settings

The page is reached directly at `/remote` on the LAN listener, or at
`https://<dnsname>/fgc/remote` through Tailscale Serve. The root Serve mount also
proxies the listener, so `/remote` can be reachable there as well. Possession of
the URL is not authorisation; the token is still required for writes.

Settings currently exposes the overlay Browser Source URLs only. It does not
list or reveal the remote-control URL. Adding that entry is a discoverability
follow-up, not part of this implementation. The session card's hint points the
operator to **Settings → Local control** for the token.

---

## 10. Verification

Automated coverage lives with the control server and the app:

- canonical HMAC signing and rejection of tampered bodies, timestamps, nonces,
  paths, and methods;
- bearer accepted from loopback and refused elsewhere;
- HMAC refused while remote control is disabled;
- replayed nonce, stale timestamp, malformed nonce, and rate limit responses;
- `confirmation_required` for prepared destructive writes;
- undo token derivation, single-use consumption, expiry, and `undo_unavailable`;
- action parsing and app-side application for the exposed match, score, and map
  actions;
- gated `/remote` and `/remote/data`, including the 204 no-snapshot response.

The full workspace gates ran before the owner review: `cargo fmt --all --
--check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace`, `git diff --check`, and
`dx build --desktop`.

Loopback browser QA on a debug build covered:

- the 404 gate with remote access off, and the page loading with it on;
- unlock, forget, wrong token, and locked-state disabling;
- all four tabs, included-only scene buttons, and a live scene switch;
- format, title, subtitle, scheduled start, status, side, team, record, and swap
  changes;
- derived and manual scoring, score entry, and one-point adjustments;
- map name and mode derivation, picker, scores, current and complete switches,
  add, move, remove, reset maps, first ban, hero bans, and reset bans;
- confirmation cancel and confirm, focus return, undo, and the post-write
  refresh;
- phone-width layout, keyboard tabs, status announcements, and a clean console.

A94, the second-device LAN and tailnet case, is still pending. It must be run
before remote control is treated as release-verified. Until then, the loopback
review is the evidence of record.

---

## 11. Deferred work

- **A94 second-device QA.** Run the LAN half and the Tailscale half from another
  device, including page load, token entry, one write, one confirmation pair,
  one undo, one auth failure, token regeneration, and teardown. The result is
  not recorded yet.
- **Settings discoverability.** Decide whether Settings should reveal the
  `/remote` URL alongside the overlay URLs.
- **Frozen overlay clears.** Clearing a title, subtitle, or other string back to
  empty can lag on the live overlay because the frozen HTML uses truthiness
  guards. The browser page sends the correct value; changing the frozen overlay
  needs separate owner approval.
- **Funnel and public exposure.** D8-5 remains out of scope and unapproved.
- **Broader action surface.** Timer, show/hide, saved matches, tournament, and
  map pool are available on the control API but not on the browser page. Adding
  them later needs its own design and QA pass.
