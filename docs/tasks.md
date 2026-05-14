# TimeTrace Tasks

## Phase 1 — Foundation

### TT-1 — Event schema and validator
Status: complete

- Domain types defined in `crates/tt-core/src/lib.rs`
- Strong newtype IDs: `EventId`, `CapabilityId`, `AtomId`, `BugSignatureId`, `ContextId`
- All event types, verification states, evidence bundle, symbol ref, context types
- JSON round-trip test passes

### TT-2 — Append-only storage
Status: complete

- JSONL append-only write path in `crates/tt-registry/src/lib.rs`
- Integrity: no rewrite on append; malformed JSONL fails with line number
- `init_workspace` creates `.timetrace/` directory structure + default config
- 4 tests pass: append/read roundtrip, malformed JSONL line number, init directories, capability filter

### TT-3 — Capability/atom index
Status: complete

- `list_by_capability`, `list_by_atom`, `list_by_bug_signature`, `list_by_files` in `JsonlRegistry`
- `bug_signatures.json` and `capabilities.json` index files maintained under `.timetrace/indexes/`
- `TemporalState` summary in `.timetrace/summaries/temporal_state.json`

## Phase 2 — Query and ranking

### TT-4 — Truth-priority ranking
Status: complete

- `rank_by_truth_priority` in `crates/tt-guard/src/lib.rs`
- Implements: verified > unverified, approved > unapproved, evidence-backed > inferred, stable > recent
- 2 tests pass: verified before unverified, approved beats unapproved

### TT-5 — Targeted history endpoint
Status: complete

- `tt history --capability-id` and `tt history --atom-id` in CLI
- Unscoped dump rejected with actionable error
- Truth-priority ranking applied before output
- `compile_history` in `crates/tt-compiler/src/lib.rs` (Markdown, JSON, text)

### TT-6 — Capability comparison endpoint
Status: complete

- `tt compare --capability-id` in CLI
- `compile_comparison` + `CapabilityStats` in `crates/tt-compiler/src/lib.rs`
- Outputs: total events, audit count, approval rate, verified count, mutations, rollbacks, evidence quality, confidence level
- Rollback warning emitted when recent history contains a rollback event

## Phase 3 — Context guard

### TT-7 — Context Guard Engine
Status: complete

- `evaluate_context` in `crates/tt-guard/src/lib.rs`
- Applies: Superseded → Exclude, Failed → Exclude, VerifiedAlternative → Exclude, StaleUnverified → Exclude, Verified → Include/WarnOnly, Unverified → WeakInclude
- Every decision carries reasons with code + message; no unexplained decisions
- 5 guard tests pass

### TT-8 — Evidence scoring
Status: complete

- `EvidenceScores` struct: relevance_score, freshness_score, verification_score, failure_penalty, final_score
- Formula: `relevance + verification + recurrence_bonus - staleness_penalty - failure_penalty - supersession_penalty`
- Freshness decays 1.0 → 0.5 within freshness window; 0.0 outside
- Volatile file detection: ≥ 3 recent failures in 48 h triggers WarnOnly

### TT-9 — Context Packet Compiler
Status: complete

- `compile_packet` in `crates/tt-compiler/src/lib.rs`
- Markdown sections: Include, Weak Include, Warnings, Excluded, Decision Notes
- JSON output: full decision list
- `explain_decision` for single-item explanations
- 4 compiler tests pass

## Phase 4 — Skill Capsule integration

### TT-10 — Receipt ingestion integration
Status: complete (CLI layer)

- `tt record audit --capability-id --outcome --evidence-path --summary`
- Records `AuditReceipt` events with capability_id and outcome
- Ingested events are immediately queryable via `tt history --capability-id`

### TT-11 — `skillcap history` integration contract
Status: complete (CLI layer)

- `tt history --capability-id <id>` returns truth-priority ordered events
- Unscoped queries rejected with actionable error message
- JSON format available for machine consumption

### TT-12 — `skillcap evolve` integration contract
Status: complete (CLI layer)

- `tt compare --capability-id <id>` returns trend payload: approval rate, evidence quality, confidence
- Rollback warning emitted deterministically
- JSON format available for machine consumption

## Phase 5 — Hardening

### TT-13 — Auditability and observability
Status: complete (basic)

- `tt doctor` checks: registry exists, JSONL valid, config exists, event count
- Exits 1 if errors; lists each error with actionable message

### TT-14 — Performance and token efficiency checks
Status: complete

- `MAX_EVENT_PAYLOAD_BYTES = 8192`: events exceeding this size emit a stderr warning on append (write still succeeds — never silently drops data)
- `MAX_HISTORY_EVENTS = 100`: `compile_history` truncates output at 100 rows; footer notes total count and `--format json` escape hatch
- `temporal_state.json` now synced on every `append()` — per-file and per-capability counters kept live; sync failure is swallowed (JSONL is source of truth)

### TT-15 — Contract test suite
Status: complete

**Fixture tests (tt-guard):**
- `stale_unverified_outside_window_is_excluded` — event 40 days old, unverified → STALE_UNVERIFIED / Exclude
- `recurring_bug_detection_adds_reason` — 2 BugObserved + 1 verified fix → BUG_RECURRENCE / Include

**Integration tests (tt-registry/tests/integration.rs):**
- `full_ingestion_and_ranking_cycle` — append 3 events in reverse truth order, rank, assert correct order
- `list_by_capability_integration` — two capabilities, filter returns only correct subset
- `list_by_atom_integration` — atom-scoped events separated from unrelated events

**Snapshot tests (insta, tt-compiler):**
- `history_markdown_snapshot` — pinned Markdown output for a single verified audit event
- `comparison_stable_capability_snapshot` — pinned Markdown output for a stable capability summary

## Phase 6 — Optional integrations (post-MVP)

### TT-16 — Semantic adapter
Status: complete (MVP)

- `SemanticProvider` trait in `crates/tt-semantic-adapter/src/lib.rs`
- `NoopSemanticProvider` — returns empty; never errors (SmartLearn Lesson 4)
- `JsonSemanticProvider` — reads Semantic export index JSON
- `tt record edit --semantic-index` wired in CLI
- 3 adapter tests pass

### TT-17 — SQLite backend
Status: not started

- Add `rusqlite` or `redb` backend behind a feature flag
- JSONL backend must pass all tests first before SQLite migration
- Apply SmartLearn Lesson 10: SQLite + FTS5 when event count exceeds ~1000

---

## Test summary (as of TT-15)

| Crate | Unit | Integration | Snapshot | Total |
|---|---|---|---|---|
| tt-core | 3 | — | — | 3 |
| tt-registry | 5 | 3 | — | 8 |
| tt-guard | 9 | — | — | 9 |
| tt-compiler | 5 | — | 2 | 7 |
| tt-semantic-adapter | 3 | — | — | 3 |
| **Total** | **25** | **3** | **2** | **30** |

All 30 tests pass. `cargo build` clean.
