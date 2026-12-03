//! Index advice from a described schema and query shapes. No database connection and no EXPLAIN: the input states
//! the existing indexes and, for each query, the columns it filters and orders on.
//!
//! Rules:
//! - A query's filter columns are covered when some existing index on the table has them as its leading columns, in
//!   any order among themselves. Otherwise an index on the filter columns, followed by the order columns, is suggested.
//! - A query with only order columns is covered when some existing index starts with those columns in the same
//!   order. Otherwise an index on the order columns is suggested.
//! - An index whose columns are a leading prefix of another index on the same table is redundant.
//!
//! Indexes may also be described as objects, for partial, expression, and `INCLUDE` indexes:
//! `{"columns": ["lower(email)"], "include": ["name"], "where": "deleted_at IS NULL"}`.
//! - Expression key columns are written as their SQL text and matched as text (whitespace normalized).
//! - `INCLUDE` columns are stored but not searchable, so they never cover a filter.
//! - A partial index covers a query only when the query lists the same predicate in its own `where` list
//!   (text match after normalizing whitespace; PostgreSQL's implication proofs are not modelled).
//! - Redundancy is only reported between indexes with the same predicate (or both without one). An index
//!   is redundant when its key columns are a leading prefix of another's and its `INCLUDE` columns are all
//!   stored in the other, or when the key columns are equal and its `INCLUDE` columns are a strict subset.

use serde::Deserialize;
use std::collections::BTreeSet;

/// Collapse runs of whitespace to one space, trim, and drop spaces just inside parentheses and before commas,
/// so `lower( email )` and `lower(email)` compare equal. Text inside quotes is not treated specially.
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(" ,", ",")
}

/// The object form of an index. Unknown keys are refused, so a misspelt `where` or `include` is an error
/// instead of silently describing a different index.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailedIndex {
    columns: Vec<String>,
    #[serde(default)]
    include: Vec<String>,
    #[serde(rename = "where", default)]
    predicate: Option<String>,
}

/// An existing index: key columns (or expressions) in order, stored `INCLUDE` columns, and an optional
/// partial-index predicate. Written in the input as a plain column list or as an object.
#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(try_from = "serde_json::Value")]
pub struct Index {
    pub columns: Vec<String>,
    pub include: Vec<String>,
    pub predicate: Option<String>,
}

/// An index is either a column list or a [`DetailedIndex`] object. Decoding by hand (rather than with an
/// untagged enum) keeps serde's own error message, such as ``unknown field `were` ``.
impl TryFrom<serde_json::Value> for Index {
    type Error = String;

    fn try_from(value: serde_json::Value) -> Result<Self, String> {
        let DetailedIndex {
            columns,
            include,
            predicate,
        } = if value.is_array() {
            DetailedIndex {
                columns: serde_json::from_value(value)
                    .map_err(|e| format!("index column list: {e}"))?,
                include: Vec::new(),
                predicate: None,
            }
        } else if value.is_object() {
            serde_json::from_value(value).map_err(|e| format!("index object: {e}"))?
        } else {
            return Err("an index must be a column list or an object with columns".into());
        };
        Ok(Index {
            columns: columns.iter().map(|c| normalize(c)).collect(),
            include: include.iter().map(|c| normalize(c)).collect(),
            predicate: predicate.map(|p| normalize(&p)),
        })
    }
}

impl Index {
    /// `(a, b)`, then ` INCLUDE (...)` and ` WHERE ...` when present: the same format for every index printed.
    pub fn describe(&self) -> String {
        format!("({}){}", self.columns.join(", "), self.suffix())
    }

    /// ` INCLUDE (a, b)` and ` WHERE pred`, or an empty string for a plain index.
    pub fn suffix(&self) -> String {
        let mut out = String::new();
        if !self.include.is_empty() {
            out.push_str(&format!(" INCLUDE ({})", self.include.join(", ")));
        }
        if let Some(p) = &self.predicate {
            out.push_str(&format!(" WHERE {p}"));
        }
        out
    }
}

#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub name: String,
    #[serde(default)]
    pub indexes: Vec<Index>,
}

