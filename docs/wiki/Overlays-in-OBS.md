# Overlays in OBS

The app serves nine plain HTML match overlays plus standalone timer, ending, schedule, starting and intermission overlays.
Each one is a separate OBS Browser Source at **1920×1080** with a transparent
background.

## The nine match overlays

Replace `<base>` with the **Base URL** shown on the **Overlay** page. The
default is `http://127.0.0.1:3001`.

| Overlay | URL | What it shows |
|---|---|---|
| Game overlay | `<base>/overlays/game-overlay.html` | Score, team names, title, subtitle, current map, first-to and side indicators. The team logo sits on the outer end of each bar and the ban block next to the score. Turn on **Team abbreviations** in Match Controller → Config to show the short team tag instead of the full name |
| Map select | `<base>/overlays/map-select.html` | The map picks and who chose each map, with the banned heroes inside the map image |
| Hero bans | `<base>/overlays/hero-bans.html` | The banned heroes for the selected map as two full-bleed halves: the hero art fills the screen, the team logo sits in a hexagonal badge in the outer top corner, the role badge and the hero name sit over the lower half of the art, and the ban order is written in the team colour underneath. A faint honeycomb wall sits behind the hero and along the outer edge of each half, and the banner between the halves carries both team colours |
| Map pool | `<base>/overlays/map-pool.html` | The map pool in the order set on the Map Pool tab. Each game-mode column enters on its own beat, and a picked map is greyscale with an accent glow rising from the bottom of the card |
| Home team roster | `<base>/overlays/team-roster-home.html` | The home team's players, roles, portraits and heroes |
| Away team roster | `<base>/overlays/team-roster-away.html` | The away team's players, roles, portraits and heroes |
| Casters row | `<base>/overlays/row-casters.html` | The assigned casters and their social handles |
| Hosts and analysts row | `<base>/overlays/row-hosts.html` | The host and the analyst panel |
| Interview row | `<base>/overlays/row-interviews.html` | The interviewer and the guest |

The timer is a separate plain source: `<base>/overlays/timer.html`. It shows the
last broadcast timer value with the sent alignment, leading-zeroes and
show-hours settings. With **Show hours** off, hours are added to the minutes
(`01:12:00` appears as `72:00`). It is not part of the auto-overlay scene list;
add it as its own Browser Source.

The ending overlay is another plain source: `<base>/overlays/ending.html`. It
shows the centred text set under **Overlay → Setup → Stream ending** (default
`Thanks for watching!`) in the active theme; clear the text for a blank ending
screen. Edits reach the source live. It is also the tenth scene in the
**Auto-overlay scenes** switcher, on key `0`. The card is the centred shape by
default; add `?layout=spine` to the URL to move the same text into the left
column.

The schedule overlay is another plain source: `<base>/overlays/schedule.html`.
It shows up to five matches: the current match in Match Controller first, then
saved matches, then tournament bracket and group fixtures. When none of those
exist, it uses the rows set under the **Schedule** tab. Each row shows the date
and the time, the two team logos with their names, and `VS` until both scores
are entered or a numeric score line once the match is marked completed - no
stage, no round and no tournament name. The date follows the **Show dates**
switch, and the names are full names or short tags depending on the **Full
team names** switch in the Schedule tab. With no matches from any source, the
source stays blank. It is not part of the auto-overlay scene switcher; add it
as its own Browser Source. The board is the centred card by default; add
`?layout=spine` to the URL to move it into the left column with a next-up
card beside it.

The Starting and Intermission downtime overlays are plain sources too:
`<base>/overlays/starting.html` and `<base>/overlays/intermission.html`. Each has
its own panel under **Overlay → Setup** with an editable title, a **Layout**
choice, switches to show the existing match timer, the schedule, and rotating
images or 16:9 videos every 15 seconds. Adverts come from a local folder path
or an http(s) URL entered in that screen's **Advert folder or URL** box; a local
folder is served only by the machine running the app, so a remote OBS machine
needs an http(s) URL. These two sources are not part of the auto-overlay scene
switcher; add each as its own Browser Source.

**Layout** picks the shape of these two screens. Both shapes are built as a
poster that fills the frame: the tournament logo is the hero at the top of the
left column, and everything else is quiet. *Auto* uses the left column
when the screen has a video to play and the two-column shape when it does not.
*Spine* always uses the left column: the tournament logo and the title at the
top with the list of
upcoming matches beneath it, a much larger video beside them, and a bottom row
split in two - the countdown under the column, and a full-width strip under the
video. *Aperture* always uses the two-column shape: the tournament logo at the
top of a transparent column on the left with the countdown under it, and the
current match and the schedule list in a column on the right. No video plays.
You can also force either shape from the address: `?layout=spine` or
`?layout=aperture` on the URL beats the panel setting.

A bar runs across the bottom of both break screens. On one side it carries the
current match - the two team logos, the two short names and the live score -
and on the other a branding section holding the tournament logo and the sponsor
logo set under **Overlay → Appearance → Branding**. The current match appears
only while a match is loaded; without one, the branding section is drawn on
its own.

