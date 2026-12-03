# postgres-index-advisor-lite

`index-advise` reads a description of PostgreSQL tables, their existing indexes, and the columns each query filters and orders on. It reports the indexes that no existing index covers, and the indexes that are redundant because another index already starts with the same columns.

It is advice from a description, not from the database. It connects to nothing and runs no `EXPLAIN`, so it cannot see table sizes, data skew, or the planner's choices.

## Safe Public Boundary

Reads one local JSON file and prints advice. It opens no connection and sends nothing. The input holds table and column names; keep it free of anything you would not share.

## Install

```bash
cargo install --locked --path .   # installs the index-advise binary
```

Requires Rust 1.85 or later: the locked clap 4.6 needs 1.85 (`rust-version` in `Cargo.toml`). Tested with cargo 1.95.0 and 1.97.0; 1.85 itself has not been run. `--locked` keeps the dependency versions in `Cargo.lock`. Dependencies: clap, serde, serde_json.

## Input

```json
{
  "tables": [
    {"name": "orders", "indexes": [["id"], ["customer_id"], ["customer_id", "created_at"]]}
  ],
  "queries": [
    {"name": "orders_by_status", "table": "orders", "filter": ["status"], "order": ["created_at"]}
  ]
}
```

- Each table has a `name` and `indexes`. Each table may be described only once. Each index is either a column list in index order, or an object for partial, expression, and `INCLUDE` indexes (below).
- Each query names a `table`, and has `filter` and `order` column lists. Each query needs at least one of them. An optional `where` list names predicates the query always applies.
- Unknown keys in a table, index object, or query are refused, so a misspelt `where`, `include`, `indexes`, or `filter` is an error rather than silently ignored.

### Partial, expression, and INCLUDE indexes

```json
{"name": "orders", "indexes": [
  {"columns": ["status", "created_at"], "where": "deleted_at IS NULL"},
  {"columns": ["customer_id"], "include": ["total"]}
]},
{"name": "users", "indexes": [{"columns": ["lower(email)"]}]}
```

- `columns`: key columns in order. An expression index lists the expression text, such as `lower(email)`; a query filters on the same text.
- `include`: `INCLUDE` columns. They are stored in the index but cannot be searched, so they never cover a filter.
- `where`: the partial-index predicate. The index covers a query only when the query lists the same predicate in its own `where`, for example `{"name": "open_orders", "table": "orders", "filter": ["status"], "where": ["deleted_at IS NULL"]}`.

Column, expression, and predicate text is compared after normalizing whitespace (runs collapsed, and spaces just inside parentheses or before commas dropped), so `lower( email )` matches `lower(email)`. Nothing else is parsed: `deleted_at IS NULL` and `deleted_at is null` are different predicates, and PostgreSQL's proof that one predicate implies another (for example `amount > 100` implies `amount > 0`) is not modelled.

## Usage

```bash
index-advise schema.json
```

Demo, from the project folder:

```bash
cargo run --quiet -- examples/schema.json            # examples/expected-advice.txt
cargo run --quiet -- examples/detailed-schema.json   # examples/expected-detailed-advice.txt
```

The example suggests `CREATE INDEX ON orders (status, created_at)` for `orders_by_status`, and flags the `customer_id` index as redundant with `customer_id, created_at`.

The detailed example suggests a plain `status` index for the query that does not state `deleted_at IS NULL` (the partial index cannot serve it), flags `(lower(email))` as redundant with `(lower(email)) INCLUDE (display_name)` and the partial `(status)` as redundant with the partial `(status, created_at)`, and keeps `(customer_id) INCLUDE (total)` because `(customer_id, created_at)` does not store `total`.

## Rules

- A query's filter is covered when an existing index on its table starts with exactly those columns, in any order. Then no suggestion is made, even if the order columns are not in that index.
- An uncovered filter gets a suggested index: the filter columns, then any order columns not already listed. A column repeated in the query is listed once.
- A query with only `order` columns is covered when an existing index starts with those columns in the same order. Otherwise it gets a suggested index on the order columns.
- An index whose columns are a leading prefix of a longer index on the same table is redundant. Identical indexes are not reported against each other.
- Redundancy is only checked between indexes with the same `where` predicate (or both without one). An index with `INCLUDE` columns is redundant with a longer one only if the longer one stores all of them (as keys or `INCLUDE`). Two indexes with the same keys: the one whose `INCLUDE` columns are a strict subset of the other's is redundant.

### Output format

One line per piece of advice, suggestions first (in query order), then redundancies (in table order):

```text
suggest: CREATE INDEX ON orders (status, created_at); for query orders_by_status
redundant: index (customer_id) on orders is covered by (customer_id, created_at)
redundant: index (status) WHERE deleted_at IS NULL on orders is covered by (status, created_at) WHERE deleted_at IS NULL
```

Every index in a `redundant:` line is printed the same way: key columns as `(a, b)`, then ` INCLUDE (c, d)` and ` WHERE predicate` when present. When several indexes cover it, they are joined with `; `. A schema with no advice prints `no index advice`.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No advice. |
| 1 | At least one suggestion or redundancy was printed. |
| 2 | The file cannot be read, is malformed or has unknown keys, describes a table twice, names an undescribed table, or a query, column name, or index is empty; or the output cannot be written. A reader that closes early (`index-advise schema.json \| head -1`) is not an error. |

## Limits

- Advice is from the rules above, not from measured plans. A suggested index may not be used, and a redundant one may still be cheaper to keep for a unique constraint.
- Order columns are not checked when the filter is already covered, so a covered query may still need a sort step. Sort direction (`ASC`/`DESC`) is not modelled.
- Suggestions are always plain indexes on the filter and order columns. No partial or `INCLUDE` index is suggested.
- Predicates and expressions are matched as normalized text, not parsed (see above).
- A redundant index that backs a unique constraint is reported like any other.

## Non-goals

- Connecting to a database, running `EXPLAIN`, or changing a schema.
- Estimating index size or write cost.

## Development

Requires the Rust toolchain above.

```bash
cargo test                                   # 21 rule tests, 7 CLI tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

See [validation.md](validation.md) for the executed evidence, [issues.md](issues.md) for known defects, and [backlog.md](backlog.md) for planned work.
