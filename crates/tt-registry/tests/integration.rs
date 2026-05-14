use chrono::Utc;
use std::path::PathBuf;
use tempfile::TempDir;
use tt_core::{
    AtomId, CapabilityId, EvidenceBundle, EventId, EventType, TemporalEvent, VerificationState,
};
use tt_guard::rank_by_truth_priority;
use tt_registry::{EventRegistry, JsonlRegistry, init_workspace};

fn make_event(id: &str, verified: VerificationState, outcome: Option<&str>) -> TemporalEvent {
    TemporalEvent {
        event_id: EventId(id.to_string()),
        event_type: EventType::AuditReceipt,
        timestamp: Utc::now(),
        repo: "test-repo".to_string(),
        files: vec![PathBuf::from("src/lib.rs")],
        symbols: vec![],
        diff_loc: None,
        bug_signature: None,
        capability_id: Some(CapabilityId("cap_route".to_string())),
        atom_id: None,
        verified,
        evidence: EvidenceBundle {
            outcome: outcome.map(str::to_string),
            ..Default::default()
        },
        summary: Some(format!("event {id}")),
    }
}

/// Full ingestion cycle: init → append N events → list → rank → assert truth order.
#[test]
fn full_ingestion_and_ranking_cycle() {
    let dir = TempDir::new().unwrap();
    let base = dir.path().join(".timetrace");
    init_workspace(&base).unwrap();
    let reg = JsonlRegistry::open(&base).unwrap();

    // Three events with different truth levels:
    //   evt_low:  Unverified, no outcome  → truth_score = 1.0
    //   evt_mid:  Verified, no outcome    → truth_score = 3.0
    //   evt_high: Verified, approved      → truth_score = 4.0
    let low = make_event("evt_low", VerificationState::Unverified, None);
    let mid = make_event("evt_mid", VerificationState::Verified, None);
    let high = make_event("evt_high", VerificationState::Verified, Some("approved"));

    // Append in reverse order to confirm ranking is independent of insertion order
    reg.append(&low).unwrap();
    reg.append(&high).unwrap();
    reg.append(&mid).unwrap();

    let events = reg.list().unwrap();
    assert_eq!(events.len(), 3);

    let ranked = rank_by_truth_priority(events);
    assert_eq!(ranked[0].event_id.0, "evt_high", "approved+verified must rank first");
    assert_eq!(ranked[1].event_id.0, "evt_mid", "verified must rank second");
    assert_eq!(ranked[2].event_id.0, "evt_low", "unverified must rank last");
}

/// list_by_capability only returns events for the requested capability.
#[test]
fn list_by_capability_integration() {
    let dir = TempDir::new().unwrap();
    let base = dir.path().join(".timetrace");
    init_workspace(&base).unwrap();
    let reg = JsonlRegistry::open(&base).unwrap();

    let mut ev_a = make_event("evt_a", VerificationState::Verified, Some("approved"));
    ev_a.capability_id = Some(CapabilityId("cap_a".to_string()));

    let mut ev_b = make_event("evt_b", VerificationState::Verified, None);
    ev_b.capability_id = Some(CapabilityId("cap_b".to_string()));

    reg.append(&ev_a).unwrap();
    reg.append(&ev_b).unwrap();

    let cap_a_events = reg.list_by_capability(&CapabilityId("cap_a".to_string())).unwrap();
    assert_eq!(cap_a_events.len(), 1);
    assert_eq!(cap_a_events[0].event_id.0, "evt_a");
}

/// list_by_atom returns only atom-scoped events.
#[test]
fn list_by_atom_integration() {
    let dir = TempDir::new().unwrap();
    let base = dir.path().join(".timetrace");
    init_workspace(&base).unwrap();
    let reg = JsonlRegistry::open(&base).unwrap();

    let mut ev = make_event("evt_atom", VerificationState::Unverified, None);
    ev.capability_id = None;
    ev.atom_id = Some(AtomId("atom_123".to_string()));
    ev.event_type = EventType::Mutation;

    let unrelated = make_event("evt_other", VerificationState::Unverified, None);

    reg.append(&ev).unwrap();
    reg.append(&unrelated).unwrap();

    let results = reg.list_by_atom(&AtomId("atom_123".to_string())).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].event_id.0, "evt_atom");
}
