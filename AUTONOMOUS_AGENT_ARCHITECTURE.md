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

## Branch audit

`origin/feature/autonomous-task-execution` is based on `origin/main` and differs from it only by commit b16250e: 17 lines in `src/models/brain/echo.rs` adding bounded `DESKDIVE_BARGE_IN_RMS_RATIO` (default remains 1.5) and opt-in RMS trace diagnostics. It contains no autonomous task execution implementation despite the branch name. The earlier huge diff against `development/autonomous-agent` came from comparing different upstream histories, not thousands of feature changes. Do not merge it as an autonomous implementation.

The Windows voice commit still needs dedicated tests and physical acceptance. It does not change the default threshold or authorization, but no evidence was gathered for ongoing microphone capture, interrupt races, or Windows devices.

## Safety invariants

- A single writer retains authority over desktop input.
- User interruption, physical takeover and emergency stop preempt normal work.
- Fresh evidence and generation/observation validation gate actions.
- Retries are bounded and loop-detected.
- A model completion statement is not objective proof.
- Persist only task checkpoints that are safe and privacy-scoped; do not persist raw transcripts by default.
