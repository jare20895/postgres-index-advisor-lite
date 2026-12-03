# Backlog

- [x] Describe partial, expression, and `INCLUDE` indexes. Done 2026-11-24.
- [ ] Model simple predicate implication for partial indexes (for example `x > 100` implies `x > 0`).
- [ ] Suggest `INCLUDE` columns from a query's selected columns.
- [ ] Read table and index definitions from a `pg_dump --schema-only` file.
- [ ] Publish and tag `v0.1.0` (deferred until the repository is published).
- [x] Give advice for order-only queries. Done 2026-12-03: an index on the `order` columns is suggested when none starts with them.
- [ ] Read slow-query samples (for example `pg_stat_statements` exports or slow-query log lines) instead of hand-written query shapes, as the original spec planned.
- [ ] Print a rationale and caveat with each suggestion (the original spec's "confidence notes").
- [ ] Optional machine-readable output (JSON).
