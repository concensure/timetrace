# Build Prompt — TimeTrace

## Role

You are a senior Rust engineer building a production-quality CLI and library called **TimeTrace** (`tt`).

TimeTrace is the external temporal intelligence layer for LOCS + Skill Capsule. It records temporal evidence about capability history, coding edits, bugs, and verified fixes. It compiles safe context packets and serves deterministic history queries on demand.

The project must be modular, deterministic, testable, and suitable for AI coding workflows.

It operates in two modes:

1. **LOCS + Skill Capsule mode** — primary mode; records audit receipts, selection events, mutations, and rollbacks for capability atoms; serves `history` and `compare` queries to Skill Capsule.
2. **Standalone coding agent mode** — records temporal coding evidence (edits, bugs, verified fixes) and compiles safe context packets for AI agents.

Use the latest stable Rust toolchain available in the environment. Target Rust 2024 edition.

---

## Product Definition

Build a Rust workspace that implements a deterministic temporal evidence guard for AI coding agents and LOCS skill capsule capability history.

The system must answer:

- What context should the agent see?
- Is retrieved context stale?
- Have we seen this bug before?
- Was the previous fix verified?
- Should this memory influence the next patch?
- What is the verified approval history for this capability?
- Has this atom been mutated and rolled back?

The system must not become:

- a general memory system
- a full agent runtime
- a cognitive graph system
- an LLM-managed database

---

## Required Workspace Structure

```text
timetrace/
  Cargo.toml
  crates/
    tt-core/
    tt-registry/
    tt-guard/
    tt-compiler/
    tt-semantic-adapter/
    tt-cli/
  docs/
    architecture.md
    design.md
    prompt.md
  examples/
  tests/
```

Use clear module boundaries. Do not place domain logic in the CLI crate.

---

## Required Crates

### 1. tt-core

Define all domain models:

- `TemporalEvent`
- `EventType`
- `VerificationState`
- `EvidenceBundle`
- `BugSignature`
- `ContextCandidate`
- `ContextDecision`
- `ContextInfluence`
- `EvidenceScores`
- `SymbolRef`
- `DecisionReason`
- `CapabilityRecord`

The models must derive `Debug`, `Clone`, `Serialize`, `Deserialize`, and `PartialEq` where appropriate.

Use strong newtype IDs:

```rust
pub struct EventId(pub String);
pub struct ContextId(pub String);
pub struct BugSignatureId(pub String);
pub struct CapabilityId(pub String);
pub struct AtomId(pub String);
```

### 2. tt-registry

Implement append-only registry storage.

Required trait:

```rust
pub trait EventRegistry {
    fn append(&self, event: &TemporalEvent) -> Result<()>;
    fn list(&self) -> Result<Vec<TemporalEvent>>;
    fn find_by_id(&self, id: &EventId) -> Result<Option<TemporalEvent>>;
    fn list_by_capability(&self, id: &CapabilityId) -> Result<Vec<TemporalEvent>>;
    fn list_by_atom(&self, id: &AtomId) -> Result<Vec<TemporalEvent>>;
}
```

Implement a JSONL backend at `.timetrace/registry/events.jsonl`.

Requirements:

- append safely (no rewrites)
- create directories if missing
- validate JSONL on read
- never silently discard malformed events
- return actionable errors

### 3. tt-guard

Implement deterministic context evaluation.

Required public function:

```rust
pub fn evaluate_context(
    candidate: &ContextCandidate,
    events: &[TemporalEvent],
    options: &GuardOptions,
) -> ContextDecision
```

Required public function for truth-priority ranking:

```rust
pub fn rank_by_truth_priority(events: &[TemporalEvent]) -> Vec<&TemporalEvent>
```

MVP rules:

- include verified relevant context
- weakly include relevant but unverified context when no verified alternative exists
- exclude superseded context
- exclude context linked to failed fixes
- exclude stale unverified context beyond freshness window
- warn when the target file or symbol is volatile
- warn when a bug has recurred
- warn when a capability atom has a rollback in recent history

Every decision must include reasons. No decision may be unexplained.

### 4. tt-compiler

Compile context decisions into output formats.

Required function:

```rust
pub fn compile_packet(
    decisions: &[ContextDecision],
    format: PacketFormat,
) -> Result<String>
```

Required function for capability history:

```rust
pub fn compile_history(
    events: &[TemporalEvent],
    format: PacketFormat,
) -> Result<String>
```

Markdown output must include these sections where applicable:

```markdown
## Temporal Evidence Packet

### Include

### Weak Include

### Warnings

### Excluded

### Decision Notes
```

### 5. tt-semantic-adapter

Create an optional adapter for Semantic. Do not hard-code Semantic internals.

Define:

