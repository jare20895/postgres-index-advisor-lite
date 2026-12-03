use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_index-advise")
}

#[test]
fn the_advice_matches_the_committed_output_and_exits_one() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let out = Command::new(bin())
        .arg(format!("{dir}/examples/schema.json"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let golden = std::fs::read_to_string(format!("{dir}/examples/expected-advice.txt")).unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), golden);
}

#[test]
fn a_fully_covered_schema_says_so_and_exits_zero() {
    let path = std::env::temp_dir().join("index-advise-clean-test.json");
    std::fs::write(&path, r#"{"tables":[{"name":"t","indexes":[["a"]]}],"queries":[{"name":"q","table":"t","filter":["a"]}]}"#).unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "no index advice\n");
}

#[test]
fn a_bad_input_exits_two() {
    let path = std::env::temp_dir().join("index-advise-bad-test.json");
    std::fs::write(
        &path,
        r#"{"tables":[],"queries":[{"name":"q","table":"gone","filter":["a"]}]}"#,
    )
    .unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("not described"));
}

#[test]
fn the_partial_expression_and_include_example_matches_its_committed_output() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let out = Command::new(bin())
        .arg(format!("{dir}/examples/detailed-schema.json"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let golden =
        std::fs::read_to_string(format!("{dir}/examples/expected-detailed-advice.txt")).unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), golden);
}

#[test]
fn both_halves_of_a_redundant_line_use_the_same_index_format() {
    let path = std::env::temp_dir().join("index-advise-format-test.json");
    std::fs::write(
        &path,
        r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"where":"live"},{"columns":["a","b"],"include":["c"],"where":"live"}]}],"queries":[]}"#,
    )
    .unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "redundant: index (a) WHERE live on t is covered by (a, b) INCLUDE (c) WHERE live\n"
    );
}

#[test]
fn an_order_only_query_on_an_unindexed_table_exits_one() {
    let path = std::env::temp_dir().join("index-advise-order-only-test.json");
    std::fs::write(
        &path,
        r#"{"tables":[{"name":"events","indexes":[]}],"queries":[{"name":"recent","table":"events","order":["created_at"]}]}"#,
    )
    .unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "suggest: CREATE INDEX ON events (created_at); for query recent\n"
    );
}

#[test]
fn a_reader_that_closes_early_does_not_crash_the_tool() {
    use std::process::Stdio;
    let queries: Vec<String> = (0..20_000)
        .map(|i| format!(r#"{{"name":"q{i}","table":"t","filter":["a"]}}"#))
        .collect();
    let path = std::env::temp_dir().join("index-advise-broken-pipe-test.json");
    std::fs::write(
        &path,
        format!(
            r#"{{"tables":[{{"name":"t","indexes":[]}}],"queries":[{}]}}"#,
            queries.join(",")
        ),
    )
    .unwrap();
    let mut child = Command::new(bin())
        .arg(&path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(out.status.code(), Some(1));
    assert!(!String::from_utf8(out.stderr).unwrap().contains("panicked"));
}
