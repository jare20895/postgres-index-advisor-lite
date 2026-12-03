use postgres_index_advisor_lite::{advise, parse, Advice};

fn advice_for(json: &str) -> Vec<Advice> {
    advise(&parse(json).unwrap())
}

#[test]
fn a_filter_covered_by_a_leading_index_gets_no_suggestion_in_any_column_order() {
    let json = r#"{"tables":[{"name":"t","indexes":[["a","b","c"]]}],
                   "queries":[{"name":"q","table":"t","filter":["b","a"]}]}"#;
    assert!(advice_for(json).is_empty());
}

#[test]
fn an_uncovered_filter_is_suggested_with_the_order_columns_appended_once() {
    let json = r#"{"tables":[{"name":"t","indexes":[["x"]]}],
                   "queries":[{"name":"q","table":"t","filter":["a"],"order":["a","ts"]}]}"#;
    assert_eq!(
        advice_for(json),
        vec![Advice::Suggest {
            table: "t".into(),
            columns: vec!["a".into(), "ts".into()],
            for_query: "q".into()
        }]
    );
}

#[test]
fn a_single_column_index_that_prefixes_another_is_redundant() {
    let json = r#"{"tables":[{"name":"t","indexes":[["a"],["a","b"]]}],"queries":[]}"#;
    assert_eq!(
        advice_for(json),
        vec![Advice::Redundant {
            table: "t".into(),
            index: "(a)".into(),
            covered_by: vec!["(a, b)".into()]
        }]
    );
}

#[test]
fn identical_indexes_are_not_reported_as_prefixes_of_each_other() {
    let json = r#"{"tables":[{"name":"t","indexes":[["a"],["a"]]}],"queries":[]}"#;
    assert!(advice_for(json).is_empty());
}

#[test]
fn a_query_on_an_undescribed_table_is_refused() {
    let json = r#"{"tables":[],"queries":[{"name":"q","table":"missing","filter":["a"]}]}"#;
    assert!(parse(json).unwrap_err().contains("names table missing"));
}

#[test]
fn a_query_with_no_columns_and_an_empty_index_are_refused() {
    assert!(
        parse(r#"{"tables":[{"name":"t"}],"queries":[{"name":"q","table":"t"}]}"#)
            .unwrap_err()
            .contains("no filter or order")
    );
    assert!(
        parse(r#"{"tables":[{"name":"t","indexes":[[]]}],"queries":[]}"#)
            .unwrap_err()
            .contains("empty index")
    );
}

fn redundant(table: &str, index: &str, covered_by: &[&str]) -> Advice {
    Advice::Redundant {
        table: table.into(),
        index: index.into(),
        covered_by: covered_by.iter().map(|c| c.to_string()).collect(),
    }
}

#[test]
fn plain_and_object_index_forms_mean_the_same_thing() {
    let plain = r#"{"tables":[{"name":"t","indexes":[["a"],["a","b"]]}],"queries":[]}"#;
    let object = r#"{"tables":[{"name":"t","indexes":[{"columns":["a"]},{"columns":["a","b"]}]}],"queries":[]}"#;
    assert_eq!(advice_for(plain), advice_for(object));
}

#[test]
fn an_expression_index_covers_a_query_on_the_same_expression_with_whitespace_ignored() {
    let json = r#"{"tables":[{"name":"users","indexes":[{"columns":["lower(email)"]}]}],
                   "queries":[{"name":"q","table":"users","filter":["lower( email )"]},
                              {"name":"raw","table":"users","filter":["email"]}]}"#;
    assert_eq!(
        advice_for(json),
        vec![Advice::Suggest {
            table: "users".into(),
            columns: vec!["email".into()],
            for_query: "raw".into()
        }]
    );
}

#[test]
fn include_columns_never_cover_a_filter() {
    let json = r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"include":["b"]}]}],
                   "queries":[{"name":"q","table":"t","filter":["b"]}]}"#;
    assert_eq!(advice_for(json).len(), 1);
}

#[test]
fn a_partial_index_covers_only_queries_that_state_its_predicate() {
    let json = r#"{"tables":[{"name":"orders","indexes":[{"columns":["status"],"where":"deleted_at IS NULL"}]}],
                   "queries":[{"name":"live","table":"orders","filter":["status"],"where":["deleted_at  IS NULL"]},
                              {"name":"all","table":"orders","filter":["status"]},
                              {"name":"other","table":"orders","filter":["status"],"where":["archived"]}]}"#;
    let names: Vec<String> = advice_for(json)
        .into_iter()
        .map(|a| match a {
            Advice::Suggest { for_query, .. } => for_query,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(names, vec!["all".to_string(), "other".to_string()]);
}

#[test]
fn indexes_with_different_predicates_are_not_redundant_with_each_other() {
    let json = r#"{"tables":[{"name":"t","indexes":[
                     {"columns":["a"],"where":"active"},["a","b"],{"columns":["a","b"],"where":"NOT active"}]}],
                   "queries":[]}"#;
    assert!(advice_for(json).is_empty());
}

#[test]
fn a_partial_prefix_with_the_same_predicate_is_redundant_and_described() {
    let json = r#"{"tables":[{"name":"t","indexes":[
                     {"columns":["a"],"where":"active"},{"columns":["a","b"],"where":"active"}]}],
                   "queries":[]}"#;
    assert_eq!(
        advice_for(json),
        vec![redundant("t", "(a) WHERE active", &["(a, b) WHERE active"])]
    );
}

