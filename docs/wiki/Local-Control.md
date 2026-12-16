# Local control

Local control is available in v1.1.0 for driving show actions and the Match
Controller from hardware buttons, touch panels, or the browser page on another
device. It is one authenticated HTTP endpoint on the overlay server. It does not
replace the Match Controller, change the overlay protocol, or expose the app
outside the local network or tailnet.

## How it works

Think of local control as a safe way for a button on the controller computer to
press the app's existing **Show**, **Hide** and scene controls. It does not
control OBS and it does not invent a new kind of overlay message. OBS keeps
showing the ordinary Browser Sources. The button talks to the app, the app
changes its overlay state, and the existing Browser Source connection repaints
the overlays.

There are three parts:

1. **The overlay server** is already running so OBS can load the Browser
   Sources. It also accepts `POST /control` and serves the browser page at
   `/remote`. A controller on this computer sends a bearer token; a browser on
   another device signs each request instead.
2. **The control password** is a secret shown in **Settings → Local control**.
   A Stream Deck or Touch Portal action includes it with every request, like a
   key.
3. **The app bridge** receives accepted actions from the server. The server does
   not edit the UI or the overlays itself; it hands the action to the running
   app, which calls the same functions used by the app's own controls.

The path for one button press is:

```text
Stream Deck / Touch Portal on this computer
  -> POST /control with token, action, timestamp and nonce
  -> overlay server checks the request
  -> desktop app applies the action through its existing controls
  -> OBS Browser Sources update over the normal overlay connection
```

Here is a concrete example. Suppose a Stream Deck key is set to **Hide**:

1. The key action creates a fresh Unix timestamp and a new random nonce.
2. It sends `{"action":"hide", ...}` to `http://127.0.0.1:<port>/control` with
   `Authorization: Bearer <token>`.
3. The server checks that the bearer request came from this computer, that the
   token matches, that the timestamp is recent, and that the nonce has not been
   used already.
4. If those checks pass, the server forwards `hide` to the app and replies with
   HTTP 200. The reply means the request was accepted and handed to the app; the
   app then applies it on its UI task.
5. All connected overlays are hidden through the existing show message. Nothing
   changes in OBS itself.

The extra request values exist for specific reasons:

| Value | Why it is there |
|---|---|
| Token | The control password, sent as `Bearer`. Without it, any local program could press the app's controls. |
| Timestamp | Proves the command is being sent now. A request captured earlier stops working once it is more than 60 seconds old. |
| Nonce | Gives every press a unique ID. A repeated press or captured request cannot be applied twice within five minutes. |

Set-up is a one-time job. Start the overlay server from the app, copy the
endpoint and password into the hardware client, then assign one of the actions
below to each button. After that, the client generates a new timestamp and nonce
for every press. You do not need to touch the app again unless the port or
password changes.

The endpoint is available only after the overlay server is running. The app
shows the current address under **Settings → Local control**, using the loopback
address and the configured overlay port:

```text
POST http://127.0.0.1:<port>/control
```

The default port is `3001`. If the port changes, the settings card shows the new
address as soon as the server restarts.

## Control password

Every request needs the control password. The app creates one on first use and
stores it in a plain file beside `app.json`:

```text
<app data root>\data\control-token
```

The app data root is resolved in this order:

1. the path passed with `--data-dir`;
2. the `FGC_DATA_DIR` environment variable;
3. in debug builds, `%APPDATA%\Fruiterra\Fruiterra Graphics Controller (dev)`;
4. in release builds, `%APPDATA%\Fruiterra\Fruiterra Graphics Controller`.

A new password is a UUIDv4 string, but you can replace it with any non-empty value
up to 128 characters without line breaks. The server keeps a SHA-256 digest for
bearer checks and the raw value in memory as the HMAC key, and it compares
submitted values in constant time. The password is not part of `app.json`,
project bundles or backups, so importing a project does not rotate it and
exporting one does not share it.

