//! Persistent user-objective lifecycle for autonomous multi-step execution.
//!
//! [`crate::owner::Owner`] governs *how* one action may execute (authority,
//! press edges, capture barriers). This module governs *why*: the operator's
//! objective that spans many model turns, the action receipts that belong to
//! it, and the independent evidence required before it may be called complete.
//!
//! Invariants (ported from the fork's autonomous runtime onto the v0.6 core):
//!
//! * A provider "done" message or a single successful action never completes
//!   an objective. Completion requires [`ObjectiveCompletionEvidence`] from a
//!   fresh observation that was taken *after* the last settled effect.
//! * A new operator instruction supersedes an unresolved objective; neither
//!   objective is marked complete by that hand-off.
//! * Terminal objectives are never reopened, not by late provider events and
//!   not by recovery after a restart.
//! * Receipts keep the identity of the objective that opened them, so a late
//!   settlement for a superseded objective is never attributed to the new one.
//! * Checkpoints exclude pixels, OCR and screen text.

use crate::action::Action;
use crate::request_id::{EffectDisposition, LogicalEffectId};
use crate::timeline::ObservationRef;
use crate::topology::ProposalSource;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Checkpoint schema written by this build. Older or newer payloads are rejected.
pub const OBJECTIVE_SCHEMA_VERSION: u32 = 1;
/// Longest operator instruction kept as an objective.
pub const MAX_OBJECTIVE_CHARS: usize = 4096;
/// Upper bound on persisted receipts per checkpoint.
pub const MAX_RECEIPTS: usize = 512;
/// Longest textual summary kept for one receipt.
pub const MAX_RECEIPT_CHARS: usize = 240;
/// Default number of consecutive failed effects before an objective fails.
pub const DEFAULT_MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// Lifecycle of an operator objective.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveState {
    /// Accepted from operator speech or text, not yet planned.
    #[default]
    Accepted,
    /// The model is planning the first action.
    Planning,
    /// At least one effect has been proposed under this objective.
    Executing,
    /// Completion needs an explicit operator decision (consequential work).
    AwaitingApproval,
    /// The model asked the operator a clarifying question.
    AwaitingClarification,
    /// Effects are settled; independent confirmation is outstanding.
    Verifying,
    /// Restored from a checkpoint after an interrupted runtime.
    Recovering,
    /// Parked by the operator; nothing executes until it is resumed.
    Suspended,
    Completed,
    Failed,
    Cancelled,
    Superseded,
}

impl ObjectiveState {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Superseded
        )
    }

    /// Explicit pauses, approvals, clarifications and terminal states need a
    /// new operator decision; only interrupted execution may auto-resume.
    pub fn resumable(self) -> bool {
        matches!(
            self,
            Self::Accepted | Self::Planning | Self::Executing | Self::Verifying | Self::Recovering
        )
    }

    pub fn active(self) -> bool {
        !self.terminal()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Planning => "planning",
            Self::Executing => "executing",
            Self::AwaitingApproval => "awaiting approval",
            Self::AwaitingClarification => "awaiting clarification",
            Self::Verifying => "verifying",
            Self::Recovering => "recovering",
            Self::Suspended => "suspended",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Superseded => "superseded",
        }
    }
}

/// Who performed the independent completion check. The acting model's own
/// claim is a [`VerificationSource::Decider`] opinion, never proof on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationSource {
    /// The acting model explicitly claimed completion with a fresh observation.
    Decider,
    /// The operator confirmed the outcome (speech or CLI).
    HumanReview,
}

/// Stable 128-bit objective identity that survives restarts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectiveId(pub u128);

impl ObjectiveId {
    /// Derives an id from wall-clock time and a per-process nonce without a
    /// dependency on a UUID crate (`deskdive-core` stays dependency-minimal).
    pub fn generate(now_unix_ms: u64, nonce: u64) -> Self {
        let mut x = (u128::from(now_unix_ms) << 64) | u128::from(nonce);
        // SplitMix64 finalizer applied twice over both halves.
        for shift in [30, 27, 31] {
            x = (x ^ (x >> shift)).wrapping_mul(0x9E3779B97F4A7C15);
        }
        let hi = (x >> 64) ^ x;
        let mut y = hi.wrapping_mul(0xBF58476D1CE4E5B9);
        for shift in [30, 27, 31] {
            y = (y ^ (y >> shift)).wrapping_mul(0x94D049BB133111EB);
        }
        Self((hi << 64) | y)
    }

