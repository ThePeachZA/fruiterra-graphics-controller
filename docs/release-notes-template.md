# Fruiterra Graphics Controller <version>

Windows 10/11 x64. Unsigned build - SmartScreen may warn; verify SHA-256 below.

## What's new

- **Remote browser control.** Turn on **Local network** or **Tailscale** and open
  `/remote` from a phone, tablet or second computer. Unlock with the control
  password, switch scenes, edit the match and series score, and change maps,
  picks and hero bans. Writes that replace data ask for confirmation, and every
  accepted change can be undone for five minutes. The first visit opens a login
  screen; after unlocking, a **Disconnect** button sits in the top right.
- **Remote access.** Settings -> Remote access has independent **Local network**
  and **Tailscale** switches. Tailscale Serve publishes the overlays and the
  control page under `/fgc`, and Browser Source URLs are listed for each enabled
  path. **Show URLs** and **Hide URLs** live in Settings as well as Overlay, and
  each remote page has a **QR** button for loading it on a phone or tablet.
  Tailscale is not bundled and Funnel is not supported.
- **Local control API.** `POST /control` on the overlay server lets Stream Deck,
  Touch Portal and other local clients trigger show, hide, force update and
  scene actions. Requests use the **Settings -> Local control** password with a
  timestamp and single-use nonce; hardware clients stay loopback-only. You can
  type your own password or generate a random one.
- **Content packs.** Import artwork from a folder or URL without touching teams,
  players, tournaments, settings or the running match. Export your own pack, and
  choose a project folder independently of the app data folder. The Overwatch
  pack v2 is published separately.
- **Overlay refresh.** Night Broadcast and Light themes with live switching and
  theme-file overrides, a transparent FX lattice and animated background,
  reworked hero bans, map select, game overlay, map pool and roster cards,
  role-filtered talent rows, and a background transparency mode.
- **Auto-overlay scenes.** Include the scenes you use, switch them from the app
  or local control, and crossfade between them in OBS.
- **Standalone timer overlay.** `timer.html` renders the app's timer for OBS,
  with alignment, leading-zeroes and show-hours options. The in-app timer
  remains the operator control.
- **Tournament start flow and live status.** **Start tournament** opens a
  seeding and settings dialog before generation. Status now follows results:
  Setup until play begins, In progress while matches are live, and Completed
  when a champion or a full round-robin finish is reached. Reopening a result
  moves the event back to In progress.
- **Match Controller cleanup.** Paired Match page cards, always-visible hero
  bans, assignment cards for talent, a non-collapsible Interview panel, an
  always-visible tournament sidebar, an alphabetical map pool and extra bottom
  clearance so the floating timer never covers controls.
- **Assets.** Replace an imported image in place, page through large libraries,
  and keep hero artwork in sync with the library.

## Fixes

- Failed asset loads no longer delete blobs, overlay URLs are generated for the
  active access path, and the two remote-access switches stay independent.
- Added map slots appear immediately, auto-overlay scene hosts no longer request
  a favicon, and a live multi-stage group stage keeps its In progress status.
- Overlay text remains escaped, asset URLs stay content-addressed, project
  bundles are verified before writing, and the saved file keeps a backup and is
  repaired on load.
- **Settings -> Project** now shows the asset storage, project folder and
  project backup controls again instead of an empty tab.
- A server that cannot start now says the address is already in use and how to
  recover, so a stale copy holding port 3001 is identified instead of leaving
  remote control unready.
- Content packs imported from a folder or URL show a progress dialog while the
  archive downloads, unpacks and installs, then report how many assets arrived.
- Remote page writes keep working after you visit another page in the app, so
  scene, team and score changes no longer fail with "The controller is not
  ready."
- **Settings -> Remote access** now has its own **Show URLs** and **Hide URLs**
  button beside the remote page list, so the addresses can be revealed without
  switching to the Overlay page.
- The remote page no longer sticks on the password screen after unlocking, and
  its save prompt is a bottom popup instead of a jump to the end of the page.
  Map move buttons are gone and **Remove map slot** sits below the card with a
  confirmation.
- Explanatory subtext in the app and remote page is now a `?` tooltip on hover
  or focus, with only genuinely required fields marked. The quoted copy that
  cluttered Match Controller, Teams, Talent and Tournament was removed.
- Hero-ban cutouts are centred in both slices, including the right-hand side.
  Overlay/Settings key-value rows and all app toggle switches now render at a
  stable width and align cleanly at desktop and phone widths.

## Known issues

- No import from the earlier Google Sheets workflow; data must be re-entered.
- LAN overlay pages have no authentication; anyone who can reach the URL can
  read the overlays. Use a trusted network or Tailscale and never expose the
  port publicly. Hardware control requests are loopback-only; the remote page
  requires the control password.
- Bracket overlay is not included.
- The build is unsigned, so Windows SmartScreen may warn on first run.
- Desktop undo/redo, presets, automatic update installation and custom points are not included. The app checks GitHub for a newer release and links to the release page, but does not download or install updates automatically.
- Funnel and public exposure are not supported.

## Assets

- `fruiterra-gc-<version>-windows-x64-setup.exe`
- `fruiterra-gc-<version>-windows-x64-portable.zip`
- `SHA256SUMS.txt`

Verify the download with:

```powershell
Get-FileHash .\fruiterra-gc-<version>-windows-x64-setup.exe -Algorithm SHA256
```
