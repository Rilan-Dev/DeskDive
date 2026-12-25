# Autonomous Agent Architecture — Assessment Baseline

Updated: 2026-12-25. Implementation status: PARTIAL / WORK IN PROGRESS.

## Required lifecycle

Objective creation → task decomposition → fresh observation → semantic target selection → validated action block → execution → result verification → checkpoint → next block → independent objective verification → final response.

Action-block limits are safety and provider-contract concerns. Do not simply raise/remove the three-action limit; the objective coordinator must schedule bounded validated blocks and preserve the single execution owner.

## Existing areas inspected

- `src/control/block.rs`: hard bound of three actions per provider block.
- `src/control/validation.rs`, `src/control/work.rs`: action/evidence validation and serialized execution.
- `src/control/owner.rs`, `src/control/owner/dialogue/turn.rs`, `src/control/owner/session.rs`: turn lifecycle, provider events and settlement.
- `src/models/brain/tools.rs`, `src/models/exchange/interactive.rs`: tool protocol and provider continuation.

## Branch and worktree audit

The active implementation worktree is `/docker/DeskDive-autonomous`, branch `feature/autonomous-task-execution`, HEAD `26406f0`. It is five commits ahead of `upstream/main` and has user/work-in-progress changes that must be preserved. Its committed branch history includes upstream synchronization, the opt-in voice barge-in change, and a small Brain instruction update requiring a complete objective and safe recovery.

The dirty worktree contains an objective lifecycle state model and turn-scoped transitions, plus tests for eight provider-driven blocks and 24 sequential actions. These are not yet committed or accepted. They preserve the three-action block cap; they do not yet prove planning/decomposition, recovery, interruption/resume, or independent objective verification. A previous preview-worktree note incorrectly claimed the named branch had no autonomous changes; that conclusion compared only the remote branch and missed this separate worktree.

The voice commit `b16250e` adds bounded `DESKDIVE_BARGE_IN_RMS_RATIO` (default remains 1.5) and opt-in RMS trace diagnostics. No repeated physical Windows acceptance or device/race evidence is recorded.

## Current lifecycle change review

`ObjectiveState` distinguishes accepted, planning, executing, verifying, recovering, suspended, approval/clarification waits, and terminal outcomes. Transitions are scoped to the objective's turn and reject stale updates after terminal state. This is in-memory session state, not durable task persistence. Settlement currently maps a command-level `Completed` outcome to objective `Completed`; confirm that the outcome entails objective-level verification before treating this as final. Cancellation/stop are suspended; failed or applied-unverified outcomes are recovering.

Open questions before acceptance:
- Define legal state transitions, especially whether a failed/suspended objective can resume under a later turn.
- Separate command/block completion from objective completion and require independent verification.
- Define checkpoint contents, privacy limits, expiration, and restart recovery.
- Cover clarification, approval, physical takeover, emergency stop and superseding user requests.
- Bound retries and demonstrate no duplicate dispatch after ambiguous receipts.

## Safety invariants

- A single writer retains authority over desktop input.
- User interruption, physical takeover and emergency stop preempt normal work.
- Fresh evidence and generation/observation validation gate actions.
- Retries are bounded and loop-detected.
- A model completion statement is not objective proof.
- Persist only task checkpoints that are safe and privacy-scoped; do not persist raw transcripts by default.