    pub fn to_hex(self) -> String {
        format!("{:032x}", self.0)
    }
}

impl std::fmt::Display for ObjectiveId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// One operator objective. `turn_id` scopes it to the operator instruction
/// that created it; `generation_id` is the owner epoch at that moment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    pub id: ObjectiveId,
    pub turn_id: u64,
    pub generation_id: u64,
    pub text: String,
    pub state: ObjectiveState,
    /// Consequential work (sending, deleting, purchasing, ...) requires
    /// [`VerificationSource::HumanReview`] before completion.
    pub consequential: bool,
    pub accepted_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
}

/// Independent evidence that the objective's intended effect is present.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveCompletionEvidence {
    /// Observation taken after the last settled effect, not a cached frame.
    pub observed_after: ObservationRef,
    pub verified_by: VerificationSource,
    /// Whether the intended effect was actually seen.
    pub effect_confirmed: bool,
}

/// Execution receipt of one effect, linked to the objective that opened it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionReceipt {
    pub objective_id: ObjectiveId,
    pub effect_id: LogicalEffectId,
    pub source: ProposalSource,
    pub summary: String,
    /// `None` while the effect is in flight.
    pub disposition: Option<EffectDisposition>,
    pub observation_id: Option<u64>,
    pub mono_us: u64,
}

impl ActionReceipt {
    pub fn is_settled(&self) -> bool {
        self.disposition.is_some()
    }

    pub fn is_failure(&self) -> bool {
        matches!(
            self.disposition,
            Some(
                EffectDisposition::Rejected { .. }
                    | EffectDisposition::Blocked { .. }
                    | EffectDisposition::Interrupted
                    | EffectDisposition::Cancelled
            )
        )
    }
}

/// Durable recovery payload. Deliberately excludes pixels, OCR and screen text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveCheckpoint {
    pub schema_version: u32,
    pub objective: Objective,
    pub receipts: Vec<ActionReceipt>,
    pub written_at_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    Schema(u32),
    EmptyObjective,
    ObjectiveTooLong,
    TooManyReceipts,
    ReceiptForOtherObjective,
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema(v) => write!(f, "unsupported objective checkpoint schema {v}"),
            Self::EmptyObjective => write!(f, "objective text is empty"),
            Self::ObjectiveTooLong => {
                write!(f, "objective text exceeds {MAX_OBJECTIVE_CHARS} characters")
            }
            Self::TooManyReceipts => write!(f, "checkpoint exceeds {MAX_RECEIPTS} receipts"),
            Self::ReceiptForOtherObjective => {
                write!(f, "checkpoint contains a receipt for another objective")
            }
        }
    }
}

impl std::error::Error for CheckpointError {}

impl ObjectiveCheckpoint {
    pub fn validate(&self) -> Result<(), CheckpointError> {
        if self.schema_version != OBJECTIVE_SCHEMA_VERSION {
            return Err(CheckpointError::Schema(self.schema_version));
        }
        let chars = self.objective.text.chars().count();
        if self.objective.text.trim().is_empty() {
            return Err(CheckpointError::EmptyObjective);
        }
        if chars > MAX_OBJECTIVE_CHARS {
            return Err(CheckpointError::ObjectiveTooLong);
        }
        if self.receipts.len() > MAX_RECEIPTS {
            return Err(CheckpointError::TooManyReceipts);
        }
        if self
            .receipts
            .iter()
            .any(|receipt| receipt.objective_id != self.objective.id)
        {
            return Err(CheckpointError::ReceiptForOtherObjective);
        }
        Ok(())
    }

    pub fn may_resume_after_fresh_observation(&self) -> bool {
        self.objective.state.resumable()
    }

