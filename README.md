# TimeTrace

External Temporal Intelligence Layer for LOCS + Skill Capsule.

## Purpose

TimeTrace stores append-only temporal evidence outside Skill Capsule atom JSON so capsules remain lightweight, retrieval-efficient, and deterministic.

It serves two roles:

1. **Capability history store** — records audit receipts, selection events, mutations, rollbacks, and governance outcomes for LOCS + Skill Capsule.
2. **Coding agent context guard** — records temporal coding evidence (edits, bugs, verified fixes) and compiles safe context packets so AI agents receive only verified, non-stale, non-superseded information.

## Core Design Principle

> Do not make memory smarter by adding more memory.  
> Make memory safer by adding evidence, time, and verification gates.

## Responsibilities

- Store audit receipts and governance outcomes
- Store mutation and rollback history for capability atoms
- Store capability compatibility and dependency stability history
- Store token-efficiency evolution and promotion/demotion decisions
- Record temporal coding evidence: edits, bugs, verified fixes, test results
- Serve targeted capability history queries on demand
- Compile safe context packets for AI agents

## Non-goals

- No direct mutation of Skill Capsule atoms
- No replacement of capability contracts in LOCS
- No bulk context preload into LLM flows
- Not a general memory system or cognitive graph

## Truth Priority

TimeTrace ranks temporal evidence by:

1. verified > unverified
2. approved > unapproved
3. evidence-backed > inferred
4. stable > recent

Recency alone does not determine truth.

## Interfaces

**Capability history:**

- `tt history --capability-id <id>`
- `tt history --atom-id <id>`
- `tt compare --capability-id <id>`

**Recording events:**

- `tt record audit --capability-id <id> --outcome <approved|rejected>`
- `tt record selection --capability-id <id> --context <text>`
- `tt record mutation --atom-id <id> --change-type <edit|rollback>`
- `tt record edit --files <files> --diff-loc <n>`
- `tt record bug --signature <id> --symptom <text>`
- `tt record test --command <cmd> --status pass|fail`
- `tt verify fix --event <id> --status pass|fail`

**Context and explanation:**

- `tt compile-context --files <files> --format markdown`
- `tt explain <context_id|event_id>`
- `tt doctor`

## Storage

```text
.timetrace/
  registry/events.jsonl
  indexes/bug_signatures.json
  indexes/context_items.json
  indexes/capabilities.json
  summaries/temporal_state.json
  config/timetrace.toml
```

## Workspace Structure

```text
timetrace/
  Cargo.toml
  crates/
    tt-core/        — domain types
    tt-registry/    — append-only JSONL storage
    tt-guard/       — deterministic context evaluation and truth-priority ranking
    tt-compiler/    — context packet and history output compiler
    tt-semantic-adapter/  — optional Semantic symbol integration
    tt-cli/         — tt binary
```

## Relationship to Skill Capsule

Skill Capsule remains the runtime and routing system.

TimeTrace provides optional temporal lookups when requested by risk or evidence policy in `skillcap history` and `skillcap evolve`. It does not mutate atoms or override capability contracts.

## Status

**Phases 1–5 complete.** 30 tests pass (25 unit, 3 integration, 2 insta snapshot). `cargo build` clean.

See [docs/tasks.md](docs/tasks.md) for the full task breakdown.

## Quick start

```sh
# Build
cargo build --release -p tt-cli

# Initialize a workspace
./target/release/tt init --workspace .timetrace

# Record an audit receipt
./target/release/tt record audit \
  --capability-id my-capability \
  --outcome approved \
  --summary "First approval"

# Query history (truth-priority ordered)
./target/release/tt history --capability-id my-capability

# Trend comparison
./target/release/tt compare --capability-id my-capability

# Compile a safe context packet from recent file edits
./target/release/tt compile-context --files src/main.rs --format markdown

# Health check
./target/release/tt doctor
```

## Requirements

- Rust 1.85+ (`rust-toolchain.toml` pins the toolchain automatically)
