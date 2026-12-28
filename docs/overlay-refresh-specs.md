# Per-overlay visual specifications — Fruiterra Night Broadcast refresh

**Status:** **implemented and QA'd 2026-11-22.** All seven overlays in scope
(`hero-bans.html`, `map-pool.html`, `map-select.html`, `row-casters.html`,
`team-roster-home.html`, `team-roster-away.html`, `timer.html`) are restyled to
the Night Broadcast tokens. A58 in
[`docs/manual-qa.md`](manual-qa.md) records the real WebView2 evidence; one
recorded deviation is noted in §4.9.

**Source of truth:** `docs/overlay-refresh-design.md` (§1–§8, philosophy, token system, layout concepts, owner decisions).  
**Reference pilot:** `crates/server/overlays/game-overlay.html` — its `:root` token block (lines 52–93) is the approved pattern to imitate in spirit; it is DONE and is reference only.  
**Scope (this spec):** `hero-bans.html`, `map-pool.html`, `map-select.html`, `row-casters.html`, `team-roster-home.html`, `team-roster-away.html`, `timer.html`.  
**Out of scope:** `auto.html` (pure iframe host); `game-overlay.html` (already refreshed — reference only).

**Frozen contracts (hard constraints):** same filenames; identical wire message types and payload field names; identical DOM ids/classes the JS relies on; no new message types; no schema/persistence changes; same pixel geometry (no box, padding, font-size, gap, radius or position moves); 1920×1080 transparent canvas; `html`/`body` background stays `transparent`; no remote/CDN assets, no external URLs, no new fonts, no new files; no official league or team marks. The static test requires the literal string `@font-face` exactly 5 times in each of the 7 match overlays (never in a comment or string literal); `timer.html` keeps its single Archivo 600 face.

Retired values to purge everywhere (CSS, inline SVG `fill`, JS string literals): `#fff`, `#ffffff`, `#090909`, `#151515`, `#eeeeee`, `#eee`, `#ac46f7`, `#444444`, `#2d2d2d`, `#1a1a1a`, `#666`, `rgba(172, 70, 247, ...)`, `rgba(9, 9, 9, 0.6)` and `rgba(0, 0, 0, 0.3)` scrims. Replace every one with a Night Broadcast token or a token-derived value. `rgba(0, 0, 0, 0.65)` on `timer.html` is explicitly NOT retired (kept per the timer special note).

No new visual features: no new panels, badges, or animation beyond colour/state change.

---

## 0. Shared token block (inline in every overlay file)

Each overlay inlines its own `:root` block, exactly as it inlines its own `@font-face` rules today. No shared external stylesheet. Copy verbatim into each target file's `<head>` `<style>` block, placed after the `@font-face` rules and before the existing layout CSS (the pilot places it at lines 49–93 of `game-overlay.html`).

```css
/* === NIGHT BROADCAST TOKENS ===
   Shared design tokens for the Fruiterra overlay refresh. Each overlay
   inlines this block, exactly as it inlines its own font faces. */
:root {
  --fgc-canvas: transparent;

  --fgc-surface: #0b0d12;
  --fgc-surface-raised: #11151d;
  --fgc-surface-inverse: #eef2f8;
  --fgc-surface-muted: #151922;

  --fgc-line: #2a3140;
  --fgc-line-strong: #3a4356;
  --fgc-line-on-inverse: #0b0d12;

  --fgc-text: #eef2f8;
  --fgc-text-muted: #8d99ad;
  --fgc-text-faint: #6b7688;
  --fgc-text-inverse: #0b0d12;

  --fgc-accent: #ff7a1a;
  --fgc-accent-strong: #ff9346;
  --fgc-accent-soft: rgb(255 122 26 / 16%);
  --fgc-on-accent: #0b0d12;

  --fgc-success: #3ecf8e;
  --fgc-warning: #f5b84b;
  --fgc-danger: #ef5b5b;

  --fgc-space-1: 4px;
  --fgc-space-2: 8px;
  --fgc-space-3: 12px;
  --fgc-space-4: 16px;
  --fgc-radius-sm: 4px;
  --fgc-radius-md: 6px;
  --fgc-radius-lg: 10px;
  --fgc-radius-pill: 999px;
  --fgc-margin: 43px;

  --fgc-duration-micro: 120ms;
  --fgc-duration-state: 240ms;
  --fgc-duration-reveal: 480ms;
  --fgc-duration-scene: 900ms;
  --fgc-ease-out: cubic-bezier(0.22, 1, 0.36, 1);
}
```

Token usage rules (from §3.1):
- `--fgc-surface` is the default chrome. `--fgc-surface-inverse` is reserved for score chips and other high-contrast readouts.
- `--fgc-accent` (orange) is the system signal: one primary state per view (active map, live score, selected caster, first-ban indicator). `--fgc-accent-soft` for fills/scrims; `--fgc-accent` for text/rules.
- Team colours (`--fgc-team-a` / `--fgc-team-b`, set dynamically via inline style) are the primary identity where relevant, with the matching `--fgc-team-a-text` / `--fgc-team-b-text` colour. Neutral dark chrome fallback when colours are off or the surface is not team-owned.
- `--fgc-success` / `--fgc-warning` / `--fgc-danger` are semantic states only, never decoration.

---

## 1. hero-bans.html

### 1.1 Purpose & wire
Shows the two team score chips, team names/logos, first-to format, hero ban portraits, current ban hero per side, map type/name, and first/second ban order indicators in the footer. Consumes wire message types `scoreboard`, `gameOverlay`, and `heroBans`; reads `teamA`, `teamB`, `scoreA`, `scoreB`, `teamColorsEnabled`, `teamA.color`, `teamB.color`, `firstTo`, `heroBans` (with `currentMapIndex`, `firstBanTeam`, `teamA[]`, `teamB[]`), `heroPortraits`, and `maps[]`.

### 1.2 Surface plan

> This table records the first Night Broadcast pass of hero bans, before the
> full-bleed rework. The current layout is §1.9 to §1.13; the table is kept for
> the record and no longer describes the shipped overlay.

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.team-name` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (neutral dark bg) |
| `.team-score` | background `#fff`, color `#090909` | background `var(--fgc-surface-inverse)` → `rgb(238, 242, 248)`; color `var(--fgc-text-inverse)` → `rgb(11, 13, 18)` | inverse score chip |
| `.first-to-section` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface |
| `.first-to-text` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier |
| `.ban-order` (both `.ban-order-1-container` and `.ban-order-2-container`) | background `#ac46f7` | `var(--fgc-accent)` → `rgb(255, 122, 26)` | accent (first/second ban indicator) |
| `.ban-order-text` | color `#fff` | `var(--fgc-on-accent)` → `rgb(11, 13, 18)` | text on accent |
| `.ban-hero-name` | background `#fff`, color `#090909` | background `var(--fgc-surface-inverse)` → `rgb(238, 242, 248)`; color `var(--fgc-text-inverse)` → `rgb(11, 13, 18)` | inverse chip (ban hero name) |
| `.map-info` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface (map strip) |
| `.map-info-type` | color `#ac46f7` | `var(--fgc-accent)` → `rgb(255, 122, 26)` | accent text (map number) |
| `.map-info-name` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (map name) |

Team-section backgrounds (`#home-section`, `#away-section`, class `.team-section`): currently `#090909` fallback / `d.teamA.color` / `d.teamB.color` set inline by JS. New: fallback `var(--fgc-surface)` → `rgb(11, 13, 18)`; when team colours are on, `d.teamA.color` / `d.teamB.color` with matching contrast text (see §1.4).

Placeholder/empty state: `.ban-hero-name-text` shows `-` when no ban; colour `--fgc-text-inverse` on `--fgc-surface-inverse`. No error styling.

### 1.3 State matrix
- Team colours ON: `.team-section` fill = `d.teamA.color` / `d.teamB.color`; `.team-name` = computed contrast colour (see §1.4); score chip stays `--fgc-surface-inverse` with `--fgc-text-inverse` text (score chips never team-coloured).
- Team colours OFF: `.team-section` = `--fgc-surface`; `.team-name` = `--fgc-text`; score chip = inverse plate.
- Empty/placeholder: ban hero text = `-`; `.ban-order` shows `FIRST`/`SECOND` (default `FIRST`/`SECOND` when `firstBan` is null); map name = `TBD`/`MAP N`.
- Active ban: the `.ban-order` container on the first-ban side reads `FIRST`, the other `SECOND`; both use `--fgc-accent` fill with `--fgc-on-accent` text.
- Map populated vs TBD: `.map-info-type` = `MAP N` (accent); `.map-info-name` = map name or `TBD` (`--fgc-text`).

### 1.4 JS helpers
Add a contrast helper identical in behaviour to the pilot's `getContrastColor`:

```
getContrastColor(hexColor) {
  // returns '#0b0d12' when luminance > 0.5, else '#eef2f8'
  return luminance > 0.5 ? '#0b0d12' : '#eef2f8';
}
```

Apply it to `.team-name` when team colours are enabled:
- `team-coloured` → `el.homeName.style.color = getContrastColor(d.teamA.color)`; `el.awayName.style.color = getContrastColor(d.teamB.color)`.
- Not team-coloured → `el.homeName.style.color = ''` (reverts to CSS `var(--fgc-text)`); `el.awayName.style.color = ''`.

Placeholder colour fallback: `teamLogoPlaceholderColor` is not used in hero-bans (no logo placeholder text); the hero-bans placeholder is the `-` dash in `.ban-hero-name-text`, styled `--fgc-text-inverse` on `--fgc-surface-inverse`.

Team-section fallback colour: replace hardcoded `'#090909'` with `var(--fgc-surface)` (resolves to `rgb(11, 13, 18)`).

### 1.5 Font/face note
`@font-face` count stays exactly 5 (Light 300, Regular 400, Medium 500, SemiBold 600, Black 900). Aliases:
- `.team-name`, `.first-to-text`, `.ban-order-text`, `.ban-hero-name-text`, `.map-info-name`: `'FGC Display Medium'` (500), sizes 24–36px.
- `.team-score`: `'FGC Display SemiBold'` (600), 48px, `tabular-nums`.
- `.map-info-type`: `'FGC Display Medium'` (500), 24px.

### 1.6 Favicon
`<link rel="icon" href="data:,">` is currently ABSENT from `<head>`. Add it immediately after `<meta name="viewport">` (before `<title>`), matching `game-overlay.html` line 6 and `timer.html` line 6.

### 1.7 CDP-verifiable assertions
- `getComputedStyle(document.querySelector('.team-score')).backgroundColor === 'rgb(238, 242, 248)'` and `.color === 'rgb(11, 13, 18)'`.
- `getComputedStyle(document.querySelector('.ban-order')).backgroundColor === 'rgb(255, 122, 26)'` and `.color` of `.ban-order-text` === `rgb(11, 13, 18)`.
- `getComputedStyle(document.querySelector('.map-info')).backgroundColor === 'rgb(11, 13, 18)'`; `.map-info-type` color === `rgb(255, 122, 26)`; `.map-info-name` color === `rgb(238, 242, 248)`.
- With team colours OFF: `.team-section` background === `rgb(11, 13, 18)`; `.team-name` color === `rgb(238, 242, 248)`.
- With team colours ON and a dark team colour: `.team-name` color === `rgb(238, 242, 248)`; with a light team colour: `.team-name` color === `rgb(11, 13, 18)`.
- `@font-face` literal count === 5; none inside a comment or string literal.

### 1.8 Retired-value purge map (hero-bans.html)
- `#fff` → `--fgc-text` / `--fgc-surface-inverse` / `--fgc-on-accent` context (`.team-name`, `.first-to-text`, `.ban-order-text`, `.ban-hero-name` bg, `.map-info-name`, `.team-score` bg).
- `#090909` → `--fgc-surface` / `--fgc-text-inverse` context (`.team-score` color, `.first-to-section`, `.ban-hero-name-text`, `.map-info`, JS fallback `'#090909'` ×2).
- `#ac46f7` → `--fgc-accent` (`.ban-order` background, `.map-info-type` color).

### 1.9 Owner-requested redesign - the OWWC27 full-bleed layout (2026-11-22)

The owner reviewed the two-panel layout and said there were "too many elements
on the screen". The overlay was rebuilt around the OWWC27 hero bans reference:
two full-bleed halves that fill the screen, with the hero art as the picture
and only four things on top of it - the team logo in the outer top corner, the
role hexagon, the hero name over the lower half of the art and the ban order
underneath in the team colour.

The header (team names, logos, scores and the first-to count) and the map
strip are **gone**. The first ban of each side is the only one shown; any
further bans stay on the map select cards.

**New surface plan.** The old `.hero-panel`, `.hero-panel__art`,
`.hero-panel__tag`, `.hero-panel__extra`, `.hero-panel__band`,
`.hero-panel__name`, `.map-strip` and the whole `.header` are gone.

| Element selector | Token value | Treatment |
|---|---|---|
| `.hero-bans` | - | the full-bleed row, `display: flex` |
| `.hero-half` | background `var(--fgc-surface)` | one half per team, `flex: 1 1 0` |
| `.hero-half__wall` | background `var(--fgc-surface-raised)`, masked with the honeycomb tile | the honeycomb wall behind the art (see §1.11) |
| `.hero-half__grid` | a white radial and linear gradient, masked with the honeycomb tile | the faint honeycomb in front of the art, weighted to the outer edge (see §1.11) |
| `.hero-half__art` | - | the hero art, `object-fit: cover` |
| `.hero-half__art--cutout img` | - | `object-fit: contain; object-position: center bottom` for a transparent cut-out |
| `.hero-half__scrim` | `linear-gradient(to top, rgb(0 0 0 / 78%) 0%, rgb(0 0 0 / 42%) 24%, rgb(0 0 0 / 0%) 56%)` | legibility under the caption |
| `.hero-half__logo` | background `var(--fgc-plate-dark)` | the 100x115 hexagonal team logo badge, outer top corner, `clip-path: polygon(50% 0%, 100% 25%, 100% 75%, 50% 100%, 0% 75%, 0% 25%)` |
| `.hero-half__logo-art` | `background-size: contain` | the artwork inside the band the hexagon inscribes, so the badge never cuts into it |
| `.hero-half__role` | background `var(--fgc-plate-dark)` | the 60x68 role badge, the same pointy-top hexagon as the logo |
| `.hero-half__name` | color `var(--fgc-ink-on-art)` | the hero name, Display 900 |
| `.hero-half__order` | color `var(--fgc-accent)`, overridden inline with the team colour | the `1ST BAN` / `2ND BAN` label |
| `.hero-bans__centre` | a `linear-gradient` between the two team colours | the 110px banner between the halves (see §1.11) |

`--fgc-plate-dark` and `--fgc-ink-on-art` are local tokens in the same `:root`
block, because the white role icons, the white team logos and the hero name
over art need a dark plate and near-white ink whichever theme is active.

**New data.** Two per-hero facts were added, both optional:
- `Asset.transparent` links a hero to a transparent cut-out of the art. The
  overlay prefers it and falls back to the regular hero art.
- `Asset.role` records the hero's role (tank, damage or support), which the
  overlay shows as the role hexagon.

They reach the overlay in the scoreboard payload as `heroTransparent` and
`heroRoles`, both keyed by the hero name. The role hexagon only appears when
the hero has a role and the app has a role icon for it.

**State matrix.** The ban order follows the first-ban team: when
`firstBanTeam` is `A` the home half reads `1ST BAN` and the away half
`2ND BAN`; when it is `B` the two swap. The label is written in the colour of
the team that made the ban and falls back to `var(--fgc-accent)`. A side with
no ban shows `-` as its name and an empty art box.

**JS helpers.** `renderHalf(art, role, roleIcon, name, heroName)` picks the
transparent art before the regular art and resolves the role hexagon.
`updateHeroBans(teamABans, teamBBans)` renders the first ban of each side.
`updateBanOrder(firstBan)` writes the two labels, and `applyTeamColour(order,
colour)` paints them.

### 1.10 CDP-verifiable assertions (redesign)

- Two `.hero-half` elements fill the width (905px each at 1920x1080) with the
  110px `.hero-bans__centre` banner between them, and both reach the full
  1080px height.
- `#home-art img` and `#away-art img` resolve to the first ban of each side
  and load; a cut-out computes `object-fit: contain` and
  `object-position: 50% 100%`, the fallback computes `object-fit: cover`.
- `#home-name` and `#away-name` hold the banned hero's name in
  `FGC Display Black` at 92px, colour `rgb(238, 242, 248)`.
- `#home-order` and `#away-order` read `1ST BAN` and `2ND BAN` and compute to
  the two team colours.
- `#home-logo` sits at `left: 43px` and `#away-logo` at `right: 43px`, both
  100x115 on a `rgb(11, 13, 18)` plate with the pointy-top hexagon
  `clip-path`.
- `#home-role` and `#away-role` are 60x68 with the same hexagon `clip-path`,
  and their icons load.
- The scrim computes to the gradient above.
- No `#header`, no `#map-strip` and no `.hero-panel` remain.

### 1.11 Owner-requested redesign - the honeycomb wall (2026-11-22)

The owner reviewed the first full-bleed version and said the hexagons "kind
of just exist meaninglessly there with no creativity behind it". They were
right: the tile was small enough to read as a screen door, it was uniform, it
was painted in the generic accent (the same hue as the ban label, so it
carried no information), it sat behind the full-bleed art where it could not
be seen at all, and it had also been pushed into the centre banner, which is
the one place the OWWC27 reference has none.

The hexagons are now the overlay's **shape language** instead of a texture.
The OWWC27 reference uses the same shape three times - the team logo is a
hexagonal badge, the role badge is a hexagon, and the backdrop is a honeycomb
wall - so the hexagon now appears at three scales in one composition.

**The wall.** `.hero-half__wall` sits behind the art at `z-index: 0` and is
built from a 56x100 tessellating SVG used as a mask at `mask-size: 180px
322px`. That is roughly five cells across a 905px half, which reads as
architecture rather than noise. The fill is `var(--fgc-surface-raised)` and
the joints are `var(--fgc-line-strong)`, so the wall is neutral and the
accent stays reserved for the ban label. A `::after` gradient fades the wall
up into the surface from 30% down, which keeps the caption area clean and
gives the field a direction.

**The grid.** `.hero-half__grid` sits in front of the art and the scrim at
`z-index: 3` and uses the same tile, so the wall reads on regular hero art as
well as through a transparent cut-out. Its background is a radial gradient
weighted to the **outer** edge of the half (where the team logo sits and the
hero is not) plus a linear gradient that is denser towards the caption. The
away half mirrors the radial. It never reaches the centre of the half, so the
hero is never veiled.

**The badges.** The team logo and the role badge now share the wall's
pointy-top hexagon, `clip-path: polygon(50% 0%, 100% 25%, 100% 75%, 50% 100%,
0% 75%, 0% 25%)`. The logo grew from 100x100 to 100x115 and uses a
`drop-shadow` instead of a `box-shadow`, because a box shadow is clipped by a
`clip-path`. The artwork moved into `.hero-half__logo-art`, the band the
hexagon inscribes, so the badge never cuts into the logo.

**The banner.** `.hero-bans__centre` no longer carries a texture. It is the
seam where the two teams meet, so it is a `linear-gradient` from the home
team's colour to the away team's colour, each blended 42% into the surface.
The two colours arrive as `--team-a-color` and `--team-b-color`, which the
overlay sets from the scoreboard payload.

**State matrix.** Nothing about the payload changed. The wall, the grid and
the badges are static; only the team colours, the team logo artwork and the
ban order follow the payload, exactly as before.

### 1.12 CDP-verifiable assertions (honeycomb wall)

- `.hero-half__wall` computes to `z-index: 0`, `.hero-half__art` to `1`,
  `.hero-half__grid` to `3` and `.hero-half__caption` to `4`.
- The wall computes to `rgb(17, 21, 29)` with `rgb(58, 67, 86)` joints, and
  its mask size is `180px 322px` (about five cells across a 905px half).
- The wall is not the accent colour: `rgb(17, 21, 29)` is not
  `rgb(255, 122, 26)`.
- The grid computes to a radial and a linear gradient, and the away half
  mirrors the radial to `at 100% 46%`.
- `#home-logo` and `#away-logo` are 100x115 with the pointy-top hexagon
  `clip-path`, and `#home-logo-art` is the inscribed 100x57.5 band.
- `#home-role` and `#away-role` are 60x68 with the same `clip-path`.
- The pointy-top hexagon appears exactly twice in the file: the logo badge and
  the role badge.
- `.hero-bans__centre` computes to a `linear-gradient` between the two team
  colours, and no `.hero-half__texture` element remains.

### 1.13 Owner-requested redesign - the cut-out placement, the outer edge wash and the reveal delay (2026-11-23)

The owner reviewed the honeycomb build and raised five things: the transparent
hero cut-outs were letterboxed in the middle of the half with the hero small and
floating, the hexagons were too opaque, the centre seam read as a seam, the team
colour sat on the ban label instead of on the half, and the `1ST BAN` /
`2ND BAN` wording was shouted. The reveal also started immediately, so a stinger
or a scene transition was cut short by the bans appearing on top of it. The
overlay was reworked around each point.

**The cut-out placement.** The cut-out files are a full 1920x1080 transparent
canvas with the hero standing on the bottom, so `object-fit: contain` scaled the
whole canvas into the half and left the hero at roughly 47% of the height. The
cut-out is now placed by script. `subjectBox(img)` draws the image into an
offscreen canvas and scans the alpha channel (alpha above 8) for the hero's
opaque bounding box; `placeCutout(img, box)` computes
`const scale = box.height / subject.height;` and centres that box on the half
with `transform-origin: bottom center`, so the hero fills the half height and
stands on the bottom. The `<img>` inside `.hero-half__art--cutout` keeps its
natural size (`width: auto; height: auto;`), is absolutely positioned, and the
`transform` alone moves and scales it.
`.hero-half__art--cutout-fallback` covers a canvas that cannot be read and falls
back to `object-fit: cover` with `object-position: center bottom`.

