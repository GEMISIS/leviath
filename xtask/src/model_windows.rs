//! `cargo xtask prices --windows` - whether every published model gets the
//! context window and output cap the compiled tables give it.
//!
//! Each provider carries a `MODELS: &[Row]` table, and the first row that
//! recognises a model name sizes it. Those numbers are load-bearing:
//! percentage region budgets resolve against `max_context_tokens` at spawn,
//! and a prompt over it is refused before it is sent. A model with no row gets
//! its provider's unknown-model answer, so the check walks the published
//! models, not the rows: a new family is a finding the week it is published.
//!
//! The command reports and fails. It writes nothing, because the tables are
//! Rust source.
//!
//! ## Sources
//!
//! LiteLLM's `model_prices_and_context_window.json` publishes each model's
//! input window and output cap. OpenRouter lists a new model sooner but only
//! its total window, so a model LiteLLM does not know yet is a finding when no
//! row recognises it or the row is larger than that total.
//!
//! ## Which number belongs in the field
//!
//! `ModelCapabilities::max_context_tokens` is the maximum *input* tokens, so
//! LiteLLM's `max_input_tokens` is the like-for-like figure. OpenRouter's
//! `context_length` is the whole window: 1,050,000 for a model that takes
//! 922,000 in and 128,000 out.

use std::collections::BTreeMap;

use anyhow::{Context, Result};

use super::codex_catalog;
use super::fetch::Fetch;

/// What a vendor publishes for one model: input window, output cap.
pub type Windows = BTreeMap<String, (u64, u64)>;

/// What OpenRouter publishes for one model: the whole window.
pub type Totals = BTreeMap<String, u64>;

/// One of the runtime's `Match` patterns, read from source.
#[derive(Debug, PartialEq)]
pub enum Pattern {
    /// `Match::Prefix`.
    Prefix(String),
    /// `Match::Contains`.
    Contains(String),
    /// `Match::PrefixAnd`.
    PrefixAnd(String, String),
}

impl Pattern {
    /// The runtime's `Match::hits`.
    fn hits(&self, model: &str) -> bool {
        match self {
            Self::Prefix(p) => model.starts_with(p.as_str()),
            Self::Contains(c) => model.contains(c.as_str()),
            Self::PrefixAnd(p, c) => model.starts_with(p.as_str()) && model.contains(c.as_str()),
        }
    }
}

/// One `Row` from a provider's compiled table.
#[derive(Debug, PartialEq)]
pub struct Row {
    /// Any of these recognises the model.
    pub patterns: Vec<Pattern>,
    /// `max_context_tokens`: the input window.
    pub context: u64,
    /// `max_output_tokens`.
    pub output: u64,
}