The settings card masks the password by default and offers **Show**, **Hide**,
**Save**, **Copy** and **Generate random**. Saving or generating a new password
immediately invalidates every saved client configuration. If the server is
running, the app restarts the listener so the new value takes effect. Stop and
restart the server before using a password that was changed while the server was
stopped.

## Request format

Send JSON with `Content-Type: application/json` and an `Authorization` header in
the form `Bearer <token>`. A controller on this computer uses that bearer form. A
remote browser sends the same body with `Authorization: HMAC-SHA256 <signature>`
instead; see [Browser page](#browser-page).

```http
POST /control HTTP/1.1
Host: 127.0.0.1:3001
Authorization: Bearer 0c7e0bd7-2c16-4d3a-9c70-4c44e2a56f31
Content-Type: application/json

{
  "action": "show",
  "timestamp": 1764147600,
  "nonce": "3f8a7c1d9b0e4a62"
}
```

| Field | Type | Rules |
|---|---|---|
| `action` | string | One of the actions below. |
| `timestamp` | integer | Unix time in seconds. The server rejects values more than 60 seconds away from its clock. |
| `nonce` | string | 8–128 characters: ASCII letters, digits, `-` or `_`. Each nonce may be used once within five minutes. |
| `scene` | string | Required only for `set_scene`; 1–128 characters limited to ASCII letters, digits, `-`, `_` or `.`. |

Use a fresh timestamp and a new nonce for every button press. Clients must
generate these values themselves; they cannot reuse a captured request. A nonce
is remembered for five minutes, so a duplicate press inside that window is
rejected rather than applied twice.

| Action | Extra field | Effect |
|---|---|---|
| `show` | — | Shows every connected overlay with the existing show message. |
| `hide` | — | Hides every connected overlay with the existing show message. |
| `force_update` | — | Rebuilds and resends every current overlay section. |
| `set_scene` | `scene` | Activates one auto-overlay scene. |
| `next_scene` | — | Moves to the next included auto-overlay scene. |
| `previous_scene` | — | Moves to the previous included auto-overlay scene. |

This table covers the original show actions used by hardware clients. The
browser page also changes match, series-score, and map values through the same
endpoint. Its action table lives in
[Remote browser control](../remote-control-design.md).

The scene value is the bundled overlay file name, for example
`game-overlay.html`, `map-select.html`, `hero-bans.html`, `map-pool.html`,
`team-roster-home.html`, `team-roster-away.html`, `row-casters.html`,
`row-hosts.html` or `row-interviews.html`. A control request adds the scene to
the included auto-overlay set if needed, then activates it. Use **Next scene**
and **Previous scene** to move through the included set.

## Browser page

When **Local network** or **Tailscale** is on, the overlay server also serves a
standalone control page at `/remote` on the LAN or `/fgc/remote` through
Tailscale. With both switches off the page and its data endpoint return 404.

Open the page, paste the password from **Settings → Local control**, and select
**Unlock controls**. The first visit shows a login screen; after unlocking, the
controls appear and **Disconnect** sits in the top right. The password stays in
the page's memory for that tab until you disconnect. It is never stored in the
browser or sent in a request; the page signs each write with HMAC-SHA256. A
**QR** button beside each remote URL in Settings opens a code for loading that
page on a phone or tablet.

The page has four tabs:

- **Scenes** shows only the scenes included in the app's **Auto-overlay scenes**
  list. Selecting one makes it active. Show, hide, next, and previous are not on
  the page.
- **Match** changes the title, subtitle, scheduled start, format, status, side,
  teams, records, and side swap.
- **Score** switches between derived and manual scoring and edits the series
  score. Quick adjust appears only under manual scoring.
- **Maps** shows one card per map with its name, mode, picker, scores, current
  and complete switches, and hero bans. **Remove map slot** sits below the card
  and asks for confirmation. The toolbar can add a map, reset maps, and reset
  bans.

Actions that replace or remove match records ask for confirmation. Unconfirmed
changes collect in a sticky popup at the bottom of the page instead of scrolling
the page away. Every accepted write offers **Undo last change** for five minutes.
The page disables its controls when the password is missing, the server is
offline, or a request is in flight.

`GET /remote/data` feeds the page with the same teams, maps, modes, heroes,
scenes, and current match that the app has. It is gated by the same remote
switches, carries no password, and is never cached.

## Responses

A valid request returns HTTP 200 and a short JSON body:

```json
{ "ok": true, "action": "show" }
```

`set_scene` also echoes the requested scene:

```json
{ "ok": true, "action": "set_scene", "scene": "game-overlay.html" }
```

Every control response sends `Cache-Control: no-store`. The control route has no
CORS layer, so a browser page on another origin cannot read its response even if
it can reach the endpoint.

These are the guard responses:

| Status | Error code | Meaning |
|---|---|---|
| 503 | `control_unavailable` | The app has not installed a control bridge. Start the server from the app rather than launching a bare listener. |
| 401 | `unauthorised` | The bearer or HMAC credential is missing, wrong, or not allowed in this mode. |
| 403 | `loopback_only` | The request did not arrive from `127.0.0.1` or `::1`. |
| 400 | `stale_timestamp` | The timestamp is outside the 60-second window or the system clock cannot be read. |
| 400 | `invalid_nonce` | The nonce has an invalid shape. |
| 409 | `replayed_nonce` | That nonce was already used inside its five-minute lifetime. |
| 429 | `rate_limited` | More than 30 requests arrived from the same peer inside one minute. |
| 422 | — | The JSON body or action value is malformed. |

Errors use the same JSON shape:

```json
{ "error": "replayed_nonce" }
```

Do not retry a rejected request with the same nonce. Generate a fresh request;
otherwise the replay guard will reject it again.

## Remote-access boundary

**Local network** and **Tailscale** still decide which addresses can load the
overlay Browser Sources. They also enable remote control. While either switch is
on, the server serves `/remote` and `/remote/data` and accepts HMAC-signed
requests. Bearer requests remain limited to this computer.

Tailscale Serve keeps `/fgc` for prefixed traffic and `/` for the overlay
WebSocket. The page is reached at `https://<dnsname>/fgc/remote`. Serve can make
a tailnet request look like a loopback connection, which is why the page always
signs its requests instead of sending the password.

Funnel and public exposure are not part of this feature. Do not forward the
overlay port through a router or public tunnel. D8-5 must be approved and
designed separately before any public exposure.

## Troubleshooting

| Problem | What to check |
|---|---|
| The endpoint returns `control_unavailable` | Start the overlay server from the app. The listener is intentionally useless as a standalone control server. |
| Every request returns `unauthorised` | Copy the current password from **Settings → Local control**. Saving or generating a new one invalidates older copies. Keep `Bearer` in the header and do not add quotes. |
| Requests from another machine return `loopback_only` | A bearer request from another machine is refused. Use the browser page at `/remote` with the control password, or keep hardware clients on the controller computer. |
| The remote page returns 404 | Turn on **Local network** or **Tailscale** and start the overlay server. The page is not served while both switches are off. |
| The remote page rejects the password | Use the current password from **Settings → Local control**. A changed password must be entered in the page again. |
| Repeated presses return `replayed_nonce` | The client is resending an old body. Generate a new nonce and current timestamp for each press. |
| Requests return `rate_limited` | Wait for the one-minute window to expire. The limit is 30 requests per peer per minute. |
| A scene press does nothing | Confirm the scene is included in the auto-overlay set. The app ignores scenes that are not currently configured. |
| A Stream Deck or Touch Portal button stops working after a password change | Update the password in that client. No old password can be restored from the app. |

## Client examples

The [control examples](../../examples/control/README.md) directory contains a
plain HTTP walkthrough, an API Monkey Action Lua script for Stream Deck, and a
Touch Portal helper script. These are request templates and setup guides, not
importable `.streamDeckProfile` or `.tpz` files.

## Related pages

- [Settings](Settings)
- [Remote overlays](Remote-Overlays)
- [Match Controller](Match-Controller)
- [Troubleshooting](Troubleshooting)