#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub name: String,
    pub table: String,
    #[serde(default)]
    pub filter: Vec<String>,
    #[serde(default)]
    pub order: Vec<String>,
    /// Predicates the query always applies, so a partial index with one of them as its `where` can serve it.
    #[serde(rename = "where", default)]
    pub predicates: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Input {
    pub tables: Vec<Table>,
    pub queries: Vec<Query>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Advice {
    Suggest {
        table: String,
        columns: Vec<String>,
        for_query: String,
    },
    Redundant {
        table: String,
        /// The redundant index, described with [`Index::describe`].
        index: String,
        /// Every index on the same table that makes it redundant, described the same way.
        covered_by: Vec<String>,
    },
}

/// Parse and check the input. Errors name the table or query at fault.
pub fn parse(json: &str) -> Result<Input, String> {
    let mut input: Input =
        serde_json::from_str(json).map_err(|e| format!("not an index advisor input: {e}"))?;
    for q in &mut input.queries {
        q.filter = q.filter.iter().map(|c| normalize(c)).collect();
        q.order = q.order.iter().map(|c| normalize(c)).collect();
        q.predicates = q.predicates.iter().map(|p| normalize(p)).collect();
        if q.predicates.iter().any(|p| p.is_empty()) {
            return Err(format!("query {} has an empty where predicate", q.name));
        }
        if q.filter.iter().chain(&q.order).any(|c| c.is_empty()) {
            return Err(format!("query {} has an empty column name", q.name));
        }
    }
    for (i, t) in input.tables.iter().enumerate() {
        if input.tables[..i].iter().any(|other| other.name == t.name) {
            return Err(format!("table {} is described more than once", t.name));
        }
    }
    for q in &input.queries {
        if !input.tables.iter().any(|t| t.name == q.table) {
            return Err(format!(
                "query {} names table {} which is not described",
                q.name, q.table
            ));
        }
        if q.filter.is_empty() && q.order.is_empty() {
            return Err(format!("query {} has no filter or order columns", q.name));
        }
    }
    for t in &input.tables {
        for index in &t.indexes {
            if index.columns.is_empty() || index.columns.iter().any(|c| c.is_empty()) {
                return Err(format!("table {} has an empty index", t.name));
            }
            if index.include.iter().any(|c| c.is_empty()) {
                return Err(format!(
                    "table {} has an index ({}) with an empty INCLUDE column",
                    t.name,
                    index.columns.join(",")
                ));
            }
            if index.predicate.as_deref() == Some("") {
                return Err(format!(
                    "table {} has an index ({}) with an empty where predicate",
                    t.name,
                    index.columns.join(",")
                ));
            }
        }
    }
    Ok(input)
}

/// Drop repeated columns, keeping the first occurrence of each.
fn dedup(columns: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in columns {
        if !out.contains(c) {
            out.push(c.clone());
        }
    }
    out
}

fn covers(index: &Index, query: &Query) -> bool {
    if let Some(p) = &index.predicate {
        if !query.predicates.contains(p) {
            return false;
        }
    }
    let keys = &index.columns;
    if query.filter.is_empty() {
        // Order-only query: the index must start with the order columns, in the same order.
        let want = dedup(&query.order);
        return want.len() <= keys.len() && keys[..want.len()] == want[..];
    }
    let want: BTreeSet<&String> = query.filter.iter().collect();
    if want.len() > keys.len() {
        return false;
    }
    let lead: BTreeSet<&String> = keys[..want.len()].iter().collect();
    lead == want
}

/// True when `short` adds nothing over `long`: same predicate, and either its keys are a strict leading
/// prefix of `long`'s with every INCLUDE column stored in `long`, or the keys are equal and its INCLUDE
/// columns are a strict subset of `long`'s.
fn is_redundant(short: &Index, long: &Index) -> bool {
    if short.predicate != long.predicate {
        return false;
    }
    let (sk, lk) = (&short.columns, &long.columns);
    let short_inc: BTreeSet<&String> = short.include.iter().collect();
    let long_inc: BTreeSet<&String> = long.include.iter().collect();
    if sk.len() < lk.len() && lk[..sk.len()] == **sk {
        let stored: BTreeSet<&String> = lk.iter().chain(long.include.iter()).collect();
        return short_inc.is_subset(&stored);
    }
    sk == lk && short_inc.len() < long_inc.len() && short_inc.is_subset(&long_inc)
}

/// Suggestions in query order, then redundant indexes in table order. Each redundant index is reported once.
pub fn advise(input: &Input) -> Vec<Advice> {
    let mut out = Vec::new();
    for q in &input.queries {
        let table = input
            .tables
            .iter()
            .find(|t| t.name == q.table)
            .expect("parse checked the table exists");
        if !table.indexes.iter().any(|ix| covers(ix, q)) {
            let columns = dedup(&[q.filter.as_slice(), q.order.as_slice()].concat());
            out.push(Advice::Suggest {
                table: table.name.clone(),
                columns,
                for_query: q.name.clone(),
            });
        }
    }
    for table in &input.tables {
        for index in &table.indexes {
            let covered_by: Vec<String> = table
                .indexes
                .iter()
                .filter(|other| is_redundant(index, other))
                .map(Index::describe)
                .collect();
            if !covered_by.is_empty() {
                out.push(Advice::Redundant {
                    table: table.name.clone(),
                    index: index.describe(),
                    covered_by,
                });
            }
        }
    }
    out
}
