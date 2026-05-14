use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use tt_core::{
    AtomId, BugSignature, BugSignatureId, CapabilityId, EventId, EventType, TemporalEvent,
    TestStatus, VerificationState,
};

/// Events whose JSON exceeds this byte count emit a stderr warning (not an error).
const MAX_EVENT_PAYLOAD_BYTES: usize = 8_192;

// ---------------------------------------------------------------------------
// Registry trait
// ---------------------------------------------------------------------------

pub trait EventRegistry {
    fn append(&self, event: &TemporalEvent) -> Result<()>;
    fn list(&self) -> Result<Vec<TemporalEvent>>;
    fn find_by_id(&self, id: &EventId) -> Result<Option<TemporalEvent>>;
    fn list_by_capability(&self, id: &CapabilityId) -> Result<Vec<TemporalEvent>>;
    fn list_by_atom(&self, id: &AtomId) -> Result<Vec<TemporalEvent>>;
    fn list_by_bug_signature(&self, id: &BugSignatureId) -> Result<Vec<TemporalEvent>>;
    fn list_by_files(&self, files: &[PathBuf]) -> Result<Vec<TemporalEvent>>;
}

// ---------------------------------------------------------------------------
// JSONL backend
// ---------------------------------------------------------------------------

pub struct JsonlRegistry {
    base_dir: PathBuf,
    events_path: PathBuf,
    bug_index_path: PathBuf,
}

