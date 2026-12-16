# Settings

Settings controls the overlay network, startup, display options and asset
storage. Changes save automatically unless a field has its own **Apply**
button.

## Overlay network

| Setting | What it does |
|---|---|
| **Port** | The port the overlay server listens on. Default `3001`. Enter a value and select **Apply**. A running server restarts on the new port. |
| **Start server on launch** | Starts the overlay server automatically when the app opens. Off by default. |
| **Remote access** | Two independent switches. **Local network** binds all interfaces so another machine can load overlays. **Tailscale** publishes them through Tailscale Serve under `/fgc`. Both may be on at once, and **Browser sources** lists a URL set for each enabled path, with its own **Show URLs** / **Hide URLs** button. Off by default. |
| **Asset URLs** | **Served URLs (/assets/…)** keeps messages small. **Inline data URLs** embeds every image in each message. |

> [!NOTE]
> Secondary panels such as **Display**, **Asset storage** and **Overlay
> overrides** start collapsed. Tailscale is not bundled and Funnel is not
> implemented. See [Remote overlays](Remote-Overlays).

> [!WARNING]
> Overlay pages have no authentication; use **Local network** only on a trusted
> network and allow the Windows Firewall prompt for private networks. Writes to
> `/control` and the `/remote` page require the **Local control** password.

## Timer controls

Timer mode, alignment, leading zeroes, the target and the live clock are in the
timer widget above the status bar. Select its sliders icon to expand the
settings. The widget is available on every page; there is no separate Timer tab.

## Display

| Setting | What it does |
|---|---|
| **Use team colours** | Tints scoreboard elements with each team's primary colour. |

Tournament and watermark logos are configured in **Match Controller → Config**.

## Asset storage

- **Unused asset data** shows how many unreferenced user image files can be
  removed and their size.
- **Clean up now** removes image data that the saved and current projects no
  longer use.
- **Open overlays folder** opens the folder used for per-overlay HTML overrides.

Unreferenced image data is deleted automatically after a successful save and on
startup. See [Assets](Assets) and [Data and Backups](Data-and-Backups).

## Overlay overrides

You can replace one of the seven bundled overlay HTML files without rebuilding
the app. Copy a file with the same name into the **Overlays folder** shown here.

A missing, empty or unreadable override falls back to the embedded file. A
readable but malformed override is served as-is. The other overlays are
unaffected.

The default folder is:

```text
%APPDATA%\Fruiterra\Fruiterra Graphics Controller\overlays\
```

See [Overlays in OBS](Overlays-in-OBS).

## Local control

The **Local control** panel shows the loopback-only endpoint used by hardware
buttons and touch panels: `POST http://127.0.0.1:<port>/control`. The port shown
is the running server's port, or the configured port when the server is stopped.
[Local control](Local-Control) explains the full button-to-overlay flow in plain
language before going into the request contract.
The control password is stored at
`%APPDATA%\Fruiterra\Fruiterra Graphics Controller\data\control-token`, beside
`app.json`; a `--data-dir` or `FGC_DATA_DIR` override moves it with the rest of
the project. A password is any non-empty value up to 128 characters without line
breaks. It is masked by default: **Show** reveals it, **Hide** masks it, **Save**
commits an edited value, and **Copy** copies the saved value without showing it
on screen. **Generate random** asks for confirmation before replacing it with a
new UUID-style password.

Changing the password while the server is running restarts the listener so the
old value stops working immediately. Keep it out of URLs, screenshots, shared
profiles and support logs.

Local network and Tailscale also enable the `/remote` control page. Each URL row
has a **QR** button that opens a code for loading that page on a phone or tablet.
Bearer `/control` requests remain loopback-only; the remote page signs its writes
with HMAC instead of sending the password. See [Local control](Local-Control)
for the request contract and client examples.

## Related pages

- [Overlays in OBS](Overlays-in-OBS)
- [Remote overlays](Remote-Overlays)
- [Local control](Local-Control)
- [Match Controller](Match-Controller)
- [Assets](Assets)
- [Data and Backups](Data-and-Backups)
