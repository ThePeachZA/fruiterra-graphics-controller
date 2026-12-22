# ISS-019: Timer overlay Local URL fails while LAN URL works (GH-1)

Source: https://github.com/ThePeachZA/fruiterra-graphics-controller/issues/1
Reporter: LordofTerrans (external). Reported 2026-12-16T10:58:38Z. App 1.1.0 portable, Windows 10 Pro, OBS 33.0.3.

## Report (verbatim summary)
- "Local URL does not work for the inbuilt timer, but local network URL does"
- Steps: launch 1.1.0 installer build (report says portable in field), add browser source, paste Local URL with timer.html.
- Expected: timer appears/counts down. Actual: no timer appears; in-app timer still counts down.
- No logs/screenshots. Labels: none.

## Triage
- Kind: bug report (external user). Area: overlay/timer/URL scope.
- Severity claimed: Minor (workaround exists: LAN URL works).
- Not a duplicate of ISS-001/IMP-023 by title/area scan; IMP-023 closed as timer overlay feature delivery, not this URL symptom.

## Verification (required before fix/close)
Status: NOT REPRODUCED (owner tested dev build on Windows: timer URL works on their PC, no issues, 2026-12-22).

Post-v1.1.0 code change: `c70654e` added `timer.html` to `OVERLAY_FILES`, so the Overlay view now shows a copyable Browser Source URL for the timer in each scope (`This PC`, `Local network`, `Tailscale`). In v1.1.0 the timer URL was absent from the Overlay view, so the reporter had to build it manually from README/path; a wrong base or port is the leading explanation. No timer-specific localhost handling exists in the server or overlay; both bind/WS paths are scope-agnostic.

Code evidence checked:
- Timer overlay exists and is embedded/served as `timer.html` (`crates/server/overlays/timer.html`, tests in `crates/server/tests/timer_overlay.rs`).
- Overlay URLs built by `overlay_url_with_background(base_url, "timer.html", ...)` (`crates/app/src/server.rs`).
- "This PC" URL uses `http://127.0.0.1:{port}` (`base_url_for(false, port)`); LAN URL uses detected LAN IPv4 (`crates/app/src/remote_access.rs`).
- Server binds `127.0.0.1:{port}` when `allow_lan` false, `0.0.0.0:{port}` when true (`crates/server/src/runtime.rs`). Localhost should remain reachable when bound to 0.0.0.0.
- Timer overlay WS connects to `location.host` by default or `?host&port` query (`crates/server/overlays/timer.html`).

Needed from reporter / repro:
1. Exact URL pasted (full string) and whether OBS Browser Source "Local file" was off.
2. Settings > Overlay server: Local network enabled? Tailscale enabled? Port value; server running?
3. Which URL label in app was copied ("This PC" vs "Local network") and screenshot of Overlay view.
4. Confirm `http://127.0.0.1:<port>/overlays/timer.html` opens in normal browser on same PC while server running.
5. OBS browser-source console/log errors; app logs from `%APPDATA%\Fruiterra\Fruiterra Graphics Controller\logs\`.
6. Confirm whether `game-overlay.html` Local URL works (isolates timer-only vs all-localhost).

## Hypotheses (unverified)
- URL copied from wrong scope / stale port / server not running on localhost-bound mode.
- OBS browser-source cache or mixed-content/host mismatch (less likely; page is plain http).
- User labeled LAN URL as "Local URL" inversely; terminology confusion.
- Real bind/scope bug only when specific setting combination used (needs repro).

## Next action
- No code fix warranted without a repro; owner dev-build test passed.
- Ask reporter on GH-1 for exact pasted URL, scope settings and OBS console errors; retest on current build (with timer URL shown in Overlay view).
- If repro confirmed, capture network/console evidence, then fix + add regression test.
- Do not close GH issue until reporter confirms or repro+fix verified.
