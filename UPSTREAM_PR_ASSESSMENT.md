# Upstream PR Assessment

Updated: 2026-12-25. This is a checkpoint, not complete functional acceptance.

| PR | Change | Disposition / status | Evidence / remaining |
|---|---|---|---|
| #278 | Turkish localization | Previously integrated at 5256953; catalog compatibility now passes | Locale test passed in the PR #285 workspace |
| #285 | Opt-in voice transcript diagnostics | Integrated and pushed as merge commit 93adf7a to fork branch integration/pr220-review; upstream PR is closed | Local check, Clippy, lib/control/CLI/contracts tests passed; no CI run for fork commit |
| #226 | Niri Wayland capture | Pending | Review current source/deps and Wayland behavior |
| #228 | Wayland virtual pointer/keyboard | Pending; depends on #226 | Review authorization gates and test with #226 |
| #154 | Hybrid Wayland/XWayland | Pending; compare with #190/#10 input approaches | Backend compatibility and feature tests |
| #10 | KDE input integration | Pending; possible overlap with other Linux input changes | Driver isolation and regression |
| #225 | macOS accessibility diagnostics | Pending | Native macOS compile/test |
| #46 | macOS application packaging | Pending | Packaging and install tests |

Earlier integrated PR identifiers from the checkpoint: #190, #212, #213, #215, #220, #221, #284, #296, #297, #303, #304, #309. This does not assert functional acceptance.

For every remaining PR, compare against the current upstream mirror, identify supersession/overlap, preserve ancestry, and record source commit, tests and resulting integration commit. Do not merge a stale branch wholesale or call a patch integrated based only on its existence.