**The hexagons.** The wall joints dropped from `opacity: 0.5` to `0.3`. The lit
grid copy in front of the art dropped from `rgb(255 255 255 / 18%)` and
`/ 7%` to `/ 11%` and `/ 4%`, and the floor wash from `6%` to `3.5%`. The wall
fill and the scrim are unchanged.

**No seam.** `.hero-bans__centre` and all of its CSS are gone. The two
`.hero-half` elements tile the full 1920 width, 0-960 and 960-1920, with no
banner between them.

**The edge wash.** `.hero-half__edge` is a new absolutely positioned layer at
`z-index: 4`, over the art and over the honeycomb. The home half paints
`linear-gradient(to right, ...)` from `--team-a-color` and the away half
`linear-gradient(to left, ...)` from `--team-b-color`, each
`color-mix(in srgb, <colour> 46%, transparent)` at the outer edge,
`16%` at 18% and transparent by 38%. The two properties are set on the
`#hero-bans` container with `style.setProperty('--team-a-color', ...)` and
`style.setProperty('--team-b-color', ...)`. The ban-order label no longer takes
the team colour.

`color-mix()` needs Chrome 111 or newer, which is OBS 31 and newer. The
documented floor for this project is OBS 31.0.4, so the wash is safe, but an
older OBS would drop the whole declaration and leave the edge bare.

**The label.** `1ST BAN` / `2ND BAN` became `First ban` / `Second ban` in the
markup and in `updateBanOrder()`, and the CSS `text-transform: uppercase` still
renders them `FIRST BAN` / `SECOND BAN`. The label is neutral -
`color: var(--fgc-ink-on-art)` (`#eef2f8`) - instead of the accent.

**The reveal delay.** `--hero-reveal-delay: 0.8s` on `:root` is read by
`triggerAnimations()`. The home half runs
`heroReveal 0.9s cubic-bezier(0.16, 1, 0.3, 1) var(--hero-reveal-delay) both`,
the away half the same animation at
`calc(var(--hero-reveal-delay) + 0.12s)`, and the two captions
`captionReveal 0.7s cubic-bezier(0.22, 1, 0.36, 1)` at
`calc(var(--hero-reveal-delay) + 0.35s)` and `+ 0.47s`.

**Wire/contract.** Nothing about the payload changed. `--team-a-color` and
`--team-b-color` still come from `teamA.color` and `teamB.color` in the
scoreboard payload, and the cut-out still arrives as `heroTransparent` keyed by
hero name with `heroPortraits` as the fallback.

**Retired values.** `object-fit: contain; object-position: 50% 100%` on the
cut-out image; `.hero-bans__centre` and its gradient; the wall joint
`opacity: 0.5`; the grid tints `18%` and `7%`; the floor wash `6%`; the
`1ST BAN` / `2ND BAN` literals; and `color: var(--fgc-accent)` on
`.hero-half__order`.

### 1.14 CDP-verifiable assertions (cut-out placement, edge wash and reveal delay)

- The document is 1920x1080 and `getComputedStyle(document.body).backgroundColor`
  is `rgba(0, 0, 0, 0)`.
- No `.hero-bans__centre` element exists, and the two `.hero-half` rectangles
  tile `0-960` and `960-1920`.
- Both `.hero-half__art` boxes carry `hero-half__art--cutout`, and both images
  report `naturalWidth` 1920 and `naturalHeight` 1080.
- An alpha-channel scan of a cut-out image drawn into a canvas returns a subject
  box, and the placed image's scaled box fills the half height with its bottom
  on the half's bottom edge.
- The `.hero-half__grid` background resolves to a radial and a linear gradient
  whose first stop is `rgba(255, 255, 255, 0.11)`, and the away half mirrors the
  radial to `at 100% 46%`.
- `getComputedStyle(wall, '::before').opacity` is `0.3`.
- `.hero-half--home .hero-half__edge` background starts
  `linear-gradient(to right` and `.hero-half--away .hero-half__edge` starts
  `linear-gradient(to left`.
- `getComputedStyle(document.querySelector('#hero-bans'))` reports
  `--team-a-color` and `--team-b-color` equal to the two live team colours.
- `#home-order` and `#away-order` `textContent` read `First ban` and
  `Second ban`, compute `text-transform: uppercase`, and colour
  `rgb(238, 242, 248)`.
- `getComputedStyle(document.documentElement)` reports `--hero-reveal-delay` as
  `0.8s`, and the two halves report animation delays of 0.8s and 0.92s.
- `getAnimations()` on a half reports `heroReveal` with an 800ms delay and a
  900ms duration, and after it finishes the opacity is 1 with
  `transform: matrix(1, 0, 0, 1, 0, 0)`.
- The role badge icon loads at 500x500.

---

## 2. map-pool.html

### 2.1 Purpose & wire
Renders the dark map-pool art grid: a header, then one column per game mode, each column containing map cards (image, name bar, chosen-by team logo overlay). Consumes `scoreboard` / `mapPool` via `init` → `mapPool` redirection; reads `mapPoolData[]` (modeName, maps[], modeIcons), `gameModeIcons`. Message types `scoreboard` and `mapPool`.

### 2.2 Surface plan

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.map-pool-header` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (96px Black title) |
| `.mode-header` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface (mode header bar) |
| `.mode-name` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier |
| `.map-image` (placeholder, no imageUrl) | background-color `#2d2d2d` | `var(--fgc-surface-muted)` → `rgb(21, 25, 34)` | placeholder surface |
| `.map-image.chosen::after` | background `rgba(0, 0, 0, 0.3)` | **Replaced 2026-11-22.** The flat scrim became `.map-pick-glow`, a bottom-up accent gradient on its own layer | gradient (picked-map glow) |
| `.map-name` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface (map name bar) |
| `.map-name-text` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier |
| `.empty-pool` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (empty state) |

Placeholder/empty state: `.empty-pool` shows "No maps in pool" in `--fgc-text` on transparent canvas. Placeholder map image (no `imageUrl`) is `--fgc-surface-muted`; a chosen map keeps the greyscale artwork and gains the `.map-pick-glow` gradient.

**Picked-map glow (owner request, 2026-11-22).** The old scrim was a child of the
greyscaled `.map-image`, so the filter drained the accent out of it and it
rendered as a flat grey wash. The glow is now its own layer, `.map-pick-glow`,
sitting above the artwork and below the team logo:

- `linear-gradient(to top, --fgc-pick-glow 0%, --fgc-pick-glow-mid 30%, --fgc-pick-glow-faint 52%, transparent 72%)`.
- The layer covers the artwork only (`bottom: 42px`, the name-bar height).
- `.map-card.picked .map-name` adds `box-shadow: inset 0 2px 0 var(--fgc-accent)` as the rule under the artwork, plus a faint accent wash on the bar.
- The three glow tokens live next to the accent tokens, so the theme system can retune them in one place.

### 2.3 State matrix
- Default: all map cards on `--fgc-surface-muted` placeholder surface when no image; name bar `--fgc-surface`; mode header `--fgc-surface`.
- Chosen/picked: `.map-image.chosen` keeps `filter: grayscale(100%)`; the `.map-pick-glow` layer carries the accent gradient and the `.map-card.picked .map-name` bar carries the accent rule; the team logo overlay sits above the glow (user asset, neutral chrome).
- Empty pool: `.empty-pool` text `--fgc-text`, no error styling.
- Team colours: do not spill into map-pool chrome (neutral only). Chosen-by logo is a user asset with no colour change to the card.

### 2.4 JS helpers
In `createMapCard`, replace the placeholder fallback:
- `background-color: #2d2d2d` → `background-color: var(--fgc-surface-muted)` (resolves `rgb(21, 25, 34)`).
No luminance/contrast function exists in this file; none is required (no dynamic team text here).

### 2.5 Font/face note
`@font-face` count stays exactly 5. Aliases:
- `.map-pool-header`: `'FGC Display Black'` (900), 96px.
- `.mode-name`: `'FGC Display SemiBold'` (600), 20px.
- `.map-name-text`: `'FGC Display SemiBold'` (600), 18px, `tabular-nums` not required (map names are text).

### 2.6 Favicon
`<link rel="icon" href="data:,">` is currently ABSENT. Add it after `<meta name="viewport">`, before `<title>`.

### 2.7 CDP-verifiable assertions
- `getComputedStyle(document.querySelector('.map-pool-header')).color === 'rgb(238, 242, 248)'`.
- `getComputedStyle(document.querySelector('.mode-header')).backgroundColor === 'rgb(11, 13, 18)'`; `.mode-name` color === `rgb(238, 242, 248)`.
- Placeholder `.map-image` background === `rgb(21, 25, 34)`.
- Chosen `.map-pick-glow` background-image contains `linear-gradient` and `255, 122, 26`; the picked `.map-name` box-shadow contains `255, 122, 26`.
- `.map-name` background === `rgb(11, 13, 18)`; `.map-name-text` color === `rgb(238, 242, 248)`.
- `@font-face` literal count === 5.
- Each `.map-column` carries a `columnReveal` animation with its own delay, 0.13s after the previous column.

### 2.8 Retired-value purge map (map-pool.html)
- `#fff` → `--fgc-text` (`.map-pool-header`, `.mode-name`, `.map-name-text`, `.empty-pool`).
- `#090909` → `--fgc-surface` (`.mode-header`, `.map-name`).
- `#2d2d2d` → `--fgc-surface-muted` (`.map-image` placeholder; JS `background-color: #2d2d2d` fallback).
- `rgba(0, 0, 0, 0.3)` → the `.map-pick-glow` accent gradient (replaced 2026-11-22).

---

## 3. map-select.html

### 3.1 Purpose & wire
Renders vertical map-select cards: one active (expanded) slot plus inactive slots, each with image, type/name, chosen-by tag, and score board for completed maps. Consumes `scoreboard`, `gameOverlay`, `mapSelect`; reads `currentMapIndex`, `loserPicks`, `gameModeIcons`, `maps[]` (name, type, scoreA, scoreB, mapImageUrl, completed, chosenByName), `heroBans[]` (firstBanTeam, teamA, teamB) and `heroPortraits` (hero name to portrait URL), `teamA`, `teamB`, `tournamentLogoUrl`. Message types `scoreboard`, `gameOverlay`, `mapSelect`.

### 3.2 Surface plan

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.map-select-title` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (128px Black title) |
| `.map-card` | background `#fff` | `var(--fgc-surface-raised)` → `rgb(17, 21, 29)` | card surface (active + inactive) |
| `.map-card__image--placeholder` | background `linear-gradient(180deg, #1a1a1a 0%, #2d2d2d 100%)` | `var(--fgc-surface-muted)` → `rgb(21, 25, 34)` (solid) | placeholder surface |
| `.map-card__image--completed::after` | background `rgba(0, 0, 0, 0.3)` | `var(--fgc-accent-soft)` → `rgba(255, 122, 26, 0.16)` | token-derived completed scrim |
| `.map-card__text` | background `#fff` | `var(--fgc-surface-raised)` → `rgb(17, 21, 29)` | text panel surface |
| `.map-card__type` | color `#ac46f7` | `var(--fgc-accent)` → `rgb(255, 122, 26)` | accent text (mode) |
| `.map-card__name` | color `#090909` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (map name, now on dark surface) |
| `.map-card__chosen-by` | color `#666` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |
| `.map-card__board` | background `rgba(9, 9, 9, 0.6)` | `rgb(11, 13, 18 / 0.60)` (token-derived from `--fgc-surface`) | semi-transparent score board |
| `.map-card__score`, `.map-card__score-divider` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (tabular nums) |
| `.watermark` | background `#fff` | `var(--fgc-surface-inverse)` → `rgb(238, 242, 248)` | inverse surface (bottom band) |
| `.watermark__text` | color `#090909` | `var(--fgc-text-inverse)` → `rgb(11, 13, 18)` | text on inverse surface |

Placeholder/empty state: cards with no map show `--fgc-surface-muted` image and `TBC` text; no error styling.

### 3.3 State matrix
- Default/inactive: card surface `--fgc-surface-raised`; placeholder image `--fgc-surface-muted`; type `--fgc-accent` only when a real mode exists, else `TBC` in `--fgc-text`; name `--fgc-text`.
- Active/current: same surface treatment; card expands via existing `flex: 1.8` geometry (unchanged); no colour change beyond the active slot's normal treatment (accent already used for type).
- Completed: image gets `--fgc-accent-soft` scrim; score board `rgb(11, 13, 18 / 0.60)`; team logo overlay (user asset).
- Empty/TBC: `--fgc-surface-muted` placeholder; `TBC` in `--fgc-text`; chosen-by hidden.
- Hero bans: a card with bans carries a `.map-card__bans` strip inside the map image; a card without bans carries none.
- Team colours: neutral only in map-select; chosen-by logo is a user asset.

**Ban thumbnails (owner request, 2026-11-22).** The OWCS27 and OWWC27 map
selects put the banned heroes inside the map image rather than in a separate
panel, so the pick and the bans read as one card:

- `.map-card__visual` wraps the map image and the strip, so the strip is anchored to the bottom of the artwork.
- The strip is a sibling of `.map-card__image`, never a child, so a completed map's `filter: grayscale(100%)` cannot drain the colour from the ban portraits.
- `.map-card__ban` is a 58×58 portrait crop; `.map-card__ban-number` is a 24×24 accent diamond (`rotate(45deg)`) with a counter-rotated label, so the ban order reads as a number.
- The order follows `firstBanTeam`: the team that banned first gets ban 1, the other team gets ban 2.
- No wire change: `heroBans` and `heroPortraits` are already part of the scoreboard payload.

### 3.4 JS helpers
No luminance/contrast function exists in this file; none required. The placeholder image branch:
- `background-color: #2d2d2d` (in the gradient) is removed entirely; `.map-card__image--placeholder` becomes solid `var(--fgc-surface-muted)`.

### 3.5 Font/face note
`@font-face` count stays exactly 5. Aliases:
- `.map-select-title`: `'FGC Display Black'` (900), 128px.
- `.map-card__type`: `'FGC Display Medium'` (500), 18px.
- `.map-card__name`: `'FGC Display Medium'` (500), 24px.
- `.map-card__chosen-by`: `'FGC Display'` (400), 14px.
- `.map-card__score`, `.map-card__score-divider`: `'FGC Display Medium'` (500), 48px, `tabular-nums` (score already sets it? the class does not set tabular-nums; add `font-variant-numeric: tabular-nums` to `.map-card__score` — this is a text-treatment clarification, not a geometry change).
- `.watermark__text`: `'FGC Display Medium'` (500), 28px.

### 3.6 Favicon
`<link rel="icon" href="data:,">` is currently ABSENT. Add it after `<meta name="viewport">`, before `<title>`.

### 3.7 CDP-verifiable assertions
- `getComputedStyle(document.querySelector('.map-select-title')).color === 'rgb(238, 242, 248)'`.
- `.map-card` background === `rgb(17, 21, 29)`.
- `.map-card__image--placeholder` background === `rgb(21, 25, 34)`.
- `.map-card__image--completed::after` background === `rgba(255, 122, 26, 0.16)`.
- `.map-card__text` background === `rgb(17, 21, 29)`.
- `.map-card__type` color === `rgb(255, 122, 26)`; `.map-card__name` color === `rgb(238, 242, 248)`.
- `.map-card__chosen-by` color === `rgb(141, 153, 173)`.
- `.map-card__board` background === `rgba(11, 13, 18, 0.6)`.
- `.map-card__score` color === `rgb(238, 242, 248)`.
- `.watermark` background === `rgb(238, 242, 248)`; `.watermark__text` color === `rgb(11, 13, 18)`.
- `@font-face` literal count === 5.
- The `.map-card__bans` strip sits inside `.map-card__visual` and never inside `.map-card__image`.
- The ban portraits compute `filter: none`, so a completed map keeps its colour under the strip.
- The badge transform is a 45° rotation (`matrix` with `b > 0` and `c < 0`) and the label transform is the counter-rotated −45°.

### 3.8 Retired-value purge map (map-select.html)
- `#fff` → `--fgc-text` / `--fgc-surface-raised` / `--fgc-surface-inverse` context (`.map-select-title`, `.map-card`, `.map-card__text`, `.map-card__score`, `.map-card__score-divider`, `.watermark`).
- `#090909` → `--fgc-text` (`.map-card__name`) / `--fgc-text-inverse` (`.watermark__text`).
- `#ac46f7` → `--fgc-accent` (`.map-card__type`).
- `#1a1a1a`, `#2d2d2d` → `--fgc-surface-muted` (`.map-card__image--placeholder` gradient replaced).
- `rgba(0, 0, 0, 0.3)` → `--fgc-accent-soft` (`.map-card__image--completed::after`).
- `#666` → `--fgc-text-muted` (`.map-card__chosen-by`).
- `rgba(9, 9, 9, 0.6)` → `rgb(11, 13, 18 / 0.60)` (`.map-card__board`).

---

## 4. row-casters.html

### 4.1 Purpose & wire
Renders the caster desk row: camera panels (portrait images) plus a shared lower bar with talent name, social handle, separator, and pronouns. Supports single-caster (narrow) and multi-caster (wide) layouts. Consumes `scoreboard` / `gameOverlay` / caster data; reads `castersData[]` (displayName, portraitUrl, socialMedia {platform, handle}, pronouns). Message type `scoreboard`/`gameOverlay` (no dedicated caster message type; piggybacks on existing).

### 4.2 Surface plan

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.talent-image` (placeholder, no portraitUrl) | background-color `#2d2d2d` | `var(--fgc-surface-muted)` → `rgb(21, 25, 34)` | placeholder surface |
| `.talent-text` | background `#fff` | `var(--fgc-surface-raised)` → `rgb(17, 21, 29)` | card text panel |
| `.talent-name` | color `#090909` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (48px Medium) |
| `.social-handle` | color `#ac46f7` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |
| `.separator` | color `#ac46f7` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |
| `.pronouns` | color `#ac46f7` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |
| Inline SVG social icons (Twitter, Twitch, YouTube, Instagram, TikTok) — 5× `fill="#ac46f7"` | `fill="#ac46f7"` | `fill="#8d99ad"` (resolved `--fgc-text-muted`) | icon colour |

Icon-colour justification: social icons are neutral metadata, not system signals. `--fgc-accent` (orange) is reserved for live/active/selected states; using it on every social icon would dilute the signal. `--fgc-text-muted` keeps icons legible but subordinate to the talent name. Resolved hex `#8d99ad` is used because an SVG presentation `fill` attribute cannot consume a CSS custom variable.

Placeholder/empty state: no casters → container renders nothing (no error styling). Missing portrait → `--fgc-surface-muted` placeholder. Missing social/pronouns → those sub-elements are omitted by JS (no empty placeholder styling).

### 4.3 State matrix
- Default/multi-caster: `.talent-text` = `--fgc-surface-raised`; `.talent-name` = `--fgc-text`; handle/separator/pronouns = `--fgc-text-muted`; icons = `#8d99ad`.
- Single-caster: same surface treatment; container narrows to `max-width: 900px` (geometry unchanged).
- Team colours: not applicable (casters are neutral; no team colour spill).
- Missing portrait: `--fgc-surface-muted` placeholder surface, never a broken image.

### 4.4 JS helpers
In `createCasterCard`, replace the placeholder fallback:
- `background-color: #2d2d2d` → `background-color: var(--fgc-surface-muted)` (resolves `rgb(21, 25, 34)`).
No luminance/contrast function exists; none required (caster name is always `--fgc-text` on `--fgc-surface-raised`).

The five `get*Icon()` functions return SVG with `fill="#ac46f7"`; replace each with `fill="#8d99ad"`.

### 4.5 Font/face note
`@font-face` count stays exactly 5. Aliases:
- `.talent-name`: `'FGC Display Medium'` (500), 48px.
- `.social-handle`, `.separator`, `.pronouns`: `'FGC Display Light'` (300), 24px.

### 4.6 Favicon
`<link rel="icon" href="data:,">` is currently ABSENT. Add it after `<meta name="viewport">`, before `<title>`.

### 4.7 CDP-verifiable assertions
- `.talent-image` placeholder background === `rgb(21, 25, 34)`.
- `.talent-text` background === `rgb(17, 21, 29)`.
- `.talent-name` color === `rgb(238, 242, 248)`.
- `.social-handle`, `.separator`, `.pronouns` color === `rgb(141, 153, 173)`.
- Each inline social-icon SVG `path` attribute `fill` === `#8d99ad` (verify via `getAttribute('fill')` on the path element, or computed `fill` === `rgb(141, 153, 173)`).
- `@font-face` literal count === 5.

### 4.8 Retired-value purge map (row-casters.html)
- `#2d2d2d` → `--fgc-surface-muted` (`.talent-image` placeholder; JS fallback).
- `#fff` → `--fgc-surface-raised` (`.talent-text`).
- `#090909` → `--fgc-text` (`.talent-name`).
- `#ac46f7` → `#8d99ad` (`.social-handle`, `.separator`, `.pronouns` color; 5× inline SVG `fill="#ac46f7"`).

### 4.9 Recorded deviation — social icon fill mechanism
The target colour is met, but the mechanism differs from §4.2/§4.7. The five
social icon paths carry **no `fill` attribute**; the muted tier is applied by a
stylesheet rule instead:

