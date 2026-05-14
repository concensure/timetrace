use anyhow::{bail, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use tt_compiler::PacketFormat;
use tt_core::{
    AtomId, BugSignature, BugSignatureId, CapabilityId, EvidenceBundle, EventId, EventType,
    TemporalEvent, VerificationState,
};
use tt_guard::{GuardOptions, candidates_for_bug, candidates_for_files};
use tt_registry::{EventRegistry, JsonlRegistry, init_workspace};

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    let base = cli
        .workspace
        .unwrap_or_else(|| PathBuf::from(".timetrace"));

    match cli.command {
        Command::Init => cmd_init(&base),
        Command::Record { record_cmd } => cmd_record(&base, record_cmd),
        Command::Verify { verify_cmd } => cmd_verify(&base, verify_cmd),
        Command::CompileContext {
            files,
            bug_signature,
            format,
            semantic_index,
        } => cmd_compile_context(&base, files, bug_signature, format, semantic_index),
        Command::History {
            capability_id,
            atom_id,
            format,
        } => cmd_history(&base, capability_id, atom_id, format),
        Command::Compare {
            capability_id,
            format,
        } => cmd_compare(&base, capability_id, format),
        Command::Explain { id } => cmd_explain(&base, id),
        Command::Doctor => cmd_doctor(&base),
    }
}

// ---------------------------------------------------------------------------
// CLI definition
// ---------------------------------------------------------------------------

#[derive(Parser)]
#[command(name = "tt", about = "TimeTrace — temporal evidence guard for LOCS + Skill Capsule")]
struct Cli {
    /// Override the .timetrace workspace directory
    #[arg(long, global = true)]
    workspace: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialise the .timetrace workspace
    Init,

    /// Record a temporal event
    Record {
        #[command(subcommand)]
        record_cmd: RecordCommand,
    },

    /// Mark a fix as verified
    Verify {
        #[command(subcommand)]
        verify_cmd: VerifyCommand,
    },

    /// Compile a context packet for AI agent consumption
    CompileContext {
        /// Files to scope the context query
        #[arg(long, num_args = 1..)]
        files: Vec<PathBuf>,

        /// Bug signature to scope the context query
        #[arg(long)]
        bug_signature: Option<String>,

        /// Output format: markdown (default), json, text
        #[arg(long, default_value = "markdown")]
        format: String,

        /// Optional Semantic index file path
        #[arg(long)]
        semantic_index: Option<PathBuf>,
    },

    /// Query capability or atom history
    History {
        /// Query by capability ID
        #[arg(long, conflicts_with = "atom_id")]
        capability_id: Option<String>,

        /// Query by atom ID
        #[arg(long, conflicts_with = "capability_id")]
        atom_id: Option<String>,

        /// Output format: markdown (default), json, text
        #[arg(long, default_value = "markdown")]
        format: String,
    },

    /// Show capability trend comparison
    Compare {
        /// Capability ID to compare
        #[arg(long)]
        capability_id: String,

        /// Output format: markdown (default), json, text
        #[arg(long, default_value = "markdown")]
        format: String,
    },

    /// Explain a context or event decision
    Explain {
        /// Context ID (ctx_...) or event ID (evt_...)
        id: String,
    },

    /// Health check the .timetrace workspace
    Doctor,
}

#[derive(Subcommand)]
enum RecordCommand {
    /// Record a code edit event
    Edit {
        #[arg(long, num_args = 1..)]
        files: Vec<PathBuf>,
        #[arg(long)]
        diff_loc: Option<u32>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        semantic_index: Option<PathBuf>,
    },

    /// Record a bug observation
    Bug {
        #[arg(long)]
        signature: String,
        #[arg(long)]
        symptom: String,
        #[arg(long, num_args = 1..)]
        files: Vec<PathBuf>,
    },

    /// Record a test result
    Test {
        #[arg(long)]
        command: String,
        #[arg(long)]
        status: String,
        #[arg(long)]
        linked_event: Option<String>,
    },

    /// Record a Skill Capsule audit receipt
    Audit {
        #[arg(long)]
        capability_id: String,
        #[arg(long)]
        outcome: String,
        #[arg(long)]
        evidence_path: Option<PathBuf>,
        #[arg(long)]
        summary: Option<String>,
    },

