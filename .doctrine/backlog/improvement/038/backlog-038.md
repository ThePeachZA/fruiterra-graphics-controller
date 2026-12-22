# IMP-038: Polish sidebar to sidebar-polish spec

## Context
Nav sidebar exists (`IMP-002` collapsible nav sidebar, closed). Requested cleanup per `sidebar-polish` skill.

## Scope
- Audit current app sidebar against `.agents/skills/sidebar-polish` rules.
- Apply tokenized geometry (5 knobs + derived tokens) for sidebar + adjacent top bar.
- Enforce 5 alignment rules: one icon spine; one label start edge; mirrored right-side actions/counts/chevrons; 0px gap inside groups, section spacing between groups; shared band height + radius.
- Align header/footer/main top-bar midline (`--sb-band`); keep controls on one radius family.
- Verify motion/interaction: color-only hover, section/collapse timing/easing, reduced-motion.
- If collapsed rail remains: meet collapse contract (width `row+2*pad`, icons stay on spine, button lands on spine, rows do not jump, labels clip/fade, counts -> dot, no clipped focus/tooltip).

## Constraints
- No route changes (7 destinations unchanged).
- Preserve a11y: accessible names, keyboard nav, focus-visible, tooltips/titles, aria state; labels not removed from accessibility tree.
- Reuse existing icon set/theme tokens; no unrelated visual redesign.

## Acceptance criteria
- [ ] Passes `sidebar-polish` section 5 checklist.
- [ ] If collapse/rail exists, passes section 6.5 checklist.
- [ ] No nav/a11y regression.

## Progress (2026-12-22)
- Implemented in `crates/app/src/app.rs` + `crates/app/assets/app.css`.
- Removed dead `fgc-nav__soon` milestone markup/CSS (all 7 destinations are implemented); added `aria_expanded` to the collapse toggle; footer regrouped into a status row plus a report/version meta row.
- Header, page header and footer now all use `--sb-band` (64px) so their midlines match the main top bar; `.fgc-nav` gap is 0 so rows touch; nav rows use symmetric `--sb-inset` padding; nav/toggle icons use `stroke-width: 1.5`; reduced-motion block widened to `.fgc-app, .fgc-app *`.
- Collapse rail fix: the sidebar separator moved from `border-right` to an inset box-shadow (keeps content width exactly `--sidebar-width-icon`), collapsed rows use `gap: 0`/`justify-content: flex-start`, and the faded label is absolutely positioned so it leaves the flex layout and the icon stays on the `--sb-spine`.
- Verified: `cargo fmt --all -- --check`, `cargo check -p fgc-app --all-targets`, `cargo clippy -p fgc-app --all-targets -- -D warnings` clean. Geometry harness (Playwright, `.gridlines/`) measured spine 32px, textX 54px, toggle centre 32px collapsed / 224px open, nav item + icon centre 32px, drift 0.00.
- Pending: owner manual UI QA, then commit.
- Owner QA: approved 2026-12-22. Shipped in `ede9c09 fix(ui): polish sidebar geometry and asset card actions`. Item closed.
