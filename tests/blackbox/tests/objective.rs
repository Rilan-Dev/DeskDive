//! Blackbox unit tests for the pure objective lifecycle in `deskdive-core`.
//!
//! Upstream keeps production crates free of in-crate test modules; these tests
//! exercise the public API of `deskdive_core::objective` from outside the crate.
use deskdive_core::objective::{
    ActionReceipt, CheckpointError, ObjectiveCompletionEvidence, ObjectiveId, ObjectiveState,
    ObjectiveTracker, VerificationFailure, VerificationSource,
};
use deskdive_core::{
    Action, EffectDisposition, LogicalEffectId, ObservationRef, ProposalSource, ViewportTransform,
};

fn tracker() -> ObjectiveTracker {
    let mut tracker = ObjectiveTracker::new();
    tracker.set_now_unix_ms(1_700_000_000_000);
    tracker
}

fn fresh(id: u64, confirmed: bool, verified_by: VerificationSource) -> ObjectiveCompletionEvidence {
    ObjectiveCompletionEvidence {
        observed_after: ObservationRef {
            surface_id: 1,
            observation_id: id,
            transform: ViewportTransform {
                monitor_id: "test".to_string(),
                virtual_x: 0,
                virtual_y: 0,
                width: 2560,
                height: 1440,
                scale_factor: 1.25,
            },
            roi: None,
        },
        verified_by,
        effect_confirmed: confirmed,
    }
}

#[test]
fn new_instruction_supersedes_unresolved_objective_without_completing_it() {
    let mut t = tracker();
    let first = t.accept(1, 0, "Open Calculator");
    assert!(t.transition(1, ObjectiveState::Executing));
    let second = t.accept(2, 0, "Open Notepad");
    assert_ne!(first.id, second.id);
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Accepted);
    assert!(!t.transition(1, ObjectiveState::Completed));
    assert_eq!(t.objective().unwrap().text, "Open Notepad");
}

#[test]
fn provider_success_alone_never_completes_an_objective() {
    let mut t = tracker();
    t.accept(1, 0, "Calculate 7 + 5");
    assert!(
        !t.verify_completion(1, &fresh(10, false, VerificationSource::Decider))
            .is_ok()
    );
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Accepted);
    assert!(t.transition(1, ObjectiveState::Verifying));
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Verifying);
}

#[test]
fn settlement_requires_a_fresh_observation_and_no_outstanding_effects() {
    let mut t = tracker();
    t.accept(1, 0, "Calculate 7 + 5");
    let effect = LogicalEffectId(7);
    t.note_proposed(effect, ProposalSource::Duplex, &Action::Release, Some(3), 0);
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Executing);
    // Still in flight.
    assert_eq!(
        t.verify_completion(1, &fresh(20, true, VerificationSource::Decider)),
        Err(VerificationFailure::OutstandingEffects)
    );
    t.settle_effect(effect, EffectDisposition::Applied, Some(5));
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Verifying);
    // Stale frame.
    assert_eq!(
        t.verify_completion(1, &fresh(5, true, VerificationSource::Decider)),
        Err(VerificationFailure::StaleObservation)
    );
    // Fresh frame but not confirmed.
    assert_eq!(
        t.verify_completion(1, &fresh(6, false, VerificationSource::Decider)),
        Err(VerificationFailure::NotConfirmed)
    );
    assert_eq!(
        t.verify_completion(1, &fresh(6, true, VerificationSource::Decider)),
        Ok(ObjectiveState::Completed)
    );
    assert!(t.objective().unwrap().state.terminal());
    assert!(!t.transition(1, ObjectiveState::Executing));
}

#[test]
fn consequential_objectives_require_operator_confirmation() {
    let mut t = tracker();
    t.accept(1, 0, "Send the email to Dana");
    t.mark_consequential();
    assert_eq!(
        t.verify_completion(1, &fresh(9, true, VerificationSource::Decider)),
        Err(VerificationFailure::NeedsOperatorConfirmation)
    );
    assert_eq!(
        t.objective().unwrap().state,
        ObjectiveState::AwaitingApproval
    );
    assert_eq!(
        t.verify_completion(1, &fresh(10, true, VerificationSource::HumanReview)),
        Ok(ObjectiveState::Completed)
    );
}

