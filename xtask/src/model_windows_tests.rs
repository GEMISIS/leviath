use super::*;

fn row(patterns: Vec<Pattern>, context: u64, output: u64) -> Row {
    Row {
        patterns,
        context,
        output,
    }
}

fn prefix(p: &str) -> Pattern {
    Pattern::Prefix(p.to_string())
}

fn published(entries: &[(&str, u64, u64)]) -> Windows {
    entries
        .iter()
        .map(|(id, c, o)| ((*id).to_string(), (*c, *o)))
        .collect()
}

fn totals(entries: &[(&str, u64)]) -> Totals {
    entries
        .iter()
        .map(|(id, total)| ((*id).to_string(), *total))
        .collect()
}

const SOURCE: &str = r#"
    pub(crate) const MODELS: &[Row] = &[
        Row {
            matches: &[Match::PrefixAnd("gpt-5", "-chat"), Match::Contains("daybreak")],
            temperature: true,
            tools: true,
            context: 128_000,
            output: 16_384,
        },
        Row {
            matches: &[Match::Prefix("gpt-6")],
            temperature: false,
            tools: true,
            context: 922_000,
            output: 128_000,
        },
    ];
"#;

#[test]
fn every_kind_of_pattern_parses_and_matches_as_the_runtime_does() {
    let rows = parse_rows(SOURCE).expect("parses");
    let size = |id: &str| resolve(&rows, id).map(|row| row.context);
    assert_eq!(size("gpt-5-chat-latest"), Some(128_000));
    assert_eq!(size("gpt-daybreak-red"), Some(128_000));
    assert_eq!(size("gpt-6.1-sol"), Some(922_000));
    assert_eq!(size("gpt-5-mini"), None);
}

#[test]
fn a_pattern_it_cannot_read_is_left_out() {
    for text in [
        "Prefix",
        "Prefix(\"a\"",
        "Prefix(x)",
        "Exact(\"a\")",
        "PrefixAnd(\"a\")",
    ] {
        assert_eq!(pattern(text), None, "{text}");
    }
}

#[test]
fn a_table_it_cannot_read_is_an_error() {
    for source in [
        "nothing here",
        "MODELS: &[Row] = &[",
        "MODELS: &[Row] = &[\n];",
        "MODELS: &[Row] = &[\nRow { context: LARGE, output: 1 },\n];",
    ] {
        assert!(parse_rows(source).is_err(), "{source}");
    }
}

#[test]
fn a_published_model_with_no_row_is_a_finding() {
    let report = check(
        "openai",
        &[row(vec![prefix("gpt-5")], 272_000, 128_000)],
        &published(&[("gpt-6.1-sol", 922_000, 128_000)]),
        &Totals::new(),
    );
    assert_eq!(
        report,
        ["openai: gpt-6.1-sol has no row (published 922000 in, 128000 out)"]
    );
}

#[test]
fn a_wrong_window_or_too_large_an_output_cap_is_a_finding() {
    let rows = [row(vec![prefix("m")], 100, 50)];
    for (context, output) in [(200, 50), (100, 40)] {
        let report = check(
            "openai",
            &rows,
            &published(&[("m", context, output)]),
            &Totals::new(),
        );
        assert_eq!(report.len(), 1, "{context}/{output}: {report:?}");
    }
    // A smaller cap than published, and a cap as large as the window.
    for output in [60, 100] {
        let report = check(
            "openai",
            &rows,
            &published(&[("m", 100, output)]),
            &Totals::new(),
        );
        assert!(report.is_empty(), "{output}: {report:?}");
    }
}

#[test]
fn an_accepted_difference_holds_only_for_that_table_and_those_figures() {
    let upstream = published(&[("gpt-5.5", 1_050_000, 128_000)]);
    let report = |label: &str, context| {
        let rows = [row(vec![prefix("gpt-5.5")], context, 128_000)];
        check(label, &rows, &upstream, &Totals::new()).len()
    };
    assert_eq!(report("openai", 922_000), 0);
    assert_eq!(report("anthropic", 922_000), 1);
    assert_eq!(report("openai", 900_000), 1);
}

