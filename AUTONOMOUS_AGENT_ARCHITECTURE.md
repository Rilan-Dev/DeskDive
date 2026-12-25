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

Existing `feature/autonomous-task-execution` branch must be inspected before reuse. Current branch inventory shows `development/autonomous-agent` at 86b8fac and a separate remote feature branch; no A01–A20 acceptance has been recorded.

## Safety invariants

- A single writer retains authority over desktop input.
- User interruption, physical takeover and emergency stop preempt normal work.
- Fresh evidence and generation/observation validation gate actions.
- Retries are bounded and loop-detected.
- A model completion statement is not objective proof.
- Persist only task checkpoints that are safe and privacy-scoped; do not persist raw transcripts by default.