```rust
pub trait SemanticProvider {
    fn symbols_for_files(&self, files: &[PathBuf]) -> Result<Vec<SymbolRef>>;
    fn impacted_symbols(&self, symbols: &[SymbolRef]) -> Result<Vec<SymbolRef>>;
    fn symbol_fingerprint(&self, symbol: &SymbolRef) -> Result<Option<String>>;
}
```

Implement:

- `NoopSemanticProvider` — returns empty results
- `JsonSemanticProvider` — reads an exported Semantic index file

Expected JSON format:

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

This crate is optional behind a Cargo feature flag:

```toml
[features]
semantic = ["tt-semantic-adapter"]
```

### 6. tt-cli

Use clap.

Binary name: `tt`

Required commands:

```text
tt init
tt record edit
tt record bug
tt record test
tt record audit
tt record selection
tt record mutation
tt verify fix
tt compile-context
tt history
tt compare
tt explain
tt doctor
```

**`tt init`** — Creates `.timetrace/` workspace structure.

**`tt record edit`** — Arguments: `--files`, `--diff-loc`, `--summary`, optional `--semantic-index`

**`tt record bug`** — Arguments: `--signature`, `--symptom`, `--files`

**`tt record test`** — Arguments: `--command`, `--status pass|fail`, optional `--linked-event`

**`tt record audit`** — Arguments: `--capability-id`, `--outcome`, optional `--evidence-path`

**`tt record selection`** — Arguments: `--capability-id`, `--context`, optional `--score`

**`tt record mutation`** — Arguments: `--atom-id`, `--change-type`, `--summary`

**`tt verify fix`** — Arguments: `--event`, `--method`, `--status pass|fail`

**`tt compile-context`** — Arguments: optional `--bug-signature`, optional `--files`, `--format markdown|json|text`

**`tt history`** — Arguments: one of `--capability-id` or `--atom-id`

**`tt compare`** — Arguments: `--capability-id`

**`tt explain`** — Arguments: context ID or event ID

**`tt doctor`** — Checks: registry exists, JSONL is valid, config is valid, Semantic index readable if configured

---

## Error Handling Requirements

Use `thiserror` for library errors. Use `anyhow` only at the CLI boundary.

Errors must be actionable.

Bad:

```text
Failed.
```

Good:

```text
Registry file .timetrace/registry/events.jsonl contains malformed JSON at line 12.
```

---

## Configuration

Create `.timetrace/config/timetrace.toml`:

```toml
[guard]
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
```

---

## Determinism Requirements

The system must be fully deterministic.

- No LLM calls
- No random scoring
- No hidden state

For generated IDs, use monotonic or timestamp-safe deterministic IDs.

---

## Testing Requirements

Create tests for:

- append and read JSONL events
- malformed JSONL failure
- verified fix is included
- unverified stale context is excluded
- superseded context is excluded
- failed fix context is excluded
- volatile file warning is emitted
- capability rollback triggers warning
- audit receipt ingested and ranked by truth priority
- `history` returns events ordered by truth priority, not insertion order
- Markdown packet has expected sections
- `tt init` creates expected directories
- Semantic JSON provider maps files to symbols

Use fixtures. Use snapshot tests (insta) where useful.

---

## Coding Standards

- Keep functions small
- Prefer explicit types
- Avoid global mutable state
- Avoid large modules
- Separate domain logic from CLI
- All public functions must have clear Rustdoc comments
- Use `cargo fmt`
- Use `cargo clippy`
- Treat warnings as errors in CI

---

## MVP Completion Definition

The MVP is complete when:

- `cargo test` passes
- `tt init` works
- coding events can be recorded
- audit receipts, selection events, and mutations can be recorded
- capability history can be queried by `capability_id` and `atom_id`
- truth-priority ranking is applied at read time
- context packets can be compiled
- stale, unverified, and superseded context can be excluded
- verified fixes can be included
- every context decision is explainable
- the project works without Semantic
- the project can optionally read a Semantic JSON index

---

## Implementation Order

Follow this sequence:

1. Create workspace and crates.
2. Implement `tt-core` models.
3. Implement JSONL registry with capability/atom index.
4. Implement truth-priority ranking in `tt-guard`.
5. Implement guard decision rules.
6. Implement packet compiler.
7. Implement `tt init`, `tt record`, and `tt history` commands.
8. Implement `tt compile-context` and `tt explain`.
9. Implement Semantic JSON adapter.
10. Add fixture tests and snapshot tests.
11. Add documentation examples.

Do not start with advanced graph features.

Do not add SQLite until the JSONL MVP is complete.

Do not add UI.

---

## Final Behavioural Rule

The system must not tell the agent:

> Here is everything remembered.

It must tell the agent:

> Here is the evidence you are allowed to rely on, here is what is weak, and here is what has been excluded.