    /// Record a capability selection event
    Selection {
        #[arg(long)]
        capability_id: String,
        #[arg(long)]
        context: Option<String>,
        #[arg(long)]
        score: Option<f32>,
    },

    /// Record a capability atom mutation
    Mutation {
        #[arg(long)]
        atom_id: String,
        #[arg(long)]
        change_type: String,
        #[arg(long)]
        summary: String,
    },

    /// Record a capability atom rollback
    Rollback {
        #[arg(long)]
        atom_id: String,
        #[arg(long)]
        summary: String,
        #[arg(long)]
        linked_event: Option<String>,
    },
}

#[derive(Subcommand)]
enum VerifyCommand {
    /// Mark a fix event as verified
    Fix {
        #[arg(long)]
        event: String,
        #[arg(long)]
        method: String,
        #[arg(long)]
        status: String,
    },
}

// ---------------------------------------------------------------------------
// Command implementations
// ---------------------------------------------------------------------------

fn cmd_init(base: &Path) -> Result<()> {
    init_workspace(base)?;
    println!("Initialised TimeTrace workspace at {}", base.display());
    Ok(())
}

fn cmd_record(base: &Path, record_cmd: RecordCommand) -> Result<()> {
    let reg = JsonlRegistry::open(base)?;

    let event = match record_cmd {
        RecordCommand::Edit {
            files,
            diff_loc,
            summary,
            semantic_index: _,
        } => TemporalEvent {
            event_id: new_event_id("evt"),
            event_type: EventType::Edit,
            timestamp: Utc::now(),
            repo: detect_repo(),
            files,
            symbols: vec![],
            diff_loc,
            bug_signature: None,
            capability_id: None,
            atom_id: None,
            verified: VerificationState::Unverified,
            evidence: EvidenceBundle::default(),
            summary,
        },

        RecordCommand::Bug {
            signature,
            symptom,
            files,
        } => {
            let sig_id = BugSignatureId(signature.clone());

            // Update bug signature index
            let mut bug_sig = reg
                .find_bug_signature(&sig_id)?
                .unwrap_or_else(|| BugSignature {
                    signature_id: sig_id.clone(),
                    canonical_name: signature.clone(),
                    symptoms: vec![],
                    linked_events: vec![],
                    last_seen: None,
                    verified_fix_event: None,
                });
            bug_sig.symptoms.push(symptom.clone());
            bug_sig.last_seen = Some(Utc::now());
            reg.upsert_bug_signature(bug_sig)?;

            TemporalEvent {
                event_id: new_event_id("evt"),
                event_type: EventType::BugObserved,
                timestamp: Utc::now(),
                repo: detect_repo(),
                files,
                symbols: vec![],
                diff_loc: None,
                bug_signature: Some(sig_id),
                capability_id: None,
                atom_id: None,
                verified: VerificationState::Unverified,
                evidence: EvidenceBundle {
                    notes: vec![symptom],
                    ..Default::default()
                },
                summary: Some(format!("Bug observed: {signature}")),
            }
        }

        RecordCommand::Test {
            command,
            status,
            linked_event,
        } => {
            let test_status = parse_test_status(&status)?;
            let verified = if matches!(test_status, tt_core::TestStatus::Pass) {
                VerificationState::Verified
            } else {
                VerificationState::Failed
            };

            TemporalEvent {
                event_id: new_event_id("evt"),
                event_type: EventType::TestRun,
                timestamp: Utc::now(),
                repo: detect_repo(),
                files: vec![],
                symbols: vec![],
                diff_loc: None,
                bug_signature: None,
                capability_id: None,
                atom_id: None,
                verified,
                evidence: EvidenceBundle {
                    test_command: Some(command),
                    test_status: Some(test_status),
                    linked_events: linked_event
                        .map(|id| vec![EventId(id)])
                        .unwrap_or_default(),
                    ..Default::default()
                },
                summary: Some(format!("Test: {status}")),
            }
        }

        RecordCommand::Audit {
            capability_id,
            outcome,
            evidence_path: _,
            summary,
        } => TemporalEvent {
            event_id: new_event_id("evt"),
            event_type: EventType::AuditReceipt,
            timestamp: Utc::now(),
            repo: detect_repo(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: Some(CapabilityId(capability_id)),
            atom_id: None,
            verified: VerificationState::Verified,
            evidence: EvidenceBundle {
                outcome: Some(outcome),
                ..Default::default()
            },
            summary,
        },

        RecordCommand::Selection {
            capability_id,
            context,
            score,
        } => TemporalEvent {
            event_id: new_event_id("evt"),
            event_type: EventType::SelectionEvent,
            timestamp: Utc::now(),
            repo: detect_repo(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: Some(CapabilityId(capability_id)),
            atom_id: None,
            verified: VerificationState::Unverified,
            evidence: EvidenceBundle {
                score,
                notes: context.map(|c| vec![c]).unwrap_or_default(),
                ..Default::default()
            },
            summary: Some("Capability selected".to_string()),
        },

        RecordCommand::Mutation {
            atom_id,
            change_type,
            summary,
        } => TemporalEvent {
            event_id: new_event_id("evt"),
            event_type: EventType::Mutation,
            timestamp: Utc::now(),
            repo: detect_repo(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: None,
            atom_id: Some(AtomId(atom_id)),
            verified: VerificationState::Unverified,
            evidence: EvidenceBundle {
                notes: vec![change_type],
                ..Default::default()
            },
            summary: Some(summary),
        },

        RecordCommand::Rollback {
            atom_id,
            summary,
            linked_event,
        } => TemporalEvent {
            event_id: new_event_id("evt"),
            event_type: EventType::Rollback,
            timestamp: Utc::now(),
            repo: detect_repo(),
            files: vec![],
            symbols: vec![],
            diff_loc: None,
            bug_signature: None,
            capability_id: None,
            atom_id: Some(AtomId(atom_id)),
            verified: VerificationState::Unverified,
            evidence: EvidenceBundle {
                linked_events: linked_event
                    .map(|id| vec![EventId(id)])
                    .unwrap_or_default(),
                ..Default::default()
            },
            summary: Some(summary),
        },
    };

    let event_id = event.event_id.clone();
    reg.append(&event)?;
    println!("Recorded {}", event_id);
    Ok(())
}

fn cmd_verify(base: &Path, verify_cmd: VerifyCommand) -> Result<()> {
    let VerifyCommand::Fix { event, method, status } = verify_cmd;

    let test_status = parse_test_status(&status)?;
    let verified = if matches!(test_status, tt_core::TestStatus::Pass) {
        VerificationState::Verified
    } else {
        VerificationState::Failed
    };

    let reg = JsonlRegistry::open(base)?;
    let source_id = EventId(event.clone());

    // Check source event exists
    if reg.find_by_id(&source_id)?.is_none() {
        bail!(
            "Event not found: {}. Use `tt history` or check {} to find valid event IDs.",
            event,
            base.join("registry/events.jsonl").display()
        );
    }

    let verification_event = TemporalEvent {
        event_id: new_event_id("evt"),
        event_type: EventType::Verification,
        timestamp: Utc::now(),
        repo: detect_repo(),
        files: vec![],
        symbols: vec![],
        diff_loc: None,
        bug_signature: None,
        capability_id: None,
        atom_id: None,
        verified: verified.clone(),
        evidence: EvidenceBundle {
            test_command: Some(method),
            test_status: Some(test_status),
            linked_events: vec![source_id],
            ..Default::default()
        },
        summary: Some(format!("Fix verification: {status}")),
    };

    let id = verification_event.event_id.clone();
    reg.append(&verification_event)?;
    println!("Recorded verification {} (status: {})", id, verified);
    Ok(())
}

fn cmd_compile_context(
    base: &Path,
    files: Vec<PathBuf>,
    bug_signature: Option<String>,
    format: String,
    _semantic_index: Option<PathBuf>,
) -> Result<()> {
    if files.is_empty() && bug_signature.is_none() {
        bail!(
            "tt compile-context requires --files or --bug-signature. \
             Unscoped context dumps are not supported."
        );
    }

    let format = parse_format(&format)?;
    let reg = JsonlRegistry::open(base)?;
    let events = reg.list()?;
    let opts = GuardOptions::default();

    let candidates = if let Some(sig) = &bug_signature {
        let sig_id = BugSignatureId(sig.clone());
        candidates_for_bug(&sig_id, &events)
    } else {
        candidates_for_files(&files, &events)
    };

    if candidates.is_empty() {
        println!("No relevant events found for the given scope.");
        return Ok(());
    }

    let decisions: Vec<_> = candidates
        .iter()
        .map(|c| tt_guard::evaluate_context(c, &events, &opts))
        .collect();

    let output = tt_compiler::compile_packet(&decisions, &format)?;
    print!("{output}");
    Ok(())
}

fn cmd_history(
    base: &Path,
    capability_id: Option<String>,
    atom_id: Option<String>,
    format: String,
) -> Result<()> {
    if capability_id.is_none() && atom_id.is_none() {
        bail!(
            "tt history requires --capability-id or --atom-id. \
             Unscoped history dumps are not supported."
        );
    }

    let format = parse_format(&format)?;
    let reg = JsonlRegistry::open(base)?;

    let mut events = if let Some(cap) = capability_id {
        reg.list_by_capability(&CapabilityId(cap))?
    } else {
        reg.list_by_atom(&AtomId(atom_id.unwrap()))?
    };

    // Apply truth-priority ranking
    events = tt_guard::rank_by_truth_priority(events);

    let output = tt_compiler::compile_history(&events, &format)?;
    print!("{output}");
    Ok(())
}

fn cmd_compare(base: &Path, capability_id: String, format: String) -> Result<()> {
    let format = parse_format(&format)?;
    let reg = JsonlRegistry::open(base)?;
    let events = reg.list_by_capability(&CapabilityId(capability_id.clone()))?;

    let output = tt_compiler::compile_comparison(&events, &capability_id, &format)?;
    print!("{output}");
    Ok(())
}

fn cmd_explain(base: &Path, id: String) -> Result<()> {
    let reg = JsonlRegistry::open(base)?;
    let events = reg.list()?;

    // Try to find the source event matching the ID (ctx_* or evt_*)
    let source_id = if id.starts_with("ctx_") {
        // ctx_<event_id> — strip prefix
        EventId(id.trim_start_matches("ctx_").to_string())
    } else {
        EventId(id.clone())
    };

    let source_event = events
        .iter()
        .find(|e| e.event_id == source_id || format!("ctx_{}", e.event_id.0) == id)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Event or context not found: {}. \
                 Check {} for valid IDs.",
                id,
                base.join("registry/events.jsonl").display()
            )
        })?;

    let candidate = tt_core::ContextCandidate::from_event(source_event);
    let opts = GuardOptions::default();
    let decision = tt_guard::evaluate_context(&candidate, &events, &opts);
    let explanation = tt_compiler::explain_decision(&decision);
    print!("{explanation}");
    Ok(())
}

