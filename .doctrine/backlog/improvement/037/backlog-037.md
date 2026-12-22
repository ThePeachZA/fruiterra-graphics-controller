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
- [ ] App can check latest GitHub release (on startup/manual; configurable).
- [ ] When newer version exists, UI shows clear notification with version and release link.
- [ ] Preferred path: user can trigger update flow from notification (download/install) for supported install type.
- [ ] If auto-install unsupported, notification fallback ships (no silent failure).
- [ ] Update check/install errors are surfaced clearly; no crash, no partial install corruption.
