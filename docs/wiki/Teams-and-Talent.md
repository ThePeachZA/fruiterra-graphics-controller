# Teams and Talent

Teams hold the identity, colours and roster that the scoreboard and roster
overlays display. Talent holds the people shown by the casters overlay and the
interview desk.

## Teams

Open **Teams** in the sidebar. The left panel lists every team and shows its
tag, name, colour and player count.

### Create a team

1. Select **+ New team**.
2. The new team is selected automatically and opens on **Team Info**.

### Import a team from JSON

Select **Import team** to load one team from a version 1 JSON file. First choose
whether to create a new team or update an existing one by its stable ID, then
select **Select JSON file**. The file can be exported from a Google Sheets
template. Image URLs are downloaded over HTTPS, and the whole file is checked
before anything is changed. See [Team JSON Import](Team-JSON-Import) for the
schema and rules.

### Team Info

| Field | What it does |
|---|---|
| **Team name** | The full name shown on the overlays. |
| **Team tag** | The short tag, usually 3–4 letters. |
| **Record** | Free text such as `12-3`, shown on the scoreboard. |
| **Team logo** | An image from the **Logo** category in Assets. Choosing a logo samples the team's colours automatically; adjust them below if needed. |
| **Background** | The team's primary colour. |
| **Text** | The colour used for text on the team's background. |
| **Logo background** | The colour used behind the logo when a separate logo background is enabled. |
| **Separate logo background** | Off by default. When off, the logo uses the normal background colour. Turn it on to place the logo on its own colour. |

The **Preview** panel shows the badge and the scoreboard treatment as you edit.
Changes save automatically.

### Players

1. Select the **Players** tab.
2. Select **+ Add player**.
3. Fill in the player fields:

| Field | What it does |
|---|---|
| **Player name** | The name shown on the roster overlay. |
| **Role** | **Tank**, **Damage** or **Support**. |
| **Position** | **Starter**, **Sub** or **Coach**. |
| **Portrait** | An image from the **Portrait** category. |
| **Featured hero** | An image from the **Hero** category. |
| **Pronouns** | Optional. |

4. Select **Done** to return to the roster list.

The roster list shows each player's portrait, role, hero and position. Select a
player card to edit that player again. Reordering players is not available in
version 1.

### Delete a team

Select **Delete team** on **Team Info**.

If the team is used by the current match or by a tournament, the app lists every
reference and asks you to confirm. **Remove references and delete** clears those
references and removes the team. **Cancel** keeps the team.

## Talent

Open **Talent** in the sidebar.

### Create a talent member

1. Select **+ Add talent**.
2. Fill in the fields:

| Field | What it does |
|---|---|
| **Display name** | The name shown on the overlay. |
| **Real name** | Optional. |
| **Pronouns** | Optional. |
| **Portrait** | An image from the **Portrait** category. |
| **Social** | Platform, handle and an optional profile URL. |

3. Changes save automatically.

The on-air role is not stored on the person. Set **Role** on each talent
assignment card in **Match Controller → Talent**: **Caster**, **Host**,
**Analyst**, **Interviewer** or **Other**. The same person can take a different
role in another match.

Deleting a talent member clears them from the current match's talent
assignments and interview.

## Image pickers

Team, player and talent image fields use the asset picker. Pickers can select an
existing asset, clear the selection, or upload a new image directly into the
relevant category.

## Related pages

- [Match Controller](Match-Controller)
- [Assets](Assets)
- [Tournament](Tournament)
