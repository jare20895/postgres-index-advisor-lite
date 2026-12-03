use clap::Parser;
use postgres_index_advisor_lite::{advise, parse, Advice};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// Suggest and check PostgreSQL indexes from a described schema and query shapes.
#[derive(Parser)]
#[command(name = "index-advise", version, about)]
struct Args {
    /// JSON file describing the tables, their indexes, and the queries
    file: PathBuf,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let text = match std::fs::read_to_string(&args.file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("index-advise: cannot read {}: {e}", args.file.display());
            return ExitCode::from(2);
        }
    };
    let input = match parse(&text) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("index-advise: {e}");
            return ExitCode::from(2);
        }
    };
    let advice = advise(&input);
    let code = if advice.is_empty() { 0 } else { 1 };
    match print_advice(&advice) {
        Ok(()) => ExitCode::from(code),
        // A reader that stops early (`index-advise schema.json | head -1`) is not an error.
        Err(e) if e.kind() == ErrorKind::BrokenPipe => ExitCode::from(code),
        Err(e) => {
            eprintln!("index-advise: cannot write output: {e}");
            ExitCode::from(2)
        }
    }
}

/// Print one line per piece of advice, or `no index advice`. Write errors are returned, not panicked on.
fn print_advice(advice: &[Advice]) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    for a in advice {
        match a {
            Advice::Suggest {
                table,
                columns,
                for_query,
            } => writeln!(
                out,
                "suggest: CREATE INDEX ON {table} ({}); for query {for_query}",
                columns.join(", ")
            )?,
            Advice::Redundant {
                table,
                index,
                covered_by,
            } => writeln!(
                out,
                "redundant: index {index} on {table} is covered by {}",
                covered_by.join("; ")
            )?,
        }
    }
    if advice.is_empty() {
        writeln!(out, "no index advice")?;
    }
    out.flush()
}
