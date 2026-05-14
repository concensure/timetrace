use anyhow::Result;
use serde::Serialize;
use tt_core::{ContextDecision, ContextInfluence, EventType, TemporalEvent, VerificationState};

/// Default cap on history output rows; prevents unbounded token usage.
const MAX_HISTORY_EVENTS: usize = 100;

// ---------------------------------------------------------------------------
// Output format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum PacketFormat {
    Markdown,
    Json,
    Text,
}

impl PacketFormat {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "markdown" | "md" => Some(Self::Markdown),
            "json" => Some(Self::Json),
            "text" | "txt" => Some(Self::Text),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Context packet  (TT-9)
// ---------------------------------------------------------------------------

/// Compile a set of context decisions into a formatted output string.
pub fn compile_packet(decisions: &[ContextDecision], format: &PacketFormat) -> Result<String> {
    match format {
        PacketFormat::Markdown => Ok(packet_markdown(decisions)),
        PacketFormat::Json => {
            serde_json::to_string_pretty(decisions).map_err(Into::into)
        }
        PacketFormat::Text => Ok(packet_text(decisions)),
    }
}

fn packet_markdown(decisions: &[ContextDecision]) -> String {
    let mut out = String::from("## Temporal Evidence Packet\n");

    let include: Vec<_> = decisions
        .iter()
        .filter(|d| matches!(d.influence, ContextInfluence::Include))
        .collect();
    let weak: Vec<_> = decisions
        .iter()
        .filter(|d| matches!(d.influence, ContextInfluence::WeakInclude))
        .collect();
    let warn: Vec<_> = decisions
        .iter()
        .filter(|d| matches!(d.influence, ContextInfluence::WarnOnly))
        .collect();
    let excluded: Vec<_> = decisions
        .iter()
        .filter(|d| matches!(d.influence, ContextInfluence::Exclude))
        .collect();

    // Include
    out.push_str("\n### Include\n");
    if include.is_empty() {
        out.push_str("_No verified context available._\n");
    } else {
        for d in &include {
            let primary = d.reasons.first().map(|r| r.message.as_str()).unwrap_or("");
            out.push_str(&format!("- {} — {}\n", d.context_id, primary));
        }
    }

    // Weak Include
    out.push_str("\n### Weak Include\n");
    if weak.is_empty() {
        out.push_str("_None._\n");
    } else {
        for d in &weak {
            let primary = d.reasons.first().map(|r| r.message.as_str()).unwrap_or("");
            out.push_str(&format!(
                "- {} _(unverified)_ — {}\n",
                d.context_id, primary
            ));
        }
    }

    // Warnings
    out.push_str("\n### Warnings\n");
    if warn.is_empty() {
        out.push_str("_None._\n");
    } else {
        for d in &warn {
            for r in &d.reasons {
                out.push_str(&format!("- **{}**: {}\n", r.code, r.message));
            }
        }
    }

    // Excluded
    out.push_str("\n### Excluded\n");
    if excluded.is_empty() {
        out.push_str("_None._\n");
    } else {
        for d in &excluded {
            let reason = d
                .reasons
                .first()
                .map(|r| format!("{}: {}", r.code, r.message))
                .unwrap_or_else(|| "no reason recorded".to_string());
            out.push_str(&format!("- {} excluded — {}\n", d.context_id, reason));
        }
    }

    // Decision Notes
    let all_with_extra_reasons: Vec<_> = decisions
        .iter()
        .filter(|d| d.reasons.len() > 1)
        .collect();
    if !all_with_extra_reasons.is_empty() {
        out.push_str("\n### Decision Notes\n");
        for d in all_with_extra_reasons {
            for r in d.reasons.iter().skip(1) {
                out.push_str(&format!("- [{}] {}: {}\n", d.context_id, r.code, r.message));
            }
        }
    }

    out
}

fn packet_text(decisions: &[ContextDecision]) -> String {
    let mut out = String::from("TEMPORAL EVIDENCE PACKET\n");
    out.push_str(&"=".repeat(40));
    out.push('\n');
    for d in decisions {
        out.push_str(&format!(
            "{} [{}]\n",
            d.context_id, d.influence
        ));
        for r in &d.reasons {
            out.push_str(&format!("  {}: {}\n", r.code, r.message));
        }
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// Capability history  (TT-5)
// ---------------------------------------------------------------------------

/// Compile ranked capability/atom events into a history output.
///
/// Output is capped at `MAX_HISTORY_EVENTS` rows to bound token usage.
pub fn compile_history(events: &[TemporalEvent], format: &PacketFormat) -> Result<String> {
    let truncated = events.len() > MAX_HISTORY_EVENTS;
    let slice = if truncated {
        &events[..MAX_HISTORY_EVENTS]
    } else {
        events
    };
    match format {
        PacketFormat::Markdown => Ok(history_markdown(slice, truncated, events.len())),
        PacketFormat::Json => serde_json::to_string_pretty(slice).map_err(Into::into),
        PacketFormat::Text => Ok(history_text(slice, truncated, events.len())),
    }
}

fn history_markdown(events: &[TemporalEvent], truncated: bool, total: usize) -> String {
    if events.is_empty() {
        return "## Capability History\n\n_No events found._\n".to_string();
    }

    let mut out = String::from("## Capability History\n\n");
    out.push_str("| Event | Type | Verified | Outcome | Summary |\n");
    out.push_str("|---|---|---|---|---|\n");

    for ev in events {
        let outcome = ev.evidence.outcome.as_deref().unwrap_or("—");
        let summary = ev
            .summary
            .as_deref()
            .unwrap_or("—")
            .chars()
            .take(60)
            .collect::<String>();
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            ev.event_id, ev.event_type, ev.verified, outcome, summary
        ));
    }

    out.push('\n');
    if truncated {
        out.push_str(&format!(
            "_Showing {} of {} event(s). Ranked by truth priority. \
             Use --format json for full output._\n",
            events.len(),
            total
        ));
    } else {
        out.push_str(&format!(
            "_Total: {} event(s). Ranked by truth priority._\n",
            events.len()
        ));
    }
    out
}

fn history_text(events: &[TemporalEvent], truncated: bool, total: usize) -> String {
    let mut out = String::from("CAPABILITY HISTORY\n");
    out.push_str(&"=".repeat(40));
    out.push('\n');
    for ev in events {
        out.push_str(&format!(
            "{} [{}] {} {}\n",
            ev.event_id,
            ev.event_type,
            ev.verified,
            ev.evidence.outcome.as_deref().unwrap_or("")
        ));
        if let Some(s) = &ev.summary {
            out.push_str(&format!("  {s}\n"));
        }
        out.push('\n');
    }
    if truncated {
        out.push_str(&format!(
            "(showing {} of {} events)\n",
            events.len(),
            total
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// Capability comparison  (TT-6)
// ---------------------------------------------------------------------------

/// Compile a trend comparison for a capability.
pub fn compile_comparison(
    events: &[TemporalEvent],
    capability_id: &str,
    format: &PacketFormat,
) -> Result<String> {
    let stats = CapabilityStats::compute(events);
    match format {
        PacketFormat::Markdown => Ok(comparison_markdown(capability_id, &stats)),
        PacketFormat::Json => serde_json::to_string_pretty(&stats).map_err(Into::into),
        PacketFormat::Text => Ok(comparison_text(capability_id, &stats)),
    }
}

#[derive(Debug, Serialize)]
pub struct CapabilityStats {
    pub total_events: usize,
    pub audit_count: usize,
    pub approved_count: usize,
    pub rejected_count: usize,
    pub verified_count: usize,
    pub rollback_count: usize,
    pub mutation_count: usize,
    pub approval_rate: f32,
    pub evidence_quality: &'static str,
    pub has_recent_rollback: bool,
    pub confidence: &'static str,
}

impl CapabilityStats {
    fn compute(events: &[TemporalEvent]) -> Self {
        let total_events = events.len();
        let audit_count = events
            .iter()
            .filter(|e| matches!(e.event_type, EventType::AuditReceipt))
            .count();
        let approved_count = events
            .iter()
            .filter(|e| e.evidence.outcome.as_deref() == Some("approved"))
            .count();
        let rejected_count = events
            .iter()
            .filter(|e| e.evidence.outcome.as_deref() == Some("rejected"))
            .count();
        let verified_count = events
            .iter()
            .filter(|e| matches!(e.verified, VerificationState::Verified))
            .count();
        let rollback_count = events
            .iter()
            .filter(|e| matches!(e.event_type, EventType::Rollback))
            .count();
        let mutation_count = events
            .iter()
            .filter(|e| matches!(e.event_type, EventType::Mutation))
            .count();

        let approval_rate = if audit_count > 0 {
            approved_count as f32 / audit_count as f32
        } else {
            0.0
        };

        let evidence_quality = if verified_count == total_events && total_events > 0 {
            "high"
        } else if verified_count > total_events / 2 {
            "medium"
        } else {
            "low"
        };

        // Recent rollback: any rollback among the most recent 5 events
        let recent_events: Vec<_> = events.iter().rev().take(5).collect();
        let has_recent_rollback = recent_events
            .iter()
            .any(|e| matches!(e.event_type, EventType::Rollback));

        let confidence = if approval_rate >= 0.8 && !has_recent_rollback {
            "stable"
        } else if approval_rate >= 0.5 {
            "watch"
        } else {
            "unstable"
        };

        Self {
            total_events,
            audit_count,
            approved_count,
            rejected_count,
            verified_count,
            rollback_count,
            mutation_count,
            approval_rate,
            evidence_quality,
            has_recent_rollback,
            confidence,
        }
    }
}

fn comparison_markdown(cap_id: &str, stats: &CapabilityStats) -> String {
    let mut out = format!("## Capability Comparison: `{cap_id}`\n\n");

    out.push_str("| Metric | Value |\n");
    out.push_str("|---|---|\n");
    out.push_str(&format!("| Total events | {} |\n", stats.total_events));
    out.push_str(&format!("| Audit receipts | {} |\n", stats.audit_count));
    out.push_str(&format!(
        "| Approval rate | {:.0}% ({}/{}) |\n",
        stats.approval_rate * 100.0,
        stats.approved_count,
        stats.audit_count
    ));
    out.push_str(&format!("| Verified events | {} |\n", stats.verified_count));
    out.push_str(&format!("| Mutations | {} |\n", stats.mutation_count));
    out.push_str(&format!("| Rollbacks | {} |\n", stats.rollback_count));
    out.push_str(&format!("| Evidence quality | {} |\n", stats.evidence_quality));
    out.push_str(&format!("| Confidence | **{}** |\n", stats.confidence));

    if stats.has_recent_rollback {
        out.push_str(
            "\n> **Warning:** This capability has a rollback in its recent history. \
             Require explicit approval before promotion.\n",
        );
    }

    out
}

fn comparison_text(cap_id: &str, stats: &CapabilityStats) -> String {
    format!(
        "CAPABILITY: {cap_id}\n\
         Total: {} | Audits: {} | Approved: {} | Approval rate: {:.0}%\n\
         Verified: {} | Mutations: {} | Rollbacks: {} | Confidence: {}\n",
        stats.total_events,
        stats.audit_count,
        stats.approved_count,
        stats.approval_rate * 100.0,
        stats.verified_count,
        stats.mutation_count,
        stats.rollback_count,
        stats.confidence
    )
}

// ---------------------------------------------------------------------------
// Explain a single decision
// ---------------------------------------------------------------------------

pub fn explain_decision(decision: &ContextDecision) -> String {
    let mut out = format!("Decision: {}\n\n", decision.influence);
    out.push_str("Reasons:\n");
    for r in &decision.reasons {
        out.push_str(&format!("- {}: {}\n", r.code, r.message));
    }
    out.push_str(&format!(
        "\nScores:\n  relevance={:.2}  freshness={:.2}  verification={:.2}\n  \
         failure_penalty={:.2}  final={:.2}\n",
        decision.scores.relevance_score,
        decision.scores.freshness_score,
        decision.scores.verification_score,
        decision.scores.failure_penalty,
        decision.scores.final_score
    ));
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use tt_core::*;

    fn make_decision(ctx_id: &str, influence: ContextInfluence) -> ContextDecision {
        ContextDecision {
            context_id: ContextId(ctx_id.to_string()),
            influence,
            reasons: vec![DecisionReason {
                code: "TEST".to_string(),
                message: "test reason".to_string(),
            }],
            scores: EvidenceScores {
                relevance_score: 0.8,
                freshness_score: 0.9,
                verification_score: 1.0,
                failure_penalty: 0.0,
                final_score: 1.8,
            },
        }
    }

    #[test]
    fn markdown_packet_has_all_sections() {
        let decisions = vec![
            make_decision("ctx_001", ContextInfluence::Include),
            make_decision("ctx_002", ContextInfluence::WeakInclude),
            make_decision("ctx_003", ContextInfluence::Exclude),
        ];
        let out = compile_packet(&decisions, &PacketFormat::Markdown).unwrap();
        assert!(out.contains("### Include"));
        assert!(out.contains("### Weak Include"));
        assert!(out.contains("### Excluded"));
        assert!(out.contains("ctx_001"));
        assert!(out.contains("ctx_003"));
    }

    #[test]
    fn json_packet_is_valid_json() {
        let decisions = vec![make_decision("ctx_001", ContextInfluence::Include)];
        let out = compile_packet(&decisions, &PacketFormat::Json).unwrap();
        let _: serde_json::Value = serde_json::from_str(&out).unwrap();
    }

    #[test]
    fn history_empty_shows_message() {
        let out = compile_history(&[], &PacketFormat::Markdown).unwrap();
        assert!(out.contains("No events found"));
    }

    #[test]
    fn comparison_shows_rollback_warning() {
        let ev = TemporalEvent {
            event_id: EventId("evt_001".to_string()),
            event_type: EventType::Rollback,
            timestamp: Utc::now(),
            repo: "repo".to_string(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: Some(CapabilityId("cap_a".to_string())),
            atom_id: None,
            verified: VerificationState::Verified,
            evidence: EvidenceBundle::default(),
            summary: None,
        };
        let out =
            compile_comparison(&[ev], "cap_a", &PacketFormat::Markdown).unwrap();
        assert!(out.contains("rollback"));
    }

    // --- TT-14 ---

    #[test]
    fn history_truncated_at_max_events() {
        let ev_base = TemporalEvent {
            event_id: EventId("evt_001".to_string()),
            event_type: EventType::Edit,
            timestamp: Utc::now(),
            repo: "r".to_string(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: None,
            atom_id: None,
            verified: VerificationState::Unverified,
            evidence: EvidenceBundle::default(),
            summary: None,
        };
        // Build 110 events (> MAX_HISTORY_EVENTS of 100)
        let events: Vec<TemporalEvent> = (0..110)
            .map(|i| {
                let mut e = ev_base.clone();
                e.event_id = EventId(format!("evt_{i:03}"));
                e
            })
            .collect();
        let out = compile_history(&events, &PacketFormat::Markdown).unwrap();
        assert!(out.contains("Showing 100 of 110"));
    }

    // --- TT-15 snapshot tests ---

    fn fixed_audit_event() -> TemporalEvent {
        use chrono::TimeZone;
        let ts = Utc.with_ymd_and_hms(2024, 1, 15, 10, 0, 0).unwrap();
        TemporalEvent {
            event_id: EventId("evt_001".to_string()),
            event_type: EventType::AuditReceipt,
            timestamp: ts,
            repo: "my-repo".to_string(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: Some(CapabilityId("cap_a".to_string())),
            atom_id: None,
            verified: VerificationState::Verified,
            evidence: EvidenceBundle {
                outcome: Some("approved".to_string()),
                ..Default::default()
            },
            summary: Some("fix summary".to_string()),
        }
    }

    #[test]
    fn history_markdown_snapshot() {
        let events = vec![fixed_audit_event()];
        let out = compile_history(&events, &PacketFormat::Markdown).unwrap();
        insta::assert_snapshot!(out);
    }

    #[test]
    fn comparison_stable_capability_snapshot() {
        let events = vec![fixed_audit_event()];
        let out = compile_comparison(&events, "cap_a", &PacketFormat::Markdown).unwrap();
        insta::assert_snapshot!(out);
    }
}
