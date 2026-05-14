# SmartLearn Lessons Enforced on TimeTrace

SmartLearn is a production-validated evidence-gated learning system (Rust, 0.1.0) that achieved 40.43% token savings (6/6 fixture correctness) in an objective benchmark. These are its proven lessons applied to TimeTrace before implementation begins.

---

## Lesson 1 — Evidence-gated writes only

**SmartLearn finding:** Requiring proof of fix before lesson promotion prevents false positives and registry bloat.

**Enforced in TimeTrace:**
- `tt-registry` validates event schema before every append
- Events with missing required fields are rejected with an actionable error naming the field
- No event is silently discarded; malformed JSONL lines fail loudly with line number

---

## Lesson 2 — Deterministic retrieval outperforms embedding

**SmartLearn finding:** Exact scope matching + local hints (command signature, file paths) consistently retrieves correct lessons without LLM overhead. Deterministic beats embedding for structured evidence.

**Enforced in TimeTrace:**
- `tt-guard` is fully deterministic — no LLM calls, no randomness
- Truth-priority ranking uses explicit rules: verified > unverified, approved > unapproved, evidence-backed > inferred, stable > recent
- File path and event-type matches are first-class ranking signals in `rank_by_truth_priority`

---

## Lesson 3 — Compact output by default; reject unscoped dumps

**SmartLearn finding:** 1–2 line injection budgets force lesson concision and prevent context bloat.

**Enforced in TimeTrace:**
- `tt compile-context` requires `--files` or `--bug-signature` scope; refuses to dump entire registry unscoped
- `tt history` requires `--capability-id` or `--atom-id`; no global unscoped list
- `tt-compiler` Markdown output is bounded: Include, Weak Include, Warnings, Excluded, Decision Notes — no freeform dumps

---

## Lesson 4 — Optional integrations must degrade cleanly

**SmartLearn finding:** The Semantic adapter returning a safe default on error was critical for adoption — users could run SmartLearn without Semantic installed.

**Enforced in TimeTrace:**
- `NoopSemanticProvider` returns empty results for all queries — never an error
- `tt` core functions without Semantic; `--semantic-index` is always optional
- `tt-semantic-adapter` is behind a `semantic` Cargo feature flag; default build excludes it

---

## Lesson 5 — Confidence decay prevents stale evidence

**SmartLearn finding:** Auto-archiving lessons with score < 0.35 and marking unused lessons as stale keeps retrieval quality high over time.

**Enforced in TimeTrace:**
- `freshness_window_days` (default: 30) penalizes old unverified context
- `freshness_score = 0.0` outside the window + no verification = Exclude
- Volatile file detection: files with ≥ 3 recent failures in 48 hours trigger WarnOnly promotion

---

## Lesson 6 — File paths and event types are the strongest ranking signals

**SmartLearn finding:** `command_signature_hint` (+20) and `file_path_hints` (+15) dominated global lexical matching in SmartLearn's retrieval ranking.

**Enforced in TimeTrace:**
- Guard relevance score is primarily driven by file path overlap between candidate and query scope
- Symbol fingerprint comparison (when Semantic is enabled) adds a secondary ranking signal
- Capability ID and atom ID are exact-match index keys — no fuzzy matching

---

## Lesson 7 — Pin the toolchain

**SmartLearn finding:** `rust-toolchain.toml` with a pinned channel prevents silent compiler-version regressions across machines and CI.

**Enforced in TimeTrace:**
- `rust-toolchain.toml` at repo root pins `channel = "1.95.0"`
- Same toolchain version as SmartLearn for cross-project consistency

---

## Lesson 8 — Actionable errors; never "Failed."

**SmartLearn finding:** Every error surface that named the file path, line number, and remediation step saved debug time.

**Enforced in TimeTrace:**
- All `tt-registry` errors include the file path and line number (e.g., `Registry file .timetrace/registry/events.jsonl contains malformed JSON at line 12`)
- All `tt-cli` errors print what was expected vs what was found
- `thiserror` for library errors; `anyhow` only at the CLI boundary

---

## Lesson 9 — Test with fixtures: blind scenario + oracle verification

**SmartLearn finding:** Running classification blind from `scenario.json` with `oracle.json` used only for post-classification scoring eliminated test-data leakage and produced trustworthy benchmark numbers.

**Enforced in TimeTrace:**
- Fixture tests in `tests/` define input events without the expected decision
- Expected decision is verified post-evaluation against an oracle
- Snapshot tests (insta) for Markdown/JSON output ensure compiler output stability

---

## Lesson 10 — Keep the hot path under 5 ms

**SmartLearn finding:** With a 400-lesson SQLite + FTS5 index, SmartLearn averaged <10ms on the retrieval hot path. Target was <5ms.

**Enforced in TimeTrace:**
- `tt history` and `tt compile-context` are the hot paths
- JSONL sequential scan is acceptable for MVP (hundreds of events)
- When event count exceeds ~1000, SQLite migration (TT-17) is triggered
- No JSON index rebuild on every query — indexes are maintained incrementally

---

## Summary

These 10 lessons are not aspirational. Each one was validated in SmartLearn's production implementation before being applied here. They represent the minimum bar for TimeTrace to avoid the same failure modes.