fn cmd_doctor(base: &Path) -> Result<()> {
    let report = tt_registry::doctor(base);
    println!("TimeTrace Doctor");
    println!("  workspace:       {}", base.display());
    println!("  registry exists: {}", report.registry_exists);
    println!("  JSONL valid:     {}", report.jsonl_valid);
    println!("  config exists:   {}", report.config_exists);
    println!("  event count:     {}", report.event_count);

    if report.errors.is_empty() {
        println!("  status:          OK");
    } else {
        println!("  status:          ERRORS");
        for e in &report.errors {
            println!("  - {e}");
        }
    }

    if !report.errors.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn new_event_id(prefix: &str) -> EventId {
    let ts = Utc::now().format("%Y%m%dT%H%M%S");
    // Use a short pseudo-random suffix derived from nanoseconds
    let ns = Utc::now().timestamp_subsec_nanos() % 100_000;
    EventId(format!("{prefix}_{ts}_{ns:05}"))
}

fn detect_repo() -> String {
    std::env::current_dir()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}

fn parse_format(s: &str) -> Result<PacketFormat> {
    PacketFormat::from_str(s).ok_or_else(|| {
        anyhow::anyhow!(
            "Unknown format '{}'. Valid options: markdown, json, text.",
            s
        )
    })
}

fn parse_test_status(s: &str) -> Result<tt_core::TestStatus> {
    match s {
        "pass" | "Pass" | "PASS" => Ok(tt_core::TestStatus::Pass),
        "fail" | "Fail" | "FAIL" => Ok(tt_core::TestStatus::Fail),
        other => bail!(
            "Unknown test status '{}'. Valid options: pass, fail.",
            other
        ),
    }
}