```css
/* Social icons are neutral metadata, so they take the muted text tier.
   A stylesheet rule keeps them on the shared token; an SVG presentation
   attribute could not read a custom property. */
.social-icon path { fill: var(--fgc-text-muted); }
```

Reason: a literal `fill="#8d99ad"` on each inline path would hard-code the
value instead of tracking `--fgc-text-muted`, and the spec's own justification
required the shared token. The resolved result is identical.

Verified in a real WebView2 build with the CDP `CSS.getComputedStyleForNode`
domain (`getComputedStyle(path).fill` is not exposed in this Chromium build):
the resolved `fill` was `rgb(141, 153, 173)` for all five icon paths, and the
rule `.social-icon path { fill: var(--fgc-text-muted); }` was present in the
stylesheet. `--fgc-text-muted` resolved to `#8d99ad` on every icon.

---

## 5. team-roster-home.html & team-roster-away.html (shared spec)

### 5.1 Purpose & wire
Renders a team roster: header (logo + name), five core player cards in a row, and substitute cards right-aligned. Two files are byte-identical except `<title>` ("Team Roster - Home" vs "Team Roster - Away") and `const TEAM_SIDE` (`'A'` vs `'B'`). Consumes `scoreboard`, `gameOverlay`, `teamRoster`; reads `teamA`/`teamB`, `teamAPlayers`/`teamBPlayers`, `teamColorsEnabled`, `teamData.color`, `teamData.logoUrl`, `teamData.logoBgColor`, `roleIcons`, `showPlayerPortraits`, player `portraitUrl`/`heroImageUrl`/`role`/`name`/`pronouns`/`position`.

### 5.2 Surface plan (identical for home and away)

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.team-header` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface (team header bar) |
| `.team-logo` | background-color `#eee` | `var(--fgc-surface-inverse)` → `rgb(238, 242, 248)` | logo plate |
| `.team-name` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (72px Black) |
| `.player-card-core` | background `#fff` | `var(--fgc-surface-raised)` → `rgb(17, 21, 29)` | card surface (core, 284×600) |
| `.player-card-core .role-badge` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface (role icon well) |
| `.player-card-core .player-name` | color `#090909` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (36px Medium) |
| `.player-card-core .player-pronouns` | color `#444444` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |
| `.player-card-sub` | background `#fff` | `var(--fgc-surface-raised)` → `rgb(17, 21, 29)` | card surface (substitute) |
| `.player-card-sub .role-badge` | background `#090909` | `var(--fgc-surface)` → `rgb(11, 13, 18)` | surface |
| `.player-card-sub .player-name` | color `#090909` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (24px Medium) |
| `.player-card-sub .player-pronouns` | color `#444444` | `var(--fgc-text-muted)` → `rgb(141, 153, 173)` | muted text |

Placeholder/empty state: no team → `teamName` = "NO TEAM" (`--fgc-text`), cards cleared. Missing logo → logo plate stays `--fgc-surface-inverse` empty; name still `--fgc-text`. Missing portrait/hero image → core card `.hero-image` = `--fgc-surface-muted` (already the existing fallback; keep, just re-tokenize to `var(--fgc-surface-muted)`).

### 5.3 State matrix
- Team colours OFF: `.team-header` = `--fgc-surface`; `.team-name` = `--fgc-text`; logo plate = `--fgc-surface-inverse`; player cards = `--fgc-surface-raised`; names = `--fgc-text`; pronouns = `--fgc-text-muted`.
- Team colours ON: `.team-header` = `teamData.color` (user asset); `.team-name` = computed contrast text (`--fgc-team-a-text`/`--fgc-team-b-text` equivalent via luminance helper); logo plate stays `--fgc-surface-inverse` (logo plates are never team-coloured); player cards stay neutral `--fgc-surface-raised` (roster cards are not team-owned surfaces; team colour appears only on the header per §4.5).
- Core vs substitute: identical surface treatment; core cards are larger (600px) and use role badges; substitutes are shorter rows. Colour tokens identical for both.
- Empty roster: no cards; "NO TEAM" in `--fgc-text`.

