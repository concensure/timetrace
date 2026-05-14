# TimeTrace — Architecture

## 1. Purpose

TimeTrace is a deterministic temporal evidence system for AI coding workflows, serving two primary roles:

1. **External temporal intelligence layer for LOCS + Skill Capsule** — records audit receipts, capability mutations, selection history, and governance outcomes outside atom JSON so capsules remain lightweight and retrieval-efficient.
2. **Standalone coding agent context guard** — records temporal evidence about edits, bugs, and verified fixes, and compiles safe context packets so AI agents receive only verified, non-stale, non-superseded information.

Both roles share the same append-only registry and evidence scoring core. The LOCS integration is the primary use case.

The core design principle is:

> Do not make memory smarter by adding more memory.  
> Make memory safer by adding evidence, time, and verification gates.

---

## 2. Operational Questions

TimeTrace answers five questions:

- What context should the agent see?
- Is retrieved context stale?
- Have we seen this bug before?
- Was the previous fix verified?
- Should this memory influence the next patch?

In the LOCS context, these extend to:

- Has this capability been stable across recent audit cycles?
- Was the last promotion or demotion evidence-backed?
- Has this atom been mutated and rolled back?
- Does the current capability contract have verified coverage?

---

## 3. Non-Goals

TimeTrace is not:

- a full cognitive memory system
- a replacement for Semantic
- a replacement for Omnymem or ContextCLI
- a general RAG system
- a temporal graph visualiser
- an autonomous agent runtime
- an LLM-maintained memory store

It is a deterministic context and history guard.

---

## 4. Core Architecture

```text
┌──────────────────────────────┐
│  Skill Capsule / AI Agent    │
└──────────────┬───────────────┘
               │ requests history / context
               ▼
┌──────────────────────────────┐
│  Context Packet Compiler     │
└──────────────┬───────────────┘
               │ requests eligible evidence
               ▼
┌──────────────────────────────┐
│  Context Guard Engine        │
│  - stale check               │
│  - verification check        │
│  - recurrence check          │
│  - influence decision        │
└──────────────┬───────────────┘
               │ reads evidence
               ▼
┌──────────────────────────────┐
│  Temporal Evidence Registry  │
│  append-only events (JSONL)  │
└──────────────┬───────────────┘
               │ optional symbol mapping
               ▼
┌──────────────────────────────┐
│  Semantic Adapter (optional) │
│  AST / symbol / impact data  │
└──────────────────────────────┘
```

---

## 5. Modes of Operation

### 5.1 Standalone Mode

Standalone mode uses:

- Git diff
- file path changes
- test command results
- user-supplied bug signatures
- optional language parsers
- append-only event logs

Useful for:

- skill capsule temporal evidence
- AI coding workflows
- debugging memory
- repository-level guardrails

### 5.2 LOCS + Skill Capsule Mode

In this mode, TimeTrace stores and serves:

- audit receipts from `skillcap audit`
- capability selection events from routing decisions
- mutation and rollback records for atoms
- compatibility and dependency stability history
- token-efficiency trend data for promotion/demotion decisions

Skill Capsule consumes TimeTrace via `skillcap history` and `skillcap evolve`.

### 5.3 Semantic Add-on Mode

Semantic add-on mode uses Semantic for:

- function and symbol extraction
- impact scope
- symbol-to-file mapping
- dependency-aware context selection
- safer stale detection

In this mode, TimeTrace becomes a temporal evidence layer over Semantic's structural model.

---

## 6. Main Components

### 6.1 Temporal Evidence Registry

The registry is append-only.

It records:

- edits
- test runs
- bug observations
- fixes
- verification results
- stale or superseded context
- failed fix attempts
- audit receipts
- capability selection events
- mutation and rollback events
- governance outcomes

Example event:

```json
{
  "event_id": "evt_000001",
  "event_type": "fix_attempt",
  "timestamp": "2026-05-13T09:30:00Z",
  "repo": "example-project",
  "files": ["src/context/compiler.rs"],
  "symbols": ["compile_context_packet"],
  "diff_loc": 48,
  "bug_signature": "STALE_CONTEXT_INCLUDED",
  "verified": false,
  "evidence": {
    "test_command": "cargo test",
    "test_status": "failed"
  }
}
```

### 6.2 Bug Signature Index

A bug signature is a normalised representation of a recurring issue.

Example:

```json
{
  "signature_id": "BUG_STALE_CONTEXT_INCLUDED",
  "canonical_name": "Stale context included in prompt packet",
  "symptoms": [
    "agent uses superseded implementation notes",
    "patch references deprecated function"
  ],
  "linked_events": ["evt_000001", "evt_000004"],
  "last_seen": "2026-05-13T09:30:00Z",
  "verified_fix_event": "evt_000006"
}
```