impl JsonlRegistry {
    pub fn open(base_dir: &Path) -> Result<Self> {
        let registry_dir = base_dir.join("registry");
        let indexes_dir = base_dir.join("indexes");
        fs::create_dir_all(&registry_dir)
            .with_context(|| format!("Cannot create registry dir: {}", registry_dir.display()))?;
        fs::create_dir_all(&indexes_dir)
            .with_context(|| format!("Cannot create indexes dir: {}", indexes_dir.display()))?;
        Ok(Self {
            events_path: registry_dir.join("events.jsonl"),
            bug_index_path: indexes_dir.join("bug_signatures.json"),
            base_dir: base_dir.to_path_buf(),
        })
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    // --- Bug signature index ---

    pub fn load_bug_index(&self) -> Result<Vec<BugSignature>> {
        if !self.bug_index_path.exists() {
            return Ok(vec![]);
        }
        let data = fs::read_to_string(&self.bug_index_path)
            .with_context(|| format!("Cannot read bug index: {}", self.bug_index_path.display()))?;
        serde_json::from_str(&data)
            .with_context(|| format!("Malformed JSON in bug index: {}", self.bug_index_path.display()))
    }

    pub fn save_bug_index(&self, index: &[BugSignature]) -> Result<()> {
        let json = serde_json::to_string_pretty(index)
            .context("Failed to serialize bug index")?;
        fs::write(&self.bug_index_path, json)
            .with_context(|| format!("Cannot write bug index: {}", self.bug_index_path.display()))
    }

    pub fn upsert_bug_signature(&self, sig: BugSignature) -> Result<()> {
        let mut index = self.load_bug_index()?;
        if let Some(existing) = index.iter_mut().find(|s| s.signature_id == sig.signature_id) {
            *existing = sig;
        } else {
            index.push(sig);
        }
        self.save_bug_index(&index)
    }

    pub fn find_bug_signature(&self, id: &BugSignatureId) -> Result<Option<BugSignature>> {
        Ok(self
            .load_bug_index()?
            .into_iter()
            .find(|s| &s.signature_id == id))
    }

    // --- Temporal state summary ---

    pub fn load_temporal_state(&self) -> Result<TemporalState> {
        let path = self.base_dir.join("summaries/temporal_state.json");
        if !path.exists() {
            return Ok(TemporalState::default());
        }
        let data = fs::read_to_string(&path)
            .with_context(|| format!("Cannot read temporal state: {}", path.display()))?;
        serde_json::from_str(&data)
            .with_context(|| format!("Malformed JSON in temporal state: {}", path.display()))
    }

    pub fn save_temporal_state(&self, state: &TemporalState) -> Result<()> {
        let path = self.base_dir.join("summaries/temporal_state.json");
        fs::create_dir_all(path.parent().unwrap())?;
        let json = serde_json::to_string_pretty(state)
            .context("Failed to serialize temporal state")?;
        fs::write(&path, json)
            .with_context(|| format!("Cannot write temporal state: {}", path.display()))
    }

    /// Update `temporal_state.json` to reflect a newly appended event.
    ///
    /// Called automatically after every successful `append`. Errors are
    /// swallowed at the call site — the write to JSONL is the source of truth.
    pub fn update_temporal_state(&self, event: &TemporalEvent) -> Result<()> {
        let mut state = self.load_temporal_state()?;
        let ts = event.timestamp.to_rfc3339();

        // --- Update per-file state ---
        let is_failure = matches!(event.evidence.test_status, Some(TestStatus::Fail));
        let is_edit = matches!(
            event.event_type,
            EventType::Edit | EventType::Mutation | EventType::FixAttempt
        );

        for file in &event.files {
            let key = file.to_string_lossy().to_string();
            let entry = state.files.entry(key).or_insert_with(|| FileState {
                recent_edits: 0,
                recent_failures: 0,
                last_verified_event: None,
                stability: "stable".to_string(),
                recommended_max_patch_loc: 120,
            });
            if is_edit {
                entry.recent_edits += 1;
            }
            if is_failure {
                entry.recent_failures += 1;
            }
            if matches!(event.verified, VerificationState::Verified) {
                entry.last_verified_event = Some(event.event_id.to_string());
            }
            // Recompute stability and LOC limit
            if entry.recent_failures >= 3 || entry.recent_edits >= 5 {
                entry.stability = "volatile".to_string();
                entry.recommended_max_patch_loc = 80;
            } else if entry.recent_failures == 0 && entry.recent_edits < 3 {
                entry.stability = "stable".to_string();
                entry.recommended_max_patch_loc = 120;
            } else {
                entry.stability = "moderate".to_string();
                entry.recommended_max_patch_loc = 100;
            }
        }

        // --- Update per-capability state ---
        if let Some(cap_id) = &event.capability_id {
            let key = cap_id.to_string();
            let entry = state.capabilities.entry(key).or_insert_with(|| CapabilityState {
                recent_audits: 0,
                last_approved: None,
                last_demotion: None,
                stability: "stable".to_string(),
            });
            if matches!(event.event_type, EventType::AuditReceipt) {
                entry.recent_audits += 1;
                match event.evidence.outcome.as_deref() {
                    Some("approved") => {
                        entry.last_approved = Some(ts.clone());
                    }
                    Some("rejected") => {
                        entry.last_demotion = Some(ts.clone());
                    }
                    _ => {}
                }
            }
            if matches!(event.event_type, EventType::Rollback) {
                entry.last_demotion = Some(ts);
            }
            entry.stability = if entry.last_demotion.is_some() {
                "unstable".to_string()
            } else {
                "stable".to_string()
            };
        }

        self.save_temporal_state(&state)
    }
}

// ---------------------------------------------------------------------------
// EventRegistry implementation
// ---------------------------------------------------------------------------

impl EventRegistry for JsonlRegistry {
    fn append(&self, event: &TemporalEvent) -> Result<()> {
        let json = serde_json::to_string(event)
            .context("Failed to serialize event")?;

        if json.len() > MAX_EVENT_PAYLOAD_BYTES {
            eprintln!(
                "tt-registry warning: event {} payload is {} bytes (limit {}). \
                 Truncate notes/summary to keep context compact.",
                event.event_id,
                json.len(),
                MAX_EVENT_PAYLOAD_BYTES
            );
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.events_path)
            .with_context(|| {
                format!(
                    "Cannot open registry file for append: {}",
                    self.events_path.display()
                )
            })?;

        writeln!(file, "{json}")
            .with_context(|| {
                format!(
                    "Failed to write event to registry file: {}",
                    self.events_path.display()
                )
            })?;

        // Keep temporal_state.json in sync; a sync failure never fails the write.
        let _ = self.update_temporal_state(event);

        Ok(())
    }

    fn list(&self) -> Result<Vec<TemporalEvent>> {
        if !self.events_path.exists() {
            return Ok(vec![]);
        }

        let file = File::open(&self.events_path)
            .with_context(|| format!("Cannot open registry file: {}", self.events_path.display()))?;

        let reader = BufReader::new(file);
        let mut events = Vec::new();

        for (line_num, line_result) in reader.lines().enumerate() {
            let line = line_result.with_context(|| {
                format!(
                    "Cannot read line {} from {}",
                    line_num + 1,
                    self.events_path.display()
                )
            })?;

            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let event: TemporalEvent = serde_json::from_str(trimmed).with_context(|| {
                format!(
                    "Registry file {} contains malformed JSON at line {}",
                    self.events_path.display(),
                    line_num + 1
                )
            })?;

            events.push(event);
        }

        Ok(events)
    }

