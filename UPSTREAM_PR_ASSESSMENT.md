# Upstream PR Assessment

Updated: 2026-12-25. Scope: the 20 PRs tracked for this integration effort. Current upstream main was fetched to e2d5cd4.

| PR | Change | Disposition | Evidence / remaining |
|---|---|---|---|
| #10 | KDE Wayland input via KWin fake-input and a safety beacon | DEFERRED; do not merge | Upstream maintainer deferred with #154 until verified Wayland physical-takeover/confirmation safety is resolved. Huge input surface; current branch needs a human line-by-line review and live Plasma validation. |
| #46 | Optional macOS .app packaging | OPEN / DEFERRED | Companion packaging branch targets v0.4.0; keep separate from core until rebased against current macOS tray/release and signing/notarization requirements are defined. |
| #154 | Hybrid Wayland capture + XWayland input | DEFERRED; do not merge | Maintainer states hybrid X11 input cannot safely inherit physical monitoring over native Wayland surfaces; `intervention: None` and capture-only/fail-closed are required until shared verified monitor exists. |
| #190 | Wayland RemoteDesktop input | Integrated in preview history | Merge 7c41f26; later Wayland safety work still requires current-architecture review. |
| #212 | Worker Python diagnostic | Integrated in preview history | Merge ada3965. |
| #213 | Gemini normalized-coordinate guidance | Integrated in preview history | Merge 3274758. |
| #215 | Control settings docs | Integrated in preview history | Merge 79d3a57. |
| #220 | Ollama prefix diagnostics | Integrated | Merge 0fa7666; preserve endpoint probe regression tests. |
| #221 | Windows ARM64 TLS | Integrated in preview history | Merge 6f9576b. |
| #225 | macOS Accessibility diagnostics | SUPERSEDED upstream | Closed by maintainer; diagnostic specificity consolidated with attribution at upstream commit 0bf4317. |
| #226 | Niri native capture/layer-shell/read-only focus metadata | QUEUED FOR CONSOLIDATION; not yet in current main | Open PR; maintainers asked to wait for v0.4.2 consolidation. Current upstream tree has no Niri implementation. Port after architecture review rather than merging stale branch. |
| #228 | Niri/wlroots virtual input plus evdev monitor | PAUSED DRAFT; do not merge | Depends on #226. Maintainers require shared monitor first and real-device takeover latency, hotplug fail-closed, and proof virtual input cannot trigger false takeover; trusted confirmation remains unavailable. |
| #278 | Turkish UI locale | Integrated at 5256953 | Locale slot test passes in current integration worktree. |
| #284 | macOS Cmd+V/paste | Integrated in preview history | Merge 9c92bb3. |
| #296 | runtime.lock docs | Integrated in preview history | Merge 5a6d7c1. |
| #297 | Resident ScreenCaptureKit capture | Integrated in preview history | Merge 59c6d7d; confirm behavior against current macOS code in native acceptance. |
| #303 | Windows step-confirm mouse takeover | Integrated in preview history | Merge 9b27c83. |
| #304 | Preserve CLI exit status on stderr failure | Integrated in preview history | Merge 1c4a632. |
| #309 | PowerShell relative install path | Integrated in preview history | Merge 4c1f2e9. |
| #285 | Opt-in transcript echo | Integrated and pushed as merge 93adf7a | Local compile, Clippy, lib/control/CLI/contracts tests pass. Upstream PR is closed; no Actions run for fork branch. |

Fourteen tracked PRs are integrated. #225 is superseded; five remain pending/deferred (#10, #46, #154, #226, #228). Integration history is not a claim of full platform acceptance.