### 6.3 Capability / Atom Index

For LOCS integration, TimeTrace maintains a keyed index by `capability_id` and `atom_id`:

- scoped lookup by capability or atom
- date and event-type filtering
- truth-priority ordering applied at read time

### 6.4 Context Guard Engine

The engine classifies each candidate context item as:

- `include`
- `weak_include`
- `exclude`
- `warn_only`

Decision factors:

- relevance
- recency
- verification status
- supersession
- failure history
- symbol match
- bug recurrence
- test evidence
- edit volatility

Example rule:

Exclude a previous fix if it was never verified and a newer verified fix exists for the same bug signature.

### 6.5 Evidence Scoring

Each context item receives an evidence score.

```json
{
  "context_id": "ctx_001",
  "relevance_score": 0.84,
  "freshness_score": 0.70,
  "verification_score": 1.00,
  "failure_penalty": 0.00,
  "influence": "include"
}
```

Scoring is heuristic and deterministic. No LLM judgement is used as a source of truth.

### 6.6 Context Packet Compiler

The compiler produces a compact agent-facing context packet:

```markdown
## Temporal Evidence Packet

### Include
- Previous verified fix for BUG_STALE_CONTEXT_INCLUDED.
- Symbol affected: compile_context_packet.
- Verified by: cargo test on 2026-05-13.

### Warnings
- This module had 3 failed fix attempts in the last 48 hours.
- Keep patch below 80 LOC unless explicitly authorised.

### Excluded
- evt_000001 excluded because it was unverified and superseded.
```

### 6.7 Semantic Adapter (optional)

The Semantic Adapter exposes a narrow interface:

```rust
pub trait SemanticProvider {
    fn symbols_for_files(&self, files: &[PathBuf]) -> Result<Vec<SymbolRef>>;
    fn impacted_symbols(&self, symbols: &[SymbolRef]) -> Result<Vec<SymbolRef>>;
    fn symbol_fingerprint(&self, symbol: &SymbolRef) -> Result<Option<String>>;
}
```

Standalone mode uses a `NoopSemanticProvider`.

---

## 7. Data Flow

### 7.1 Recording an Edit

```text
AI patch generated
       ↓
diff inspected
       ↓
symbols resolved (if Semantic available)
       ↓
event appended to registry
       ↓
test result appended
       ↓
bug/fix index updated
```

### 7.2 Recording a Skill Capsule Event

```text
skillcap audit/evolve/select runs
       ↓
receipt or selection event emitted
       ↓
TimeTrace ingests via record_audit / record_selection
       ↓
event appended to registry
       ↓
capability index updated
       ↓
truth-priority ranking applied
```

### 7.3 Requesting Context

```text
agent asks for context
       ↓
candidate context retrieved
       ↓
guard engine evaluates staleness and verification
       ↓
packet compiler emits safe context
       ↓
agent receives only eligible context
```

---

## 8. Storage Model

```text
.timetrace/
  registry/
    events.jsonl
  indexes/
    bug_signatures.json
    context_items.json
    capabilities.json
  summaries/
    temporal_state.json
  config/
    timetrace.toml
```

Use JSONL for append-only events because it is:

- simple
- inspectable
- Git-friendly
- easy to replay

SQLite may be added later but is not required for MVP.

---

## 9. Rust Workspace Structure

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
  examples/
  tests/
  docs/
    architecture.md
    design.md
    prompt.md
```

---

## 10. Recommended Tech Stack

| Concern | Choice |
|---|---|
| Language | Rust stable (1.85.0+) |
| Edition | Rust 2024 |
| CLI | clap |
| Serialisation | serde, serde_json, toml |
| Time | time or chrono |
| Library errors | thiserror |
| CLI errors | anyhow |
| Logging | tracing |
| Snapshots | insta |
| Optional storage | rusqlite or redb |

---

## 11. Truth Priority

TimeTrace ranks temporal evidence by:

1. verified > unverified
2. approved > unapproved
3. evidence-backed > inferred
4. stable > recent

Recency alone does not determine truth.

---

## 12. Reliability Principle

TimeTrace must never claim certainty beyond evidence.

Use: `verified`, `likely`, `unverified`, `superseded`, `stale`, `conflicting`

Avoid:

- "confirmed root cause" unless proven by deterministic evidence
- "true belief"
- "agent knows"

---

## 13. Product Shape

TimeTrace must stay small.

The product identity is:

> A deterministic temporal evidence guard for AI coding context and skill capsule capability history.

It must not expand into:

- general memory orchestration
- full agent runtime
- generic knowledge graph
- visual graph platform

Those can integrate later but must not define the MVP.