/// A difference from the published figure that is right as it stands:
/// `(table, model, context, output, why)`.
///
/// `context` and `output` are the table's figures, so the entry stops applying
/// the day the row moves and the check speaks again.
type Accepted = (&'static str, &'static str, u64, u64, &'static str);

/// The API's input window for the 1,050,000-token models, where LiteLLM
/// publishes the whole window.
const SHARED: &str = "1,050,000 is the whole window; the reply shares it";
/// What the Codex route reports for itself.
const CODEX_ROUTE: &str = "the Codex route reports an 872,000 whole window (measured)";
/// LiteLLM publishes the whole window of a model whose input is smaller.
const WHOLE: &str = "LiteLLM publishes the whole window, not the input window";

/// Every accepted difference.
const ACCEPTED: &[Accepted] = &[
    ("openai", "gpt-5.4", 922_000, 128_000, SHARED),
    ("openai", "gpt-5.4-pro", 922_000, 128_000, SHARED),
    ("openai", "gpt-5.5", 922_000, 128_000, SHARED),
    ("openai", "gpt-5.5-pro", 922_000, 128_000, SHARED),
    ("codex", "gpt-5.5", 922_000, 128_000, SHARED),
    ("openai", "gpt-5-pro", 272_000, 128_000, WHOLE),
    ("openai", "gpt-5.1-codex", 272_000, 128_000, WHOLE),
    ("openai", "gpt-5.1-codex-max", 272_000, 128_000, WHOLE),
    ("openai", "gpt-5.1-codex-mini", 272_000, 128_000, WHOLE),
    ("codex", "gpt-6.1-sol", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-6.1-terra", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-6-astra", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-6-sol", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-6-luna", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-5.6-sol", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-5.6-terra", 744_000, 128_000, CODEX_ROUTE),
    ("codex", "gpt-5.6-luna", 744_000, 128_000, CODEX_ROUTE),
    (
        "xai",
        "grok-build-latest",
        256_000,
        64_000,
        "xAI's docs give no figure for the alias",
    ),
];

/// Model names that are listed under a vendor and not served by its API: open
/// weights, and a pairing only a gateway sells.
const NOT_SERVED: &[&str] = &["gpt-oss", "llama", "muse-glimmer", "gpt-5.4-image"];

/// Whether `id` is a dated snapshot, which its undated name already covers.
fn is_snapshot(id: &str) -> bool {
    let mut run = 0;
    let mut parts = Vec::new();
    for c in id.chars().chain(std::iter::once('-')) {
        if c.is_ascii_digit() {
            run += 1;
        } else {
            parts.push(run);
            run = 0;
        }
    }
    parts.contains(&8) || parts.windows(3).any(|w| w == [4, 2, 2])
}

/// Whether `id` is a model the vendor's API serves under that name.
fn is_checked(id: &str) -> bool {
    !id.contains(':')
        && !id.contains('/')
        && !is_snapshot(id)
        && !NOT_SERVED.iter().any(|p| id.starts_with(p))
}

/// The windows LiteLLM publishes for one provider's language models, named as
/// LiteLLM's `litellm_provider` names it.
pub fn parse_litellm_windows(body: &str, provider: &str) -> Result<Windows> {
    let doc: serde_json::Value = serde_json::from_str(body).context("LiteLLM: not JSON")?;
    let entries = doc.as_object().context("LiteLLM: not an object")?;
    let mut out = Windows::new();
    for (key, entry) in entries {
        let text = |name: &str| entry.get(name).and_then(serde_json::Value::as_str);
        if text("litellm_provider") != Some(provider)
            || !matches!(text("mode"), Some("chat" | "responses"))
        {
            continue;
        }
        let id = key
            .strip_prefix(provider)
            .and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(key);
        let field = |name: &str| entry.get(name).and_then(serde_json::Value::as_u64);
        if let (true, Some(input), Some(output)) = (
            is_checked(id),
            field("max_input_tokens"),
            field("max_output_tokens"),
        ) {
            out.insert(id.to_string(), (input, output));
        }
    }
    if out.is_empty() {
        anyhow::bail!("LiteLLM: no windows for '{provider}'");
    }
    Ok(out)
}

/// The whole windows OpenRouter lists under `vendor/`.
///
/// Anthropic's versions are spelled there with a dot where the API id has a
/// dash, so those are put back.
pub fn parse_openrouter_totals(body: &str, vendor: &str) -> Result<Totals> {
    let doc: serde_json::Value = serde_json::from_str(body).context("OpenRouter: not JSON")?;
    let models = doc
        .get("data")
        .and_then(serde_json::Value::as_array)
        .context("OpenRouter: no data array")?;
    let prefix = format!("{vendor}/");
    Ok(models
        .iter()
        .filter_map(|model| {
            let id = model.get("id")?.as_str()?.strip_prefix(&prefix)?;
            let total = model.get("context_length")?.as_u64()?;
            let id = match vendor {
                "anthropic" => id.replace('.', "-"),
                _ => id.to_string(),
            };
            is_checked(&id).then_some((id, total))
        })
        .collect())
}

/// The `Row` literals in a provider's source, in table order.
///
/// Read from the text rather than linked, for the reason `codex_catalog`
/// gives: `xtask` is the tool that checks the crates and depends on none of
/// them.
pub fn parse_rows(source: &str) -> Result<Vec<Row>> {
    let (_, rest) = source
        .split_once("MODELS: &[Row] = &[")
        .context("no MODELS table")?;
    // Terminated by a line that is just `];`, found line-wise rather than as
    // `"\n];"`: the real tables sit at column zero and a fixture does not.
    let mut body = String::new();
    let mut closed = false;
    for line in rest.lines() {
        if line.trim() == "];" {
            closed = true;
            break;
        }
        body.push_str(line);
        body.push('\n');
    }
    if !closed {
        anyhow::bail!("MODELS is not terminated");
    }
    let mut rows = Vec::new();
    for chunk in body.split("Row {").skip(1) {
        let (Some(context), Some(output)) = (number(chunk, "context:"), number(chunk, "output:"))
        else {
            anyhow::bail!("a MODELS row has no numeric context and output");
        };
        let patterns = chunk.split("Match::").skip(1).filter_map(pattern).collect();
        rows.push(Row {
            patterns,
            context,
            output,
        });
    }
    if rows.is_empty() {
        anyhow::bail!("MODELS parsed as empty");
    }
    Ok(rows)
}

/// The pattern `text` starts with, which is what follows `Match::`.
fn pattern(text: &str) -> Option<Pattern> {
    let (kind, rest) = text.split_once('(')?;
    let (arguments, _) = rest.split_once(')')?;
    let mut names = arguments.split('"').skip(1).step_by(2).map(str::to_string);
    let first = names.next()?;
    match kind {
        "Prefix" => Some(Pattern::Prefix(first)),
        "Contains" => Some(Pattern::Contains(first)),
        "PrefixAnd" => Some(Pattern::PrefixAnd(first, names.next()?)),
        _ => None,
    }
}

/// The number after `field` in `chunk`, with the `1_000` spelling allowed.
fn number(chunk: &str, field: &str) -> Option<u64> {
    let (_, rest) = chunk.split_once(field)?;
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .filter(|c| *c != '_')
        .collect();
    digits.parse().ok()
}

/// The first row that recognises `model`, as the runtime picks it.
fn resolve<'a>(rows: &'a [Row], model: &str) -> Option<&'a Row> {
    rows.iter()
        .find(|row| row.patterns.iter().any(|p| p.hits(model)))
}