### 5.4 JS helpers
Contrast helper (duplicate the pilot's logic in each file since files are standalone):

```
const hex = teamData.color.replace('#', '');
const r = parseInt(hex.substr(0, 2), 16);
const g = parseInt(hex.substr(2, 2), 16);
const b = parseInt(hex.substr(4, 2), 16);
const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
const textColor = luminance > 0.5 ? '#0b0d12' : '#eef2f8';
```

New return values:
- Luminance > 0.5 → `'#0b0d12'` (was `'#090909'`).
- Luminance ≤ 0.5 → `'#eef2f8'` (was `'#ffffff'`).

Applied to `el.teamName.style.color` when team colours are ON; when OFF, `el.teamName.style.color = ''` (reverts to CSS `var(--fgc-text)`).

Placeholder colour fallbacks:
- `el.teamLogo.style.backgroundColor = teamData.logoBgColor || 'var(--fgc-surface-inverse)'` (was `|| '#eee'`) → resolves `rgb(238, 242, 248)`.
- Team-header background fallback: `el.teamHeader.style.backgroundColor = 'var(--fgc-surface)'` (was `'#090909'`) → resolves `rgb(11, 13, 18)`.
- Core-card hero-image fallback: `background-color: var(--fgc-surface-muted)` (was `'#2d2d2d'`) → resolves `rgb(21, 25, 34)`.

### 5.5 Font/face note
`@font-face` count stays exactly 5 in each file. Aliases:
- `.team-name`: `'FGC Display Black'` (900), 72px.
- `.player-card-core .player-name`: `'FGC Display Medium'` (500), 36px.
- `.player-card-core .player-pronouns`: `'FGC Display Medium'` (500), 24px.
- `.player-card-sub .player-name`: `'FGC Display Medium'` (500), 24px.
- `.player-card-sub .player-pronouns`: `'FGC Display Medium'` (500), 18px.

### 5.6 Favicon
`<link rel="icon" href="data:,">` is currently ABSENT from both files. Add it after `<meta name="viewport">`, before `<title>`, in both `team-roster-home.html` and `team-roster-away.html`.

### 5.7 CDP-verifiable assertions (apply to both home and away files)
- `.team-header` background === `rgb(11, 13, 18)` (colours OFF) or `teamData.color` (colours ON).
- `.team-logo` background === `rgb(238, 242, 248)`.
- `.team-name` color === `rgb(238, 242, 248)` (colours OFF); computed contrast (colours ON).
- `.player-card-core` / `.player-card-sub` background === `rgb(17, 21, 29)`.
- `.player-card-core .role-badge` / `.player-card-sub .role-badge` background === `rgb(11, 13, 18)`.
- `.player-name` color === `rgb(238, 242, 248)` (core and sub).
- `.player-pronouns` color === `rgb(141, 153, 173)` (core and sub).
- Core-card `.hero-image` fallback background === `rgb(21, 25, 34)`.
- `@font-face` literal count === 5 in each file.

### 5.8 Retired-value purge map (both files, identical)
- `#090909` → `--fgc-surface` / `--fgc-text` context (`.team-header`, `.role-badge`, `.player-name`; JS `'#090909'` fallback + contrast dark branch).
- `#eee` → `--fgc-surface-inverse` (`.team-logo` background-color; JS `'#eee'` fallback).
- `#fff` → `--fgc-surface-raised` / `--fgc-text` context (`.team-name`, `.player-card-core`, `.player-card-sub`; JS contrast light branch `'#ffffff'`).
- `#444444` → `--fgc-text-muted` (`.player-pronouns`).

### 5.9 Owner-requested geometry change — flexible core cards (2026-11-22)
The frozen-geometry rule above is deliberately broken here, at the owner's
request: "player cards should always fill flexibly to the container width,
instead of maintaining a fixed width (exception for substitutes)".

`.player-card-core` no longer holds `width: 284px; flex-shrink: 0`. It now uses
`flex: 1 1 0; min-width: 0`, and `.core-players` no longer centres itself, so
the cards always fill the 1500px roster width. The card width follows the
roster size: five cards are 284px, three are 486.66px and six are 233.33px.
Previously a sixth card ran 304px off the canvas.

Substitutes keep their fixed 284px width because they are a separate,
right-aligned strip. Card height (600px), padding, the role badge, the portrait
box and the text blocks are unchanged.

---

## 6. timer.html

### 6.1 Purpose & wire
Standalone clock for non-game contexts (starting soon, intermission, lower-third bugs, schedule). One element: `.fgc-timer__value`, 160px, centered or left/right aligned via `data-align`. Consumes `init` (matchTimer) and `matchTimer` messages; reads `hours`, `minutes`, `seconds`, `settings.leadingZeroes`, `settings.showHours`, `settings.alignment`. Message types `init`, `matchTimer`, `show`. This overlay is NOT part of the game overlay (§3 owner decision 3).

### 6.2 Surface plan

| Element selector | Current colour(s) | New token value | Treatment |
|---|---|---|---|
| `.fgc-timer__value` | color `#fff` | `var(--fgc-text)` → `rgb(238, 242, 248)` | text tier (160px Archivo 600) |
| `.fgc-timer__value` text-shadow | `0 2px 12px rgba(0, 0, 0, 0.65)` | KEEP unchanged | legibility shadow over transparent canvas |

No background surface (transparent canvas). No other colour-bearing rules. Alignment via `data-align` left/right/center is unchanged geometry.

### 6.3 State matrix
- Running/paused: same colour treatment; no colour change for state (state is conveyed by the digits themselves, not colour).
- Hidden: `.fgc-timer--hidden` → `display: none !important` (unchanged).
- Team colours: not applicable.

### 6.4 JS helpers
No colour helpers exist in this file; none required. No retired values in JS.

### 6.5 Font/face note
`@font-face` count stays exactly 1 (Archivo 600 only — this is the exception to the 5-face rule; `timer.html` is not in the 5-face static test list). Alias: `.fgc-timer__value` uses `'FGC Display'` (600), 160px, `font-variant-numeric: tabular-nums`. Keep `Arial` fallback in the font stack as-is (it is not a remote asset and is not a "new font").

### 6.6 Favicon
`<link rel="icon" href="data:,">` is ALREADY present (line 6). Confirm it stays; no change needed.

### 6.7 CDP-verifiable assertions
- `getComputedStyle(document.querySelector('.fgc-timer__value')).color === 'rgb(238, 242, 248)'`.
- `.fgc-timer__value` `font-size === '160px'`, `font-weight === '600'`, `font-family` contains `FGC Display`, `font-variant-numeric === 'tabular-nums'`.
- `.fgc-timer__value` `text-shadow === '0px 2px 12px rgba(0, 0, 0, 0.65)'` (unchanged).
- `html`/`body` `background-color === 'rgba(0, 0, 0, 0)'` (transparent).
- `@font-face` literal count === 1.

### 6.8 Retired-value purge map (timer.html)
- `#fff` → `--fgc-text` (`.fgc-timer__value` color).
- `rgba(0, 0, 0, 0.65)` is NOT retired (kept per the timer special note).

---

## 7. Cross-file rules & geometry proposals

### Geometry proposals (owner approval required)
None. This spec changes surface, colour, text tier and state treatment only; no box, padding, font-size, gap, radius, or position is moved in any file. If the owner later wants layout changes (e.g., adding `font-variant-numeric: tabular-nums` to `.map-card__score` in map-select, noted in §3.5 as a text-treatment clarification), they must be proposed here and approved before implementation.

### Favicon summary
- Added to: `hero-bans.html`, `map-pool.html`, `map-select.html`, `row-casters.html`, `team-roster-home.html`, `team-roster-away.html`.
- Already present (unchanged): `timer.html`.

### @font-face count summary
- 5 faces (unchanged): `hero-bans.html`, `map-pool.html`, `map-select.html`, `row-casters.html`, `team-roster-home.html`, `team-roster-away.html`.
- 1 face (unchanged): `timer.html`.

### Retired values — final check
After the refresh, none of the following may appear in any in-scope file (CSS, inline SVG `fill`, or JS string literal): `#fff`, `#ffffff`, `#090909`, `#151515`, `#eeeeee`, `#eee`, `#ac46f7`, `#444444`, `#2d2d2d`, `#1a1a1a`, `#666`, `rgba(172, 70, 247, ...)`, `rgba(9, 9, 9, 0.6)`, `rgba(0, 0, 0, 0.3)`. Exception: `rgba(0, 0, 0, 0.65)` remains only in `timer.html`.

## 8. game-overlay.html (owner review, 2026-11-22)

The owner reviewed the game overlay and asked for four changes. This section
records them; it is the first spec section for `game-overlay.html`, because the
file was already in the Night Broadcast token style before the review.

### 8.1 Outline rings removed

The three hairline rings are gone:

| Selector | Before | After |
|---|---|---|
| `.team-bar` | `box-shadow: inset 0 0 0 1px var(--fgc-line);` | `box-shadow: 0 6px 22px rgb(0 0 0 / 38%);` |
| `.top-bar` | `box-shadow: inset 0 0 0 1px var(--fgc-line);` | `box-shadow: 0 4px 16px rgb(0 0 0 / 32%);` |
| `.match-bug` | `box-shadow: inset 0 0 0 1px var(--fgc-line);` | `box-shadow: 0 4px 16px rgb(0 0 0 / 32%);` |

### 8.2 Bar order and alignment

The DOM order is unchanged; the visual order comes from the CSS `order`
property, so a third-party override of the DOM still works.

| Bar | Visual order |
|---|---|
| Home | Logo 1, Name 2, Ban 3, Score 4, Side 5 |
| Away | Side 1, Score 2, Ban 3, Name 4, Logo 5 |
| Home, swapped | the away order |
| Away, swapped | the home order |

The team logo therefore sits on the outer end of each bar, the ban block sits
next to the score, and the name hugs the logo. The name alignment flipped with
the order: home is `justify-content: flex-start; text-align: left`, away is
`justify-content: flex-end; text-align: right`, and the `.swapped` variants
invert those.

### 8.3 Team abbreviations

A new persisted display setting, `settings.display.teamAbbreviations`,
defaults to `false`. It reaches the overlay as `teamAbbreviations` in the
scoreboard payload, next to `teamColorsEnabled`. The overlay keeps the full
name when the field is absent or `false`, and shows the team's short `tag`
when it is `true`. The switch lives in Match Controller → Config → Overlay
appearance.

### 8.4 Gradients and background textures

The file never had gradients or background textures, and the house style forbids
"no full opaque panels, no large gradients, no centre-frame decoration" and
"no heavy gradients, no oversized glows". The review therefore resolved to
keeping the panels flat and opaque, with the removed rings replaced by a soft
drop shadow. No gradient or texture was added.

### 8.5 CDP-verifiable assertions

- No `inset 0 0 0 1px var(--fgc-line)` remains in the file.
- The bars compute to `rgba(0, 0, 0, 0.38) 0px 6px 22px 0px` and the top bar
  and bug to `rgba(0, 0, 0, 0.32) 0px 4px 16px 0px`.
- Sorting each bar's visible children by x yields the order in §8.2.
- The logo is the outermost block on both bars.
- The ban block is directly adjacent to the score on both bars.
- The name's computed `text-align` is `left` on the home bar and `right` on the
  away bar.
- With `teamAbbreviations` on, the rendered name equals the team's `tag`.

## 9. Theme system (owner request, 2026-11-22)

### 9.1 Model

A theme is a set of CSS custom properties, not a stylesheet. The overlay
server only serves `/overlays/{file}`, `/assets/fonts/{name}` and image
assets, so an imported `.css` could never reach a page. Instead the app sends
a `theme` message:

```json
{ "type": "theme", "data": { "preset": "light", "tokens": { "--fgc-surface": "#f4f6fb" } } }
```

`tokens` is the **complete** set of properties to override. An overlay keeps
the list of properties it applied and removes any that the next theme does not
list, so a theme with no tokens restores the stylesheet defaults.

### 9.2 Where the values live

| Set | Lives in | Notes |
|---|---|---|
| Night Broadcast | Each overlay's own `:root` block | The single source of truth for the dark theme; an overlay with no `theme` message still renders correctly |
| Light | `fgc_protocol::LIGHT_THEME_TOKENS` | 18 colour overrides; spacing, radii and durations are never themed |
| Imported | `settings.display.themeTokens` | Layered over the selected preset |

### 9.3 Applied tokens

`--fgc-surface`, `--fgc-surface-raised`, `--fgc-surface-inverse`,
`--fgc-surface-muted`, `--fgc-line`, `--fgc-line-strong`,
`--fgc-line-on-inverse`, `--fgc-text`, `--fgc-text-muted`, `--fgc-text-faint`,
`--fgc-text-inverse`, `--fgc-accent`, `--fgc-accent-strong`,
`--fgc-accent-soft`, `--fgc-on-accent`, `--fgc-success`, `--fgc-warning` and
`--fgc-danger`.

A theme may only override names that the overlays declare. The static test
`the_light_theme_only_names_tokens_the_overlays_declare` guards that, so a new
token cannot drift away from the stylesheets.

### 9.4 Overlay contract

Every bundled overlay carries the same helper, before its message handler:

```js
let appliedThemeTokens = [];

function applyTheme(payload) {
  const tokens = payload && typeof payload === 'object' && payload.tokens && typeof payload.tokens === 'object' ? payload.tokens : {};
  const root = document.documentElement;
  appliedThemeTokens.forEach((name) => {
    if (!Object.prototype.hasOwnProperty.call(tokens, name)) root.style.removeProperty(name);
  });
  appliedThemeTokens = Object.keys(tokens);
  appliedThemeTokens.forEach((name) => {
    root.style.setProperty(name, String(tokens[name]));
  });
}
```

The message handler applies `data.theme` for a `theme` frame and
`data.theme` for an `init` frame, then returns.

### 9.5 CDP-verifiable assertions

- The document element carries the theme's custom properties as inline styles
  while a theme is active, and carries none after switching back.
- A themed element's computed colour matches the theme's value, for example
  `rgb(244, 246, 251)` for `--fgc-surface` in the Light theme.
- `--fgc-surface-inverse` inverts between the themes, which proves the panels
  were repainted rather than merely restyled.
- The `theme` key is present in `init` and in `/state`.
- The saved `app.json` carries `settings.display.theme`.

## 10. Type scale (owner review, 2026-11-22)

The last item of the owner's overlay review was a font-weight pass. The scope
chosen was a consistency pass: one type scale, every overlay aligned to it,
and the genuine mismatches fixed. Sizes were not changed.

### 10.1 The rule

**The alias family carries the weight, and a rule never declares a
`font-weight` of its own.**

| Tier | Weight | Alias |
|---|---|---|
| Display | 900 | `FGC Display Black` |
| Strong | 600 | `FGC Display SemiBold` |
| Body | 500 | `FGC Display Medium` |
| Secondary | 400 | `FGC Display` |
| Quiet | 300 | `FGC Display Light` |

### 10.2 Roles

| Role | Tier | Where |
|---|---|---|
| The biggest headline on a screen | Display | map pool header, map select title, roster team name, hero bans hero name |
| A score, a count, a map name | Strong | game overlay bar score and title, map select name, score and score divider, map pool map name, timer value |
| A person's or team's name, any label | Body | game overlay bar name and logo placeholder, subtitle, format label and map number, hero bans ban order, map select type label, roster and talent names, social roles, watermark text |
| Small supporting text | Secondary | map select chosen-by label |
| Handles, pronouns, separators | Quiet | social handle, separator, pronouns, roster pronouns |

### 10.3 Why the rule exists

A rule that names the `FGC Display` family and asks for weight 500 gets
nothing: the family only ships the 400 face, so the weight is dropped and the
text renders at Regular. That was true of the game overlay's bar name, bar
score, title, subtitle, map number and format label, all of which inherited
`body { font-family: 'FGC Display' }`. The timer overlay had the same problem
inverted: its `@font-face` declared the regular alias at weight 600 and so
hijacked the alias every other overlay used for the 400 face. It now declares
`'FGC Display SemiBold'`.

### 10.4 The guards

Four static tests in `crates/server/tests/overlays.rs` keep the scale honest:

- `every_overlay_uses_the_shared_type_scale` - no `font-weight` outside an
  `@font-face`, every declared face is a tier and loads the matching Archivo
  file, and every family a rule names is a tier the file declares.
  `auto.html` is special-cased: it declares no face of its own.
- `the_match_overlays_all_ship_the_five_display_faces` - the nine match
  overlays declare all five faces. `auto.html` and `timer.html` are excluded.
- `the_timer_overlay_uses_the_semi_bold_alias` - the timer loads the SemiBold
  face under the shared alias.
- `the_type_scale_gives_each_role_one_weight` - the drift guard: scores are
  SemiBold in map select and the game overlay; map names are SemiBold in map
  pool and map select; the mode label is Medium in map pool and map select;
  pronouns are Light in the two roster files and the three talent rows; names
  are Medium in the game overlay and the roster; the hero bans hero name is
  Display in the hero bans overlay.

### 10.5 CDP-verifiable assertions

- `CSS.getPlatformFontsForNode` reports the platform font a node painted with.
  WebView2 reports the font file's family and weight, so all five bundled
  faces arrive as `Archivo SemiBold` with a weight suffix: `Light` is 300,
  `Medium` is 500, `SemiBold` is 600 and `Black` is 900.
- Every text node paints the face its tier calls for.
- Every computed `font-weight` is `400` normal.

## 11. background.html (owner request, 2026-11-23)

The owner asked for an animated background in HTML and CSS: "maybe you can help
me make an animated background using html and css? But it would probably be a
separate overlay as well as built into the existing ones." It ships first as a
standalone **persistent Browser Source** that sits beneath the scene overlays.
The nine scene overlays replace one another; the background stays on screen for
the whole broadcast, so it is a source of its own and is deliberately absent
from the auto scene switcher and its number hotkeys.

The page paints no text and loads no fonts, and it is asset-free: the only
network requests are the document, the WebSocket and the inline SVG mask data
URL. It is **not** a transparent wash. `html`, `body` and `.background` all
paint a solid, opaque plate from `var(--fgc-surface)`, so the overlay is a real
backdrop and a `theme` message repaints the whole frame.

### 11.1 Purpose & wire

A 1920x1080 opaque plate built from a soft ambient glow and two drifting copies
of the product's hexagon lattice. It is the backdrop beneath everything else
rather than a scene in its own right, and it paints the active theme's surface
colour, so it reads as part of the broadcast rather than a wash laid over it.

It carries the same WebSocket client as the other overlays and consumes
`init`, `theme`, `scoreboard`, `gameOverlay`, `heroBans` and `show`:

- `theme` (and an `init` carrying `theme`) runs `applyTheme()`, which applies
  the token set and removes any property the new set omits. Because the plate
  is painted from `--fgc-surface`, a theme message repaints the whole backdrop,
  not just the washes.
- `scoreboard`, `gameOverlay`, `heroBans` and an `init` carrying `scoreboard`
  feed `updateTeamColour()`, which writes `teamA.color` and `teamB.color` to
  `--team-a-color` / `--team-b-color` on `#background`, and removes them when a
  colour is absent so a later match cannot inherit an earlier wash.
- `show` toggles `.background` between `block` and `none` and toggles
  `background-hidden` on `<html>`. The rule turns the plate transparent along
  with the artwork, so a hidden source leaves no solid colour behind.
- The socket target is `location.host`, with `?host=` and `?port=` overrides,
  matching the rest of the overlays.

### 11.2 Surface plan

| Element selector | Token value | Treatment |
|---|---|---|
| `html`, `body`, `.background` | `background: var(--fgc-surface)` on the root and body, `background-color: var(--fgc-surface)` on `.background` | the solid plate: Night Broadcast `#0b0d12` → `rgb(11, 13, 18)`, Light `#f4f6fb` → `rgb(244, 246, 251)` |
| `.background` | 1920x1080, `pointer-events: none`, `aria-hidden="true"` | the frame over the plate |
| `.background__glow` | `inset: -12%`, two radial gradients at `4% 54%` and `96% 38%`, `--background-a` at 14% and `--background-b` at 12% | the ambient wash |
| `.background__lattice--ambient` | `background-color: var(--fgc-line-strong)`, `opacity: 0.13`, `z-index: 1` | the quiet honeycomb |
| `.background__lattice--lit` | two radial gradients weighted to `-6% 52%` and `106% 38%`, `opacity: 0.68`, `z-index: 2` | the lit honeycomb |
| `.background__lattice` | the shared hexagon SVG `mask-image`, `mask-size: 180px 322px`, `inset: -180px -220px` | the drifting layer, overscanned so no edge is ever exposed |
| `html.background-hidden`, `html.background-hidden body` | `background: transparent` | the hide rule, so a hidden source takes the plate with it |

The layer aliases are `--background-a: var(--fgc-text-muted)` (`#8d99ad`) and
`--background-b: var(--fgc-line-strong)` (`#3a4356`). Under `.tone-team` they
become `var(--team-a-color, var(--fgc-text-muted))` and
`var(--team-b-color, var(--fgc-line-strong))`, so a missing team state resolves
to the same quiet greys. The aliases live on `.background`, which keeps team
colours from colliding with the root theme overrides.

The lit lattice is weighted to the outer edges, which leaves the centre of the
frame comparatively plain for a game feed, a desktop or another graphic.

### 11.3 Motion design

Three CSS animations, all `ease-in-out` and `infinite`, and all on the
compositor:

| Animation | Layer | Duration | What changes |
|---|---|---|---|
| `glowBreathe` | `.background__glow` | 84s | `opacity` 0.46 to 0.72 and `scale(1)` to `scale(1.045)` |
| `latticeDriftForward` | `.background__lattice--ambient` | 88s | `translate3d(-48px, -28px, 0)` to `translate3d(48px, 28px, 0)` and back |
| `latticeDriftReverse` | `.background__lattice--lit` | 72s | `translate3d(64px, -36px, 0)` to `translate3d(-64px, 36px, 0)` and back |

Only `transform` and `opacity` appear in the keyframes; nothing paint-heavy is
animated. The file runs no `requestAnimationFrame` and no per-frame JavaScript.
Both drift paths are closed, so they reverse without a loop jump, and the
stylesheet notes that even the fastest movement stays below 0.08 px/frame at
60 fps. The two lattices start at the 0% keyframe values, which is why a fresh
load measures `matrix(1, 0, 0, 1, -48, -28)` for the ambient layer and
`matrix(1, 0, 0, 1, 64, -36)` for the lit layer.

### 11.4 URL variants and reduced motion

OBS preserves the query string on a Browser Source URL, so the variants ship as
parameters instead of extra bundled pages:

- `?motion=still` adds `motion-still` to `<html>`. `.motion-still` sets
  `animation: none` on the glow and both lattices, leaving a composed first
  frame. Any other `motion` value, and no value at all, leaves the drift
  running; `?motion=drift` is not a separate mode.
- `?tone=team` adds `tone-team` to `<html>`, switching the two aliases to the
  live team colours. Without it the background stays neutral, whatever the
  payload says.
- `@media (prefers-reduced-motion: reduce)` sets `animation: none` on both
  layers, independent of the query string, so the OS accessibility preference
  wins.
- `--fgc-surface` owns the plate. The inlined Night Broadcast block sets
  `#0b0d12`, and the Light theme's `LIGHT_THEME_TOKENS` sets `#f4f6fb`, so the
  backdrop follows the active theme. `?tone=team` recolours only the two washes,
  never the plate.
- `?host=` and `?port=` retarget the WebSocket for third-party pages.

The query string is read once at load, so changing a variant needs a reload.

### 11.5 CDP-verifiable assertions

- `document.title` is `Animated Background` and
  `getComputedStyle(document.body).backgroundColor` is `rgb(11, 13, 18)`.
- `.background` measures 1920x1080 and carries `aria-hidden="true"`.
- The computed `background-color` of `html`, `body` and `.background` is
  `rgb(11, 13, 18)` under Night Broadcast, and all three are opaque.
- A `theme` message carrying `--fgc-surface: #f4f6fb` repaints `html`, `body`
  and `.background` to `rgb(244, 246, 251)`; removing the override restores
  `rgb(11, 13, 18)`.
- Exactly one `.background__glow`, one `.background__lattice--ambient` and one
  `.background__lattice--lit` exist.
- `getComputedStyle` reports `opacity: 0.13` on the ambient lattice and `0.68`
  on the lit lattice, and the glow starts at `0.46`.
- On load the ambient lattice computes `transform: matrix(1, 0, 0, 1, -48, -28)`
  and the lit lattice `matrix(1, 0, 0, 1, 64, -36)`.
- `getAnimations()` reports `glowBreathe` at 84000ms, `latticeDriftForward` at
  88000ms and `latticeDriftReverse` at 72000ms. `getTiming().iterations` reads
  `null`, which is the JSON form of `Infinity` and therefore an infinite loop,
  and `getTiming().easing` reads `linear`, because the `ease-in-out` easing is
  declared in the animation shorthand and lands on the keyframes rather than on
  the effect timing.
- Both lattices compute `mask-size: 180px 322px`.
- With `?motion=still`, `<html>` carries `motion-still` and both layers compute
  `animation-name: none`.
- With `?tone=team`, `<html>` carries `tone-team`, the layer aliases resolve to
  the two team colours and the plate stays `rgb(11, 13, 18)`; without it they
  resolve to `#8d99ad` and `#3a4356`.
- With a `show` message of `visible: false`, `<html>` carries
  `background-hidden`, `.background` computes `display: none` and the body
  computes `rgba(0, 0, 0, 0)`; a `visible: true` message restores all three.
- With emulated reduced motion, both layers compute `animation-name: none`.
- The page loads no font, image or external file: the requests are the
  document, the WebSocket and the inline SVG mask data URL, and the console is
  empty.

## 12. Canonical FX block and the built-in lattice (owner decision, 2026-11-23)

The owner asked for the animated background as a separate overlay "as well as
built into the existing ones", then narrowed the built-in part on 2026-11-23:
"Note: there should be no background overlay attached to the timer or the game
overlay". The built-in treatment is therefore a **transparent lattice layer**,
not the opaque plate from §11. The plate belongs only to the standalone
`background.html`, which sits below the scenes in OBS. This section covers the
transparent layer that can sit over a scene without changing its geometry,
colours or text.

The layer ships in eight scene overlays: `hero-bans.html`, `map-pool.html`,
`map-select.html`, `row-casters.html`, `row-hosts.html`, `row-interviews.html`,
`team-roster-home.html` and `team-roster-away.html`. It does not ship in
`timer.html` or `game-overlay.html`, by the owner's decision. It also does not
ship in `auto.html`, whose previews will load `?fx=off`, or in
`background.html`, which already has its own richer three-layer motion.

### 12.1 Purpose & wire

Each carrier gets one `div.fgc-fx[aria-hidden="true"]` as the first child of
`<body>`, before its existing root. The layer adds no message handling, no
network request and no state of its own. A short inline script reads the `fx`
parameter once at load and writes `data-fx` to `<html>`. The CSS then hides or
shows the layer through that attribute.

Server injection of the document-level `data-fx` attribute remains **planned,
not shipped**. The reserved hook is still there: when the server eventually
injects `data-fx="off"`, the layer will default off unless an explicit
`?fx=on` in the Browser Source URL overrides it. The application now has a UI
control for the separate background mode described in §13, and that control now
broadcasts a cached `background` section to connected sources as well as
rewriting the generated Browser Source URLs. It changes only `data-bg`; it does
not inject `data-fx` into a connected page.

### 12.2 Surface plan

| Element selector | Token value | Treatment |
|---|---|---|
| `:root` | `--fgc-hex-mask` holds the shared hexagon SVG data URL | the one source of truth for the mask |
| `.fgc-fx` | `position: absolute`, `inset: -360px`, `z-index: 0`, `pointer-events: none` | the overscanned, non-interactive layer behind the content |
| `.fgc-fx` | `background-color: var(--fgc-line-strong)`, `opacity: 0.16` | a uniform wash, so a repeat cannot reveal a moving gradient |
| `.fgc-fx` | `-webkit-mask-image` / `mask-image`, `mask-size: 180px 322px`, `mask-repeat: repeat`, `mask-position: center` | the shared hexagon lattice at the product's tile size |
| `.fgc-fx` | `transform: translate3d(0, -322px, 0)`, `animation: fgcCanonicalFxDrift 72s linear infinite`, `will-change: transform` | the only animated layer, moved on the compositor |
| `.overlay` | `z-index: 1` | lifts the existing content above the new sibling with no geometry change |
| `html[data-fx="off"] .fgc-fx` | `display: none` | the explicit off state |
| `@media (prefers-reduced-motion: reduce)` | `animation: none` on `.fgc-fx` | stops motion but keeps the static lattice |

The SVG namespace inside the data URL is escaped as
`http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg`. `crates/server/tests/timer_overlay.rs`
forbids the literal `http://` or `https://` in an overlay; the escaped form is a
normal data URL and renders the same mask. Only the canonical block uses the
escaped form; existing inline `<svg>` markup outside the sentinels is untouched.

The block is delimited by `<!-- === FGC CANONICAL FX START === -->` and
`<!-- === FGC CANONICAL FX END === -->`. The comments are part of the contract:
the Rust test extracts exactly what lies between them.

### 12.3 Motion design and the seam proof

The keyframes travel exactly one mask tile:

```css
@keyframes fgcCanonicalFxDrift {
  from { transform: translate3d(0, -322px, 0); }
  to { transform: translate3d(180px, 0, 0); }
}
```

The difference between the two states is `(180px, 322px)`, precisely the
`180px 322px` mask repeat unit. When the animation loops back to its start,
each hexagon occupies the previous position of its neighbour, so the frame is
identical and there is no jump. The `inset: -360px` overscan is larger than one
tile on every side, so the moving layer's edge never enters the 1920x1080
viewport. Overscan hides an edge; exact tile travel is what makes the loop
seamless.

Only `transform` and `opacity` are used. There is no `background-position`,
`filter`, `width`, `height`, `box-shadow`, `requestAnimationFrame` or per-frame
JavaScript. `will-change: transform` is set on `.fgc-fx` alone. The 72s cycle is
inside the council's 40s to 90s band and is deliberately slower than a viewer
can track.

### 12.4 URL variants and scope

- `?fx=off` sets `document.documentElement.dataset.fx = 'off'`; the computed
  `display` of `.fgc-fx` becomes `none` and no animation is reported.
- `?fx=on` forces the layer on even if the document element was already marked
  off.
- With no `fx` parameter, the layer is on unless the document element already
  carries `data-fx="off"`. That is the app-level hook.
- `@media (prefers-reduced-motion: reduce)` sets `animation: none`. The layer is
  still painted and the static lattice remains, so the composition does not
  collapse.
- The `fx` query string is read once at load, so an OBS source refresh is needed
  after changing it. The separate `bg` mode is seeded from the URL in the same
  way, but a cached `background` section can now change `data-bg` on a connected
  page without a refresh; see §13.

`timer.html` and `game-overlay.html` carry no sentinel block, no `.fgc-fx`
element and no `fx` script. Their bodies stay transparent and their existing
roots are unchanged. A future change that adds the block to either file
reverses an explicit owner decision and must be recorded in `docs/decisions.md`
first.

### 12.5 Byte-equality assertion

`crates/server/tests/overlays.rs` carries
`every_overlay_carries_the_same_fx_block`. It reads the eight carrier files,
extracts the text between the two sentinels and compares every extraction with
the first one. It asserts that the array has eight entries, so excluding a
carrier is a deliberate edit.

The test also guards the mechanism rather than only the equality: the shared
mask token, `mask-size: 180px 322px`, `inset: -360px`, `will-change: transform`,
the absence of `background-position` and `requestAnimationFrame`, the
`html[data-fx="off"] .fgc-fx` rule, the two accepted `fx` parameter values, the
reduced-motion media query and its `animation: none`. A copy that drifts from
the canonical block fails even if all copies drift together.

This is a source-text test and is known to be fragile against unrelated markup
edits. That is the accepted cost of inlining a shared layer without a bundler.
When it breaks for an unrelated reason, narrow the assertion; do not remove the
byte-equality check.

### 12.6 CDP-verifiable assertions

- On `hero-bans.html?fx=on`, exactly one `.fgc-fx` exists and computes
  `display: block`, `position: absolute`, `z-index: 0`, `pointer-events: none`
  and an inset of `-360px` on all four sides.
- Its computed `mask-size` is `180px 322px`, `mask-repeat` is `repeat`,
  `background-color` is `rgb(58, 67, 86)` (`--fgc-line-strong`) and `opacity` is
  `0.16`.
- `getAnimations()` reports one `fgcCanonicalFxDrift` at 72000ms. As with §11.5,
  `getTiming().iterations` reads `null` in JSON, which is the infinite loop, and
  `getTiming().easing` reads `linear` for the `linear` shorthand used here.
- `document.documentElement.dataset.fx` reads `on` with `?fx=on`, and the existing
  `.overlay` root computes `z-index: 1`.
- With `?fx=off`, `dataset.fx` reads `off`, `.fgc-fx` computes `display: none`
  and `getAnimations()` is empty for that element.
- With no parameter, `dataset.fx` reads `on` unless the document element was
  seeded with `data-fx="off"`.
- `matchMedia('(prefers-reduced-motion: reduce)').matches` is false in the normal
  test browser; the reduced-motion branch is guarded by the source-text test,
  not claimed as browser-emulated for A74.
- The overlay body stays `rgba(0, 0, 0, 0)` and the document stays 1920x1080.
  No external request, failed response or console error is introduced.
- `timer.html` and `game-overlay.html` contain neither the sentinel comments nor
  `.fgc-fx`, and their bodies remain transparent.

A74 in [`docs/manual-qa.md`](manual-qa.md) and
[`docs/manual-qa-runbook.md`](manual-qa-runbook.md) records the browser evidence
and the explicit scope of what was verified.

## 13. Background mode toggle (2026-11-23)

### 13.1 Purpose & wire

The owner observed that only `background.html` painted an opaque plate and
asked for a toggle that turns background transparency on or off, "including
removing the hexagons". A75 implemented the first reading literally: opaque
hid the lattice. The owner then clarified the intended identity rule:
opaque mode must still show the hexagons. A77 supersedes A75 and A76 on this
point. The two modes are now explicit:

- **Transparent** is the default for the eight scene overlays that carry the
  canonical FX block. Their bodies stay `rgba(0, 0, 0, 0)` and the shared
  hexagon lattice is visible.
- **Opaque** paints a solid plate from `var(--fgc-surface)` and keeps the same
  drifting hexagon lattice on top of it. It is the same theme colour used by
  the standalone background, but it is a sibling layer inside each scene
  overlay rather than a second Browser Source. The plate sits at `z-index: 0`
  and the lattice layer remains above it.
- `background.html` keeps opaque as its own default. Its `?bg=transparent`
  variant removes the plate while leaving the glow and both drifting lattices
  in place, so a user can preview the composite either way.

`BACKGROUND_MODE_FILES` in `crates/app/src/server.rs` names the ten files that
understand the mode: `auto.html`, `background.html` and the eight FX carriers.
`overlay_url_with_background(base_url, file, opaque)` appends `?bg=opaque` or
`?bg=transparent` only to those ten. `timer.html` and `game-overlay.html` are
deliberately absent; the owner's exclusion from A74 still holds, and they
receive no background mode parameter.

The app's Overlays view holds a session-only `background_opaque` signal. The
`Background` key value reads `Opaque` or `Transparent`, and a `Switch` inside a
`ToggleRow` is labelled `Opaque background`. Its hint explains that opaque
paints a solid theme colour under the lattice and that connected Browser
Sources switch straight away. It is disabled until the overlay server is
running. Changing the switch does two things. It rewrites the Browser Source
URLs shown in the app, so a source opened later starts in the selected mode. It
also broadcasts a cached `background` section over the overlay WebSocket. Every
connected source that carries the mode handler changes `data-bg` straight away.
The cached section also arrives inside the keyed init frame, so an OBS source
refresh restores the app-selected mode instead of falling back to the URL
default. The live frame is `{"type":"background","data":{"opaque":true}}` for
opaque mode and `false` for transparent mode. The init frame is
`{"type":"init","data":{"background":{"opaque":true}}}`, or `false` for
transparent mode. A77 added the init-frame parser after the owner reported that
the toggle disappeared on refresh. The state is not persisted to `app.json` and
is not dirty state. Server injection of the separate `data-fx` hook remains
unbuilt.

`auto.html` forwards the mode from its own URL to every scene iframe. It copies
`bg` through the same normalisation as the scene overlays, so the auto Browser
Source can drive the whole scene set from one URL. Timer and game overlay
ignore the harmless parameter.

### 13.2 Surface plan

| Element selector | Token value | Treatment |
|---|---|---|
| `.fgc-bg` | `position: absolute`, `inset: 0`, `z-index: 0`, `pointer-events: none` | a full-frame sibling behind the overlay content |
| `.fgc-bg` | `display: none`, `background-color: var(--fgc-surface)` | hidden in transparent mode, painted in opaque mode |
| `html[data-bg="opaque"] .fgc-bg` | `display: block` | turns the solid plate on |
| `:root` | `--fgc-surface` | the one theme token for the plate, `#0b0d12` under Night Broadcast and `#f4f6fb` under Light |
| `html, body` | `width: 100%; height: 100%; margin: 0; overflow: hidden` | the early document guard from A78 that prevents transient scrollbars during load |
| `html[data-bg="transparent"] .background` | `background-color: transparent` | the standalone page's plate-off variant |
| `html[data-bg="transparent"], html[data-bg="transparent"] body` | `background: transparent` | removes the standalone page's document plate too |

The new selector lives inside the same sentinel comments as the canonical FX
block, so `every_overlay_carries_the_same_fx_block` now compares the plate
declarations, the remaining `data-bg` rule and the mode script as well as the
original lattice rules. The test also asserts that the sentinelled block does
not contain `html[data-bg="opaque"] .fgc-fx`, so the lattice cannot be hidden
again by a copied rule. Each carrier has exactly one `.fgc-bg` and one `.fgc-fx`
sibling before the overlay root. The sentinelled script also defines
`window.fgcUpdateBackground(data)`, which reads `payload.background.opaque`
from the init frame or `data.data.opaque` from a live frame (or a top-level
`opaque`) and writes `data-bg`; each carrier's `updateOverlay` calls that helper
for every inbound frame. `background.html` has the equivalent
`data.type === 'background' || (data.type === 'init' && d.background)` branch in
its own `updateOverlay`. A test,
`background_mode_is_absent_from_sources_without_a_background`, asserts that
`timer.html` and `game-overlay.html` contain neither `data-bg` nor `fgc-bg`.
`every_overlay_has_an_early_document_overflow_guard` asserts that all twelve
overlays declare the A78 guard before any `.fgc-fx` rule or iframe.

`background_html_supports_the_transparent_variant` checks the standalone page's
transparent rules, and `auto_overlay_forwards_the_background_mode_to_its_scenes`
checks the iframe parameter forwarding. The byte-equality extraction still
starts and ends at `<!-- === FGC CANONICAL FX START === -->` and
`<!-- === FGC CANONICAL FX END === -->`; adding the plate inside those sentinels
is what keeps the two layers from drifting apart.

### 13.3 URL variants

The inline script reads `bg` from `new URLSearchParams(location.search)` in the
eight scene carriers and in `background.html`:

- `?bg=opaque` and its alias `?bg=off` select the solid plate with the hexagons
  still visible over it.
- `?bg=transparent` and its alias `?bg=on` select the transparent lattice.
- With no `bg` parameter, a scene overlay stays transparent unless its document
  element was already seeded with `data-bg="opaque"`.
- `background.html` defaults to opaque unless a parameter says otherwise.

The `fx` parameter is independent. Opaque paints the plate but does not rewrite
or clear `data-fx`. The query string is read once when the document loads and
seeds the initial mode, but the app broadcasts a `background` section when the
operator changes the switch. The handler in every modes-aware overlay overwrites
`data-bg` on that message, so connected sources change without an OBS refresh.
A newly opened source starts from its URL and then receives the cached section
inside the init frame, which keeps it aligned with the app even after a Browser
Source refresh. A77 fixed the handler, which previously only recognised the
live `background` message and therefore let a refreshed source fall back to its
URL default. §12.1 still reserves `data-fx` as a separate, unbuilt injection
hook.

### 13.4 CDP-verifiable assertions

On `http://127.0.0.1:3001/overlays/hero-bans.html?bg=opaque`, measured in a real
Chromium tab:

- `document.documentElement.dataset.bg` reads `opaque` and `dataset.fx` still
  reads `on`.
- One `.fgc-bg` computes `display: block`, `background-color: rgb(11, 13, 18)`
  under Night Broadcast and `inset: 0px`.
- The single `.fgc-fx` computes `display: block` with
  `mask-size: 180px 322px` and `opacity: 0.16`; `getAnimations()` reports
  `fgcCanonicalFxDrift`. A77 reversed the A75 assertion that the layer was
  hidden in opaque mode.
- `document.body` computes `rgba(0, 0, 0, 0)`; the plate is the sibling layer,
  not a body background. The existing `.overlay` still computes `z-index: 1`.
- The early A78 guard computes `overflow: hidden` on both the document element
  and the body. The overscanned FX layer reports `scrollWidth: 1360` and
  `scrollHeight: 738` in a 1000x700 tab, but the scrollbar gutters are zero.
- `matchMedia('(prefers-reduced-motion: reduce)').matches` is false in the test
  browser. Reduced motion is covered by the unchanged source-text assertion,
  not claimed as browser-emulated.
- The console is empty.

On the same page with `?bg=transparent`:

- `dataset.bg` reads `transparent`.
- `.fgc-bg` computes `display: none`, even though its theme colour remains
  `rgb(11, 13, 18)`.
- `.fgc-fx` computes `display: block`, and `getAnimations()` reports one
  `fgcCanonicalFxDrift` at 72000ms.
- The body stays transparent and the console stays empty.

On `http://127.0.0.1:3001/overlays/background.html?bg=transparent`:

- `dataset.bg` reads `transparent`; the document element, body and `.background`
  all compute `rgba(0, 0, 0, 0)`.
- Two `.background__lattice` layers remain, and `getAnimations()` reports
  `glowBreathe`, `latticeDriftForward` and `latticeDriftReverse`.
- The console is empty.

The live message path was checked separately in a connected tab with no URL
parameter. Before the message, `hero-bans.html` read `bgMode: 'transparent'`,
showed one `.fgc-fx` with a drift animation and kept `.fgc-bg` hidden. Calling
`window.updateOverlay({type:'background', data:{opaque:true}})` changed
`dataset.bg` to `opaque` and turned the plate on in the same document: `.fgc-bg`
became `display: block` with `backgroundColor: rgb(11, 13, 18)`, while `.fgc-fx`
stayed `display: block` with its drift animation. A76 recorded the older
hidden-layer result; A77 supersedes it. Sending `opaque: false` hid the plate
and left the lattice running. The `background.html` tab showed the inverse
mapping from its opaque default: `opaque: false` made the document, body and
plate transparent while all three animations kept running, and `opaque: true`
restored `rgb(11, 13, 18)`. The app's `Switch` was then clicked through CDP: it
exposed `role="switch"`, `aria-label="Opaque background"`, `aria-checked` and
`data-state`, and the previously connected hero-bans tab moved to opaque mode
without a refresh. All four checks had empty consoles.

A77 added the refresh proof. With the cached state at
`background: {"opaque":true}`, a fresh `hero-bans.html?probe=1795470496591` read
`bgMode: opaque`, `.fgc-bg display: block` at `rgb(11, 13, 18)`, and `.fgc-fx
display: block` with `mask-size: 180px 322px`, `opacity: 0.16` and
`fgcCanonicalFxDrift`. Reloading the same tab kept all four values. A fresh and
reloaded `background.html` tab both read `bgMode: opaque` with the
`rgb(11, 13, 18)` plate and the same empty console. An earlier switch-off pass
in the previous app instance had proved the same persistence in the other
direction: fresh hero-bans and background tabs after switching to transparent
both stayed transparent after reload, with the FX lattice still visible on
hero-bans. The A78 guard probe covered hero-bans, background, map-pool,
game-overlay and auto: every fresh and reloaded tab reported the guard,
`overflow: hidden` on html and body, empty console and a zero scrollbar gutter.
The FX carriers reported `scrollWidth: 1360` and `scrollHeight: 738` because of
the `-360px` overscan, but the clipped document has no visible scrollbars.

Both browser tabs measured a 1000x700 viewport. That is the Review-pane tab
size, not the overlay's 1920x1080 design canvas. The computed-style and
animation assertions do not depend on the viewport size; a visual sign-off in
OBS at 1920x1080 remains an outstanding owner check.

A75 and A76 in [`docs/manual-qa.md`](manual-qa.md) and
[`docs/manual-qa-runbook.md`](manual-qa-runbook.md) remain the historical
records for the URL-mode values, the live message and Switch proof, with their
1000x700 caveat and source-text coverage. A77 supersedes both on the lattice
question and adds refresh persistence. A78 records the early document overflow
guard and the zero-gutter browser proof. Visual sign-off at 1920x1080 in OBS
and browser-emulated reduced motion remain outstanding owner checks.

## 14. Roster overlays - wash, role icon and edge rails (A79)

### 14.1 Purpose and scope

A79 refines the paired `team-roster-home.html` and `team-roster-away.html`
overlays. It keeps the Night Broadcast tokens, the 1500px flexible card row
from A61, the rectangular substitute strip, and the hexagon separator outside
the rows. It does not change the wire protocol, filenames, fonts, assets, FX
block, background-mode handling or early overflow guard. The two files remain
byte-identical apart from `<title>` and `TEAM_SIDE`. The owner first asked for a
wider gradient, a subtle bottom glow, role icons at the bottom centre of the
portrait overlapping a taller name plate, smaller pronouns, and an experiment
with a country flag or country code. After the first implementation the owner
reversed the last point and the overlap: "Scrap the idea about the country flag
or tag for now. We'll revisit this later in the backlog. Maybe for the core
team, let's try reduceing the size of the role icon and move it up more so it
doesn't overlap over the name plate like we originally tried. On top of that,
let's add some decorative lines on the left and right side (similar design to
the divider between core and subs)." The experiment and its deferred status are
recorded in `docs/backlog.md`.

