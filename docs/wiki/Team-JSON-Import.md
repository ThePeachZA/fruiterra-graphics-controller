# Team JSON Import

The **Teams** view can import one team from one JSON file. This is the file
format for a Google Sheets export: one row becomes one object, and the roster
is nested under that object. The importer is UI-only; there is no CLI flag.

## Import a team

1. Open **Teams**.
2. Select **Import team**.
3. Choose **Create new team** or **Update or create by ID**.
4. Select **Select JSON file**, then choose a version 1 JSON file.
5. Check the preview, then select **Import team**.

The app validates the whole file before it downloads any image. It applies the
team and its assets in one step. If a field is invalid, or an image cannot be
downloaded, nothing changes in the project.

## Choose create or upsert

| Mode | Behaviour |
|---|---|
| **Create new team** | Always adds a new team. Any `id` in the file is ignored. Use this for a fresh Sheets row. |
| **Update or create by ID** | Requires `team.id`. If a team with that ID exists, it is replaced, so tournament and match references keep pointing at it. If not, the team is created with that exact ID. |

Re-importing the same file in upsert mode gives the same result. Player IDs
from the file are preserved. If a player has no `id`, the importer derives a
stable ID from the team ID and roster position.

## File schema

The current import schema version is **1**. The application's internal save
file uses a different schema version; do not copy `schemaVersion` from
`app.json`.

```json
{
  "schemaVersion": 1,
  "team": {
    "id": "team-8f1c",
    "name": "Fruit Snakes",
    "tag": "FRU",
    "color": "#7C3AED",
    "textColor": "#FFFFFF",
    "colorFromLogo": false,
    "textColorFromLogo": false,
    "computedContrast": false,
    "auxColor": "#1A1A24",
    "logoUrl": "https://example.com/fru-logo.png",
    "logoBackground": false,
    "players": [
      {
        "id": "player-cam",
        "name": "Cameron",
        "role": "support",
        "position": "core",
        "portraitUrl": "https://example.com/cam.png",
        "featuredHeroUrl": "https://example.com/hero.png",
        "pronouns": "they/them"
      }
    ]
  }
}
```

### Root fields

| Field | Type | Required | Notes |
|---|---|---|---|
| `schemaVersion` | integer | Yes | Must be `1`. |
| `team` | object | Yes | The team to import. |

### Team fields

| Field | Type | Required | Default when omitted | Notes |
|---|---|---|---|---|
| `id` | string | For upsert | New ID in create mode | Stable identifier. Cannot contain whitespace. |
| `name` | string | Yes | — | 1–32 characters. Trimmed. |
| `tag` | string | No | `TAG` | 3–4 letters or digits. |
| `color` | string | No | `#7C3AED` | `#RRGGBB`. |
| `textColor` | string | No | `#FFFFFF` | `#RRGGBB`. |
| `colorFromLogo` | boolean | No | `false` | Sample the logo for the background colour. |
| `textColorFromLogo` | boolean | No | `false` | Sample the logo for the text colour. |
| `computedContrast` | boolean | No | `false` | Compute a high-contrast text colour. |
| `auxColor` | string | No | `#1A1A24` | `#RRGGBB`. |
| `logoUrl` | string | No | No logo | Absolute HTTPS URL. |
| `logoBackground` | boolean | No | `false` | Show the logo on its own background. |
| `players` | array | No | Empty roster | Ordered list of player objects. |

### Player fields

| Field | Type | Required | Default when omitted | Notes |
|---|---|---|---|---|
| `id` | string | No | Derived from team ID and index | Cannot contain whitespace. Must be unique in the roster. |
| `name` | string | Yes | — | 1–24 characters. Trimmed. |
| `role` | string | No | `damage` | `tank`, `damage` or `support`. |
| `position` | string | No | `core` | `core`, `sub`, `manager` or `coach`. |
| `portraitUrl` | string | No | No portrait | Absolute HTTPS URL. |
| `featuredHeroUrl` | string | No | No hero art | Absolute HTTPS URL. |
| `pronouns` | string | No | None | Up to 24 characters. |

Unknown fields are rejected at every level. Wrong types, bad colours, bad
slugs, overlong names and non-HTTPS URLs are reported together with their JSON
path, for example `team.players[0].role`.

## Image rules

- Only absolute `https://` URLs are accepted. `http://`, `file://`, relative
  URLs and URLs with credentials are rejected.
- URLs are checked before any request is made.
- Images are downloaded with a 10 second timeout and a hard size limit.
- The file type must be PNG, JPEG, WebP, GIF or SVG. The downloaded bytes, not
  the URL extension, decide the type.
- SVG content is sanitised before it is stored.
- Identical URLs in one import share one asset record. Identical bytes across
  imports share one blob on disk.

If an image fails, the error names the field that caused it. No team, player or
asset is added to the project.