The ending, schedule, Starting and Intermission overlays follow the same
**Opaque background** switch as the match overlays: opaque adds the theme plate
under the hexagon lattice, transparent shows the lattice alone, and the change
reaches connected sources without an OBS refresh.

## Change the theme

Match Controller → Config → Overlay theme switches every bundled overlay
between **Night Broadcast** (dark) and **Light**. The change reaches the
overlays live, so the OBS Browser Source picks it up without a reload. You can
also import a JSON theme file to override individual colour tokens.

The **Overlay** page lists the same match-overlay URLs with a **Copy URL** button
for each. URLs are hidden by default, but **Copy URL** works without revealing
them. Select **Show URLs** to reveal them for reading and **Hide URLs** to hide
them again.

## Add a Browser Source

1. In OBS, select **+** under **Sources** and choose **Browser**.
2. Give the source a name, for example `FGC – Game overlay`.
3. Set **Width** to `1920` and **Height** to `1080`.
4. Paste the overlay URL into **URL**.
5. Set **Custom frame rate** only if you have a reason to; the default is fine.
6. Turn **off** **Shutdown source when not visible**. The overlay must stay
   connected to keep its state.
7. If you want the entrance animations to replay every time the scene becomes
   active, turn on **Refresh browser when scene becomes active**. With the
   source kept loaded, OBS does not replay CSS animations on its own. The three
   row overlays also replay their reveal when the controller hides and shows a
   source, so an OBS refresh is only needed for scene activation that the
   controller does not drive.
8. Leave the background transparent. Do not add a colour source behind the
   overlay unless your scene needs one.
9. Select **OK**, then check the source in the preview.

Repeat for each overlay you use. There is no fixed limit on the number of
Browser Sources; add one source per overlay file for each scene where it is
shown.

> [!TIP]
> Put each overlay in its own scene collection or scene group, then toggle the
> group rather than stopping and starting individual sources. Stopping a source
> disconnects it until OBS reloads it.

## Start and stop the server

- **Start server** starts the overlay server on the configured port.
- **Stop server** disconnects every overlay.
- **Restart** reconnects them. OBS sources reconnect within about two seconds
  and repaint from the current state.

The **Overlay** page shows the status, the base URL, the number of overlay files
and the listening port.

## Change the port

1. Open **Settings**.
2. Change **Port** and select **Apply**.
3. A running server restarts on the new port.
4. Update every OBS Browser Source URL to the new port.

The default is `3001`. Use a port between 1 and 65535.

## Show overlays on another machine

By default the server accepts connections from this PC only.

1. Open **Settings** and turn on **Remote access -> Local network**.
2. Allow the Windows Firewall prompt for **private networks**. The show network
   must be set to **Private** in Windows, not **Public**.
3. On the other machine, replace `127.0.0.1` in the overlay URL with this PC's
   local IP address, for example `http://192.168.1.20:3001/overlays/game-overlay.html`.

If the other machine still cannot connect, add an inbound **TCP** rule for the
app on the **Private** profile, limited to the **local subnet**. Do not open the
port on public networks or to any remote address.

> [!WARNING]
> Overlay pages have **no authentication**. Anyone who can reach the port can read
> the overlay state and load the overlays. Use LAN mode only on a network you
> trust, and turn it off when you are finished.

**Local network** binds the server to all interfaces. **Tailscale** is a separate
switch in the same panel; both switches can be on at once, and **Browser sources**
lists a URL set for each enabled path. Tailscale shares overlays through your own
client at `https://<dnsname>/fgc/overlays/<file>.html`. See
[Remote overlays](Remote-Overlays).

## Third-party and custom overlays

An overlay served from a different origin can pass the port explicitly:

```text
http://other-host/overlay.html?port=3001
```

Add `?host=<address>` when the app server is on another machine, for example:

```text
http://other-host/overlay.html?host=192.168.1.20&port=3001
```

A page served by the app uses its own origin automatically.

Third-party overlays receive the same messages as the bundled ones. This
includes `matchTimer` ticks and the start, pause and reset actions.

The in-app timer remains the operator control. The bundled `timer.html` renders
those ticks directly and does not run its own clock. Its **Show hours** setting
is carried in each tick; turning it off folds hours into the minutes for display
without changing the underlying broadcast values.

For the WebSocket contract, message types, payload fields and a copyable
listener, see [Custom overlays](Custom-Overlays).

## Replace one overlay without rebuilding

You can override a single overlay file:

1. Open **Settings → Overlay overrides** and note the **Overlays folder**, or
   select **Open overlays folder**.
2. Copy one of the nine HTML files into that folder, keeping the same name.
3. Edit the copy.
4. Reload the Browser Source in OBS.

A missing, empty or unreadable override falls back to the built-in file. The other
six overlays are unaffected.

The default folder is:

```text
%APPDATA%\Fruiterra\Fruiterra Graphics Controller\overlays\
```

## Related pages

- [Custom overlays](Custom-Overlays)
- [Settings](Settings)
- [Match Controller](Match-Controller)
- [Troubleshooting](Troubleshooting)
