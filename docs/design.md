# TimeTrace — Design

## 1. MVP Summary

TimeTrace is a Rust-based CLI and library that records temporal evidence for skill capsule capability history and AI coding workflows, and compiles safe context packets for AI coding agents.

The MVP focuses on:

1. append-only temporal evidence
2. capability/atom indexed history for LOCS + Skill Capsule
3. truth-priority ranking (verified > unverified, evidence-backed > inferred)
4. bug recurrence detection
5. verification-aware context gating
6. stale context exclusion
7. optional Semantic integration

---

## 2. MVP User Stories

### 2.1 Skill Capsule System

As Skill Capsule, I need TimeTrace to:

- accept audit receipts from `skillcap audit` and store them with a deterministic event ID
- accept selection events so routing decisions are traceable
- accept mutation and rollback records for capability atoms
- serve compact history by `capability_id` or `atom_id` on demand
- apply truth-priority ordering so `skillcap evolve` receives the most reliable evidence first

### 2.2 AI Coding Agent

As an AI coding agent, I need to know:

- which previous fixes are safe to reuse
- which memories are stale
- whether a bug has appeared before
- whether a prior fix was verified
- whether I should avoid large patches in unstable areas

### 2.3 Developer

As a developer, I need a small CLI that can:

- record an edit, test result, bug, or verification event
- mark a fix as verified
- compile a safe context packet
- explain why context was included or excluded
- check workspace health

### 2.4 Semantic Project User

As a Semantic user, I need TimeTrace to optionally consume Semantic symbol evidence without forcing TimeTrace to depend on Semantic internally.

---

## 3. CLI Commands

The CLI binary is `tt`.

### 3.1 Initialise

```bash
tt init
```

Creates:

```text
.timetrace/
  registry/events.jsonl
  indexes/bug_signatures.json
  indexes/context_items.json
  indexes/capabilities.json
  summaries/temporal_state.json
  config/timetrace.toml
```

### 3.2 Record an Edit

```bash
tt record edit \
  --files src/context/compiler.rs \
  --diff-loc 48 \
  --summary "Refactor context eligibility filter"
```

Optional Semantic mode:

```bash
tt record edit \
  --files src/context/compiler.rs \
  --semantic-index .semantic/index.json \
  --diff-loc 48
```

### 3.3 Record an Audit Receipt

```bash
tt record audit \
  --capability-id cap_route_query \
  --outcome approved \
  --evidence-path audit-receipt.json
```

### 3.4 Record a Selection Event

```bash
tt record selection \
  --capability-id cap_route_query \
  --context query-routing \
  --score 0.91
```

### 3.5 Record a Mutation

```bash
tt record mutation \
  --atom-id atom_00042 \
  --change-type edit \
  --summary "Updated contract to require evidence threshold"
```

### 3.6 Record a Bug

```bash
tt record bug \
  --signature STALE_CONTEXT_INCLUDED \
  --symptom "agent included superseded fix" \
  --files src/context/compiler.rs
```

### 3.7 Record a Test Result

```bash
tt record test \
  --command "cargo test" \
  --status pass \
  --linked-event evt_000012
```

### 3.8 Mark Fix Verified

```bash
tt verify fix \
  --event evt_000012 \
  --method "cargo test" \
  --status pass
```

### 3.9 Compile Context Packet

```bash
tt compile-context \
  --bug-signature STALE_CONTEXT_INCLUDED \
  --files src/context/compiler.rs \
  --format markdown
```

Output:

```markdown
## Temporal Evidence Packet

### Include
- Verified fix evt_000012 for STALE_CONTEXT_INCLUDED.

### Warnings
- src/context/compiler.rs had 2 failed fixes in the last 48 hours.

### Excluded
- evt_000008 excluded: unverified and superseded.
```

### 3.10 Query Capability History

```bash
tt history --capability-id cap_route_query
tt history --atom-id atom_00042
tt compare --capability-id cap_route_query
```

### 3.11 Explain Decision

