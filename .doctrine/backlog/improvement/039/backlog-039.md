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