    fn find_by_id(&self, id: &EventId) -> Result<Option<TemporalEvent>> {
        Ok(self.list()?.into_iter().find(|e| &e.event_id == id))
    }

    fn list_by_capability(&self, id: &CapabilityId) -> Result<Vec<TemporalEvent>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|e| e.capability_id.as_ref() == Some(id))
            .collect())
    }

    fn list_by_atom(&self, id: &AtomId) -> Result<Vec<TemporalEvent>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|e| e.atom_id.as_ref() == Some(id))
            .collect())
    }

    fn list_by_bug_signature(&self, id: &BugSignatureId) -> Result<Vec<TemporalEvent>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|e| e.bug_signature.as_ref() == Some(id))
            .collect())
    }

    fn list_by_files(&self, files: &[PathBuf]) -> Result<Vec<TemporalEvent>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|e| e.files.iter().any(|f| files.contains(f)))
            .collect())
    }
}

// ---------------------------------------------------------------------------
// Workspace initialiser
// ---------------------------------------------------------------------------

pub fn init_workspace(base_dir: &Path) -> Result<()> {
    let dirs = [
        base_dir.join("registry"),
        base_dir.join("indexes"),
        base_dir.join("summaries"),
        base_dir.join("config"),
    ];
    for dir in &dirs {
        fs::create_dir_all(dir)
            .with_context(|| format!("Cannot create directory: {}", dir.display()))?;
    }

    // Touch events.jsonl
    let events_path = base_dir.join("registry/events.jsonl");
    if !events_path.exists() {
        File::create(&events_path)
            .with_context(|| format!("Cannot create events.jsonl: {}", events_path.display()))?;
    }

    // Write default config if missing
    let config_path = base_dir.join("config/timetrace.toml");
    if !config_path.exists() {
        fs::write(&config_path, DEFAULT_CONFIG)
            .with_context(|| format!("Cannot write config: {}", config_path.display()))?;
    }

    // Touch bug signatures index
    let bug_index = base_dir.join("indexes/bug_signatures.json");
    if !bug_index.exists() {
        fs::write(&bug_index, "[]")
            .with_context(|| format!("Cannot create bug_signatures.json: {}", bug_index.display()))?;
    }

    // Touch capabilities index
    let cap_index = base_dir.join("indexes/capabilities.json");
    if !cap_index.exists() {
        fs::write(&cap_index, "{}")
            .with_context(|| format!("Cannot create capabilities.json: {}", cap_index.display()))?;
    }

    Ok(())
}

const DEFAULT_CONFIG: &str = r#"[guard]
freshness_window_days = 30
volatile_failure_threshold = 3
volatile_edit_threshold = 5
default_max_patch_loc = 120
volatile_max_patch_loc = 80

[ranking]
prefer_verified = true
prefer_approved = true
prefer_stable_over_recent = true

[semantic]
enabled = false
index_path = ".semantic/index.json"
"#;

