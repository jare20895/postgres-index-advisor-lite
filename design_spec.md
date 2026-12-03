# Design Spec: postgres-index-advisor-lite

## As built (2026-11-24)

The shipped tool differs from the plan below:

- It is a Rust CLI (clap, serde, serde_json), binary `index-advise` (design_spec.md originally described a Python tool). Minimum Rust 1.85.
- It does not read slow-query samples, logs, or `EXPLAIN` hints. It reads one JSON file that describes tables, their existing indexes (plain, partial, expression, `INCLUDE`), and each query's `filter`, `order`, and `where` columns.
- Output is one line per advice item (`suggest: CREATE INDEX ...` / `redundant: ...`) with exit codes 0/1/2. There are no per-suggestion confidence notes or rationale; caveats live in the README.
- It also flags redundant (prefix-duplicate) indexes, which the plan did not mention.
- Queries with only `order` columns get no advice (see issues.md).
- Usage: `index-advise schema.json`, or from the project folder `cargo run --quiet -- examples/schema.json`.

## Goal
Build a Python CLI that reads slow-query samples and suggests candidate indexes with caveats.

## V1 Scope
- Parse slow-query inputs
- Heuristic index suggestions
- Confidence notes and warnings

## Non-Goals
- No live planner integration
- No auto-index deployment
