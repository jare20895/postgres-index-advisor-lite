# Validation

**Current status (2026-12-03):** 28 tests pass (21 rule tests in `tests/rules.rs`, 7 CLI tests in `tests/cli.rs`) with cargo 1.97.0 / rustc 1.97.0; clippy and fmt clean. Seven defects found in a pre-release review are fixed (see "Pre-release fixes (2026-12-03)" at the end), and the golden outputs were regenerated for the new `redundant:` line format. Earlier dated sections show the output format of their date. The minimum Rust version is 1.85 (required by the locked clap 4.6.7); 1.85 itself has not been run.

Run from the project folder on Linux with cargo 1.95.0. The installed `index-advise` binary was built with `cargo install --path . --root <scratch>`. No database was used.

## Commands Run

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run --quiet -- examples/schema.json     # saved to examples/expected-advice.txt; exit 1
cargo install --path . --root <scratch>; <scratch>/bin/index-advise examples/schema.json
```

## Output Produced

- `cargo test`: 6 rule tests in `tests/rules.rs` and 3 CLI tests in `tests/cli.rs` pass. (Note: 15 rule and 4 CLI tests on 2026-11-24; 21 and 7 on 2026-12-03; see the dated sections below.) The rule tests cover a filter covered in any column order, a suggestion with order columns appended once, a single-column index being redundant under a longer one, identical indexes not reported against each other, an undescribed table refused, and a query with no columns or an empty index refused. The CLI tests cover the committed advice with exit 1, a fully covered schema printing `no index advice` with exit 0, and a bad input exiting 2.
- `cargo clippy --all-targets -- -D warnings`: clean. `cargo fmt --check`: clean after one `cargo fmt` pass, which only changed layout.
- The example advice: one suggestion (`orders (status, created_at)` for `orders_by_status`) and one redundancy (`customer_id` as a prefix of `customer_id, created_at`).
- The installed binary's output matched the golden advice.

## Why the output is correct

- `orders_by_customer` filters on `customer_id`, which the index `[customer_id]` covers, so it gets no suggestion.
- `orders_by_status` filters on `status`, which no index starts with, so the suggestion is `status` followed by the order column `created_at`.
- `recent_events` filters on `tenant_id`, which the index `[tenant_id, kind]` starts with, so it is covered. `user_lookup` is covered by `[email]`.
- `[customer_id]` is a leading prefix of `[customer_id, created_at]` on the same table, so it is reported as redundant. `[id]` and `[tenant_id, kind]` are not prefixes of any other index.

## Bugs found during validation

No defects were found at the time. (Note 2026-12-03: a pre-release review found and fixed seven defects; see the last section. Note 2026-11-24: a later review found sharp edges not covered here, such as order-only queries getting no advice; they are listed in [issues.md](issues.md).) The identical-index case is handled by the rule that a prefix must be shorter, and a test covers it.

## Not Verified

- Real PostgreSQL plans, sizes, or write costs. The advice is not run against a database.

## Partial, expression, and INCLUDE indexes (2026-11-24)

cargo 1.97.0.

```text
$ cargo test --quiet
test result: ok. 4 passed; 0 failed   (tests/cli.rs)
test result: ok. 15 passed; 0 failed  (tests/rules.rs)
$ cargo clippy --all-targets -- -D warnings      # no warnings
$ cargo fmt --check                              # no changes
$ cargo run --quiet -- examples/schema.json | diff - examples/expected-advice.txt   # no differences
$ cargo run --quiet -- examples/detailed-schema.json; echo $?
suggest: CREATE INDEX ON orders (status); for query audit_orders_by_status
redundant: index (lower(email)) on users is a prefix of (lower(email) INCLUDE (display_name))
redundant: index (status) WHERE deleted_at IS NULL on orders is a prefix of (status,created_at WHERE deleted_at IS NULL)
1
```

Why this is correct:

- `login_lookup` filters on `lower(email)`, the leading key of an expression index, so it gets no suggestion.
- `open_orders_by_status` states `deleted_at IS NULL`, so the partial `(status, created_at)` covers it. `audit_orders_by_status` does not state it, so the partial indexes cannot serve it and a plain `(status)` index is suggested.
- `(lower(email))` adds nothing over the same key with `INCLUDE (display_name)`.
- The partial `(status)` is a prefix of the partial `(status, created_at)` with the same predicate.
- `(customer_id) INCLUDE (total)` is kept: `(customer_id, created_at)` starts with the same key but does not store `total`, so the shorter index still allows index-only scans that return `total`.

The plain-list input form is unchanged, and the original golden still matches. The new rule tests also cover: the plain and object forms giving the same advice, `INCLUDE` columns never covering a filter, indexes with different predicates never being redundant with each other, and empty `INCLUDE` columns or predicates being refused.

## Documentation review (2026-11-24)

cargo 1.97.0. Docs only; no code or output changed.

```text
$ cat order-only.json
{"tables":[{"name":"events","indexes":[]}],"queries":[{"name":"recent","table":"events","order":["created_at"]}]}
$ cargo run --quiet -- order-only.json; echo $?
no index advice
0
$ grep rust-version ~/.cargo/registry/src/*/clap-4.6.7/Cargo.toml
rust-version = "1.85"
$ cargo test       # 4 passed (cli.rs), 15 passed (rules.rs)
$ cargo clippy --all-targets -- -D warnings   # no warnings
$ cargo fmt --check                           # no changes
```

The README now states Rust 1.85 as the minimum (added as `rust-version` in `Cargo.toml`), documents the order-only and output-format edges, and both are open in issues.md. Rust 1.85 itself was not installed or run.

## Pre-release fixes (2026-12-03)

cargo 1.97.0, rustc 1.97.0, clippy 0.1.97, Linux. Run in a scratch copy of the project folder so no `target/` was written into the project.

Each defect was reproduced with the previous build before fixing:

| Input | Before | After |
| --- | --- | --- |
| order-only query on an unindexed table | `no index advice`, exit 0 | `suggest: CREATE INDEX ON events (created_at); for query recent`, exit 1 |
| index object with a misspelt key (`"were"`), query with `"filters"`, table with `"index"` | key silently ignored (the partial index was treated as plain and claimed to cover the query; `no index advice`, exit 0) | refused with ``unknown field `were` `` etc., exit 2 |
| query filter `["  "]` | `suggest: CREATE INDEX ON t ();`, exit 1 | `query q has an empty column name`, exit 2 |
| query filter `["a","a"]` | `suggest: CREATE INDEX ON t (a, a);` | `suggest: CREATE INDEX ON t (a);` |
| the same table name described twice | second table's indexes ignored; a covered query got a suggestion | `table t is described more than once`, exit 2 |
| 20,000 suggestions piped to `head -1` | panic `failed printing to stdout: Broken pipe`, exit 101 | first line printed, exit 1, no panic |
| `redundant:` lines | two formats in one line (`(a, b)` vs `(a,b WHERE ...)`), and "is a prefix of" even when the keys were equal | every index printed as `(a, b) INCLUDE (...) WHERE ...`, wording "is covered by" |

```text
$ cargo test
test result: ok. 7 passed; 0 failed   (tests/cli.rs)
test result: ok. 21 passed; 0 failed  (tests/rules.rs)
$ cargo clippy --all-targets -- -D warnings      # no warnings
$ cargo fmt --check                              # no changes
$ cargo run --quiet -- examples/schema.json | diff - examples/expected-advice.txt   # no differences
$ cargo run --quiet -- examples/detailed-schema.json; echo $?
suggest: CREATE INDEX ON orders (status); for query audit_orders_by_status
redundant: index (lower(email)) on users is covered by (lower(email)) INCLUDE (display_name)
redundant: index (status) WHERE deleted_at IS NULL on orders is covered by (status, created_at) WHERE deleted_at IS NULL
1
$ cargo install --locked --path . --root <scratch>; <scratch>/bin/index-advise examples/schema.json   # matches the golden
```

New regression tests: order-only suggestion and coverage (including column order and partial-index predicates), repeated query columns suggested once, empty query column names refused, a table described twice refused, misspelt keys refused, one index format in `redundant:` lines (CLI), order-only exit code 1 (CLI), and a reader closing the pipe early (CLI). The advice for both committed examples is unchanged apart from the `redundant:` line format.