### 14.2 Surface plan

The `.roster-wash` is 760px wide and spans the full 1080px height. It no
longer has element-level opacity; its alpha lives in the token colours.
`.roster-wash::after` adds a 320px bottom glow at `bottom: -120px` with
`filter: blur(14px)`. Home anchors the wash at `left: 0`, paints
`linear-gradient(90deg, var(--fgc-wash), transparent 82%)` and puts the glow at
`22% 100%`. Away anchors at `right: 0`, mirrors the angle to 270deg and the
glow centre to `78% 100%`. The default custom properties are
`--fgc-wash: rgb(255 122 26 / 16%)` and
`--fgc-glow: rgb(255 122 26 / 20%)`.

The core row is wrapped in `.core-stage`, a 1500×600 positioned box. The
`.core-players` child fills that box and keeps the 20px gap and flexible card
widths. Two `.core-rail` siblings sit at `left: -92px` and `right: -92px`,
each 20px wide and 520px tall with `top: 40px` and `bottom: 40px`. Their
`::before` is a 1px `var(--fgc-line)` rule; their `.core-rail__hex` is an
18×20 `var(--fgc-line-strong)` hexagon using `--fgc-hex-cell`. This repeats
the `.roster-separator` construction as a vertical motif without changing the
row geometry.

The core role badge lives inside `.hero-image` and is 56×56 at
`left: 50%`, `bottom: 16px`, `transform: translateX(-50%)`. It uses
`--fgc-surface`, the shared hexagon clip, `z-index: 3`, and a centred flex
layout. Its image is 40×40 and `:empty` hides the badge when no icon exists.
The hero remains 740×474 and `position: relative`. With a 126px plate below,
the badge bottom sits 16px above the plate top. The earlier 76px badge at
`bottom: -36px` is forbidden; source-text assertions guard both numbers.

The substitute badge is unchanged by the reversal: it stays in the 72×76
`.sub-portrait` at 58×58, `bottom: 8px`, with a 44×44 image. The substitute
card, row and plate are 76px high. Core `.player-info` is 126px high with
`padding: 20px 24px` and `justify-content: center`. Core pronouns are 18px
with 22px line height; substitute pronouns are 14px with 16px line height.
Names use `overflow: hidden`, `white-space: nowrap` and `text-overflow:
ellipsis`, with the full value retained in `title`. `fitRosterText()` still
shifts from 36px to an 18px floor on core and from 24px to a 14px floor on
substitutes.

There is no name-plate code chip. The `NAME-PLATE CODE CHIP` CSS block,
`teamCode()`, `rosterCode` and every `code` parameter were removed. The
constructor signatures are `createCorePlayerCard(player, index)` and
`createSubCard(player, index, totalSubs)`. Source-text assertions require the
absence of `player-code`, `teamCode`, `data-initials` and `playerInitials`.

### 14.3 State matrix

| State | Required result |
|---|---|
| Team colours on | Header uses the team colour; `--fgc-team`, `--fgc-wash` and `--fgc-glow` are set from the hex, with alpha 0.16 and 0.22. |
| Team colours off | All three inline properties are removed; header returns to `var(--fgc-surface)`; wash and glow return to orange. |
| Role icon present | Hexagon badge renders the icon at 40px on core and 44px on substitutes. |
| Role icon absent | `:empty` hides the badge; no empty hexagon remains. |
| Long core name | Font shrinks to the 18px floor if needed, then ellipsizes; `title` keeps the full name. |
| Long substitute name | Font shrinks to the 14px floor if needed, then ellipsizes; `title` keeps the full name. |
| No substitutes | Separator and substitute strip remain in place with no rows added. |
| Fresh or reloaded source | A79 styling is intrinsic HTML/CSS/JS; no cached message is required. The A77 background init replay and A78 overflow guard remain in force. |

### 14.4 JS helpers

`escapeHtml()` and `fitText()` are unchanged. `fitRosterText()` keeps the
floors described above and runs from `document.fonts.ready`. `getRoleIcon()`
still normalises the role to lower case and returns an `<img>` only when a URL
exists. `updateRoster()` chooses the team and players from `TEAM_SIDE`, applies
or removes the three team-colour properties, filters players by
`position === 'core'` and `position === 'sub'`, and passes only the player and
row metadata to the constructors. No new payload field, helper or message type
was introduced.

### 14.5 CDP-verifiable assertions

On a fresh home probe tab at the 1920×1080 design canvas:

- `.overlay` reports `dataset.rosterSide === 'home'`; `.roster-wash` is 760×1080
  at x = 0; its computed background starts
  `linear-gradient(90deg, rgba(62, 207, 142, 0.16)`; the `::after` background
  is `radial-gradient(58% 100% at 22% 100%, rgba(62, 207, 142, 0.22)` with
  height 320px, bottom -120px and `blur(14px)`.
- Away mirrors the wash at x = 1160 with 270deg and `78% 100%`.
- `--fgc-team`, `--fgc-wash` and `--fgc-glow` match the live team colour when
  enabled and are empty after `teamColorsEnabled: false`.
- Core hero is 740×474; badge is 56×56 with a 40px icon, hex clip, centre
  offset 0 and badge-bottom minus plate-top equal to -16px; plate is 126px
  with `20px 24px` padding; pronouns are 18px.
- Sub portrait is 72×76; badge is 58×58 with 8px inset, 44px icon and 0px
  centre offset; pronouns are 14px.
- `.core-stage` is 1500×600; left and right rails are 20×520 at x = 118 and
  x = 1782, outside the card row; line and hex colours are
  `rgb(42, 49, 64)` and `rgb(58, 67, 86)`.
- Long names report ellipsis, a full `title`, and `scrollWidth >=
  clientWidth` only after the fit floor is reached.
- No `.player-code`, `teamCode`, `data-initials` or `playerInitials` exists.
- Core bottom <= separator top and separator bottom <= substitutes top.
- `innerWidth - clientWidth` and `innerHeight - clientHeight` are zero;
  html and body overflow both compute `hidden`; console is empty.

A79's real-browser evidence is in `docs/manual-qa.md` row A79, with repeatable
steps in `docs/manual-qa-runbook.md` section A79. Screenshots were captured,
but observer review failed because of an OpenCode Go usage limit, so OBS
visual sign-off at 1920×1080 remains an owner check.

## 15. Roster overlays - role order, proportion and full-width glow (A80)

### 15.1 Purpose and scope

A80 continues the paired `team-roster-home.html` and `team-roster-away.html`
refresh. The owner asked to remove the left and right decorations, fix the
squashed substitute hexagon by shrinking the role icon, force both rows into
Damage, Tank, Support order, and soften the gradient so the glow spans the whole
bottom of the window rather than following the home or away side. A80 supersedes
only the A79 side rails and the side-anchored radial glow. It keeps the A79 core
badge, taller plate, smaller pronouns, removal of the code chip, separator and
zero-gutter contract. The two files remain byte-identical apart from `<title>`
and `TEAM_SIDE`. No new asset, font, message type, payload field, FX sentinel or
filename is introduced.

### 15.2 Surface plan

The `.core-stage` wrapper and both `.core-rail` elements are gone.
`.core-players` is again the direct 1500×600 flex row with a 20px gap; the
A61 flexible card widths and the 284px substitute cards are unchanged. The
`.roster-separator` remains between core and substitutes.

The core badge stays at 56×56 with a 40×40 image, `left: 50%`, `bottom: 16px`
inside the 740×474 `.hero-image`, hexagon clipped and hidden by `:empty`. The
126px `.player-info` keeps `padding: 20px 24px`, 18px/22px pronouns, ellipsis
and the full-value `title`. Substitute cards stay 76px high. Their `.sub-portrait`
is 72×76; the badge is now 46×54 with a 34×34 image, `bottom: 8px`, zero
centre offset and the shared hexagon clip. The old 58×58 badge and 44×44 image
are forbidden.

The `.roster-wash` stays 760px wide and side-anchored: home uses 90deg from the
left, away uses 270deg from the right. Its alpha is softer. The defaults are
`--fgc-wash: rgb(255 122 26 / 12%)` and
`--fgc-glow: rgb(255 122 26 / 12%)`. When team colours are enabled the JS sets
`--fgc-wash` to `rgba(r, g, b, 0.12)` and `--fgc-glow` to
`rgba(r, g, b, 0.14)`, and removes both properties when they are disabled.
`.roster-wash::after` spans the whole 1920px canvas with `left: 50%` and
`transform: translateX(-50%)`, height 320px, `bottom: -120px`,
`filter: blur(14px)` and `linear-gradient(0deg, var(--fgc-glow), transparent
100%)`. Side-specific radial glows are removed.

### 15.3 State matrix

| State | Required result |
|---|---|
| Scrambled core and substitute input | Both rows render Damage, then Tank, then Support, with stable order inside each role. |
| Unknown role | Ranked with Damage so the player remains visible in a deterministic slot. |
| Team colours on | Header uses the team colour; wash alpha is 0.12 and glow alpha is 0.14. |
| Team colours off | Inline wash and glow properties are removed; the orange 12% defaults return. |
| Role icon present | Core badge shows a 40px icon; substitute badge shows a 34px icon in the 46×54 hexagon. |
| Role icon absent | `:empty` hides the badge. |
| Long name | Font shrinks to the core 18px or substitute 14px floor, then ellipsizes; `title` keeps the full value. |
| No substitutes | Separator and substitute strip remain in place with no rows added. |
| Fresh or reloaded source | A80 styling is intrinsic HTML/CSS/JS; A77 init replay and A78 overflow guard remain in force. |

### 15.4 JS helpers

`escapeHtml()`, `fitText()`, `fitRosterText()` and `getRoleIcon()` are unchanged.
A80 adds `ROLE_RANK` with `damage: 0`, `tank: 1`, `support: 2`, `roleRank(role)`
and `sortPlayersByRole(players)`. `roleRank()` lowercases and trims the role,
returns the mapped rank or 0 for unknown and empty roles, and
`sortPlayersByRole()` copies the array, attaches the original index and sorts by
rank then index. `updateRoster()` calls the sorter on both filtered lists before
creating cards. The incoming payload is not mutated and no new field is read.
The application model in `crates/core/src/model.rs` stores `tank`, `damage` and
`support`; the visible labels are `Tank`, `Damage` and `Support`.

### 15.5 CDP-verifiable assertions

On fresh home and away probe tabs at the 1920×1080 design canvas:

- Both `#core-players` and `#substitutes` expose names in Damage, Damage, Tank,
  Tank, Support order for the scrambled A80 fixture.
- `.core-stage`, `.core-rail` and `.core-rail__hex` counts are all zero, and
  `.core-players` measures 1500×600.
- `.player-card-sub .role-badge` measures 46×54 with an 8px inset and a 34×34
  image; its centre offset is 0. Core badge remains 56×56 with a 40×40 image.
- `.roster-wash` remains 760px; home and away keep their 90deg and 270deg side
  gradients with alpha 0.12.
- `.roster-wash::after` measures 1920×320, is centred on the window, and paints
  `linear-gradient(0deg, rgba(<team>, 0.14), rgba(0, 0, 0, 0) 100%)`.
- No `radial-gradient`, `.core-rail`, 58×58 substitute badge or 44×44 substitute
  image remains.
- Long names report ellipsis and a full `title`; the verified core name reaches
  the 18px floor with 236/552.
- Core bottom <= separator top and separator bottom <= substitutes top.
- `innerWidth - clientWidth` and `innerHeight - clientHeight` are zero; html and
  body overflow both compute `hidden`; console is empty.

A80's real-browser evidence is in `docs/manual-qa.md` row A80, with repeatable
steps in `docs/manual-qa-runbook.md` section A80. Screenshots were captured, but
the observer subagent again failed with an OpenCode Go usage limit, so OBS visual
sign-off at 1920×1080 remains an owner check.

## 16. Roster overlays - one full-width bottom gradient (A81)

### 16.1 Purpose and scope

A81 changes only the paired `team-roster-home.html` and
`team-roster-away.html` wash treatment. The owner rejected the A80 side wash
after seeing it in review: it still read as a side gradient and was cut off
before the frame edge. The new contract is one subtle glow rising from the
bottom of the overlay and stretching edge to edge across the full 1920px frame.
A81 supersedes only the gradient geometry in A80. The rail removal, substitute
hexagon proportion, Damage/Tank/Support sort, role badges, plate height,
pronoun sizes, ellipsis guard and byte-equality contract are unchanged.

### 16.2 Surface plan

`.roster-wash` is the primary layer. It is absolutely positioned with `left: 0`,
`right: 0`, `bottom: 0`, `height: 420px`, `z-index: 0` and
`pointer-events: none`. Its background is
`linear-gradient(0deg, var(--fgc-wash), transparent 100%)`, so colour is
strongest at the bottom and fades upward. It no longer has a width, top, left
or right edge that depends on `data-roster-side`.

`.roster-wash::after` is the softer second layer. It uses `left: 0`, `right: 0`,
`bottom: -100px`, `height: 300px`, `filter: blur(24px)` and
`linear-gradient(0deg, var(--fgc-glow), transparent 100%)`. The negative bottom
lets the blur soften below the visible frame; the overlay's A78 overflow guard
clips the excess. Both layers are as wide as the overlay, so no centred 1920px
child can be clipped by a 760px parent.

No `.overlay[data-roster-side="home"] .roster-wash` or
`.overlay[data-roster-side="away"] .roster-wash` rule remains. The
`data-roster-side` attribute is still assigned for diagnostics and the
byte-equality guard, but it does not select any styling.

### 16.3 State matrix

| State | Required result |
|---|---|
| Default colours | wash and glow paint the orange defaults at 8% and 9% respectively |
| Team colours on | JS sets `--fgc-wash` to `rgba(r, g, b, 0.08)` and `--fgc-glow` to `rgba(r, g, b, 0.09)` |
| Team colours off | all inline `--fgc-team`, `--fgc-wash` and `--fgc-glow` properties are removed |
| Home and away | identical wash geometry and gradient direction; only `data-roster-side` differs |
| Fresh or reloaded source | styling is intrinsic HTML and CSS; A77 init replay and A78 overflow guard remain in force |

### 16.4 JS helpers

A81 adds no helper and changes no message handler. The A80 `ROLE_RANK`,
`roleRank()` and `sortPlayersByRole()` helpers remain in both files. The team
colour branch keeps writing the two gradient custom properties; A81 changes
only the CSS that consumes them.