    /// Instruction for the model after a restart: reconcile with a fresh
    /// observation before touching anything; never replay blindly.
    pub fn recovery_prompt(&self) -> String {
        let mut lines = String::new();
        for (index, receipt) in self.receipts.iter().enumerate() {
            let disposition = receipt
                .disposition
                .as_ref()
                .map(|d| format!("{d:?}"))
                .unwrap_or_else(|| "in-flight (outcome unknown)".to_string());
            lines.push_str(&format!(
                "{}. [effect {}] {} -> {}\n",
                index + 1,
                receipt.effect_id.0,
                receipt.summary,
                disposition
            ));
        }
        if lines.is_empty() {
            lines.push_str("No persisted action receipts are available.\n");
        }
        format!(
            "An earlier runtime was interrupted before this objective reached a terminal state. \
             Reconcile it with the fresh desktop observation first. Do not assume an action with an \
             uncertain or in-flight receipt failed, and do not replay consequential actions unless the \
             fresh observation proves the intended effect is absent and retrying is safe. Keep the \
             objective open if evidence is insufficient and ask the operator.\n\
             Original objective: {}\n\
             State when interrupted: {}\n\
             Persisted action receipts:\n{}",
            self.objective.text,
            self.objective.state.label(),
            lines
        )
    }
}

/// Why an independent completion check did not complete the objective.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationFailure {
    NoObjective,
    StaleTurn,
    Terminal,
    NotConfirmed,
    /// The evidence predates the last settled effect.
    StaleObservation,
    /// Some effects proposed under this objective are still in flight.
    OutstandingEffects,
    /// Rejected or interrupted effects must be reconciled or retried first.
    FailedEffects,
    /// Consequential objectives need the operator's explicit confirmation.
    NeedsOperatorConfirmation,
}

impl std::fmt::Display for VerificationFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::NoObjective => "there is no open objective",
            Self::StaleTurn => "the objective belongs to an earlier instruction",
            Self::Terminal => "the objective is already in a terminal state",
            Self::NotConfirmed => "the intended effect was not confirmed",
            Self::StaleObservation => {
                "the observation predates the last action; observe the desktop again"
            }
            Self::OutstandingEffects => {
                "actions from this objective are still executing; wait for them to settle"
            }
            Self::FailedEffects => {
                "some actions of this objective failed; reconcile or retry them before claiming completion"
            }
            Self::NeedsOperatorConfirmation => {
                "this objective was marked consequential and needs the operator's confirmation"
            }
        };
        f.write_str(text)
    }
}

/// Pure objective state machine; persistence is the caller's concern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveTracker {
    objective: Option<Objective>,
    receipts: Vec<ActionReceipt>,
    /// Effects proposed under the current objective, not yet settled.
    open: HashMap<LogicalEffectId, usize>,
    revision: u64,
    nonce: u64,
    now_unix_ms: u64,
    /// Observation id seen when the latest effect settled under this objective.
    last_settled_observation_id: u64,
    consecutive_failures: u32,
    max_consecutive_failures: u32,
}

impl Default for ObjectiveTracker {
    fn default() -> Self {
        Self {
            objective: None,
            receipts: Vec::new(),
            open: HashMap::new(),
            revision: 0,
            nonce: 0,
            now_unix_ms: 0,
            last_settled_observation_id: 0,
            consecutive_failures: 0,
            max_consecutive_failures: DEFAULT_MAX_CONSECUTIVE_FAILURES,
        }
    }
}

