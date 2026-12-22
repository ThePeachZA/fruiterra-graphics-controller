# IMP-037: App update check and optional auto-update (GitHub releases)

## Context
App distributed via GitHub Releases (Windows x64 setup/portable). README: no auto-update. Users must manually download new versions.

## Requested scope (2026-12-16)
- Preferred: automatically update app to latest GitHub release.
- Fallback/minimum: notify user when new update is available.

## Design/feasibility notes
- Check latest release via GitHub Releases API; compare semver/tag to current version.
- Windows install modes differ (setup.exe vs portable): auto-install may be feasible for only some modes.
- Safe update flow needs: asset selection, download integrity (checksum/signature), install/replace/rollback rules, permissions/WebView2 considerations.
- Notification-only fallback must still work when auto-install not feasible.
- Update checks must be non-blocking, configurable, and fail safely offline/rate-limited/no release.

## Acceptance criteria
- [x] App can check latest GitHub release (on startup/manual; configurable).
- [x] When newer version exists, UI shows clear notification with version and release link.
- [ ] Preferred path: user can trigger update flow from notification (download/install) for supported install type. — phase 2, still open.
- [x] If auto-install unsupported, notification fallback ships (no silent failure).
- [ ] Update check/install errors are surfaced clearly; no crash, no partial install corruption. — check errors are surfaced now; the install half belongs to phase 2.

## Plan (2026-12-22, owner chose option A)
Phase 1 — notification only (this pass):
- Check `https://api.github.com/repos/ThePeachZA/fruiterra-graphics-controller/releases/latest` on startup (toggleable) and on demand from Settings → Updates.
- Compare the release tag with the running version (`fgc_core::VERSION`, `semver`), show a dismissible banner with the new version and a "View release" link.
- Offline, rate-limited or unparseable responses fail safely: the Settings row shows the failure, no crash, no global error spam.
- QA seam: `FGC_UPDATE_CHECK_URL` (alternate API URL) so the "update available" path can be exercised without a real release. The temporary fake-version seam was removed after QA on owner request.

Phase 2 — auto-install (later pass, still open):
- Download the asset matching the install type (setup.exe vs portable zip), verify `SHA256SUMS.txt`, then run/replace the installer with rollback rules.
- Only feasible for the installer build; portable stays notification-only.

Status: phase 1 shipped; phase 2 (auto-install) is split out as a follow-up.

## Progress (2026-12-22)
Phase 1 implemented, owner QA approved 2026-12-22. Shipped in `0720665`.
- New `crates/app/src/updates.rs`: GitHub Releases check (`Accept: application/vnd.github+json`, `User-Agent: fruiterra-graphics-controller`, 10 s timeout), tag → `semver` parse, comparison against `fgc_core::VERSION`, 7 unit tests.
- `crates/core/src/model.rs`: new `UpdateSettings { check_on_startup }` group, default on, additive (no schema bump); core test `update_checks_default_on_and_round_trip`.
- `crates/app/src/state.rs`: `AppStore` holds the check status; the check runs on startup (when enabled) and on demand, never blocks the UI, ignores concurrent runs, and fails safely.
- `crates/app/src/app.rs`: condensed, dismissible sidebar notice above the footer ("Update available" + version + release-page link), shown only when a newer release exists. The earlier wide banner was dropped after owner review.
- `crates/app/src/views/settings.rs`: third settings tab "Updates" — startup toggle, installed version, latest release state, "Check now", "View release", failure line.
- Verification: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (all suites green), `cargo about generate` output matches the committed `THIRD_PARTY_NOTICES.md` (SHA256 equal), `dx build --desktop` succeeded.
- Phase 2 (auto-install with `SHA256SUMS.txt` verification, installer-only) started 2026-12-22 under deepwork slug `imp-037-auto-update`: pass 0 agrees the trusted-update chain, install-type detection and rollback rules before any code. The `FGC_UPDATE_CHECK_FAKE_VERSION` seam was removed after QA (owner request); `FGC_UPDATE_CHECK_URL` stays as the fixture seam.

## Result (2026-12-22)
- Owner QA approved the sidebar notice (condensed copy: "Update available" + version, dismissible, collapsed rail keeps the icon only) and the Settings → Updates panel.
- Release notes are rendered markdown-aware: headings, bullets and inline `**` markers are stripped so the notice shows a plain sentence.
- QA: the "update available" path was exercised with a temporary fake-version seam (`9.9.9`), which was removed after approval; it is now exercised with `FGC_UPDATE_CHECK_URL` pointed at a fixture. The live check against the GitHub API reports v1.1.0 as up to date.
- Phase 2 (auto-install) is in progress; it stays open until the installer path ships.
