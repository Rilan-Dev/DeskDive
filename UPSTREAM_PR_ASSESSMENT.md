# Upstream PR Assessment

Updated: 2026-12-25. This is a checkpoint, not acceptance evidence.

| PR | Change | Disposition / status | Required evidence |
|---|---|---|---|
| #278 | Turkish localization | Published at historical commit 5256953; functional acceptance pending | Locale regression and full catalog checks |
| #285 | Opt-in voice transcript diagnostics | Local merge conflict resolved by adapting into `dialogue/turn.rs`; tests pending | Focused and full regression, remote push, CI |
| #226 | Niri Wayland capture | Pending | Review current source/deps, Wayland tests |
| #228 | Wayland virtual pointer/keyboard | Pending; depends on #226 | Review security gates and test with #226 |
| #154 | Hybrid Wayland/XWayland | Pending; compare with #190/#10 input approaches | Backend compatibility and feature tests |
| #10 | KDE input integration | Pending; competing Linux input surface possible | Platform-driver isolation and regression |
| #225 | macOS accessibility diagnostics | Pending | Native macOS compile/test |
| #46 | macOS application packaging | Pending | Packaging, signing expectations and install tests |

Earlier integrated PR identifiers from the checkpoint: #190, #212, #213, #215, #220, #221, #284, #296, #297, #303, #304, #309. This table does not assert those are functionally accepted.

For every PR, compare against the current upstream mirror, identify supersession/overlap, preserve contributor ancestry, then record source commit, tests, and resulting integration commit. Do not call a PR integrated based only on a branch or patch existing.
