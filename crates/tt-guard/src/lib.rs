use chrono::Utc;
use std::path::PathBuf;
use tt_core::{
    ContextCandidate, ContextDecision, ContextInfluence, DecisionReason, EvidenceScores,
    EventType, TemporalEvent, TestStatus, VerificationState,
};

// ---------------------------------------------------------------------------
// Guard options (mirrors timetrace.toml [guard] section)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct GuardOptions {
    pub freshness_window_days: i64,
    pub volatile_failure_threshold: usize,
    pub volatile_edit_threshold: usize,
    pub default_max_patch_loc: u32,
    pub volatile_max_patch_loc: u32,
}

impl Default for GuardOptions {
    fn default() -> Self {
        Self {
            freshness_window_days: 30,
            volatile_failure_threshold: 3,
            volatile_edit_threshold: 5,
            default_max_patch_loc: 120,
            volatile_max_patch_loc: 80,
        }
    }
}

// ---------------------------------------------------------------------------
// Truth-priority ranking  (TT-4)
// ---------------------------------------------------------------------------

/// Rank events by: verified > unverified, approved > unapproved,
/// evidence-backed > inferred, stable > recent.
///
/// Recency alone does not promote a record.
pub fn rank_by_truth_priority(mut events: Vec<TemporalEvent>) -> Vec<TemporalEvent> {
    events.sort_by(|a, b| {
        truth_score(b)
            .partial_cmp(&truth_score(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

fn truth_score(event: &TemporalEvent) -> f32 {
    let verification: f32 = match &event.verified {
        VerificationState::Verified => 3.0,
        VerificationState::Unverified | VerificationState::Unknown => 1.0,
        VerificationState::Failed | VerificationState::Superseded => 0.0,
    };

    let approval: f32 = match event.evidence.outcome.as_deref() {
        Some("approved") => 1.0,
        Some("rejected") => -0.5,
        _ => 0.0,
    };

    // Evidence-backed: has external proof (test run, commit, score)
    let evidence: f32 = if event.evidence.is_evidence_backed() {
        1.0
    } else {
        0.0
    };

    // stable > recent: no recency bonus; older stable verified evidence wins over new unverified
    verification + approval + evidence
}

// ---------------------------------------------------------------------------
// Context evaluation  (TT-7, TT-8)
// ---------------------------------------------------------------------------

/// Evaluate a single context candidate against the full event history.
///
/// Every decision carries reasons. No decision is ever unexplained.
pub fn evaluate_context(
    candidate: &ContextCandidate,
    events: &[TemporalEvent],
    options: &GuardOptions,
) -> ContextDecision {
    let mut reasons: Vec<DecisionReason> = Vec::new();
    let now = Utc::now();

    // --- Locate source event ---
    let source = events.iter().find(|e| e.event_id == candidate.source_event);

    // --- Relevance score: file overlap with candidate scope ---
    let relevance_score = compute_relevance(candidate, events);

    // --- Freshness score ---
    let age_days = (now - candidate.created_at).num_days();
    let freshness_score = if age_days <= options.freshness_window_days {
        let fraction = age_days as f32 / options.freshness_window_days as f32;
        1.0 - fraction * 0.5 // decays from 1.0 → 0.5 within window
    } else {
        0.0
    };

    // --- Verification score and state flags ---
    let (verification_score, is_verified, is_superseded, is_failed_state) =
        match source.map(|s| &s.verified) {
            Some(VerificationState::Verified) => (1.0, true, false, false),
            Some(VerificationState::Unverified | VerificationState::Unknown) | None => {
                (0.5, false, false, false)
            }
            Some(VerificationState::Failed) => (0.0, false, false, true),
            Some(VerificationState::Superseded) => (0.0, false, true, false),
        };

    // --- Failure penalty: linked to failed test or failed linked events ---
    let has_failed_test = source
        .map(|s| matches!(s.evidence.test_status, Some(TestStatus::Fail)))
        .unwrap_or(false);

    let has_failed_linked = source
        .map(|s| {
            s.evidence.linked_events.iter().any(|linked| {
                events.iter().any(|e| {
                    &e.event_id == linked && matches!(e.verified, VerificationState::Failed)
                })
            })
        })
        .unwrap_or(false);

    let failure_penalty: f32 = if has_failed_test || has_failed_linked {
        0.5
    } else {
        0.0
    };

    // --- Verified alternative check ---
    let has_verified_alternative = candidate
        .bug_signature
        .as_ref()
        .map(|sig| {
            events.iter().any(|e| {
                e.bug_signature.as_ref() == Some(sig)
                    && e.event_id != candidate.source_event
                    && matches!(e.verified, VerificationState::Verified)
                    && e.timestamp > candidate.created_at
            })
        })
        .unwrap_or(false);

    // --- Volatility: recent failures on candidate files in the last 48 h ---
    let recent_cutoff = now - chrono::Duration::hours(48);
    let recent_failures: usize = candidate
        .files
        .iter()
        .map(|f| {
            events
                .iter()
                .filter(|e| {
                    e.files.contains(f)
                        && e.timestamp > recent_cutoff
                        && matches!(e.evidence.test_status, Some(TestStatus::Fail))
                })
                .count()
        })
        .sum();
    let is_volatile = recent_failures >= options.volatile_failure_threshold;

    // --- Recent edits volatility ---
    let recent_edits: usize = candidate
        .files
        .iter()
        .map(|f| {
            events
                .iter()
                .filter(|e| {
                    e.files.contains(f)
                        && e.timestamp > recent_cutoff
                        && matches!(e.event_type, EventType::Edit | EventType::Mutation)
                })
                .count()
        })
        .sum();
    let is_edit_volatile = recent_edits >= options.volatile_edit_threshold;

    // --- Bug recurrence check ---
    let bug_has_recurred = candidate
        .bug_signature
        .as_ref()
        .map(|sig| {
            events
                .iter()
                .filter(|e| {
                    e.bug_signature.as_ref() == Some(sig)
                        && matches!(e.event_type, EventType::BugObserved)
                })
                .count()
                > 1
        })
        .unwrap_or(false);

    // --- Final score ---
    let recurrence_bonus: f32 = if is_verified && bug_has_recurred { 0.1 } else { 0.0 };
    let staleness_penalty: f32 = (1.0 - freshness_score) * 0.3;
    let supersession_penalty: f32 = if is_superseded { 0.5 } else { 0.0 };

    let final_score = relevance_score
        + verification_score
        + recurrence_bonus
        - staleness_penalty
        - failure_penalty
        - supersession_penalty;

    let scores = EvidenceScores {
        relevance_score,
        freshness_score,
        verification_score,
        failure_penalty,
        final_score,
    };

    // --- Determine influence (rules applied in priority order) ---

    let influence = if is_superseded {
        reasons.push(reason("SUPERSEDED", "Context item is marked as superseded."));
        ContextInfluence::Exclude
    } else if is_failed_state {
        reasons.push(reason(
            "FAILED_SOURCE",
            "Source event is marked as failed.",
        ));
        ContextInfluence::Exclude
    } else if has_failed_test {
        reasons.push(reason(
            "FAILED_TEST",
            "Source event is linked to a failed test run.",
        ));
        ContextInfluence::Exclude
    } else if has_failed_linked {
        reasons.push(reason(
            "FAILED_LINKED_EVENT",
            "Source event has linked events that are marked failed.",
        ));
        ContextInfluence::Exclude
    } else if has_verified_alternative && !is_verified {
        reasons.push(reason(
            "VERIFIED_ALTERNATIVE_EXISTS",
            "A newer verified fix exists for the same bug signature; this unverified context is excluded.",
        ));
        ContextInfluence::Exclude
    } else if freshness_score == 0.0 && !is_verified {
        reasons.push(reason(
            "STALE_UNVERIFIED",
            &format!(
                "Context is outside the {}-day freshness window and has no verification.",
                options.freshness_window_days
            ),
        ));
        ContextInfluence::Exclude
    } else if is_verified {
        reasons.push(reason("VERIFIED", "Context is from a verified event."));
        if is_volatile || is_edit_volatile {
            reasons.push(reason(
                "VOLATILE_FILE",
                &format!(
                    "Target file(s) show instability ({} recent failures, {} recent edits). \
                     Keep patch below {} LOC.",
                    recent_failures, recent_edits, options.volatile_max_patch_loc
                ),
            ));
            ContextInfluence::WarnOnly
        } else {
            ContextInfluence::Include
        }
    } else {
        // Unverified, within freshness window, no better alternative
        reasons.push(reason(
            "UNVERIFIED",
            "Context is relevant but unverified. No verified alternative exists. \
             Treat as weak evidence.",
        ));
        if is_volatile {
            reasons.push(reason(
                "VOLATILE_FILE",
                &format!(
                    "Target file(s) show instability ({} recent failures). \
                     Use caution.",
                    recent_failures
                ),
            ));
        }
        ContextInfluence::WeakInclude
    };

    // --- Bug recurrence warning (appended after influence is set) ---
    if bug_has_recurred && !matches!(influence, ContextInfluence::Exclude) {
        reasons.push(reason(
            "BUG_RECURRENCE",
            "This bug signature has been observed more than once. \
             Verify fix is complete before closing.",
        ));
    }

    ContextDecision {
        context_id: candidate.context_id.clone(),
        influence,
        reasons,
        scores,
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn reason(code: &str, message: &str) -> DecisionReason {
    DecisionReason {
        code: code.to_string(),
        message: message.to_string(),
    }
}

fn compute_relevance(candidate: &ContextCandidate, events: &[TemporalEvent]) -> f32 {
    if candidate.files.is_empty() {
        return 0.3;
    }

    // File overlap: what fraction of candidate files appear anywhere in the registry
    let matched = candidate
        .files
        .iter()
        .filter(|f| events.iter().any(|e| e.files.contains(f)))
        .count();

    let file_ratio = matched as f32 / candidate.files.len() as f32;

    // Symbol overlap bonus
    let symbol_bonus: f32 = if !candidate.symbols.is_empty() {
        let sym_names: Vec<&str> = candidate.symbols.iter().map(|s| s.name.as_str()).collect();
        let matched_syms = events.iter().any(|e| {
            e.symbols
                .iter()
                .any(|s| sym_names.contains(&s.name.as_str()))
        });
        if matched_syms { 0.15 } else { 0.0 }
    } else {
        0.0
    };

    (file_ratio * 0.8 + symbol_bonus).min(1.0)
}

/// Build candidates from events that touch any of the given files.
pub fn candidates_for_files(
    files: &[PathBuf],
    events: &[TemporalEvent],
) -> Vec<ContextCandidate> {
    events
        .iter()
        .filter(|e| e.files.iter().any(|f| files.contains(f)))
        .map(tt_core::ContextCandidate::from_event)
        .collect()
}

/// Build candidates from events that share a bug signature.
pub fn candidates_for_bug(
    sig: &tt_core::BugSignatureId,
    events: &[TemporalEvent],
) -> Vec<ContextCandidate> {
    events
        .iter()
        .filter(|e| e.bug_signature.as_ref() == Some(sig))
        .map(tt_core::ContextCandidate::from_event)
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::path::PathBuf;
    use tt_core::*;

    fn make_event(
        id: &str,
        verified: VerificationState,
        files: Vec<PathBuf>,
        test_status: Option<TestStatus>,
    ) -> TemporalEvent {
        TemporalEvent {
            event_id: EventId(id.to_string()),
            event_type: EventType::FixAttempt,
            timestamp: Utc::now(),
            repo: "repo".to_string(),
            files,
            symbols: vec![],
            diff_loc: None,
            bug_signature: Some(BugSignatureId("BUG_001".to_string())),
            capability_id: None,
            atom_id: None,
            verified,
            evidence: EvidenceBundle {
                test_status,
                ..Default::default()
            },
            summary: Some("fix".to_string()),
        }
    }

    fn make_candidate(event: &TemporalEvent) -> ContextCandidate {
        ContextCandidate::from_event(event)
    }

    #[test]
    fn verified_fix_is_included() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let ev = make_event("evt_001", VerificationState::Verified, f, None);
        let cand = make_candidate(&ev);
        let opts = GuardOptions::default();
        let decision = evaluate_context(&cand, &[ev], &opts);
        assert_eq!(decision.influence, ContextInfluence::Include);
        assert!(decision.reasons.iter().any(|r| r.code == "VERIFIED"));
    }

    #[test]
    fn superseded_event_is_excluded() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let ev = make_event("evt_002", VerificationState::Superseded, f, None);
        let cand = make_candidate(&ev);
        let decision = evaluate_context(&cand, &[ev], &GuardOptions::default());
        assert_eq!(decision.influence, ContextInfluence::Exclude);
        assert!(decision.reasons.iter().any(|r| r.code == "SUPERSEDED"));
    }

    #[test]
    fn failed_test_is_excluded() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let ev = make_event(
            "evt_003",
            VerificationState::Unverified,
            f,
            Some(TestStatus::Fail),
        );
        let cand = make_candidate(&ev);
        let decision = evaluate_context(&cand, &[ev], &GuardOptions::default());
        assert_eq!(decision.influence, ContextInfluence::Exclude);
        assert!(decision.reasons.iter().any(|r| r.code == "FAILED_TEST"));
    }

    #[test]
    fn unverified_within_window_is_weak_include() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let ev = make_event("evt_004", VerificationState::Unverified, f, None);
        let cand = make_candidate(&ev);
        let decision = evaluate_context(&cand, &[ev], &GuardOptions::default());
        assert_eq!(decision.influence, ContextInfluence::WeakInclude);
    }

    #[test]
    fn verified_alternative_excludes_unverified() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let unverified = make_event("evt_005", VerificationState::Unverified, f.clone(), None);
        let mut verified = make_event("evt_006", VerificationState::Verified, f, None);
        // Make verified newer
        verified.timestamp = unverified.timestamp + chrono::Duration::seconds(1);

        let cand = make_candidate(&unverified);
        let events = vec![unverified, verified];
        let decision = evaluate_context(&cand, &events, &GuardOptions::default());
        assert_eq!(decision.influence, ContextInfluence::Exclude);
        assert!(decision
            .reasons
            .iter()
            .any(|r| r.code == "VERIFIED_ALTERNATIVE_EXISTS"));
    }

    #[test]
    fn truth_priority_verified_before_unverified() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let unverified = make_event("evt_a", VerificationState::Unverified, f.clone(), None);
        let verified = make_event("evt_b", VerificationState::Verified, f, None);
        let ranked = rank_by_truth_priority(vec![unverified, verified]);
        assert_eq!(ranked[0].event_id.0, "evt_b");
    }

    #[test]
    fn truth_priority_approved_beats_unapproved() {
        let mut approved = make_event("evt_c", VerificationState::Verified, vec![], None);
        approved.evidence.outcome = Some("approved".to_string());
        approved.evidence.test_command = Some("cargo test".to_string());

        let mut unapproved = make_event("evt_d", VerificationState::Verified, vec![], None);
        unapproved.evidence.outcome = None;

        let ranked = rank_by_truth_priority(vec![unapproved, approved]);
        assert_eq!(ranked[0].event_id.0, "evt_c");
    }

    // --- TT-15 fixture tests ---

    #[test]
    fn stale_unverified_outside_window_is_excluded() {
        let f = vec![PathBuf::from("src/lib.rs")];
        let mut ev = make_event("evt_stale", VerificationState::Unverified, f, None);
        // Push timestamp outside the 30-day freshness window
        ev.timestamp = Utc::now() - chrono::Duration::days(40);

        let cand = ContextCandidate::from_event(&ev);
        let decision = evaluate_context(&cand, &[ev], &GuardOptions::default());
        assert_eq!(decision.influence, ContextInfluence::Exclude);
        assert!(
            decision.reasons.iter().any(|r| r.code == "STALE_UNVERIFIED"),
            "expected STALE_UNVERIFIED, got: {:?}",
            decision.reasons
        );
    }

    #[test]
    fn recurring_bug_detection_adds_reason() {
        let f = vec![PathBuf::from("src/router.rs")];
        let sig = BugSignatureId("BUG_ROUTE_001".to_string());

        // Two separate BugObserved events → same signature recurred
        let mut bug1 = make_event("evt_bug1", VerificationState::Unverified, f.clone(), None);
        bug1.event_type = EventType::BugObserved;
        bug1.bug_signature = Some(sig.clone());

        let mut bug2 = make_event("evt_bug2", VerificationState::Unverified, f.clone(), None);
        bug2.event_type = EventType::BugObserved;
        bug2.bug_signature = Some(sig.clone());
        bug2.timestamp = bug1.timestamp + chrono::Duration::hours(1);

        // The fix attempt we're evaluating
        let mut fix = make_event("evt_fix", VerificationState::Verified, f, None);
        fix.bug_signature = Some(sig.clone());
        fix.timestamp = bug2.timestamp + chrono::Duration::hours(1);

        let cand = ContextCandidate::from_event(&fix);
        let events = vec![bug1, bug2, fix];
        let decision = evaluate_context(&cand, &events, &GuardOptions::default());

        assert_eq!(decision.influence, ContextInfluence::Include);
        assert!(
            decision.reasons.iter().any(|r| r.code == "BUG_RECURRENCE"),
            "expected BUG_RECURRENCE reason, got: {:?}",
            decision.reasons
        );
    }
}