#[test]
fn failed_effects_block_completion_and_fail_the_objective_after_bounded_retries() {
    let mut t = ObjectiveTracker::with_max_consecutive_failures(2);
    t.set_now_unix_ms(1);
    t.accept(1, 0, "Open the report");
    let first = LogicalEffectId(1);
    t.note_proposed(first, ProposalSource::Brain, &Action::Release, Some(1), 0);
    t.settle_effect(
        first,
        EffectDisposition::Rejected {
            reason: "off-screen".into(),
        },
        None,
    );
    assert_eq!(t.consecutive_failures(), 1);
    assert_eq!(
        t.verify_completion(1, &fresh(5, true, VerificationSource::HumanReview)),
        Err(VerificationFailure::FailedEffects)
    );
    t.note_rejected_proposal();
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Failed);
}

#[test]
fn late_receipt_keeps_the_identity_of_the_objective_that_opened_it() {
    let mut t = tracker();
    let first = t.accept(1, 0, "first objective");
    let effect = LogicalEffectId(3);
    t.note_proposed(effect, ProposalSource::Duplex, &Action::Release, Some(1), 0);
    let second = t.accept(2, 0, "second objective");
    let late = t
        .settle_effect(effect, EffectDisposition::Applied, Some(2))
        .unwrap();
    assert_eq!(late.objective_id, first.id);
    assert_eq!(t.receipts()[0].objective_id, first.id);
    let checkpoint = t.checkpoint().unwrap();
    assert_eq!(checkpoint.objective.id, second.id);
    assert!(checkpoint.receipts.is_empty());
    assert_eq!(t.objective().unwrap().state, ObjectiveState::Accepted);
}

#[test]
fn recovery_rebinds_only_resumable_objectives() {
    let mut t = tracker();
    let original = t.accept(4, 1, "finish the report");
    let effect = LogicalEffectId(2);
    t.note_proposed(effect, ProposalSource::Brain, &Action::Release, Some(1), 0);
    t.settle_effect(
        effect,
        EffectDisposition::AppliedUnverified { reason: "?".into() },
        Some(2),
    );
    let checkpoint = t.checkpoint().unwrap();
    assert!(checkpoint.may_resume_after_fresh_observation());
    assert!(checkpoint.recovery_prompt().contains("finish the report"));
    assert!(checkpoint.recovery_prompt().contains("do not replay"));

    let mut restored = tracker();
    assert!(restored.restore(&checkpoint));
    assert_eq!(restored.objective().unwrap().id, original.id);
    assert!(restored.rebind_recovery(9, 3));
    assert_eq!(
        restored.objective().unwrap().state,
        ObjectiveState::Recovering
    );
    assert_eq!(restored.objective().unwrap().turn_id, 9);
    assert_eq!(restored.objective().unwrap().generation_id, 3);
    assert_eq!(restored.receipts().len(), 1);

    assert!(restored.transition(9, ObjectiveState::Cancelled));
    assert!(!restored.rebind_recovery(10, 4));
    assert!(!restored.restore(&restored.checkpoint().unwrap()));
}

#[test]
fn checkpoint_validation_rejects_foreign_receipts_and_bad_schema() {
    let mut t = tracker();
    t.accept(1, 0, "valid");
    let mut checkpoint = t.checkpoint().unwrap();
    checkpoint.receipts.push(ActionReceipt {
        objective_id: ObjectiveId(42),
        effect_id: LogicalEffectId(1),
        source: ProposalSource::Cli,
        summary: "foreign".into(),
        disposition: Some(EffectDisposition::Applied),
        observation_id: None,
        mono_us: 0,
    });
    assert_eq!(
        checkpoint.validate(),
        Err(CheckpointError::ReceiptForOtherObjective)
    );
    checkpoint.receipts.clear();
    checkpoint.schema_version = 99;
    assert_eq!(checkpoint.validate(), Err(CheckpointError::Schema(99)));
}

#[test]
fn objective_ids_are_unique_within_a_process() {
    let ids: std::collections::HashSet<ObjectiveId> = (0..1_000u64)
        .map(|nonce| ObjectiveId::generate(1_700_000_000_000, nonce))
        .collect();
    assert_eq!(ids.len(), 1_000);
}

#[test]
fn checkpoint_serializes_without_screen_payloads() {
    let mut t = tracker();
    t.accept(1, 0, "take a note");
    let json = serde_json::to_string(&t.checkpoint().unwrap()).unwrap();
    assert!(json.contains("\"schema_version\":1"));
    assert!(!json.contains("pixels"));
    assert!(!json.contains("encoded"));
}