#[test]
fn a_prefix_with_include_columns_the_longer_index_does_not_store_is_kept() {
    // (a) INCLUDE (c) allows index-only scans returning c; (a, b) does not store c.
    let json = r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"include":["c"]},["a","b"]]}],
                   "queries":[]}"#;
    assert!(advice_for(json).is_empty());
    let stored = r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"include":["c"]},
                       {"columns":["a","b"],"include":["c"]}]}],"queries":[]}"#;
    assert_eq!(
        advice_for(stored),
        vec![redundant("t", "(a) INCLUDE (c)", &["(a, b) INCLUDE (c)"])]
    );
}

#[test]
fn equal_keys_with_a_strict_subset_of_include_columns_are_redundant() {
    let json = r#"{"tables":[{"name":"t","indexes":[["a"],{"columns":["a"],"include":["b","c"]},
                     {"columns":["a"],"include":["b"]}]}],"queries":[]}"#;
    assert_eq!(
        advice_for(json),
        vec![
            redundant("t", "(a)", &["(a) INCLUDE (b, c)", "(a) INCLUDE (b)"]),
            redundant("t", "(a) INCLUDE (b)", &["(a) INCLUDE (b, c)"]),
        ]
    );
}

#[test]
fn empty_include_columns_and_empty_predicates_are_refused() {
    assert!(parse(
        r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"include":[" "]}]}],"queries":[]}"#
    )
    .unwrap_err()
    .contains("empty INCLUDE column"));
    assert!(parse(
        r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"where":"  "}]}],"queries":[]}"#
    )
    .unwrap_err()
    .contains("empty where predicate"));
    assert!(
        parse(r#"{"tables":[{"name":"t","indexes":[{"columns":[]}]}],"queries":[]}"#)
            .unwrap_err()
            .contains("empty index")
    );
    assert!(
        parse(r#"{"tables":[{"name":"t"}],"queries":[{"name":"q","table":"t","filter":["a"],"where":[""]}]}"#)
            .unwrap_err()
            .contains("empty where predicate")
    );
}

#[test]
fn an_order_only_query_on_an_unindexed_table_gets_a_suggestion() {
    let json = r#"{"tables":[{"name":"events","indexes":[]}],
                   "queries":[{"name":"recent","table":"events","order":["created_at"]}]}"#;
    assert_eq!(
        advice_for(json),
        vec![Advice::Suggest {
            table: "events".into(),
            columns: vec!["created_at".into()],
            for_query: "recent".into()
        }]
    );
}

#[test]
fn an_order_only_query_is_covered_only_by_an_index_starting_with_its_columns_in_order() {
    let covered = r#"{"tables":[{"name":"t","indexes":[["a","b","c"]]}],
                      "queries":[{"name":"q","table":"t","order":["a","b"]}]}"#;
    assert!(advice_for(covered).is_empty());
    let wrong_order = r#"{"tables":[{"name":"t","indexes":[["b","a"]]}],
                          "queries":[{"name":"q","table":"t","order":["a","b"]}]}"#;
    assert_eq!(advice_for(wrong_order).len(), 1);
    let partial = r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"where":"live"}]}],
                      "queries":[{"name":"q","table":"t","order":["a"]},
                                 {"name":"live_q","table":"t","order":["a"],"where":["live"]}]}"#;
    let names: Vec<String> = advice_for(partial)
        .into_iter()
        .map(|a| match a {
            Advice::Suggest { for_query, .. } => for_query,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(names, vec!["q".to_string()]);
}

#[test]
fn repeated_filter_columns_are_suggested_once() {
    let json = r#"{"tables":[{"name":"t","indexes":[]}],
                   "queries":[{"name":"q","table":"t","filter":["a","a"],"order":["b","b"]}]}"#;
    assert_eq!(
        advice_for(json),
        vec![Advice::Suggest {
            table: "t".into(),
            columns: vec!["a".into(), "b".into()],
            for_query: "q".into()
        }]
    );
}

#[test]
fn empty_query_column_names_are_refused() {
    for json in [
        r#"{"tables":[{"name":"t"}],"queries":[{"name":"q","table":"t","filter":["  "]}]}"#,
        r#"{"tables":[{"name":"t"}],"queries":[{"name":"q","table":"t","filter":["a"],"order":[""]}]}"#,
    ] {
        assert!(parse(json).unwrap_err().contains("empty column name"));
    }
}

#[test]
fn a_table_described_twice_is_refused() {
    let json = r#"{"tables":[{"name":"t","indexes":[]},{"name":"t","indexes":[["a"]]}],
                   "queries":[{"name":"q","table":"t","filter":["a"]}]}"#;
    assert!(parse(json)
        .unwrap_err()
        .contains("described more than once"));
}

#[test]
fn misspelt_keys_are_refused_instead_of_ignored() {
    for (json, key) in [
        (
            r#"{"tables":[{"name":"t","indexes":[{"columns":["a"],"were":"live"}]}],"queries":[]}"#,
            "were",
        ),
        (
            r#"{"tables":[{"name":"t","index":[["a"]]}],"queries":[]}"#,
            "index",
        ),
        (
            r#"{"tables":[{"name":"t"}],"queries":[{"name":"q","table":"t","filters":["a"],"order":["b"]}]}"#,
            "filters",
        ),
    ] {
        let err = parse(json).unwrap_err();
        assert!(err.contains(&format!("unknown field `{key}`")), "{err}");
    }
}
