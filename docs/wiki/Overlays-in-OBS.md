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
shows the text set under **Overlay → Screens & scenes → Stream ending** (default
`Thanks for watching!`) in the active theme; clear the text for a blank ending
screen. Edits reach the source live. It is also the tenth scene in the
**Auto-overlay scenes** switcher, on key `0`. **Show credits** rolls large,
centred pure Markdown credits (headings, lists, bold, italic, inline code,
quotes and `---` rules) upward and then shows the ending text; line breaks and
blank lines in the editor are kept on screen, with extra space around headings.
With credits off or empty the text appears
straight away. **Play media** adds a 16:9 media stage on the right, playing
one video or cycling a folder of `.mp4`/`.webm` clips, a single local video
file, or an http(s) video URL. **Media sound** switches media audio on or off
and remembers the last choice. Local media is served at
`/media/ending/<file>` and work only on the machine running the app; a remote
OBS machine needs an http(s) URL.

The schedule overlay is another plain source: `<base>/overlays/schedule.html`.
It shows up to five matches from the source chosen in the **Schedule** tab.
**Auto bracket schedule** on fills the board from the selected tournaments'
fixtures (upcoming first, then your custom order); off shows only the manual
rows. The Match Controller's current match and the saved match library are
never pulled. A horizontal `Schedule` title sits above a centred board of
separate rounded match cards, with no gridlines, dividers or logo frames. Each
card shows both team names with plain unframed logos, the score or `VS`, and a
right-hand block with the stage or round label above the time and optional
date; names, labels, times and dates wrap instead of truncating. Short team
codes narrow the board from about 1520px to about 1120px, and a balanced empty
left column keeps the score and matchup visually centred in each card. Manual
rows get that label from the **Label** field in the Schedule tab. The date follows the
**Show dates** switch, and the names are full names or short tags depending on
the **Full team names** switch in the Schedule tab. With no matches, the source
stays blank. It is also the last (thirteenth) scene in the auto-overlay scene
switcher if you want it there; otherwise add it as its own Browser Source.

The Starting and Intermission downtime overlays are plain sources too:
`<base>/overlays/starting.html` and `<base>/overlays/intermission.html`. Each has
its own panel under **Overlay → Screens & scenes** with an editable title, switches to show
the existing match timer, the schedule, and rotating images or 16:9 videos every
15 seconds. Media comes from a local folder path or an http(s) URL entered in
that screen's **Media folder or URL** box; a local folder is served only by the
machine running the app, so a remote OBS machine needs an http(s) URL. The
per-screen **Media transition** choice sets **Crossfade** (default), which
preloads the next media item and fades it over the still opaque outgoing media
with no grey frame, or **Clean cut**, which swaps straight to the ready media.
**Media sound** plays video media with sound instead of muted (the default);
if the browser refuses unmuted autoplay it falls back to muted. With media
off, the title and countdown are centred on the full canvas; with media on, the big framed
media stage dominates and a compact title and countdown sit above the match
ticker, which holds each of the next matches for about five seconds before
stepping to the next. There is no progress bar. These two sources are also
scenes eleven and twelve in the auto-overlay scene switcher; or add each as its
own Browser Source.

All four downtime screens share the **Left Spine** frame without a vertical
hairline, hexagon mark or orange position pill. The ending screen keeps its
vertical section label at the left spine; the schedule screen moves its label to
the horizontal `Schedule` title above the cards; the break screens use the spine
for their compact title and countdown when media is on and centre the title,
countdown and ticker on the full canvas when media is off. Extra rule, corner and bracket decoration
is removed. Line draws and wipes are compositor-only; ending and schedule freeze
them under reduced motion, while the break screens always play their reveals,
ticker and media transition and only the shared FX block freezes under reduced
motion. No sponsor logos are drawn.

**Screen heading** in **Overlay → Screens & scenes** makes all four downtime screens follow
a tournament heading. In Auto mode with exactly one tournament selected, that
tournament's name is used automatically. Otherwise the combined / custom heading
text wins, then the explicitly picked tournament, then the first Auto
tournament, then the sole tournament. With the switch off, each screen keeps its
own fallback title.

The ending, schedule, Starting and Intermission overlays follow the same
**Opaque background** switch as the match overlays: opaque adds the theme plate
under the hexagon lattice, transparent shows the lattice alone, and the change
reaches connected sources without an OBS refresh.

## Change the theme

Match Controller → Config → Overlay theme switches every bundled overlay
The built-in **Hex Night** theme is the only preset. The change reaches the
overlays live, so the OBS Browser Source picks it up without a reload. You can
also import a JSON theme file to override individual colour tokens; an older
**Light** choice loads as Hex Night.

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