### 16.5 CDP-verifiable assertions

On fresh 1920×1080 probe tabs for both roster files with a loaded `teamRoster`
payload:

- `.roster-wash` reports left 0, right 0, width 1920, bottom 0, y 660 and
  height 420.
- Its computed background is `linear-gradient(0deg, rgba(<team>, 0.08),
  rgba(0, 0, 0, 0) 100%)`.
- `.roster-wash::after` reports left 0, right 0, width 1920, bottom -100, height
  300, `blur(24px)` and `linear-gradient(0deg, rgba(<team>, 0.09),
  rgba(0, 0, 0, 0) 100%)`.
- No `radial-gradient`, `linear-gradient(90deg, var(--fgc-wash)`,
  `linear-gradient(270deg, var(--fgc-wash)`, `width: 760px` or side-specific
  `.roster-wash` selector remains in either source file.
- Core and substitute names remain in Damage, Tank, Support order; the core
  badge is 56×56, the substitute badge is 46×54 with a 34px icon, and no rail
  node exists.
- Long names report ellipsis and a full `title`; gutters are zero; html and body
  overflow are `hidden`; console is empty.

A81's real-browser evidence is in `docs/manual-qa.md` row A81, with repeatable
steps in `docs/manual-qa-runbook.md` section A81. Screenshots were captured, but
visual review was unavailable in this session, so OBS sign-off at 1920×1080
remains an owner check.

## 17. Roster overlays and team colour controls (A82)

### 17.1 Purpose and scope

A82 completes the owner's 2026-11-24 roster and team-properties review. The
owner asked for spacing around uploaded logos, an animated divider between the
core and substitute rows, stored team colours to be respected, a text colour
option, and gradients that make dark blue and bright pink read with the same
visual weight. They then refined the colour controls: automatic logo colouring
must apply to Background and Text individually, both colours need recommended
values, computed contrast must change Text only, computed contrast must be
usable at the same time as automatic logo colours, and the functions must adjust
a logo-derived text colour when a manually chosen background is too similar.
A82 supersedes the single `Text colour mode` select from the in-progress A82
work. It does not supersede A80 or A81 geometry: rails stay removed, the
substitute hexagon stays 46×54 with a 34px icon, both rows stay sorted Damage,
Tank, Support, and the bottom wash stays full width and bottom only.

### 17.2 Roster surface plan

`.team-logo` gains `padding: 12px` and `background-origin: content-box` while
its background colour remains `var(--fgc-surface-inverse)`, so the panel still
fills the same frame but an uploaded logo no longer touches its edge. The
`.roster-separator` between the two rectangular rows gains three keyframe
groups: `dividerReveal` for the container, `dividerLine` for the two rules, and
`dividerHex` for the centre mark. The reveal starts after the existing 1.6s
entrance beat, runs once with `both` fill, and is disabled under
`prefers-reduced-motion: reduce`.

### 17.3 Colour propagation

`team_dto()` now writes `textColor` beside `color`, and the two protocol golden
fixtures carry the stored value. Both roster files read `teamData.textColor`
and use it directly for the team name when it parses as six-digit hex. If no
valid colour is present, they fall back to the existing Night Broadcast
contrast colour derived from the background. No new payload field is needed for
the app's automatic-colour switches because they are editing inputs, not
overlay state.

### 17.4 Luminance-balanced wash

The bottom-only gradient contracts from A81 stay fixed in geometry, but live
team colours no longer produce the same alpha for every hue. Each roster
computes sRGB relative luminance and uses
`wash = clamp(0.20 - luminance * 0.16, 0.08, 0.20)` and
`glow = clamp(wash + 0.01, 0.09, 0.21)`. A dark blue therefore gets a stronger
wash and glow than a bright pink, so the two read as equally present. The
default orange tokens remain unchanged at 8% and 9%; only the live colour path
uses the compensation.

### 17.5 Team-properties control plan

The Colours panel exposes two automatic switches and one computed switch.
`colorFromLogo` recommends a Background value from the sampled logo and disables
the Background field while on. `textColorFromLogo` recommends a Text value from
the same palette and disables the Text field while on. `computedContrast` always
changes Text only, can be enabled with either automatic switch, and uses the
Night Broadcast `#0b0d12` or `#eef2f8` colours when it is the only active text
rule. When both `textColorFromLogo` and `computedContrast` are on, the sampled
text is adjusted toward the contrast target instead of being replaced. Manual
background changes re-harmonise an automatic text colour; computed contrast uses
the stricter 4.5:1 target, while automatic text alone uses the 3:1 display-text
target. Turning off an automatic switch enables manual editing of that field.

### 17.6 CDP-verifiable assertions

- Both roster sources keep the same normalised bytes apart from `<title>` and
  `TEAM_SIDE`.
- Source assertions require the 12px logo padding, content-box background
  origin, three divider keyframe names, the reduced-motion fallback,
  `teamData.textColor`, the luminance formula, and the nested init replay of
  `teamColorsEnabled`, `roleIcons` and `showPlayerPortraits`.
- At a fresh 1920×1080 tab with `#0f3b8f`, the wash alpha is 0.19 and the glow
  alpha is 0.20; with `#ff5c7a`, they are 0.15 and 0.16.
- A stored yellow or cyan `textColor` renders as that exact RGB value on the
  team name.
- The app panel shows independent `Background from logo`, `Text from logo` and
  `Computed contrast` switches. Computed contrast changes only Text and can be
  switched on while both automatic switches remain on.
- The palette sampler reports opaque logo buckets, ignores alpha values below
  128, and keeps at most eight quantised colours. Harmonisation preserves the
  dominant channel of the sampled text while reaching the required contrast
  ratio against the actual background.

A82's real-browser evidence is in `docs/manual-qa.md` row A82, with repeatable
steps in `docs/manual-qa-runbook.md` section A82. The owner opened the app in OBS
at 1920×1080 and reported: "A82 is a pass." The visual sign-off is complete.

## 18. Map select clarity, scores and winner treatment (A83)

### 18.1 Purpose and scope

A83 refreshes `map-select.html` only. The owner chose it over game overlay and
gave five goals: continue the established theme philosophy, rework map scores,
make the winning team logo more visible with a subtle map glow, keep hero square
images for now, and make the current map unmistakable. A83 does not change the
canonical FX block, the early overflow guard, the five bundled fonts, the
Night Broadcast tokens, the projected card count, the legacy tiebreaker card or
the ban portrait source. Hexagonal hero images remain a later consideration.

### 18.2 Current-map treatment

`.map-card--current` keeps its wider `flex: 1.8` layout and gains a 2px inset
accent border. A new `.map-card__current` badge sits at top 16 and left 16 with
z-index 4. It is an accent plate with on-accent text, 14px SemiBold uppercase
type and 0.08em letter spacing. Its `::before` uses the Night Broadcast
hexagon `clip-path` as a dot. The card HTML inserts exactly one badge for the
card whose index matches `currentMapIndex`. Upcoming cards do not receive it.

### 18.3 Score rework

The old translucent 60px board and bare numeric divider are removed. Each
completed board is now a 64px surface panel at top 286 with a 1px line border,
medium radius, a 10px gap and 5px padding. It contains two `.map-card__score-team`
plates, each using its own team colour through `--team-a-color` or
`--team-b-color` with a 0.16-opacity wash. The winner plate adds a 2px coloured
border and a 14px coloured glow through `::after`. A faint colon separates the
two scores. Team tags appear above or beside the numbers so a viewer can tell
which side each score belongs to without relying on order alone.

`safeHexColor()` sanitises values before they are written to CSS variables.
Unknown or malformed colours fall back to Night Broadcast tokens instead of
breaking the board. `createMapCard()` derives `aWon` and `bWon` from completed
scores, applies the winner class and passes the winning colour to the card.

### 18.4 Winner logo and map glow

The winning logo receives `.map-card__logo--winner`, which adds a drop shadow
and a hexagon `::before` halo behind the 120×120 image. Completed map images
receive a 0.12-opacity radial winner-colour wash through `::before` while the
existing 0.16-opacity accent scrim remains on `::after`. Upcoming maps keep their
placeholder, hidden board and hidden logo. The glow is deliberately subtle and
never replaces the map artwork.

### 18.5 Square ban portraits

`createBanStrip()` continues to use `heroPortraits[heroName]` for each ban and
keeps the 58×58 square `<img>` element. This slice must not apply a hexagon
clip-path or border-radius to ban portraits. The rotated orange ban-order
diamond remains outside the image. A future slice may evaluate hexagonal hero
art when the owner is ready.

### 18.6 CDP-verifiable assertions

- One current card, one `Current map` badge and one board per projected map.
- Current card inset border is `rgb(255,122,26) 0 0 0 2px` under Night Broadcast.
- The badge measures 150×28 with orange background, dark text, 14px SemiBold and
  a hexagon `::before` clip-path.
- Completed boards measure 215×64 at top 286 with `rgb(11,13,18)`, a 1px
  `rgb(42,49,64)` border, 6px radius, 10px gap, 5px padding and z-index 3.
- Each completed board has two 86×52 score plates; the winner plate has a 2px
  coloured border, a 14px coloured glow and 0.55 opacity.
- The winner logo is 120×120 with a hexagon halo at 0.24 opacity and 10px blur;
  the completed map radial wash is 0.12 opacity.
- With `#0f3b8f` and `#ff5c7a`, the winner treatment follows the higher score and
  reverses on the next completed map.
- Ban portraits report 58×58, natural 1920×1080 art, `border-radius: 0`,
  `clip-path: none` and `object-fit: cover`.
- Overlay geometry stays 1920×1080 with hidden overflow, zero gutters and no
  console errors. The canonical FX sentinels are unchanged.

A83's real-browser evidence is in `docs/manual-qa.md` row A83, with repeatable
steps in `docs/manual-qa-runbook.md` section A83. A screenshot could not be
captured because the desktop window was not visible, so OBS visual sign-off
remains with the owner.

## 19. Map select and hero bans - Clean Canvas and targeted reveals (A84)

**Status:** **implemented and QA'd 2026-11-24.** A84 was reviewed by the owner in
the running overlays and accepted. It supersedes the chrome-heavy A83 treatment
on `map-select.html` while retaining the Night Broadcast tokens, the five
bundled faces, the early overflow guard, the canonical FX block, square ban
portraits, the projected card count and the legacy tiebreaker behaviour.

**Scope (this spec):** `map-select.html`, `hero-bans.html`, the eight canonical
FX carriers, `crates/app/src/state.rs`, the Match Controller hero picker and
`crates/server/tests/overlays.rs`.

### 19.1 Clean Canvas

Map select removes `.map-card__current`, the 2px inset accent border, the score
board, the per-card game-mode icon and the `Now playing` pill. The footer keeps
only the map type text. The current card keeps `flex: var(--current-grow, 1.8) 1
0;` while opening, then settles to 1.8 after the row reveals; a later current-
map change trades width in one handoff. No card header competes with the art.

### 19.2 Winner treatment

The winning logo is centred at `top: calc(50% - 52px)` and `left: 50%`, 112px
wide, with a dark drop shadow and a soft team-colour glow. The old giant hexagon
`::after` plate and its `-12px` inset are gone. Completed art uses
`brightness(0.52) saturate(0.45)` under a radial team-colour wash at 0.13
opacity. `safeHexColor()` validates six-digit hex values before they reach
`--winner-color`, so malformed team data cannot break the glow.

### 19.3 Opening and live reconciliation

The opening reveal is a one-shot. After `settleInitialAnimations()`, duplicate
payloads produce zero animations. Stable card identity lets the overlay call
`reconcileMaps()`, `refreshCardContent()`, `animateContentSwap()`,
`setCurrentVisual()` and `animateCardWidth()` instead of rebuilding the row.
Only changed art, type and name animate; the old text is cloned into a ghost,
faded out and removed while the new text fades in. A dark curtain covers art
swaps; empty slots update in place without a curtain. Unchanged image elements
stay mounted so unrelated updates do not reload the same art.

### 19.4 Hero bans and app controls

Hero bans reveal the changed side only. `animateBanReveal(side, firstSide)`
animates art blur/opacity, name translation and role scale over 560ms, with a
90ms stagger for the second side. `renderedHomeHero` and `renderedAwayHero`
track the last painted hero so the opening does not replay on every broadcast.
Match Controller hero pickers use native `<select>` elements so long hero lists
remain visible. `AppStore` now seeds `background_opaque` as `true`; transparent
remains an explicit override and the cached `background` broadcast is unchanged.

### 19.5 Evidence

A84's evidence is in `docs/manual-qa.md` row A84 and sign-off table, with
repeatable steps in `docs/manual-qa-runbook.md` section A84. The source guards
are `map_select_keeps_a_clean_canvas_with_centred_winners`,
`map_select_reconciles_live_data_without_replaying_the_opening`,
`hero_bans_reveals_each_new_ban_without_replaying_the_opening` and
`hero_bans_keeps_unchanged_images_when_another_ban_updates`.

## 20. Map pool - Clean Canvas and readable team-colour picks (A85)

**Status:** **implemented and QA'd 2026-11-24.** The owner reviewed the final
live render and answered "Approve A85". The overlay keeps the Night Broadcast
tokens, five bundled faces, early overflow guard, canonical FX block, grouped
mode order and existing payload contract.

### 20.1 Layout and motion

`map-pool.html` renders a centred 1768×968 grid with 56px vertical and 72px
horizontal padding, five mode columns and no `Map Pool` heading. `fitText` and
`fitMapNames` are removed. Names use `container-type: inline-size`,
`font-size: clamp(13px, 9cqw, 20px)` and a two-line clamp. Map art overscans
flex rounding by `-1px` on each side and keeps the black bottom gradient. Mode
marks are plain contain-style icons with a drop shadow; no `.mode-icon` rule or
image uses `clip-path`. Columns, cards and mode marks enter on staggered beats,
and the reduced-motion branch includes the mode marks.

### 20.2 Pick state

A picked image uses `grayscale(100%) brightness(0.56) saturate(0.45)`. A radial
winner wash sits above the art, the existing black footer gradient remains
above that, and a team-colour bottom wash, crest reveal and name rule complete
the state. Every pick colour is `rgb(var(--pick-glow-rgb, 255 122 26) / ...)`;
no static `--fgc-pick-glow*` token remains. The crest drop shadow, radial wash,
bottom wash and inset name rule all use that same derived colour. The pick
animation is 620ms, delayed 60ms, and joins the card's existing animation batch.

### 20.3 Colour derivation and init contract

`lightenedRgbTriplet()` lifts each team channel 45% toward white with
`PICK_LIGHTEN_MIX = 0.45`, preserving hue while making dark teams readable.
Only the derived pick treatment uses it; logo artwork remains untouched. The
keyed init frame wraps the scoreboard, so `updateOverlay()` now reads
`const scoreboard = d.scoreboard || d;` and forwards
`{ ...scoreboard, mapPoolData }`. Without this unwrap, the pool renders but
loses team colours and falls back to orange.

### 20.4 Live-update contract

Cards are matched by stable `dataset.slot`. Repeated payloads with the same
pool and pick signature cause no animation. Changed slots run one batch of
card, content, mode-mark and pick animations; `refreshPickedState()` reveals
the crest only when the pick key changes. Opening marks are cancelled and
removed by `settleOpening()`, and post-opening updates cannot restart the
opening. Reduced motion remains guarded.

### 20.5 CDP-verifiable assertions

- 1920×1080 document, opaque canvas, zero headings and no console errors.
- Five columns, seven fixture cards, five plain mode icons and `modeClip: none`.
- Bottom black gradient, `-1px` image margin, wrapped two-line names.
- Picked filter is `grayscale(1) brightness(0.56) saturate(0.45)`.
- Pick glow, wash, name rule and crest shadow use the same lightened team rgb.
- Live Inglorious Blasters evidence derives `127 120 149` from `#17093e`.
- Opening reports 22 CSS animations; duplicates report zero.
- A name change produces one four-animation batch.
- A pick change produces one six-animation batch including glow and crest.

A85's evidence is in `docs/manual-qa.md` row A85 and sign-off table, with
repeatable steps in `docs/manual-qa-runbook.md` section A85. The source guards
are `map_pool_applies_the_clean_canvas_and_targeted_update_contract`,
`map_pool_animates_mode_marks_and_team_pick_reveal` and
`map_pool_lifts_dark_team_colours_for_the_pick_glow`.

## 21. Talent rows - clear photos and replayable reveals (A86)

### 21.1 Layout and photo treatment

`row-casters.html`, `row-hosts.html` and `row-interviews.html` share the same
Clean Canvas card: square portraits stay unobstructed, and the role pill,
hexagon frame, wash and photo gradients are gone. The guest card keeps its
accent-coloured name and stable `guest` slot. The Night Broadcast plate remains
opaque at `rgb(11, 13, 18)` and the canonical FX block is byte-for-byte the same
as the other carriers.

### 21.2 Interview sources

The `interviewee` object keeps its `displayName`, `subtext` and `portraitUrl`
shape. The server composes it in talent → player → custom order. A talent uses
portrait and pronouns. A player uses the player portrait with the featured
hero's art as fallback, and joins team name, role label, position label and
pronouns with ` · `. A custom entry uses its saved name, subtext and uploaded
portrait. Match Controller writes only the selected source fields.

### 21.3 Motion contract

`LOAD_IN_START_DELAY` is 500. The opening calls
`replayLoadIn(LOAD_IN_START_DELAY)`. A changed card arriving before the opening
settles uses the same delay with a 90ms stagger; after settling, changed slots
animate immediately. Hidden→visible calls `replayLoadIn()` with no delay.
Duplicate frames are no-ops, and only changed stable slots animate after the
opening settles. Reduced motion is still guarded.

### 21.4 CDP-verifiable assertions

- 1920×1080 document, opaque canvas, canonical FX block and zero console errors.
- No `.talent-role`, `.talent-image-frame`, wash or photo gradient in any row.
- Guest keeps the accent name and `guest` data slot.
- A late guest frame has `animate-card` and `--card-delay: 500ms`.
- Guest opacity is 0.00 at 100ms, about 0.93 at 700ms and 1.00 at 1300ms.
- `show:false` gives `display: none`; `show:true` animates every stable slot.
- A duplicate show animates nothing; a later change animates only its slot.

A86's evidence is in `docs/manual-qa.md` row A86 and sign-off table, with
repeatable steps in `docs/manual-qa-runbook.md` section A86. The source guards
include `talent_rows_reconcile_cards_by_stable_slot`,
`talent_rows_delay_the_opening_load_in` and
`talent_rows_replay_load_in_when_shown`.

## 22. Game overlay and pick overlays - fixed chrome and match records (A87)

### 22.1 Fixed geometry and position colour

A87 does not move the five game-overlay boxes. A real 1920×1080 CDP measurement
reads the info bar at `x43 y13 525x25`, the mode bar at `x1348 y13 525x25`, the
status bar at `x821 y12 278x50`, and the team bars at `x43 y52 525x55` and
`x1348 y52 525x55`. The document scroll size stays `1920x1080`, so there is no
gutter or overflow. Source assertions in
`game_overlay_uses_position_side_gradients_without_resizing_bars` pin each box
and require the gradients to reverse with the `.swapped` class: home default
270deg blue, away default 90deg red, home swapped 90deg red and away swapped
270deg blue. Blue always belongs to the left box and red to the right box even
when the teams exchange sides.

### 22.2 Logo, type and gradients

The logo tile itself is transparent. Artwork boxes are 134×84 at `top: -12px`
and an outer offset of -28px, so the fixed bar crops the art on all four sides;
home default and away swapped use `inset(12px 0 17px 28px)`, while away default
and home swapped use `inset(12px 28px 17px 0)`. A mask fades the cropped art
toward the team name. `game_overlay_drops_the_outline_rings_and_moves_the_logo_outward`
forbids the old opaque tile and outline rings. The team name uses the SemiBold
face at 27px through `fitText(..., 27, 18)`, and active mode segments use the
600 weight. Long titles, subtitles, team names and active-mode labels ellipsise
inside the same fixed boxes instead of pushing their neighbours.

### 22.3 Centre ban chips

Bans no longer occupy the team bars. The two `.center-ban` chips sit at
`x762 y12 47x50` and `x1111 y12 47x50`, leaving 12px gaps to the status bar.
Each chip renders a 35×42 art-only tile with a 5px radius, inset keyline, bottom
scrim and visually hidden text; a 2px accent sits on the left of the blue chip
and the right of the red chip. `banChipIn` runs for 0.36s with
`cubic-bezier(0.16, 1, 0.3, 1)`, translating 8px and scaling from 0.88 to 1.
The initial delays are 2.5s and 2.62s. A changed ban after startup enters at
0ms with a 120ms stagger, and a dataset key prevents duplicate frames from
replaying the entrance. The live proof read opacity 0 initially, opacity
0.741954, scale 0.969034 and `translateY` 2.06437px at an early 4% seek, then a
crisp 35×42 final tile with accents `rgb(47, 111, 235)` and
`rgb(223, 68, 80)`. The front-loaded easing explains why the old 50% midpoint
looked nearly settled; the earlier seek demonstrates the in-flight state.

### 22.4 Empty logos on the pick overlays

`hero-bans.html`, `map-select.html` and `map-pool.html` substitute a tag or name
initial when an expected logo is empty. The token `--fgc-tag-ink: #eef2f8` is
fixed rather than following `--fgc-text`, which flips dark in the Light theme.
Map Select and Map Pool add dark backplates so the initial stays legible over
bright artwork. The source guards
`game_overlay_shows_a_tag_placeholder_for_empty_logo_slots` and
`pick_overlays_show_a_tag_placeholder_for_empty_logo_slots` check the token and
the absence of a broken image for every empty slot.