```bash
tt explain ctx_000044
```

Output:

```text
Decision: EXCLUDE

Reasons:
- context item is linked to an unverified fix
- newer verified fix exists
- affected symbol has changed since this fix
```

### 3.12 Health Check

```bash
tt doctor
```

---

## 4. Crate Design

### 4.1 tt-core

Contains all domain types.

Responsibilities:

- event model
- evidence model
- context decision model
- bug signature model
- capability record model
- risk model

### 4.2 tt-registry

Responsibilities:

- append events
- read and replay events
- rebuild indexes
- validate event schema
- keyed lookup by capability_id and atom_id

Storage: `.timetrace/registry/events.jsonl`

### 4.3 tt-guard

Responsibilities:

- evaluate candidate context
- detect stale evidence
- detect superseded fixes
- apply verification policy
- apply truth-priority ranking
- assign influence decision

The guard engine must be deterministic. No LLM calls, no randomness, no hidden state.

### 4.4 tt-compiler

Responsibilities:

- build Markdown packets
- build JSON packets
- build skill-capsule evidence fragments
- emit compact capability history responses
- emit warnings and exclusions

Output formats: Markdown, JSON, plain text

### 4.5 tt-semantic-adapter

Responsibilities:

- consume Semantic index output
- resolve files to symbols
- resolve changed symbols
- compare symbol fingerprints
- support Noop mode

This crate is optional behind a Cargo feature:

```toml
[features]
semantic = ["tt-semantic-adapter"]
```

### 4.6 tt-cli

Responsibilities:

- expose the `tt` CLI binary
- handle command arguments
- print user-facing output
- call library crates only, no domain logic

---

## 5. Data Models

### 5.1 Event

```rust
pub struct TemporalEvent {
    pub event_id: EventId,
    pub event_type: EventType,
    pub timestamp: OffsetDateTime,
    pub repo: String,
    pub files: Vec<PathBuf>,
    pub symbols: Vec<SymbolRef>,
    pub diff_loc: Option<u32>,
    pub bug_signature: Option<BugSignatureId>,
    pub capability_id: Option<CapabilityId>,
    pub atom_id: Option<AtomId>,
    pub verified: VerificationState,
    pub evidence: EvidenceBundle,
}
```

### 5.2 Event Type

```rust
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
```

### 5.3 Verification State

```rust
pub enum VerificationState {
    Unknown,
    Unverified,
    Verified,
    Failed,
    Superseded,
}
```

### 5.4 Evidence Bundle

```rust
pub struct EvidenceBundle {
    pub test_command: Option<String>,
    pub test_status: Option<TestStatus>,
    pub commit_hash: Option<String>,
    pub linked_events: Vec<EventId>,
    pub outcome: Option<String>,
    pub score: Option<f32>,
    pub notes: Vec<String>,
}
```

### 5.5 Context Candidate

```rust
pub struct ContextCandidate {
    pub context_id: ContextId,
    pub source_event: EventId,
    pub files: Vec<PathBuf>,
    pub symbols: Vec<SymbolRef>,
    pub summary: String,
    pub created_at: OffsetDateTime,
}
```

### 5.6 Context Decision

```rust
pub struct ContextDecision {
    pub context_id: ContextId,
    pub influence: ContextInfluence,
    pub reasons: Vec<DecisionReason>,
    pub scores: EvidenceScores,
}
```

---

## 6. Guard Rules

### 6.1 Include Rules

Include context if:

- it is relevant to the file or symbol
- it is verified
- it is not superseded
- it is not contradicted by a later failed event

### 6.2 Weak Include Rules

Weakly include context if:

- it is relevant
- it is not verified
- no better verified evidence exists
- it is clearly labelled as unverified

### 6.3 Exclude Rules

Exclude context if:

- it is superseded
- it is linked to a failed fix
- a newer verified fix exists for the same bug signature
- affected symbols have materially changed since the fix
- it is outside the freshness window and has no verification evidence

### 6.4 Warning Rules

