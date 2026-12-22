# IMP-039: Consistent asset card actions and settings layout

## Context
Assets view (`crates/app/src/views/assets.rs`) shows per-asset actions/settings with mixed button variants/sizes/labels and type-specific options (map game mode, hero properties/ban icon/transparent/badge). Layout feels messy/inconsistent.

## Problem
- Action buttons and settings controls have inconsistent visual weight/size/spacing.
- Different asset types expose different options; current layout does not normalize this.
- Harder to scan/use quickly; risk of misclicks.

## Scope
- Define consistent action pattern for asset cards/list items across all asset types.
- Normalize control sizes, spacing, alignment, icon usage, and label/tooltip rules.
- Use icon buttons (with accessible names/tooltips; text where needed) for common actions; keep destructive action visually distinct but same size family.
- Handle type-specific options (e.g. map `Game mode`, hero properties) via consistent slots/sections so cards align.

## Design direction (from make-interfaces-feel-better)
- Same hit target/height for action controls (desktop >=40px; touch >=44px where applicable).
- One icon set/stroke weight; icons use `currentColor`; outline default.
- Keep labels/tooltips/`aria-label` explicit; no icon-only ambiguity.
- Stable layout: fixed action row/grid, no jumpy wrapping; align to shared spacing/radius tokens.
- Destructive action separated (position/color), not mixed into primary flow.

## Constraints
- No behavior change to asset operations (import/replace/rename/delete/properties/game-mode) except layout/usability.
- Preserve keyboard/focus/tooltip/a11y behavior.
- Reuse existing button/component/token system; no new styling system.

## Acceptance criteria
- [ ] Asset cards use consistent button/control sizes and spacing across categories.
- [ ] Common actions share one icon/button pattern with accessible names + tooltips.
- [ ] Type-specific settings render in consistent slots/sections; unsupported options do not break alignment.
- [ ] Destructive action is visually distinct but layout-consistent.
- [ ] No functional/a11y regression in Assets view.

## Progress (2026-12-22)
- Implemented in `crates/app/src/views/assets.rs` + `crates/app/assets/assets.css`.
- One action pattern per card: fixed bottom action row (`border-top` separator, no wrapping) holding 40px icon buttons — `Properties…` (hero only, `SlidersHorizontal`), `Replace…` (`RefreshCw`), `Rename` (`Pencil`), then a divider and `Delete` (`Trash2`) as the visually distinct destructive action. Hero cards keep a spacer slot so every card's action row aligns column-for-column.
- Type-specific options moved into a dedicated `fgc-asset-card__options` slot (map `Game mode` select) with `aria_label` naming the asset; body grows to fill so cards keep one height.
- Sizing normalised: icon buttons 40px, `Game mode` select and filter chips 40px, pager and dialog buttons on `ButtonSize::Lg` (40px).
- Icons: Lucide only, 16px, `stroke-width: 1.5`, `currentColor`; each icon button carries an `aria_label` ("Delete {name}") plus a `title` tooltip, and the glyph is `aria-hidden`.
- Destructive styling uses the existing `--fgc-danger` token at higher specificity than the vendored button stylesheet (danger border + danger text, tinted hover).
- Verified: `cargo fmt --all -- --check`, `cargo check -p fgc-app --all-targets`, `cargo clippy -p fgc-app --all-targets -- -D warnings` clean. Harness (`.gridlines/asset-card.html` + Playwright) measured 40x40 action buttons, 6px gaps, 16px svg at `stroke-width: 1.5px`, danger border `oklab(... / 0.55)`, identical hero/map card heights (420.3px) and aligned per-card action offsets.
- Pending: owner manual UI QA, then commit.
- Owner QA: approved 2026-12-22. Shipped in `ede9c09 fix(ui): polish sidebar geometry and asset card actions`. Item closed.