### 22.5 Match records

`Team.record` is removed. `Match` carries `tournament_id`, `team_a_record` and
`team_b_record` with serde defaults so older state files load. The core helper
`fgc_core::tournament::team_record()` scans played group standings first and
then falls back to `Seed n`. `Projector::match_record()` takes a non-empty manual
override first, then the selected tournament, then `0-0`, and still writes the
same `record` string into `TeamDto`. Match Controller Setup offers a Tournament
select and two record inputs with derived placeholders. Tests
`team_record_prefers_a_played_group_result`,
`team_record_falls_back_to_the_entrant_seed`,
`tournament_seed_supplies_a_record_when_no_fixtures_are_played`,
`played_group_fixture_supplies_a_win_loss_record` and
`manual_record_takes_precedence_over_tournament_data` cover the precedence.

### 22.6 Verification

All gates passed: `cargo fmt --all`, `git diff --check`,
`cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace --quiet`. `dx build --desktop` succeeded and the app was
relaunched against the isolated probe data; `/health` reported two overlays on
port 3001. A87's evidence is in `docs/manual-qa.md` row A87 and sign-off table,
with repeatable steps in `docs/manual-qa-runbook.md` section A87. The source
guards include `game_overlay_uses_position_side_gradients_without_resizing_bars`,
`game_overlay_drops_the_outline_rings_and_moves_the_logo_outward` and
`pick_overlays_show_a_tag_placeholder_for_empty_logo_slots`.

## 23. Game overlay - team-coloured ban chips (A90)

### 23.1 Colour source

The two centre chips keep their art-only treatment and fixed positions but no
longer always use the broadcast side colours. The home chip sets
`--ban-accent: var(--team-a-color, var(--fgc-team-left))` and the away chip sets
the equivalent with `--team-b-color` and `--fgc-team-right`. When team colours
are enabled, the same update block that paints the bars writes `--team-a-color`
onto the home ban element and `--team-b-color` onto the away ban element. When
team colours are disabled, both properties are removed along with the bar
properties, so the fallback restores blue on the left and red on the right.

The variables follow team identity, not screen position. In the swapped proof
the score bars exchanged sides while the left chip stayed Team A's pink and the
right chip stayed Team B's green. No geometry or timing changed: both chips stay
at `x762 y12 47x50` and `x1111 y12 47x50`, the art stays 35x42 with 2px accents,
and the entrance remains 0.36s at 2.5s/2.62s or 0/120ms for later changes.

### 23.2 Verification

A rebuilt desktop app ran in WebView2 at 1920x1080 with the local overlay server
and isolated probe data. The proof drove `updateOverlay()` through CDP, settled
animations and sampled the computed chip accents and glows. With team colours
off, the accents read `rgb(47, 111, 235)` and `rgb(223, 68, 80)`. With team
colours on, they read `rgb(255, 93, 177)` and `rgb(140, 255, 77)`. With the
teams swapped, the bars exchanged sides while the chip colours stayed unchanged.
All three captures kept the exact chip boxes and accents, recorded zero console
errors, and passed a fresh visual review. The source guard in
`crates/server/tests/overlays.rs` requires both chip colour variables and both
removal statements alongside the existing ban geometry assertions. Evidence is
in `docs/manual-qa.md` row A90 and the A90 sign-off entry, with repeatable steps
in `docs/manual-qa-runbook.md` section A90.

## 24. Game overlay - readable dense modes and centred team names (A91)

### 24.1 Mode queue density

The mode bar remains at `x1348 y13 525x25`. Its items keep `text-overflow:
ellipsis`, but A91 no longer relies on ellipsis alone to make a long queue
readable. `fitModeLabels()` clears `.mode-order-container--compact`, restores
every label from `data-full-name`, and measures each label against the space left
after the icon, gap and padding. A queue is compact when `items.length > 5` or
when any label has `label.scrollWidth > available`. Compact items use a 4px gap,
a 22px icon and a label containing `fullName.slice(0, 3)`. Normal three- and
five-map queues keep the original full label and 14px icon.

Each mode item carries the full mode name in both `title` and `aria-label`. The
visible three-letter text therefore has an accessible full name, and a later
queue that fits restores the stored full name instead of keeping an abbreviation
from an earlier update. `fitModeLabels()` runs at the end of `updateModeOrder()`
and again after `document.fonts.ready`, alongside `fitTeamNames()`.

### 24.2 Team name alignment

The `.team-bar__name` rule uses `text-align: center` in the flex section between
the logo and score. The home, away and swapped rules that set `justify-content`
or left/right text alignment are removed. Flex order and the team-colour washes
are untouched, and long names continue through `fitText(el.homeName, 27, 18)` and
`fitText(el.awayName, 27, 18)` with ellipsis inside the fixed 525x55 bars.

### 24.3 Verification

The rebuilt desktop app ran in WebView2 at 1920x1080 with the local overlay
server and isolated probe data. The density proof drove `updateOverlay()` through
CDP and read the DOM state directly. First to 4 produced seven items,
`compact: true`, labels `Con/Esc/Hyb/Fla/Pus/Con/Esc`, seven 22px icons and intact
full names in `title` and `aria-label`. First to 3 and First to 2 kept full labels
and 14px icons. The bar measured `x1348 y13 525x25` in every case.

The centring proof measured computed alignment and text centres in default,
swapped and long-name states. Default home and away centres differed from their
text centres by 0 and 0.01px; swapped differed by 0 and 0.01px; long names
differed by 0. All bars stayed at `x43 y52 525x55` and `x1348 y52 525x55`, and no
name clipped. The first default capture missed the mode bar because the proof
shot before the 1.8s opening reveal; the proof now waits until the reveal has
settled, and the regenerated screenshots show the populated bar in all states.
Source guards require the compact CSS, the measurement threshold, the three-letter
conversion, the accessible-name attributes, centred name text and the absence of
the old alignment overrides. Evidence is in `docs/manual-qa.md` row A91 and the
A91 sign-off entry, with repeatable steps in `docs/manual-qa-runbook.md`
section A91.

## 25. Downtime screens - the Spine/Aperture pair (A101)

### 25.1 Purpose and wire

The four downtime screens - ending, schedule, starting and intermission - were
rebuilt around two compositions. **Spine** puts the identity and the title at
the top of a narrow column down the left edge, the list of upcoming matches
beneath them, the next match in a one-line strip under the list and the
countdown pinned to the bottom of the column, with the advert in a 16:9 frame
to the right. **Aperture** puts the same information in one centred card and
never plays a video. Both are the same DOM tree and the same stylesheet,
selected by a document-level attribute, so the switch costs nothing at runtime.

In A102 the schedule table itself was cut down to three facts - the date and
the time, the two team logos with their names, and the result - and the stage,
round and tournament name were dropped from every table. The break screens'
list moved into the Spine column and the wide band along the bottom of the
frame is gone.

Wire:

- `downtimeOverlay` carries `starting` and `intermission`. Each screen is
  `{ title, showTimer, showSchedule, showAdverts, adverts, layout }`. `layout`
  is new in A101: `"auto"`, `"spine"` or `"aperture"`. It is always serialised,
  and a settings file written before A101 loads as `"auto"`.
- `endingOverlay` still carries `{ text }` and nothing else. The ending screen
  has no timer, no schedule and no advert, so it never needs a layout of its own.