#[test]
fn a_model_only_openrouter_lists_needs_a_row_that_fits_it() {
    let rows = [row(vec![prefix("gpt")], 922_000, 128_000)];
    let report = check(
        "openai",
        &rows,
        &published(&[("gpt-a", 922_000, 128_000)]),
        // `gpt-a` is already judged by the figures above.
        &totals(&[
            ("gpt-a", 1),
            ("gpt-b", 1_050_000),
            ("gpt-c", 400_000),
            ("o9", 1_000),
        ]),
    );
    assert_eq!(
        report,
        [
            "openai: gpt-c is sized 922000 in, over its whole window of 400000",
            "openai: o9 has no row (whole window 1000)",
        ]
    );
}

#[test]
fn only_the_models_a_vendor_serves_under_that_name_are_read() {
    let entry = |provider: &str, mode: &str| {
        serde_json::json!({
            "litellm_provider": provider, "mode": mode,
            "max_input_tokens": 10, "max_output_tokens": 5,
        })
    };
    let body = serde_json::json!({
        "xai/grok-1": entry("xai", "chat"),
        "grok-2": entry("xai", "responses"),
        "grok-3": entry("xai", "embedding"),
        "grok-4": entry("other", "chat"),
        "xai/eu/grok-5": entry("xai", "chat"),
        "grok-6:free": entry("xai", "chat"),
        "grok-7-20260101": entry("xai", "chat"),
        "grok-8-2026-01-01": entry("xai", "chat"),
        "gpt-oss-9": entry("xai", "chat"),
        "grok-10": { "litellm_provider": "xai", "mode": "chat" },
    })
    .to_string();
    let read = parse_litellm_windows(&body, "xai").expect("parses");
    assert_eq!(read, published(&[("grok-1", 10, 5), ("grok-2", 10, 5)]));
    for bad in ["x", "[]", "{}"] {
        assert!(parse_litellm_windows(bad, "xai").is_err(), "{bad}");
    }
}

#[test]
fn openrouter_ids_are_read_under_their_vendor() {
    let body = r#"{"data":[
        {"id":"anthropic/claude-x-4.5","context_length":200000},
        {"id":"anthropic/claude-x:free","context_length":1},
        {"id":"openai/gpt-6.1","context_length":5},
        {"id":"anthropic/no-window"},
        {"context_length":1}
    ]}"#;
    assert_eq!(
        parse_openrouter_totals(body, "anthropic").expect("parses"),
        totals(&[("claude-x-4-5", 200_000)])
    );
    assert_eq!(
        parse_openrouter_totals(body, "openai").expect("parses"),
        totals(&[("gpt-6.1", 5)])
    );
    for bad in ["x", "{}"] {
        assert!(parse_openrouter_totals(bad, "openai").is_err(), "{bad}");
    }
}

/// One Codex model and one model per vendor, each sized as the shipped
/// tables size it.
fn current(url: &str) -> Result<String> {
    let entry = |provider: &str, context: u64, output: u64| {
        serde_json::json!({
            "litellm_provider": provider, "mode": "chat",
            "max_input_tokens": context, "max_output_tokens": output,
        })
    };
    Ok(match url {
        "litellm" => serde_json::json!({
            "gpt-6.1-sol": entry("openai", 922_000, 128_000),
            "claude-opus-5-5": entry("anthropic", 1_000_000, 128_000),
            "xai/grok-4.7": entry("xai", 500_000, 128_000),
            "meta/muse-ember-1.1": entry("meta", 1_048_576, 524_288),
        })
        .to_string(),
        _ => r#"{"data":[]}"#.to_string(),
    })
}

/// A new family upstream that no table names.
fn unknown_family(url: &str) -> Result<String> {
    match url {
        "litellm" => current(url),
        _ => Ok(r#"{"data":[{"id":"openai/zz-9","context_length":10}]}"#.to_string()),
    }
}

#[test]
fn the_shipped_tables_pass_when_they_match_and_fail_when_a_model_is_missing() {
    run_with(current, "litellm", "openrouter").expect("current");
    let err = run_with(unknown_family, "litellm", "openrouter").unwrap_err();
    assert!(err.to_string().starts_with("1 model(s)"), "{err}");
}
