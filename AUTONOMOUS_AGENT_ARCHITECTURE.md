# Autonomous Agent Architecture — Assessment Baseline

Updated: 2026-12-25. Implementation status: PENDING.

## Required lifecycle

Objective creation → task decomposition → fresh observation → semantic target selection → validated action block → execution → result verification → checkpoint → next block → independent objective verification → final response.

Action-block limits are safety and provider-contract concerns. Do not simply raise/remove the three-action limit; the objective coordinator must schedule bounded validated blocks and preserve the single execution owner.

## Existing areas to inspect

- `src/control/block.rs`
- `src/control/validation.rs`
- `src/control/work.rs`
- `src/control/owner.rs`
- `src/control/owner/dialogue.rs`
- `src/control/owner/dialogue/turn.rs`
- `src/models/brain/tools.rs`
- `src/models/exchange/interactive.rs`

The autonomous feature branch was compared against `development/autonomous-agent`: the diff spans about 70 files and includes thousands of removals across platform drivers, HUD, TUI and tests. Do not merge it wholesale. Isolate feature commits and review each against the current architecture first. The Windows voice commit b16250e is a small opt-in RMS-ratio/trace change in `src/models/brain/echo.rs`; it preserves the default 1.5 threshold, but still needs dedicated tests and Windows acceptance before reuse.

## Safety invariants

- A single writer retains authority over desktop input.
- User interruption, physical takeover and emergency stop preempt normal work.
- Fresh evidence and generation/observation validation gate actions.
- Retries are bounded and loop-detected.
- A model completion statement is not objective proof.
- Persist only task checkpoints that are safe and privacy-scoped; do not persist raw transcripts by default.