impl ObjectiveTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_max_consecutive_failures(max_consecutive_failures: u32) -> Self {
        Self {
            max_consecutive_failures: max_consecutive_failures.max(1),
            ..Self::default()
        }
    }

    pub fn set_now_unix_ms(&mut self, now_unix_ms: u64) {
        self.now_unix_ms = now_unix_ms;
    }

    pub fn objective(&self) -> Option<&Objective> {
        self.objective.as_ref()
    }

    pub fn receipts(&self) -> &[ActionReceipt] {
        &self.receipts
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn max_consecutive_failures(&self) -> u32 {
        self.max_consecutive_failures
    }

    fn touch(&mut self, state: ObjectiveState) {
        if let Some(objective) = self.objective.as_mut() {
            objective.state = state;
            objective.updated_at_unix_ms = self.now_unix_ms;
        }
        self.revision = self.revision.saturating_add(1);
    }

    /// Accept an operator instruction as the current objective. An unresolved
    /// previous objective becomes [`ObjectiveState::Superseded`], never Completed.
    pub fn accept(&mut self, turn_id: u64, generation_id: u64, text: &str) -> Objective {
        let text: String = text.trim().chars().take(MAX_OBJECTIVE_CHARS).collect();
        if let Some(previous) = self.objective.as_mut()
            && !previous.state.terminal()
        {
            previous.state = ObjectiveState::Superseded;
            previous.updated_at_unix_ms = self.now_unix_ms;
        }
        self.nonce = self.nonce.wrapping_add(1);
        let objective = Objective {
            id: ObjectiveId::generate(self.now_unix_ms, self.nonce),
            turn_id,
            generation_id,
            text,
            state: ObjectiveState::Accepted,
            consequential: false,
            accepted_at_unix_ms: self.now_unix_ms,
            updated_at_unix_ms: self.now_unix_ms,
        };
        // Settled receipts of earlier objectives are no longer needed; effects
        // still in flight stay so a late settlement keeps its original owner.
        self.receipts
            .retain(|receipt| receipt.disposition.is_none());
        self.open.clear();
        for (index, receipt) in self.receipts.iter().enumerate() {
            self.open.insert(receipt.effect_id, index);
        }
        self.last_settled_observation_id = 0;
        self.consecutive_failures = 0;
        self.objective = Some(objective.clone());
        self.revision = self.revision.saturating_add(1);
        objective
    }

    /// Move only the objective owned by `turn_id`. Terminal objectives cannot
    /// be revived by late provider events or stale execution completions.
    pub fn transition(&mut self, turn_id: u64, state: ObjectiveState) -> bool {
        let Some(objective) = self.objective.as_mut() else {
            return false;
        };
        if objective.turn_id != turn_id || objective.state.terminal() {
            return false;
        }
        if objective.state != state {
            self.touch(state);
        }
        true
    }

    /// Transition the current objective regardless of which turn owns it, as
    /// long as it is not terminal. For runtime-level events (takeover, stop).
    pub fn transition_current(&mut self, state: ObjectiveState) -> bool {
        let Some(objective) = self.objective.as_mut() else {
            return false;
        };
        let turn_id = objective.turn_id;
        self.transition(turn_id, state)
    }

    /// Mark the current objective as consequential; completion then needs the
    /// operator's confirmation rather than the model's claim alone.
    pub fn mark_consequential(&mut self) {
        if let Some(objective) = self.objective.as_mut()
            && !objective.consequential
        {
            objective.consequential = true;
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// An effect was proposed under the current objective.
    pub fn note_proposed(
        &mut self,
        effect_id: LogicalEffectId,
        source: ProposalSource,
        action: &Action,
        observation_id: Option<u64>,
        mono_us: u64,
    ) {
        let Some(objective) = self.objective.clone() else {
            return;
        };
        if objective.state.terminal() {
            return;
        }
        let summary = format!("{action:?}");
        let summary: String = summary.chars().take(MAX_RECEIPT_CHARS).collect();
        let receipt_index = self.receipts.len();
        self.receipts.push(ActionReceipt {
            objective_id: objective.id,
            effect_id,
            source,
            summary,
            disposition: None,
            observation_id,
            mono_us,
        });
        self.open.insert(effect_id, receipt_index);
        if objective.state == ObjectiveState::Accepted
            || objective.state == ObjectiveState::Planning
            || objective.state == ObjectiveState::Recovering
            || objective.state == ObjectiveState::Verifying
        {
            self.touch(ObjectiveState::Executing);
        }
    }

    /// An effect settled. Returns the receipt when it belonged to an objective.
    pub fn settle_effect(
        &mut self,
        effect_id: LogicalEffectId,
        disposition: EffectDisposition,
        observation_id: Option<u64>,
    ) -> Option<&ActionReceipt> {
        let index = self.open.remove(&effect_id)?;
        let belongs_to_current = self
            .objective
            .as_ref()
            .is_some_and(|objective| self.receipts[index].objective_id == objective.id);
        if let Some(receipt) = self.receipts.get_mut(index) {
            receipt.disposition = Some(disposition);
            receipt.observation_id = observation_id.or(receipt.observation_id);
        }
        if !belongs_to_current {
            // A late settlement for a superseded objective is recorded for
            // audit but never drives the current objective's state.
            self.revision = self.revision.saturating_add(1);
            return self.receipts.get(index);
        }
        if let Some(observation) = observation_id {
            self.last_settled_observation_id = self.last_settled_observation_id.max(observation);
        }
        let failed = self.receipts[index].is_failure();
        let turn_id = self.objective.as_ref().map(|o| o.turn_id)?;
        if failed {
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);
            if self.consecutive_failures >= self.max_consecutive_failures {
                self.transition(turn_id, ObjectiveState::Failed);
            }
        } else {
            self.consecutive_failures = 0;
            if self
                .objective
                .as_ref()
                .is_some_and(|o| o.state == ObjectiveState::Executing && self.open.is_empty())
            {
                self.transition(turn_id, ObjectiveState::Verifying);
            }
        }
        self.revision = self.revision.saturating_add(1);
        self.receipts.get(index)
    }

    /// A proposal was rejected before it became an effect (invalid arguments,
    /// boundary, stale basis). Counts toward no-progress detection.
    pub fn note_rejected_proposal(&mut self) {
        let Some(turn_id) = self.objective.as_ref().map(|o| o.turn_id) else {
            return;
        };
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures >= self.max_consecutive_failures {
            self.transition(turn_id, ObjectiveState::Failed);
        }
    }

    /// Number of effects proposed under the current objective that have not settled.
    pub fn outstanding_effects(&self) -> usize {
        self.open.len()
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// Statistics of the current objective: (applied, unverified, failed, in flight).
    pub fn receipt_counts(&self) -> (usize, usize, usize, usize) {
        let mut counts = (0usize, 0usize, 0usize, 0usize);
        for receipt in &self.receipts {
            match &receipt.disposition {
                None => counts.3 += 1,
                Some(EffectDisposition::Applied) => counts.0 += 1,
                Some(EffectDisposition::AppliedUnverified { .. }) => counts.1 += 1,
                Some(_) => counts.2 += 1,
            }
        }
        counts
    }

    /// Independent objective completion.
    ///
    /// Succeeds only when the evidence is confirmed, comes from an observation
    /// newer than the last settled effect, no effect is outstanding or failed,
    /// and — for consequential objectives — the operator confirmed. On success
    /// the objective becomes [`ObjectiveState::Completed`]; a model claim on a
    /// consequential objective moves it to [`ObjectiveState::AwaitingApproval`].
    pub fn verify_completion(
        &mut self,
        turn_id: u64,
        evidence: &ObjectiveCompletionEvidence,
    ) -> Result<ObjectiveState, VerificationFailure> {
        let Some(objective) = self.objective.as_mut() else {
            return Err(VerificationFailure::NoObjective);
        };
        if objective.turn_id != turn_id {
            return Err(VerificationFailure::StaleTurn);
        }
        if objective.state.terminal() {
            return Err(VerificationFailure::Terminal);
        }
        if !evidence.effect_confirmed {
            return Err(VerificationFailure::NotConfirmed);
        }
        if evidence.observed_after.observation_id <= self.last_settled_observation_id {
            return Err(VerificationFailure::StaleObservation);
        }
        if !self.open.is_empty() {
            return Err(VerificationFailure::OutstandingEffects);
        }
        if self.receipts.iter().any(ActionReceipt::is_failure) {
            return Err(VerificationFailure::FailedEffects);
        }
        let needs_operator =
            objective.consequential && evidence.verified_by != VerificationSource::HumanReview;
        if needs_operator {
            self.touch(ObjectiveState::AwaitingApproval);
            return Err(VerificationFailure::NeedsOperatorConfirmation);
        }
        self.touch(ObjectiveState::Completed);
        Ok(ObjectiveState::Completed)
    }

    /// Restore a checkpoint after a restart. Terminal objectives are not
    /// restored as open work; their receipts are kept for audit only.
    pub fn restore(&mut self, checkpoint: &ObjectiveCheckpoint) -> bool {
        if checkpoint.validate().is_err() || checkpoint.objective.state.terminal() {
            return false;
        }
        self.objective = Some(checkpoint.objective.clone());
        self.receipts = checkpoint.receipts.clone();
        self.open.clear();
        self.last_settled_observation_id = 0;
        self.consecutive_failures = 0;
        self.revision = self.revision.saturating_add(1);
        true
    }

    /// Rebind a recoverable objective to the restarted runtime's turn and epoch.
    pub fn rebind_recovery(&mut self, turn_id: u64, generation_id: u64) -> bool {
        let Some(objective) = self.objective.as_mut() else {
            return false;
        };
        if !objective.state.resumable() {
            return false;
        }
        objective.turn_id = turn_id;
        objective.generation_id = generation_id;
        objective.updated_at_unix_ms = self.now_unix_ms;
        self.touch(ObjectiveState::Recovering);
        true
    }

    /// Clear any open objective as cancelled (operator stop, takeover, close).
    pub fn cancel_current(&mut self) -> bool {
        self.transition_current(ObjectiveState::Cancelled)
    }

    pub fn checkpoint(&self) -> Option<ObjectiveCheckpoint> {
        let objective = self.objective.clone()?;
        let objective_id = objective.id;
        Some(ObjectiveCheckpoint {
            schema_version: OBJECTIVE_SCHEMA_VERSION,
            objective,
            receipts: self
                .receipts
                .iter()
                .filter(|receipt| receipt.objective_id == objective_id)
                .take(MAX_RECEIPTS)
                .cloned()
                .collect(),
            written_at_unix_ms: self.now_unix_ms,
        })
    }

    /// Short human-readable status for the HUD and reports.
    pub fn status_line(&self) -> Option<String> {
        let objective = self.objective.as_ref()?;
        let (applied, unverified, failed, in_flight) = self.receipt_counts();
        let mut line = format!(
            "Objective {}: {}",
            objective.state.label(),
            objective.text.chars().take(80).collect::<String>()
        );
        if applied + unverified + failed + in_flight > 0 {
            line.push_str(&format!(
                " ({applied} applied, {unverified} unverified, {failed} failed, {in_flight} in flight)"
            ));
        }
        Some(line)
    }

    /// Compact machine-facing summary used in model nudges and tool results.
    pub fn prompt_summary(&self) -> String {
        let Some(objective) = self.objective.as_ref() else {
            return "No objective is open.".to_string();
        };
        let (applied, unverified, failed, in_flight) = self.receipt_counts();
        let mut lines = String::new();
        for (index, receipt) in self.receipts.iter().enumerate() {
            let disposition = receipt
                .disposition
                .as_ref()
                .map(|d| format!("{d:?}"))
                .unwrap_or_else(|| "in-flight".to_string());
            lines.push_str(&format!(
                "{}. {} -> {}\n",
                index + 1,
                receipt.summary,
                disposition
            ));
        }
        format!(
            "Objective id {}: \"{}\"\nState: {}\nActions: {applied} applied, {unverified} unverified, \
             {failed} failed, {in_flight} in flight.\n{}",
            objective.id,
            objective.text,
            objective.state.label(),
            if lines.is_empty() {
                "No actions executed yet."
            } else {
                &lines
            }
        )
    }
}

/// Model-side status report about the operator's objective (`report_objective`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveReportStatus {
    InProgress,
    Blocked,
    Complete,
}

/// Payload of the `report_objective` tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveReport {
    pub status: ObjectiveReportStatus,
    /// What is visible on the desktop that supports the claim.
    #[serde(default)]
    pub evidence: String,
    /// Completing this objective performed consequential actions.
    #[serde(default)]
    pub irreversible: bool,
}