/// Every published model the table `label` sizes wrongly.
///
/// An output cap below the published one is not a finding: it asks for less
/// than the model allows. A published output cap as large as the input window
/// is not a cap at all, and is not compared.
pub fn check(label: &str, rows: &[Row], published: &Windows, totals: &Totals) -> Vec<String> {
    let accepted = |id: &str, row: &Row| {
        ACCEPTED.iter().any(|(table, model, context, output, _)| {
            (*table, *model, *context, *output) == (label, id, row.context, row.output)
        })
    };
    let mut report = Vec::new();
    for (id, (context, output)) in published {
        let Some(row) = resolve(rows, id) else {
            report.push(format!(
                "{label}: {id} has no row (published {context} in, {output} out)"
            ));
            continue;
        };
        let wrong_context = row.context != *context;
        let wrong_output = output < context && row.output > *output;
        if (wrong_context || wrong_output) && !accepted(id, row) {
            report.push(format!(
                "{label}: {id} is sized {} in, {} out; published {context} in, {output} out",
                row.context, row.output
            ));
        }
    }
    for (id, total) in totals {
        if published.contains_key(id) {
            continue;
        }
        match resolve(rows, id) {
            None => report.push(format!("{label}: {id} has no row (whole window {total})")),
            Some(row) if row.context > *total => report.push(format!(
                "{label}: {id} is sized {} in, over its whole window of {total}",
                row.context
            )),
            Some(_) => {}
        }
    }
    report
}

/// The provider tables checked against their vendor's whole line-up, as
/// (label, LiteLLM provider, OpenRouter vendor, source).
///
/// Gemini sizes by family in code rather than a row table, and Bedrock's
/// windows are a generated file of their own.
const TABLES: &[(&str, &str, &str, &str)] = &[
    (
        "openai",
        "openai",
        "openai",
        include_str!("../../crates/leviath-providers/src/openai.rs"),
    ),
    (
        "anthropic",
        "anthropic",
        "anthropic",
        include_str!("../../crates/leviath-providers/src/anthropic.rs"),
    ),
    (
        "xai",
        "xai",
        "x-ai",
        include_str!("../../crates/leviath-providers/src/xai/catalog.rs"),
    ),
    (
        "meta",
        "meta",
        "meta",
        include_str!("../../crates/leviath-providers/src/meta.rs"),
    ),
];

/// The Codex table and catalog. The route serves only the ids in its catalog,
/// so those are what it is checked for.
const CODEX: &str = include_str!("../../crates/leviath-providers/src/codex/catalog.rs");

/// Every finding across every table, given the two documents.
pub fn findings(litellm: &str, openrouter: &str) -> Result<Vec<String>> {
    let mut report = Vec::new();
    for (label, provider, vendor, source) in TABLES {
        report.extend(check(
            label,
            &parse_rows(source)?,
            &parse_litellm_windows(litellm, provider)?,
            &parse_openrouter_totals(openrouter, vendor)?,
        ));
    }
    let openai = parse_litellm_windows(litellm, "openai")?;
    let served = codex_catalog::catalog_ids(CODEX)?;
    let published = served
        .iter()
        .filter_map(|id| Some((id.clone(), *openai.get(id)?)))
        .collect();
    report.extend(check(
        "codex",
        &parse_rows(CODEX)?,
        &published,
        &Totals::new(),
    ));
    Ok(report)
}

/// Fetch both sources and fail if any table sizes a published model wrongly.
pub fn run_with(fetch: Fetch, litellm_url: &str, openrouter_url: &str) -> Result<()> {
    let report = findings(&fetch(litellm_url)?, &fetch(openrouter_url)?)?;
    for line in &report {
        println!("{line}");
    }
    if !report.is_empty() {
        anyhow::bail!(
            "{} model(s) sized wrongly; fix the provider's MODELS table, or add the \
             difference to ACCEPTED in xtask/src/model_windows.rs with its reason",
            report.len()
        );
    }
    println!("windows: every published model is sized as published");
    Ok(())
}

#[cfg(test)]
#[path = "model_windows_tests.rs"]
mod tests;
