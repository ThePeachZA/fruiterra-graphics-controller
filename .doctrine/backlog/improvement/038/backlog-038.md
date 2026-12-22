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