Warn if:

- file has repeated failed fixes
- symbol has high change frequency
- bug signature has recurred
- diff size exceeds safe threshold
- previous verified fix exists but target symbol has changed
- capability atom has a rollback in its recent history

---

## 7. Scoring Model

```text
final_score =
  relevance_score
  + verification_bonus
  + recurrence_bonus
  - staleness_penalty
  - failure_penalty
  - supersession_penalty
```

This is a transparent heuristic. It is not statistically guaranteed.

---

## 8. Truth-Priority Ranking

Applied at read time for all history and context queries:

1. verified > unverified
2. approved > unapproved
3. evidence-backed > inferred
4. stable > recent

Recency alone does not promote a record.

---

## 9. Temporal State Summary

TimeTrace maintains a derived summary:

```json
{
  "files": {
    "src/context/compiler.rs": {
      "recent_edits": 5,
      "recent_failures": 2,
      "last_verified_event": "evt_000012",
      "stability": "volatile",
      "recommended_max_patch_loc": 80
    }
  },
  "capabilities": {
    "cap_route_query": {
      "recent_audits": 3,
      "last_approved": "2026-05-10T11:00:00Z",
      "last_demotion": null,
      "stability": "stable"
    }
  }
}
```

---

## 10. Skill Capsule Integration

TimeTrace emits skill-capsule evidence fragments:

```markdown
## Temporal Evidence

Before applying this skill:

- Check `.timetrace/summaries/temporal_state.json`.
- Prefer verified fixes over recent unverified fixes.
- Exclude superseded context.
- If the target module is volatile, keep the patch small and run targeted tests.
- If the capability has a recent rollback, require explicit approval before promotion.
```

This allows skill capsules to be temporally aware without becoming temporal systems themselves.

---

## 11. Semantic Integration Contract

TimeTrace does not assume Semantic internals.

Semantic provides an export format:

```json
{
  "files": [
    {
      "path": "src/context/compiler.rs",
      "symbols": [
        {
          "name": "compile_context_packet",
          "kind": "function",
          "start_line": 20,
          "end_line": 92,
          "fingerprint": "sha256:abc123"
        }
      ]
    }
  ]
}
```

TimeTrace consumes this as evidence through `tt-semantic-adapter`.

---

## 12. Testing Strategy

### 12.1 Unit Tests

Test:

- event parsing and serialisation
- event appending
- registry replay
- scoring rules
- include/exclude decisions
- truth-priority ordering
- capability/atom index lookup

### 12.2 Snapshot Tests

Use snapshot tests (insta) for:

- Markdown context packet output
- JSON packet output
- explanation output
- capability history output

### 12.3 Fixture Tests

Create fixtures for:

- verified fix reused
- stale fix excluded
- recurring bug detected
- superseded context removed
- volatile file warning emitted
- audit receipt ingested and ranked
- capability rollback triggers warning

---

## 13. MVP Acceptance Criteria

The MVP is complete when it can:

- initialise a `.timetrace` workspace
- record edits, bugs, tests, verification events, audit receipts, selection events, and mutations
- generate deterministic context decisions
- serve capability history by `capability_id` and `atom_id`
- apply truth-priority ranking at read time
- compile a Markdown context packet
- explain inclusion and exclusion decisions
- run without Semantic
- optionally consume a Semantic JSON index
- provide stable CLI output suitable for AI agents

---

## 14. Reliability Boundaries

TimeTrace **may** say:

- this fix was verified
- this context is stale
- this event superseded another event
- this file is volatile based on observed history
- this capability has a stable approval record

TimeTrace **must not** say:

- this is the true root cause, unless directly proven
- this patch is guaranteed safe
- this memory is universally correct
- this context should override tests

---

## 15. Future Extensions

After MVP:

- SQLite or redb backend for large registries
- richer Semantic adapter
- LOCS temporal summary writer
- Git hook integration
- context budget optimiser
- patch-size policy engine
- multi-agent coordination locks
- visual capability evolution timeline