// ---------------------------------------------------------------------------
// Temporal state summary types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TemporalState {
    #[serde(default)]
    pub files: std::collections::HashMap<String, FileState>,
    #[serde(default)]
    pub capabilities: std::collections::HashMap<String, CapabilityState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileState {
    pub recent_edits: u32,
    pub recent_failures: u32,
    pub last_verified_event: Option<String>,
    pub stability: String,
    pub recommended_max_patch_loc: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityState {
    pub recent_audits: u32,
    pub last_approved: Option<String>,
    pub last_demotion: Option<String>,
    pub stability: String,
}

// ---------------------------------------------------------------------------
// Doctor check
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct DoctorReport {
    pub registry_exists: bool,
    pub jsonl_valid: bool,
    pub config_exists: bool,
    pub event_count: usize,
    pub errors: Vec<String>,
}

pub fn doctor(base_dir: &Path) -> DoctorReport {
    let mut report = DoctorReport {
        registry_exists: false,
        jsonl_valid: false,
        config_exists: false,
        event_count: 0,
        errors: vec![],
    };

    let events_path = base_dir.join("registry/events.jsonl");
    report.registry_exists = events_path.exists();
    if !report.registry_exists {
        report.errors.push(format!(
            "Registry file not found: {}. Run `tt init` first.",
            events_path.display()
        ));
        return report;
    }

    let config_path = base_dir.join("config/timetrace.toml");
    report.config_exists = config_path.exists();
    if !report.config_exists {
        report.errors.push(format!(
            "Config file not found: {}. Run `tt init` to regenerate.",
            config_path.display()
        ));
    }

    match JsonlRegistry::open(base_dir) {
        Ok(reg) => match reg.list() {
            Ok(events) => {
                report.jsonl_valid = true;
                report.event_count = events.len();
            }
            Err(e) => {
                report.errors.push(format!("JSONL parse error: {e}"));
            }
        },
        Err(e) => {
            report.errors.push(format!("Cannot open registry: {e}"));
        }
    }

    report
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::path::PathBuf;
    use tempfile::TempDir;
    use tt_core::*;

    fn make_event(id: &str, cap: Option<&str>) -> TemporalEvent {
        TemporalEvent {
            event_id: EventId(id.to_string()),
            event_type: EventType::AuditReceipt,
            timestamp: Utc::now(),
            repo: "repo".to_string(),
            files: vec![PathBuf::from("src/lib.rs")],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: cap.map(|s| CapabilityId(s.to_string())),
            atom_id: None,
            verified: VerificationState::Verified,
            evidence: EvidenceBundle {
                outcome: Some("approved".to_string()),
                ..Default::default()
            },
            summary: None,
        }
    }

    #[test]
    fn append_and_read_roundtrip() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join(".timetrace");
        init_workspace(&base).unwrap();
        let reg = JsonlRegistry::open(&base).unwrap();

        let ev = make_event("evt_001", Some("cap_route"));
        reg.append(&ev).unwrap();

        let events = reg.list().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_id, ev.event_id);
    }

    #[test]
    fn list_by_capability_filters_correctly() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join(".timetrace");
        init_workspace(&base).unwrap();
        let reg = JsonlRegistry::open(&base).unwrap();

        reg.append(&make_event("evt_001", Some("cap_a"))).unwrap();
        reg.append(&make_event("evt_002", Some("cap_b"))).unwrap();
        reg.append(&make_event("evt_003", Some("cap_a"))).unwrap();

        let cap_a = CapabilityId("cap_a".to_string());
        let results = reg.list_by_capability(&cap_a).unwrap();
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn malformed_jsonl_fails_with_line_number() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join(".timetrace");
        init_workspace(&base).unwrap();
        let reg = JsonlRegistry::open(&base).unwrap();

        // Write one valid then one malformed line
        let valid = serde_json::to_string(&make_event("evt_001", None)).unwrap();
        let events_path = base.join("registry/events.jsonl");
        let mut f = OpenOptions::new().append(true).open(&events_path).unwrap();
        writeln!(f, "{valid}").unwrap();
        writeln!(f, "{{not valid json}}").unwrap();

        let err = reg.list().unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("line 2"), "expected line number in: {msg}");
    }

    #[test]
    fn init_workspace_creates_directories() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join(".timetrace");
        init_workspace(&base).unwrap();
        assert!(base.join("registry/events.jsonl").exists());
        assert!(base.join("config/timetrace.toml").exists());
        assert!(base.join("indexes/bug_signatures.json").exists());
        assert!(base.join("summaries").exists());
    }

    #[test]
    fn temporal_state_synced_after_append() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join(".timetrace");
        init_workspace(&base).unwrap();
        let reg = JsonlRegistry::open(&base).unwrap();

        // Append an audit-receipt for a capability
        let mut ev = make_event("evt_001", Some("cap_route"));
        ev.event_type = EventType::AuditReceipt;
        ev.evidence.outcome = Some("approved".to_string());
        reg.append(&ev).unwrap();

        let state = reg.load_temporal_state().unwrap();
        let cap_entry = state.capabilities.get("cap_route").expect("capability state missing");
        assert_eq!(cap_entry.recent_audits, 1);
        assert!(cap_entry.last_approved.is_some(), "last_approved should be set");
        assert_eq!(cap_entry.stability, "stable");

        // Append an edit to a file and verify file state is updated
        let mut edit_ev = make_event("evt_002", None);
        edit_ev.event_type = EventType::Edit;
        edit_ev.files = vec![PathBuf::from("src/lib.rs")];
        reg.append(&edit_ev).unwrap();

        let state2 = reg.load_temporal_state().unwrap();
        let file_entry = state2.files.get("src/lib.rs").expect("file state missing");
        assert_eq!(file_entry.recent_edits, 1);
    }
}