- `scheduleOverlay` is `{ showDate, fullNames, matches[] }`, at most five rows,
  each with `time`, `date`, `home`, `away`, optional `homeAbbr`/`awayAbbr` (the
  team's short tag, omitted when the team has none), optional
  `homeLogo`/`awayLogo` and `homeColor`/`awayColor`, optional `stage`,
  `scoreText`, `winner` and `completed`. `fullNames` is new in A102: the
  operator's choice between the full name and the short tag on the large table.
  `stage` still arrives for a third party that wants it; no bundled overlay
  draws it.
- `matchTimer` ticks keep `{ hours, minutes, seconds, settings }`.
- `theme` carries the complete token set and `show` is flat `{ type, visible }`.

Resolution order, in every file that carries a switch:

1. `?layout=spine` or `?layout=aperture` in the address wins.
2. Otherwise the payload's `layout`, when it is `"spine"` or `"aperture"`.
3. Otherwise Auto: Spine when the screen has adverts to show (`showAdverts` is
   true and at least one advert URL is valid), Aperture otherwise.

The resolved value is written to `data-layout` on the **document** element as
`"spine"` or `"aperture"`. It is never `"auto"`, because `"auto"` is a rule and
not a shape. Every stylesheet switch reads `html[data-layout="spine"]` and
`html[data-layout="aperture"]`.

### 25.2 Surface plan

Spine, on the 1920x1080 canvas with `--fgc-margin: 43px`:

| Part | Geometry | Treatment |
|---|---|---|
| Column plate | x43 to x563, full height less 2x margin | `--fgc-surface`, `border-right: 1px solid var(--fgc-line-strong)`, drawn as a `::before` with `box-sizing: border-box` so it measures exactly 520px |
| Identity | 40x45 at the top of the column | hexagon, pointy-top, `background: var(--fgc-text)` |
| Title | 448px wide in the column | Archivo Black 64px, uppercase, `line-height: .95`, wraps to two lines |
| Match list | 448px wide in the column | the minimal table, 34px rows, between the title and the next-up strip |
| Next-up strip | 448px wide, `margin-top: auto` | one line: logo, short name, `VS` or the score, and the time |
| Clock | 448px wide, pinned to the bottom of the column | label Archivo Medium 16px `.22em` uppercase muted with a 6px `--fgc-accent` live dot; value Archivo Black 64px tabular `--fgc-accent` |
| Advert slot | x603 to x1877, `aspect-ratio: 16 / 9`, vertically centred in the space beside the column | 1px `--fgc-line-strong` border, `--fgc-surface-raised`, media `object-fit: contain`; hidden entirely when there is no advert |

Aperture is one centred stack with `max-width: 1180px`: the mark, the title, a
hairline, the clock label and value, a hairline and the large table as a
centred block. The advert slot is removed from the composition and the advert
rotation stops, because a card with an empty hole in it is worse than a card
without one.

There are two tables, and they are the same table at two sizes. The **minimal
table** carries the date, the time, the two team logos with their short tags
and the result; it is what the break screens' column and the board's column
hold, because a 448px column cannot take a full team name next to a date, a
logo and a result. The **large table** carries the same cells with the full
name or the short tag according to `fullNames`, and it is what the board's
centred card and the break screens' centred card hold. Neither table has a
stage, a round or a tournament name.

The large table is a grid of `104px 28px minmax(0, 1fr) 64px 28px
minmax(0, 1fr)` - date and time, home logo, home name, score, away logo, away
name - with 56px rows. The minimal table is a grid of `64px 20px
minmax(0, 1fr) 46px 20px minmax(0, 1fr)` with 34px rows: the date and the
time stacked in the first cell, the home logo, the home name, the score, the
away logo, the away name. The date and the time stack rather than sit side by
side, and no separator glyph joins them - a row that needs two facts gives them
two lines.

Team logos are **plain square badges**, 24x24 with a 1px `--fgc-line` border, a
`--fgc-surface-raised` fill and a two-letter monogram fallback; a hexagon on a
table row breaks the horizontal scan rhythm and the shape rule forbids it. The
image gate accepts `data:image/`, a relative `/assets/` or `/media/` path, and
an absolute http(s) URL whose path starts with `/assets/` or `/media/` - the
app's own asset resolver emits absolute URLs in Served mode, which is the
default, and the overlay may be loaded from a LAN address while the app
reports loopback, so the origin is not compared. Team names are Archivo
SemiBold 24px on the large table and 15px on the minimal one, uppercase in
CSS, lowercase in the markup, and they ellipsize. The score is Archivo Black
tabular - muted `VS` while the match is unplayed, an inverse
`--fgc-surface-inverse` plate with `--fgc-text-inverse` ink once it is
completed - and it is clipped so a long score cannot push into a team column.
The row time is the board's one orange job: `--fgc-accent` in both
compositions.

The first row whose `completed` is not true gets a `--fgc-surface-muted`
background on the board, so the next match is readable at a glance without
spending more orange. The break screens do not need it: their next-up strip
already carries that fact.

Team colour appears only as a 3px tick on a row's outer edge - home on the
left, away on the right - and is removed when the wire carries no colour for
that team. The downtime screens do not take the outer frame wash from section
3.2: they are chrome over a game feed, not art, and a wash behind the title and
the countdown would fight the type.

The iris is one inline SVG hexagon outline in all four files: a 1650x1856
container at `translate(-50%, -50%) scale(0.58)`, coloured
`--fgc-line-strong`, with base `opacity: 0` and a `viewBox="0 0 100 100"`
polygon carrying `stroke="currentColor"` and
`vector-effect="non-scaling-stroke"`. It must not carry
`preserveAspectRatio="none"`, which would stretch the hexagon into a third
shape.

### 25.3 State matrix

| State | Behaviour |
|---|---|
| Empty title | the ending stack is emptied and the screen holds nothing but the mark; the break screens show the title element empty and the clock hidden until a timer frame arrives |
| No advert | the Spine hides the slot outright instead of leaving an empty 16:9 plate; the Aperture never had one |
| One row to five rows | the list in the column grows to the rows it holds; the board's count states how many |
| Long team names | the name ellipsizes inside its column; the date, time and score cells are fixed so a long name cannot move the row |
| Missing logo | the square badge shows a two-letter monogram and the row height does not change |
| Winner | the score plate swaps to the inverse surface immediately; the row's team name keeps the same face as every other name |
| Completed | the score shows the final value on the inverse plate |
| No theme | the Night Broadcast tokens in the first `:root` block apply |
| Light theme | the `theme` message repaints all eighteen tokens live, including the perimeter hairlines, which move to `--fgc-line-strong` because a 1px `--fgc-line` is barely visible in the Light theme |
| Opaque on and off | the canonical FX block toggles `data-bg` on the document element and the plate appears or disappears without an OBS refresh |
| Reduced motion | every animation and transition stops; the composition still reads, and the iris is gone because its base opacity is 0 |

### 25.4 Motion contract

Motion is an answer to an event. The rules are in `docs/overlay-design-language.md`
section 6.4; for these four files they resolve to:

- Scene open, Spine: the column plate, identity, title and clock slide in from
  the left edge (`fgcColumnIn`, 460ms, 120ms delay), the advert slot and the
  band have their own reveals, and the title steps up in sequence.
- Scene open, Aperture: the iris opens and fades out (`fgcIrisOpen`, 620ms)
  while the stack settles (`fgcApertureIn` / `fgcStackOpen`, 480ms, 120ms
  delay).
- The clock value changes text quietly. There is no per-second scale: it was
  noise and it pushed the column's edge.
- A row animates only when its signature changed (`fgcRowIn`, 320ms, 55ms
  stagger) and only while the list is visible.
- A change of composition mid-broadcast crossfades over 320ms: the frame fades
  out, the commit happens, the rows and the adverts are rendered in the
  committed layout and the scene open plays once. Under reduced motion the
  commit is immediate, so the screen never goes blank.
- The live dot beside the clock label is the only infinite animation in these
  files (`fgcLiveBreathe`, 4s). The 72-second lattice in the canonical FX block
  is the other.
- The advert that has not changed keeps playing. The advert path caches the
  ordered URL list as a signature; an unchanged list returns early and the
  current video is left running rather than rebuilt and restarted in front of
  the audience.

All keyframes animate `transform` and `opacity` only. There is no
`requestAnimationFrame` and no per-frame JavaScript in any of the four files.

### 25.5 JS helpers

| File | Helpers |
|---|---|
| ending.html | `setLayout`, `playOpen`, `requestOpen`, `renderEnding`, `fitEndingText`, `measureText`, `maxTextSize`, `replayTextEntry`, `prefersReducedMotion`, `applyTheme`, `connect`, `handleMessage` |
| schedule.html | `applyLayout`, `renderSchedule`, `buildRow`, `rowSignature`, `makeLogo`, `initials`, `syncVisibility`, `replayOpen`, `safeColor`, `safeImageUrl`, `applyTheme`, `connect`, `handleMessage` |
| starting.html / intermission.html | `resolveLayout`, `normalizeLayout`, `applyLayout`, `playSceneOpen`, `renderScreen`, `renderAdverts`, `mountAdvert`, `makeMedia`, `stopRotation`, `renderTimerValue`, `renderSchedule`, `renderScheduleRows`, `createRow`, `makeTeamRow`, `fillRow`, `fillTeam`, `fillBadge`, `initials`, `replayClass`, `safeAdvertUrl`, `safeColor`, `safeImageUrl`, `applyTheme`, `connect`, `handleMessage` |

`starting.html` and `intermission.html` are byte-identical apart from the
`<title>`, the `data-slot` value and one console string; the source guard
`the_break_screen_pair_stays_byte_identical_apart_from_its_slot` normalises
those three and compares the bytes.

### 25.6 Font and face note

Each file declares the same five Archivo alias faces as the rest of the
package - FGC Display Light 300, FGC Display 400, FGC Display Medium 500,
FGC Display SemiBold 600 and FGC Display Black 900 - at
`/assets/fonts/archivo-<weight>.woff2`. The type roles are: title Archivo
Black 64px (76px in the Aperture), countdown Archivo Black 64px tabular, clock
label Archivo Medium 16px `.22em`, up-next head and count Archivo Medium 14px
`.22em`, row time and score Archivo Black 22px tabular, team name Archivo
SemiBold 24px, date and stage Archivo Light 14px, monogram Archivo Medium 12px.

### 25.7 Favicon

`<link rel="icon" href="data:,">`.

### 25.8 Source guards

`crates/server/tests/overlays.rs` carries the A101 rules:

- `the_downtime_overlays_only_ever_animate_transform_and_opacity` - every
  property declared inside a keyframe is `transform` or `opacity`.
- `the_downtime_overlays_keep_the_shape_budget` - no `border-radius` anywhere,
  and every `clip-path` belongs to a selector that carries `mark` or `iris`.
- `the_downtime_overlays_drop_the_ambient_decoration` - none of the old
  ambient keyframes (`fgcEndingFloat`, `fgcEndingBreathe`, `fgcEndingCore`,
  `fgcSchedulePulse`, `fgcScheduleScan`, `fgcScheduleBob`, `fgcScheduleEdge`,
  `fgcDowntimeBars`, `fgcDowntimePulse`, `fgcDowntimeWash`, `fgcDowntimeFloat`)
  may return, and no file may hold more than two infinite animations.
- `the_downtime_overlays_resolve_the_composition_switch` - the file reads
  `get('layout')`, writes `dataset.layout`, mentions both `spine` and
  `aperture`, and never assigns the literal `auto`.
- `the_downtime_overlays_set_the_layout_on_the_document_element` - the file
  switches on `html[data-layout="spine"]` and `html[data-layout="aperture"]` and
  writes the attribute to the document element. This guard exists because the
  first A101 pass wrote the attribute to the overlay's own root element, which
  made every requested layout silently fall back to the default.
- `the_downtime_overlays_share_one_identity_mark` - the mark in all four files
  is 40x45.
- `the_downtime_overlays_keep_one_accent_job` - the mark is never orange; the
  ending screen carries no orange at all, the schedule board spends its single
  orange on the row times, and the break screens spend theirs on the countdown.
- `the_break_screen_pair_stays_byte_identical_apart_from_its_slot` - the two
  break screens are the same file.

### 25.9 Retired-value purge map

| Retired | Replaced by |
|---|---|
| `fgcEndingFloat`, `fgcEndingBreathe`, `fgcEndingCore` | one scene open and the 72s lattice |
| `fgcSchedulePulse`, `fgcScheduleScan`, `fgcScheduleBob`, `fgcScheduleEdge` | one scene open, one row reveal |
| `fgcDowntimeBars`, `fgcDowntimePulse`, `fgcDowntimeWash`, `fgcDowntimeFloat` | one scene open and the 4s live dot |
| `fgcDowntimeProgress` (advert progress line) | removed; the advert frame keeps its hairline |
| the per-second clock tick | quiet tabular updates |
| the wide up-next band along the bottom of the frame | the list in the Spine column, the next-up strip under it, and the countdown pinned to the bottom |
| the `stage` cell in every table | dropped; the wire still carries it |
| the `·` separator between the date and the time | the date and the time on two lines |
| the broad team-colour wash on the break screens | the 3px tick on a row's outer edge |
| the shrink-to-fit on the title | the title wraps at its size |
| the broad team wash and `applyTeamWashes` | the 3px outer row tick |
| the winner's orange inner border on the row name | the inverse score plate |
| the orange rule under the ending text | removed |
| `fitTitle` shrink-to-fit on the break screens | the title wraps at 64px |
| `--fgc-radius-*` on the downtime files | every plate is square |
| the 22x25 mark | one 40x45 mark in all four files |

### 25.10 Verification

Mechanical checks: `cargo fmt --all -- --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace` and `git diff --check`.
The overlay source guards above cover the rules that cannot be seen by reading.
The layout, the type and the motion were reviewed by eye against the A101
briefs, but the frames have not been rendered in OBS, so a visual pass on the
owner's machine - both compositions, both themes, opaque and transparent, the
reduced-motion setting, a five-row schedule, a long team name, a missing logo
and a completed match - is still outstanding and is not recorded as done.

## 26. The card language, the footer bar and the image candidate chain (A103)

### 26.1 Purpose and wire

A103 gave the four downtime screens the visual language the match overlays
already use, so that a break screen and a score bug read as one broadcast. It
added a footer bar carrying the current match and the operator's branding, it
replaced the identity hexagon with the operator's branding logos and, on the
ending card, the wordmark, it took the label off the
countdown, and it fixed the image gate that was silently dropping every logo.

Wire:

- The two break screens now subscribe to `scoreboard`. In the `init` frame the
  payload is the raw scoreboard object at `data.scoreboard`; live frames arrive
  as `{ type: "scoreboard", data: { … } }`. The overlay reads `teamA`/`teamB`
  (`name`, `tag`, `color`, `logoUrl`), `scoreA`, `scoreB` and `status`.
- `scheduleOverlay` gained two always-present fields: `tournamentLogoUrl` and
  `watermarkLogoUrl`. The first is null when no tournament logo is set; the
  second falls back to the bundled sponsor image and is null when that asset is
  not in the library either. A null means "draw nothing".
- Nothing else changed on the wire. `downtimeOverlay`, `endingOverlay`,
  `matchTimer`, `theme` and `show` are untouched.

### 26.2 Surface plan

| Element | Rule |
|---|---|
| card | `background: var(--fgc-surface-raised); border: 1px solid var(--fgc-line); border-radius: var(--fgc-radius-lg); clip-path: inset(0 round var(--fgc-radius-lg)); overflow: hidden; box-shadow: 0 24px 64px rgb(0 0 0 / 32%);` |
| card header | `min-height: 62px; padding: 8px 12px; background: var(--fgc-surface); border-bottom: 1px solid var(--fgc-line);` |
| wordmark (the ending card only) | `FRUITERRA`, Archivo Medium 12px, `letter-spacing: .28em`, uppercase, `--fgc-text-muted`, `text-shadow: 0 2px 10px rgb(0 0 0 / 70%)` |
| logo tile | inverse surface, 12px inner padding, image `object-fit: contain`; the monogram fallback is a `--fgc-surface-muted` plate |
| score chip | `height: 26px; padding: 0 8px; border-radius: var(--fgc-radius-sm); background: var(--fgc-surface-inverse); color: var(--fgc-text-inverse);` Archivo SemiBold 18px tabular (15px in the small table) |
| footer bar | square corners, full width, bleeding to the frame edge, `--fgc-footer-h: 96px`; current match on one side, branding on the other, segments cut by fill colour |
| branding section | one small letterspaced label ("OFFICIAL SPONSOR" or "BROADCAST") above separate square tiles for the tournament logo and the sponsor logo |
| countdown | bare 64px Archivo Black tabular value in `--fgc-accent`, with the 6px live dot beside it; no label, no pill |
| tables | minimal table 44px rows, large table 56px rows; date on a muted line above the heavy time; result chip in the middle; logos outside |
| spacing | every gap comes from `--fgc-space-1..4` |

The footer bar appears in both compositions of the break screens: in the Spine
it is the bar along the bottom of the frame with the video above it; in the
Aperture it is the bottom section of the centred card. The information is the
same; only its place changes.

### 26.3 The image candidate chain

The app reports its assets as absolute URLs, and with the remote-access path
enabled they carry a `/fgc` prefix. The overlays therefore do not pick one
path and hope: `imageCandidates(url)` returns an ordered list of candidates and
the element tries each in turn on `error` before it falls back to a monogram.

The rule:

1. `data:image/` is accepted as itself.
2. A path under the app's own routes - `/assets/`, `/media/`, optionally
   prefixed `/fgc/` - is accepted. Any other path is rejected outright, so a
   third-party URL can never be drawn as a team logo.
3. The candidates, in order: the path exactly as reported; the same path with
   `/fgc` added if it had none; the same path with `/fgc` removed if it had
   one; the absolute URL exactly as reported.

`fillBadge`, `fillLogo`, `fillBrandTile` and `makeMedia` walk the list. The
cache key for a badge is the first candidate, so a re-render never rebuilds a
tile that has not changed. `advertCandidates` adds one case: a remote http(s)
URL is kept as a single candidate, because a remote advert is a documented
feature.

`crates/server/src/routes.rs` answers `/fgc/assets/…`, `/fgc/media/…`,
`/fgc/overlays/…` and `/fgc/assets/fonts/…` as well as the unprefixed paths,
so a loopback or LAN viewer can load a URL the app reported with the Tailscale
prefix. Tailscale Serve strips the matched prefix when it proxies, so the
prefixed URL already resolves there.

### 26.4 Motion contract

One scene open per composition change, the 240ms advert crossfade, the 4s live
dot, and the 72s lattice. Nothing else loops. The advert crossfade swaps
instantly under `prefers-reduced-motion: reduce`. The footer bar has no
animation of its own: it appears with the scene.

### 26.5 Source guards

- `the_downtime_overlays_keep_the_shape_budget`: every `border-radius` is one
  of the four radius tokens, every `clip-path` is `inset(0 round …)`, and the
  pointy-top hexagon polygon appears in none of the four files.
- `the_downtime_overlays_keep_one_accent_job`: on the break screens
  `--fgc-accent` is spent on the countdown value and the live dot; on the board
  it is spent inside `.fgc-schedule__time`.
- `the_break_screens_carry_a_footer_with_the_current_match_and_branding`.
- `schedule_overlays_share_one_image_gate` and
  `schedule_overlays_try_each_image_candidate_before_falling_back`.
- `serves_assets_and_media_under_the_remote_access_prefix` in
  `crates/server/tests/routes.rs`.

### 26.6 Retired-value purge map

| Retired | Replaced by |
|---|---|
| the 40x45 hexagon identity mark in all four files | the branding logos in the footer's branding section, and the wordmark on the ending card |
| the pointy-top polygon clip path | rounded cards with a matching `inset(0 round …)` |
| `safeImageUrl` | `imageCandidates` |
| the clock label ("Starting in" / "Back in") | the bare value and the live dot |
| the hard advert cut | the 240ms crossfade |

### 26.7 Verification

Mechanical checks: `cargo fmt --all -- --check` (the only diffs are in two files
another lane is editing), `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace` and `git diff --check`. The overlay suite
stands at 70 tests. The frames still have not been rendered in OBS, so the
visual pass - both compositions, both themes, the footer with and without a
current match, the logos on every access point - remains outstanding.

## 27. The downtime screens rebuilt to the owner's layout mockups (A104)

### 27.1 Purpose and wire

The owner drew two layout mockups for the two compositions and told the
package to follow them. The mockups set the LAYOUT. The type scale, the
spacing tokens and the card recipe set the sizes, and every colour comes from
the token block.

The Spine is a narrow column on the left, a much larger video beside it, and
a bottom row split in two: the countdown sits under the column and a square
strip runs under the video. The Aperture is two columns: a card on the left
holding the title, the countdown and the branding, and a column on the right
holding the current match and the schedule list.

The wire gains one optional row field, `roundLabel`, which carries a round or
group name. `stage` stays on the wire and is not drawn, because on the current
and saved rows it can hold the tournament name, and the owner asked for no
tournament name on the schedules.

### 27.2 Surface plan

The Spine (1920x1080, `--fgc-margin: 43px`):

| Region | Box | Contents |
|---|---|---|
| Column card | x 43, w 429, y 43, h 766 | the title (Archivo Black 64px, uppercase, wraps) over the match list |
| Match list | inside the column, up to five rows of 74px | grid `56px minmax(0, 1fr) auto 56px`, gap 12: logo tile 56, time (Archivo Black 22px, tabular) with the round label (Archivo Light 12px, muted) under it, the inverse score chip (22px, 15px), logo tile 56 |
| Video card | x 515, w 1362, y 43, h 766 | 16:9, media contained, 240ms crossfade on a change |
| Countdown card | x 43, w 429, y 852, h 185 | Archivo Black 72px, tabular, `--fgc-accent`, the 6px live dot beside it, no label |
| Bottom strip | x 515, w 1362, y 852, h 185 | square, `--fgc-surface`, 1px `--fgc-line-strong` top border |

The bottom strip carries three blocks, each of which hides on its own:

| Block | Treatment |
|---|---|
| Label | 176px wide, `--fgc-surface-raised`, 1px `--fgc-line-strong` border, "UP NEXT" in Archivo Black 20px, `letter-spacing: .14em`; "LIVE NOW" when the scoreboard status is live |
| Current match | centred: logo tile 64, name Archivo SemiBold 28px, the inverse chip at 38px, the other name, the other logo tile; the 3px team-colour ticks on the outer edge of each name |
| Branding | the tournament logo and the sponsor logo in their own tiles (1px `--fgc-line` border, `--fgc-surface-raised` fill, 10px padding, logo contained), under one small letterspaced label - "BROADCAST" when both are present, "OFFICIAL SPONSOR" when only the sponsor is |

The strip hides entirely when both the current match and the branding are
empty. The label block is never accent-coloured: orange belongs to the
countdown.

The narrow list draws NO team names. A 429px column holding a logo, a time, a
round label and a result has no room for names as well, and the next match
block already names the teams.

The Aperture:

| Region | Box | Contents |
|---|---|---|
| Left card | x 43, w 547, y 158, h 764, vertically centred | the title (Archivo Black 48px) with 32px of inner padding |
| Left card footer | 200px tall, `--fgc-surface` | the countdown (Archivo Black 128px, tabular, `--fgc-accent`) with the live dot, centred, no label, and the branding section under it |
| Right column | x 640, w 1237 | the current match strip in a card, then "UPCOMING" in Archivo Black 48px right-aligned to the column's edge, then up to five schedule rows of 104px |
| Schedule row | inside the right column | the logos, the names and the chip in the left two thirds (logo 40, name Archivo SemiBold 22px, the chip), the time (Archivo Black 22px, tabular) with the round label (Archivo Light 14px, muted) under it at the right end |

The video is hidden in the Aperture and its rotation is stopped. The
schedule board takes the right column on its own, at x 43, w 1237, with no
countdown; `?layout=spine` gives it the 429px column with the narrow list and
the NEXT-UP card beside it.

### 27.3 The round label and the stage

`roundLabel` is present only on the bracket and group rows, and it carries the
round or group name. The current match, the saved matches and the manual rows
omit it. `stage` still carries every row's stage - the match title, the round
name, the group name or nothing - and no bundled overlay draws it. The reason
is the owner's: the stage on a current or saved row is the tournament name,
and the tournament name does not go on a schedule.

### 27.4 Motion contract

Unchanged from A103 and D38: everything moves when something changes, one
element carries one movement, the only infinite motion is the live dot on a
four-second cycle and the 72-second lattice, a changed row animates and an
unchanged row does not, and under `prefers-reduced-motion: reduce` every
animation stops with the composition still fully readable. The advert
crossfades over 240ms and swaps instantly under reduced motion.

### 27.5 Source guards

The overlay suite asserts the shape budget (a radius token with a matching
`inset(0 round …)` clip, and the bottom strip left square), one accent job per
screen, the presence of the bottom strip and its blocks, the shared image
candidate gate, the presence of `roundLabel` and the absence of `stage`, and
that the narrow list draws no team name.

### 27.6 Retired-value purge map

| Retired | Replaced by |
|---|---|
| the wide band under the video | the two-part bottom row |
| the identity hexagon mark | the operator's branding logos, and the FRUITERRA wordmark on the ending card |
| the clock label | the bare countdown with its live dot |
| the stage cell | the round label, present only on bracket and group rows |
| the team names in the narrow list | the logos, the time and the result only |

### 27.7 Verification

Mechanical: `cargo fmt --all -- --check` (red only in two files owned by
another lane), `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` and `git diff --check`. The overlay suite stands at
70 tests. The frames still have not been rendered in OBS, so the visual pass -
the Spine geometry, the two-part bottom row, the Aperture's two columns, the
board - remains outstanding.
## 28. The downtime screens measured in a browser (A105)

### 28.1 Purpose and wire

The four downtime screens were opened in a browser at 1920x1080 and measured.
The first build to the owner's layout mockups shipped stretched panels: the
Spine column held 438px of empty space below two rows, the Aperture card held
376px of empty space below its clock, the board's left card was 741px tall
around 195px of content, the ending card rendered its text at 36px, and every
row whose fixture carried no time printed a `--:--` placeholder that read as
noise. This section is the contract for fixing that: the screens are MEASURED,
not sketched.

No wire change. The screens keep reading the `scheduleOverlay` rows, the
`scoreboard` frame for the current match and `scheduleOverlay.tournamentLogoUrl`
/ `scheduleOverlay.watermarkLogoUrl` for the branding, and the optional
`roundLabel` row field for the round name.

### 28.2 Surface plan

| Rule | What it means in these files |
|---|---|
| A card fits its content | A card's height is its content's height plus its padding. The only fixed heights are the Spine column card, which aligns with the video beside it, and the bottom row, which aligns with the strip under the video. Every other card is content-height. |
| The match block is one group | In a wide row and in the current-match strip, logo, name, score, name and logo form ONE centred group with a fixed 24px between a name and the score. The two names are never spread across the field with the score stranded in the middle. |
| The time is pinned right | The when-cell - the time with the round label under it - sits at the far right of the row and is right-aligned. It is the last thing the eye reads. |
| A narrow field takes the tag | A field too narrow for a full team name shows the short tag (`homeAbbr` / `awayAbbr`) and never an ellipsis and never a cut-off word. |
| No placeholder text | `--:--` and `----` do not exist in these files. A row with no time renders an empty when-cell and keeps its height. |
| The branding tiles are 72px | The tournament logo and the sponsor logo sit in 72x72 tiles with 12px of inner padding, under one small letterspaced label. |
| Spacing is tokenised | Card padding 24px, row padding 16px, and the gaps come from `--fgc-space-1` to `--fgc-space-4`. No hand-typed pixel gap. |

The Spine column reads top to bottom: the title, the list of what is next, and
a NEXT-UP band pinned to the column's bottom edge with `margin-top: auto`, so
the column never shows a void above it. The narrow list row is
`40px auto minmax(0, 1fr) auto 40px` - the home logo, the home short tag, the
when-cell, the away short tag, the away logo - with the tags at Archivo
SemiBold 16px and the time at Archivo Black 18px tabular.

The Aperture's left card is fitted and vertically centred: the title, the clock
band, the current-match strip and the branding, in that order, with the current
match MOVED OUT of the right column so the right column carries only the
heading and the rows. The board's left card - the current match and the
branding - starts on the same top line as the heading and the list, at 158px,
so a short card never floats in the middle of the frame below the list.

The ending card's text WRAPS before it shrinks: the fit routine measures the
widest word against the card's available width and only reduces the size when
a single word cannot fit. The text therefore renders at 128px in the Aperture
and 64px in the Spine, wrapping onto a second line, down to a 28px floor.

### 28.3 The motion contract

Unchanged from A103 and D38. The screens play one open and then rest. The
countdown updates quietly; the 6px live dot is the only thing that breathes,
on a four-second cycle. The advert crossfades over 240ms and does not restart
when the advert list is unchanged.

### 28.4 Source guards

- `the_downtime_overlays_never_draw_a_placeholder` - none of the four downtime
  overlays contains `--:--`, `'----'` or `"----"`.
- `the_spine_narrow_list_shows_the_short_tag_and_never_a_full_name` - the
  narrow row reads the short tag from the wire, draws no full-name cell, and
  the wide row still draws the full-name cell.
- The A103 guards stay: the shape budget (radius tokens paired with
  `clip-path: inset(0 round …)`, no pointy-top polygon, the footer bar square),
  the one accent job per frame, the layout attribute on the document element,
  the round label and never the stage field, the footer with the current match
  and the branding, the shared image gate and the image candidate chain.

### 28.5 Retired-value purge map

| Retired | Replaced by |
|---|---|
| the stretched column and card heights | the fitted card and the pinned NEXT-UP band |
| the `--:--` and `----` placeholders | an empty when-cell that keeps the row height |
| the names spread across the row | one centred match group with a fixed 24px name-to-score gap |
| the ending text shrunk to fit | the text wrapping first, shrinking only for a single word |

### 28.6 Verification

Mechanical: `cargo fmt --all -- --check` (red only in two files owned by
another lane), `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` and `git diff --check`. The overlay suite stands at
70 tests. The frames have been captured in the browser at 1920x1080 and
measured, but the OBS visual pass - the Spine geometry, the two-part bottom
row, the Aperture's two columns, the board - remains outstanding.

## 29. The downtime screens as posters (A107)

### 29.1 Purpose and wire

No wire change. The owner reported that the four downtime screens looked messy and disorganised with the wrong placement and spacing, and traced that back to the instruction to copy the Roster and Map Select card designs. That instruction is retired: the rounded card with a drop shadow is gone from the package, and the screens are rebuilt as posters - compositions that span 1920x1080 with one hero and everything else quiet.

### 29.2 Surface plan

| Element | Rule |
|---|---|
| the hero | the tournament logo from `scheduleOverlay.tournamentLogoUrl`, at the full width of the left column - 520px in the Spine, 597px in the Aperture - up to 300px tall in the Spine and 420px in the Aperture, `object-fit: contain`, centred. Absent when there is no logo: the block disappears and nothing takes its place. |
| the Spine column | x43, 520 wide, a solid `--fgc-surface` plate, square corners, a 1px `--fgc-line-strong` right edge, no radius, no shadow |
| the state title | Archivo Black 64px uppercase, wrapping, never ellipsised, never below 40px |
| the Spine list row | 92px, four cells: the WHEN cell (the date 12px Light muted above the time 22px Black tabular, the round label 12px Light muted under it, blank when there is no time), the home logo 56x56 on the inverse tile, the result chip 22px tall with the score in Archivo SemiBold 15px tabular on `--fgc-surface-inverse`, the away logo 56x56. No names, no abbreviations. |
| the Spine clock | Archivo Black 96px tabular `--fgc-accent` with the 6px `--fgc-accent` live dot beside it, no label, pinned to the column's bottom edge with `margin-top: auto` |
| the video frame | x603, 1274 wide, 16:9, a 1px `--fgc-line-strong` border on `--fgc-surface-raised`, square corners, the media contained and centred, a 240ms crossfade on a change. Hidden when there are no adverts. |
| the bottom strip | x515, 1362 wide, 185 tall, a solid `--fgc-surface-raised` field with a 1px `--fgc-line-strong` top edge. Three independently hiding blocks: the 176px label block reading `UP NEXT` or `LIVE NOW` in Archivo Black 20px `letter-spacing: .14em` in `--fgc-text`; the current match as one tight group (logo 64x64, the SHORT name 28px, the score on the inverse chip 48px, the SHORT name, logo 64x64) with the 3px team-colour ticks; the partner logos drawn on the field under one small letterspaced label. |
| the Aperture left column | x43, 597 wide, TRANSPARENT - no plate, no card, no background - carrying the hero logo, then a solid `--fgc-surface` clock block 200px tall holding the 128px countdown |
| the Aperture right column | x700, 1177 wide, starting on the same top line as the left column |
| the heading | `UPCOMING` Archivo Black 56px uppercase, right-aligned to the column's edge, with a 1px `--fgc-line-strong` rule under it |
| the current-match row | one row between two hairlines: logo 64x64, the name 32px, the score on the inverse chip 48px, the name 32px, logo 64x64 |
| the wide row | 120px, the match group (logo 64x64, the name 32px, the result chip 26px tall with the score in Archivo SemiBold 18px tabular on `--fgc-surface-inverse`, the name 32px, logo 64x64) in the left two thirds, and the WHEN cell right-aligned at the far end: the time 28px Black tabular, the date 13px Light muted above it, the round label 13px Light muted below it |
| the ending screen | the `FRUITERRA` wordmark centred 180px above the message, the message in Archivo Black 128px uppercase wrapping before it shrinks, no card, no plate, no radius, no shadow |

### 29.3 The shape budget

A card is a plate with a radius and a shadow, and the package has neither. Structure is solid plates with square corners and a 1px hairline edge, hairline rules and type. The only radius left is the small one on the inverse logo tile, paired with its matching `clip-path: inset(0 round var(--fgc-radius-sm))`.

### 29.4 The colour and motion discipline

Orange still marks exactly one thing per frame: the countdown and its live dot on the break screens, the row time on the board, and nothing at all on the ending screen. The next-match marker is a quiet raised surface (`--fgc-surface-muted`), never an accent rule.

One orchestrated moment opens the frame - the hero settles (opacity 0 to 1 with a 0.98 to 1 scale, 620ms), the clock arrives 120ms later, the rows step in 60ms apart - and then the screen rests. The live dot breathes on a 4s cycle and the canonical lattice drifts on its 72s cycle.

### 29.5 The source guards

`the_downtime_overlays_do_not_repeat_one_card_recipe` (at most one drop shadow and at most six radii per file), `the_ending_screen_is_a_full_frame_message` (no shadow, the wordmark present), `the_board_left_column_is_transparent_and_carries_the_tournament_logo`, `the_next_match_marker_never_spends_the_accent`, and the existing `the_downtime_overlays_keep_one_accent_job` (0 accent usages on the ending screen, 2 on the break screens, 1 on the board).

### 29.6 Retired-value purge map

| Retired | Replaced by |
|---|---|
| the rounded card with the drop shadow | a solid plate with square corners and a 1px hairline edge |
| the 22px team names in a 104px row | 32px names in a 120px row |
| the accent rule on the next-match row | a quiet raised surface |
| the `--fgc-row-accent` alias | nothing - the accent is used once per frame and named |
| the ending card | the message on the field |

### 29.7 Verification

`cargo fmt --all -- --check` (red only in two files owned by another lane), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `git diff --check` all pass, with the overlay suite standing at 79 tests. The frames were opened in the in-app browser at 1920x1080 and measured. They have not been looked at in OBS, so the visual pass remains with the owner.
