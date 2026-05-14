use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Newtype IDs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventId(pub String);

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContextId(pub String);

impl fmt::Display for ContextId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BugSignatureId(pub String);

impl fmt::Display for BugSignatureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CapabilityId(pub String);

impl fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AtomId(pub String);

impl fmt::Display for AtomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

// ---------------------------------------------------------------------------
// Enumerations
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    Edit,
    BugObserved,
    FixAttempt,
    TestRun,
    Verification,
    Supersession,
    ContextDecision,
    AuditReceipt,
    SelectionEvent,
    Mutation,
    Rollback,
    GovernanceOutcome,
}

impl fmt::Display for EventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            EventType::Edit => "edit",
            EventType::BugObserved => "bug_observed",
            EventType::FixAttempt => "fix_attempt",
            EventType::TestRun => "test_run",
            EventType::Verification => "verification",
            EventType::Supersession => "supersession",
            EventType::ContextDecision => "context_decision",
            EventType::AuditReceipt => "audit_receipt",
            EventType::SelectionEvent => "selection_event",
            EventType::Mutation => "mutation",
            EventType::Rollback => "rollback",
            EventType::GovernanceOutcome => "governance_outcome",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationState {
    Unknown,
    Unverified,
    Verified,
    Failed,
    Superseded,
}

impl fmt::Display for VerificationState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            VerificationState::Unknown => "unknown",
            VerificationState::Unverified => "unverified",
            VerificationState::Verified => "verified",
            VerificationState::Failed => "failed",
            VerificationState::Superseded => "superseded",
        };
        write!(f, "{s}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Pass,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextInfluence {
    Include,
    WeakInclude,
    WarnOnly,
    Exclude,
}

impl fmt::Display for ContextInfluence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ContextInfluence::Include => "INCLUDE",
            ContextInfluence::WeakInclude => "WEAK_INCLUDE",
            ContextInfluence::WarnOnly => "WARN_ONLY",
            ContextInfluence::Exclude => "EXCLUDE",
        };
        write!(f, "{s}")
    }
}

// ---------------------------------------------------------------------------
// Supporting structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolRef {
    pub name: String,
    pub kind: Option<String>,
    pub file: Option<PathBuf>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EvidenceBundle {
    pub test_command: Option<String>,
    pub test_status: Option<TestStatus>,
    pub commit_hash: Option<String>,
    pub linked_events: Vec<EventId>,
    /// "approved" | "rejected" | custom outcome string (for audit receipts)
    pub outcome: Option<String>,
    /// Confidence score for selection events
    pub score: Option<f32>,
    pub notes: Vec<String>,
}

impl EvidenceBundle {
    /// Returns true when the bundle carries concrete external evidence (test run, commit, score).
    pub fn is_evidence_backed(&self) -> bool {
        self.test_command.is_some() || self.commit_hash.is_some() || self.score.is_some()
    }
}

// ---------------------------------------------------------------------------
// Primary domain event
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemporalEvent {
    pub event_id: EventId,
    pub event_type: EventType,
    pub timestamp: DateTime<Utc>,
    pub repo: String,
    pub files: Vec<PathBuf>,
    pub symbols: Vec<SymbolRef>,
    pub diff_loc: Option<u32>,
    pub bug_signature: Option<BugSignatureId>,
    pub capability_id: Option<CapabilityId>,
    pub atom_id: Option<AtomId>,
    pub verified: VerificationState,
    pub evidence: EvidenceBundle,
    pub summary: Option<String>,
}

// ---------------------------------------------------------------------------
// Bug signature index entry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BugSignature {
    pub signature_id: BugSignatureId,
    pub canonical_name: String,
    pub symptoms: Vec<String>,
    pub linked_events: Vec<EventId>,
    pub last_seen: Option<DateTime<Utc>>,
    pub verified_fix_event: Option<EventId>,
}

// ---------------------------------------------------------------------------
// Context types (for guard evaluation)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextCandidate {
    pub context_id: ContextId,
    pub source_event: EventId,
    pub files: Vec<PathBuf>,
    pub symbols: Vec<SymbolRef>,
    pub summary: String,
    pub created_at: DateTime<Utc>,
    pub bug_signature: Option<BugSignatureId>,
}

impl ContextCandidate {
    /// Build a candidate directly from an event.
    pub fn from_event(event: &TemporalEvent) -> Self {
        Self {
            context_id: ContextId(format!("ctx_{}", event.event_id.0)),
            source_event: event.event_id.clone(),
            files: event.files.clone(),
            symbols: event.symbols.clone(),
            summary: event
                .summary
                .clone()
                .unwrap_or_else(|| format!("{} event", event.event_type)),
            created_at: event.timestamp,
            bug_signature: event.bug_signature.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionReason {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceScores {
    pub relevance_score: f32,
    pub freshness_score: f32,
    pub verification_score: f32,
    pub failure_penalty: f32,
    pub final_score: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextDecision {
    pub context_id: ContextId,
    pub influence: ContextInfluence,
    pub reasons: Vec<DecisionReason>,
    pub scores: EvidenceScores,
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("Invalid event ID format: {0}")]
    InvalidId(String),
    #[error("Missing required field: {0}")]
    MissingField(String),
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_event(id: &str, verified: VerificationState) -> TemporalEvent {
        TemporalEvent {
            event_id: EventId(id.to_string()),
            event_type: EventType::FixAttempt,
            timestamp: Utc::now(),
            repo: "test-repo".to_string(),
            files: vec![PathBuf::from("src/lib.rs")],
            symbols: vec![],
            diff_loc: Some(30),
            bug_signature: Some(BugSignatureId("BUG_001".to_string())),
            capability_id: None,
            atom_id: None,
            verified,
            evidence: EvidenceBundle::default(),
            summary: Some("Test fix".to_string()),
        }
    }

    #[test]
    fn event_round_trips_json() {
        let ev = make_event("evt_001", VerificationState::Verified);
        let json = serde_json::to_string(&ev).unwrap();
        let back: TemporalEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(ev, back);
    }

    #[test]
    fn context_candidate_from_event() {
        let ev = make_event("evt_002", VerificationState::Unverified);
        let cand = ContextCandidate::from_event(&ev);
        assert_eq!(cand.source_event, ev.event_id);
        assert_eq!(cand.files, ev.files);
    }

    #[test]
    fn evidence_bundle_backed_detection() {
        let mut bundle = EvidenceBundle::default();
        assert!(!bundle.is_evidence_backed());
        bundle.test_command = Some("cargo test".to_string());
        assert!(bundle.is_evidence_backed());
    }
}
