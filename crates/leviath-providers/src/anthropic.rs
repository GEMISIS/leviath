//! Anthropic Claude provider implementation.

#[cfg(feature = "anthropic")]
mod catalog;
#[cfg(feature = "anthropic")]
mod files;
#[cfg(feature = "anthropic")]
mod stream;

use crate::capabilities::{Match, Row};
use crate::provider::ModelCapabilities;
#[cfg(feature = "anthropic")]
use {
    crate::learned::LearnedModels,
    crate::provider::{
        FinishReason, InferenceRequest, InferenceResponse, ModelCapabilityOverride, ModelInfo,
        Provider, ProviderError, Result, StreamChunk, ToolCall,
    },
    crate::rate_limit::RateLimiter,
    async_trait::async_trait,
    futures_core::Stream,
    std::collections::HashMap,
    std::pin::Pin,
    stream::anthropic_sse_stream,
};

/// Read the dump directory from the environment and delegate to
/// [`dump_request`]. See that function for the rationale.
#[cfg(feature = "anthropic")]
fn maybe_dump_request(body: &serde_json::Value) {
    dump_request(
        body,
        std::env::var("LEVIATH_DUMP_REQUEST_DIR").ok().as_deref(),
    );
}

/// The shortest prefix Anthropic will cache, in tokens.
///
/// Below this the API declines to create an entry, so a marker there buys
/// nothing and spends one of the four. Measured in a dumped request: a marker
/// sat on a 269-byte block, a quarter of the budget on a prefix that could
/// never be read back.
///
/// One number for every Anthropic model rather than a per-model table.
/// 1024 is the documented Sonnet and Opus floor and Haiku's is higher, so this
/// is the permissive bound: on Haiku a marker that clears it may still be
/// declined, which costs nothing beyond the slot. A name-keyed table would be
/// the alternative and is the shape of thing that goes stale silently - the
/// Ollama context window guessed from model names is wrong by 4x, which is
/// the failure this deliberately avoids.
#[cfg(any(feature = "anthropic", feature = "bedrock", feature = "openrouter"))]
const MIN_CACHEABLE_TOKENS: usize = 1024;

/// How far back Anthropic looks for a usable cache entry, in content blocks.
///
/// The lookup does not scan the whole request: from a marker it checks a bounded
/// number of preceding content blocks for an entry it can reuse. Anthropic
/// documents this as roughly twenty. So a marker further past the previous
/// request's entry than this never finds it, however byte-identical the prefix
/// is - the request reads nothing and rewrites the conversation at 1.25x.
///
/// This is what makes a marker that rolls forward with the conversation
/// collapse rather than merely drift: a workload appending a dozen content
/// blocks a turn outruns the lookback within a few turns and never gets back
/// inside it. Measured across a run: reads climbed while the gap stayed at or
/// below 21 blocks and died permanently at 25.
///
/// Kept a little under the documented figure. Being wrong low costs one extra
/// marker; being wrong high costs the entire conversation cache.
#[cfg(feature = "anthropic")]
const CACHE_LOOKBACK_BLOCKS: usize = 16;

/// How many of the four markers the system blocks may claim:
/// [`leviath_core::context::MAX_SYSTEM_CACHE_RUNS`], the same number assembly
/// holds itself to.
///
/// The other two are for the messages. When the system prefix has not moved, a
/// marker in the messages covers everything - every system block *and* the
/// conversation ahead of it - so it is the most valuable position in the
/// request, and the runtime asks for one on the newest message and one where
/// the previous request ended (`leviath_core::context::message_breakpoints`).
/// A third system marker could only ever cover less than either.
#[cfg(any(feature = "anthropic", feature = "bedrock", feature = "openrouter"))]
pub(crate) const MAX_SYSTEM_BREAKPOINTS: usize = leviath_core::context::MAX_SYSTEM_CACHE_RUNS;

/// Choose which messages carry a `cache_control` breakpoint.
///
/// The positions are anchored to a stride counted from the *start* of the
/// conversation rather than to an offset from its end. That is the whole point:
/// a marker at "20 blocks in" is at the same place next request, so the entry it
/// wrote is looked up exactly where it was left. A marker placed relative to the
/// end moves every turn by however much the turn appended, and once that step
/// exceeds [`CACHE_LOOKBACK_BLOCKS`] the lookup can no longer reach the previous
/// entry - which is an absorbing state, because the step does not shrink.
///
/// Anchoring also keeps the markers continuous as the conversation grows. Going
/// from 45 blocks to 57 leaves the stride multiples at 16 and 32 exactly where
/// they were; crossing 48 adds one at 48 and keeps the earlier two. There is
/// always a marker sitting on an entry that already exists.
///
/// `budget` is what the system blocks did not claim. The last positions are kept
/// when there are more than fit, because they cover the most conversation - and
/// the stride guarantees consecutive kept positions are within the lookback of
/// one another.
#[cfg(feature = "anthropic")]
fn message_cache_breakpoints(block_counts: &[usize], budget: usize) -> Vec<usize> {
    if budget == 0 {
        return Vec::new();
    }
    let mut positions = Vec::new();
    let mut blocks = 0usize;
    let mut next_anchor = CACHE_LOOKBACK_BLOCKS;
    for (index, count) in block_counts.iter().enumerate() {
        blocks = blocks.saturating_add(*count);
        // The first message whose end passes the next stride multiple owns that
        // anchor. Several multiples can fall inside one large message, which
        // still yields one marker there - the message is indivisible.
        if blocks >= next_anchor {
            positions.push(index);
            while blocks >= next_anchor {
                next_anchor = next_anchor.saturating_add(CACHE_LOOKBACK_BLOCKS);
            }
        }
    }
    // A conversation too short to reach the first anchor still gets one marker,
    // at its end. Size in blocks is what the lookback counts, but it is not what
    // makes content worth caching: two messages carrying a large file read are
    // only two blocks and plenty of tokens. Without this such a conversation
    // goes uncached for its first several turns, which is worse than simply
    // marking near the end.
    if positions.is_empty() && !block_counts.is_empty() {
        positions.push(block_counts.len() - 1);
    }
    if positions.len() > budget {
        positions.drain(..positions.len() - budget);
    }
    positions
}

/// Choose which system-block indices carry a `cache_control` breakpoint.
///
/// Anthropic caches by *prefix*: a marker stores everything from the start of
/// the request up to and including its block, and a later request reads it back
/// only if every one of those bytes is identical. Two consequences drive
/// everything here.
///
/// **A marker on content that changes is waste.** The entry it creates can never
/// match, and creating it is charged at the 1.25x write rate. So a block whose
/// region declared itself `rewritten`, or that the runtime clears every
/// iteration, is not a candidate - a prefix ending there is invalid by
/// construction. Without this the sole marker can sit on a six-token status
/// line at the end of the system array, making the whole prompt uncacheable.
///
/// **Several markers cost nothing extra and find the longest match.** The API
/// takes up to four and reads back the longest stored prefix that still
/// matches, so spreading them is free insurance: if the newest block changed,
/// an earlier marker still hits. Spending one marker of four, which is what this
/// did before, threw that away. The *last* candidates are kept rather than an
/// even spread, because the longest prefix is the most valuable and the ones
/// just behind it are the fallbacks that matter - a region of twenty chunks
/// whose tail moves wants markers near the tail, not near the head.
///
/// Volatility comes from the blueprint and the hint from the region's kind, and
/// a candidate needs both to agree: the blueprint knows whether an author
/// rewrites a region, and the runtime knows that it clears a `Temporary` one
/// whatever the blueprint says.
#[cfg(any(feature = "anthropic", feature = "bedrock", feature = "openrouter"))]
pub(crate) fn system_cache_breakpoints(
    blocks: &[crate::provider::SystemBlock],
    budget: usize,
) -> Vec<usize> {
    if budget == 0 {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let mut prefix_tokens = 0usize;
    // The deepest index whose *entire* prefix holds still, which is the only
    // kind of marker guaranteed to be readable next turn. Tracked separately
    // because the candidate test below asks only whether a block itself holds
    // still, and a prefix is all-or-nothing: one block that moves invalidates
    // every marker behind it.
    let mut stable_prefix_end: Option<usize> = None;
    let mut prefix_holds = true;
    for (index, block) in blocks.iter().enumerate() {
        prefix_tokens = prefix_tokens.saturating_add(leviath_core::estimate_tokens(&block.text));
        let holds_still = block.volatility != leviath_core::Volatility::Rewritten
            && block.cache_hint != leviath_core::CacheHint::Never;
        if holds_still && prefix_tokens >= MIN_CACHEABLE_TOKENS {
            candidates.push(index);
        }
        // `Grows` counts as movement here even though it only appends: the
        // bytes still differ from last request, so a prefix ending at or
        // behind it cannot match.
        if block.volatility != leviath_core::Volatility::Stable
            || block.cache_hint == leviath_core::CacheHint::Never
        {
            prefix_holds = false;
        }
        if prefix_holds && prefix_tokens >= MIN_CACHEABLE_TOKENS {
            stable_prefix_end = Some(index);
        }
    }

    // The reliable marker first. Without it every marker could sit on content
    // that changes: assembly sorts `stable` ahead of `grows`, the candidate
    // test admits `grows`, and keeping the *last* candidates then picked
    // exactly the regions that move. A measured research-agent block list put
    // both markers on `sources_index` and `raw_findings` - appended to on
    // almost every turn - and left the two genuinely stable blocks unmarked,
    // so each write was invalidated before it could be read.
    let mut chosen = Vec::new();
    if let Some(floor) = stable_prefix_end {
        chosen.push(floor);
    }
    // Then the deepest candidates, which pay on a turn where nothing behind
    // them moved. Anthropic reads back the longest stored prefix that still
    // matches, so these can only add to what the floor already guarantees.
    for &candidate in candidates.iter().rev() {
        if chosen.len() >= budget {
            break;
        }
        if !chosen.contains(&candidate) {
            chosen.push(candidate);
        }
    }
    chosen.sort_unstable();
    chosen
}

/// Always log the serialized request size at debug, and - when `dir` is
/// `Some` - write the full JSON body to `<dir>/anthropic-req-<unix_nanos>.json`.
///
/// Diagnostic for comparing request bodies: it lets us see exactly how a
/// request that stalls (e.g. one after a batch read, with file-tracked content
/// injected into the system prompt) differs from the small requests that
/// succeed - size, structure, and content - without a special build. Enable by
/// setting `LEVIATH_DUMP_REQUEST_DIR`.
#[cfg(feature = "anthropic")]
fn dump_request(body: &serde_json::Value, dir: Option<&str>) {
    let bytes = serde_json::to_vec(body).map(|v| v.len()).unwrap_or(0);
    tracing::debug!(request_bytes = bytes, "anthropic request body");

    let Some(dir) = dir else { return };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::path::Path::new(dir).join(format!("anthropic-req-{nanos}.json"));
    // The dump is the whole system prompt, transcript and tool results - file
    // contents and `env_var` output included. Written at the process umask,
    // into a directory created the same way, pointing this at `/tmp` on a
    // shared host would hand every local account the conversation, so both are
    // owner-only.
    let dir_path = std::path::Path::new(dir);
    // `body` is an already-built `serde_json::Value`, which is infallibly
    // serializable (no NaN/Inf numbers, keys always strings) - `to_string_pretty`
    // only fails on a custom `Serialize` impl that errors, which a `Value` never
    // has. So there is no reachable error arm; `.expect` documents that.
    let pretty = serde_json::to_string_pretty(body)
        .expect("infallible: a serde_json::Value always serializes");
    // Not a fallback to the umask: a dump that cannot be made private is a
    // dump that must not be written, so the directory, its mode and the
    // file itself are one chain with one refusal.
    let written = leviath_sys::create_private_dir_all(dir_path)
        .and_then(|()| leviath_sys::secure_dir_perms(dir_path))
        .and_then(|()| leviath_sys::write_private(&path, pretty.as_bytes()));
    match written {
        Ok(()) => {
            tracing::info!(request_bytes = bytes, path = %path.display(), "dumped anthropic request body");
        }
        Err(e) => {
            tracing::warn!(error = %e, dir, "not dumping the request: it could not be written privately");
        }
    }
}

/// Cache TTL for Anthropic prompt caching.
///
/// Settable as `[providers] anthropic_cache_ttl`. Staged agents routinely take
/// longer than five minutes between reuses of the same prefix - a compute
/// stage running scripts is the normal case - so a 5-minute cache written at
/// the start of a run is often cold by the time a later stage could reuse it;
/// the 1-hour one is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CacheTtl {
    /// 5-minute ephemeral cache (default, no extra cost).
    #[default]
    #[serde(rename = "5m")]
    Ephemeral5m,
    /// 1-hour extended cache. Costs more to write and needs a beta header,
    /// which is sent automatically when this is selected.
    #[serde(rename = "1h")]
    Ephemeral1h,
}

/// Anthropic's own endpoint, which the published prices are for.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com/v1";

/// Anthropic Claude provider.
#[cfg(feature = "anthropic")]
pub struct AnthropicProvider {
    /// HTTP client
    client: reqwest::Client,

    /// API key
    api_key: String,

    /// API base URL
    base_url: String,
    /// Whether the published price table applies: true while the provider
    /// talks to Anthropic's own endpoint.
    list_priced: bool,

    /// Rate limiter
    rate_limiter: Option<RateLimiter>,

    /// Per-model capability overrides
    capability_overrides: HashMap<String, ModelCapabilityOverride>,

    /// Cache TTL for prompt caching breakpoints.
    cache_ttl: CacheTtl,

    /// The operator's extra headers, sent after the provider's own on every
    /// request to `base_url`: a gateway's token, a tenant tag.
    extra_headers: Vec<(String, String)>,

    /// What `GET /v1/models` said, filled by [`Provider::prime_capabilities`].
    ///
    /// Empty until primed, and empty for good if the endpoint could not be
    /// reached, in which case the compiled table answers everything.
    learned: LearnedModels,
}

/// What [`MODELS`] says about `model`, for a caller with no provider in hand.
pub(crate) fn table_capabilities(model: &str) -> ModelCapabilities {
    crate::capabilities::lookup(MODELS, model, ModelCapabilities::default())
}

/// The models this build names when the listing cannot be read: the current
/// line-up, as `(id, display name)`.
pub(crate) const CATALOG: &[(&str, &str)] = &[
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("claude-opus-5", "Claude Opus 5"),
    ("claude-sonnet-5", "Claude Sonnet 5"),
    ("claude-fable-5", "Claude Fable 5"),
    ("claude-opus-4-8", "Claude Opus 4.8"),
    ("claude-opus-4-7", "Claude Opus 4.7"),
    ("claude-opus-4-6", "Claude Opus 4.6"),
    ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
    ("claude-haiku-4-5-20251001", "Claude Haiku 4.5"),
];

/// What this build knows about Anthropic's models, most specific first.
///
/// The generic Claude 4.x row at the bottom catches older snapshots; it
/// must stay below `claude-opus-4-8` and friends, which it would otherwise
/// swallow with the wrong output limit.
pub(crate) const MODELS: &[Row] = &[
    // Opus 5 and 5.5: top-tier, 1M context, 128K output, no temperature.
    Row {
        matches: &[Match::Contains("claude-opus-5")],
        temperature: false,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Sonnet 5 and 5.5: 1M context, 128K output, no temperature.
    Row {
        matches: &[Match::Contains("claude-sonnet-5")],
        temperature: false,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Haiku 5.5: 1M context, 128K output, no temperature (OpenRouter lists no
    // `temperature` parameter for it and LiteLLM marks sampling unsupported).
    Row {
        matches: &[Match::Contains("claude-haiku-5")],
        temperature: false,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Fable 5 / Mythos: top-tier, 1M context, 128K output, no temperature.
    Row {
        matches: &[
            Match::Contains("claude-fable-5"),
            Match::Contains("claude-mythos-5"),
            Match::Contains("claude-mythos-preview"),
        ],
        temperature: false,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Opus 4.8 / 4.7: 1M context, 128K output, no temperature.
    Row {
        matches: &[
            Match::Contains("claude-opus-4-8"),
            Match::Contains("claude-opus-4-7"),
        ],
        temperature: false,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Opus 4.6 and Sonnet 4.6: 1M context, 128K output, temperature supported.
    Row {
        matches: &[
            Match::Contains("claude-opus-4-6"),
            Match::Contains("claude-sonnet-4-6"),
        ],
        temperature: true,
        tools: true,
        context: 1_000_000,
        output: 128_000,
    },
    // Haiku 4.5: 200K context, 64K output, temperature supported.
    Row {
        matches: &[Match::Contains("claude-haiku-4-5")],
        temperature: true,
        tools: true,
        context: 200_000,
        output: 64_000,
    },
    // Opus 4.5 and Sonnet 4.5: 200K context, 64K output.
    Row {
        matches: &[
            Match::Contains("claude-opus-4-5"),
            Match::Contains("claude-sonnet-4-5"),
        ],
        temperature: false,
        tools: true,
        context: 200_000,
        output: 64_000,
    },
    // Generic Claude 4.x fallback (older snapshots), all 200K models.
    Row {
        matches: &[
            Match::Contains("claude-opus-4"),
            Match::Contains("claude-sonnet-4"),
            Match::Contains("claude-haiku-4"),
        ],
        temperature: false,
        tools: true,
        context: 200_000,
        output: 32_768,
    },
];

#[cfg(feature = "anthropic")]
impl AnthropicProvider {
    /// Create a new Anthropic provider.
    pub fn new(client: reqwest::Client, api_key: String) -> Self {
        Self {
            client,
            api_key,
            base_url: DEFAULT_BASE_URL.to_string(),
            list_priced: true,
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
        }
    }

    /// Create a new Anthropic provider with per-model capability overrides.
    pub fn with_overrides(
        client: reqwest::Client,
        api_key: String,
        overrides: HashMap<String, ModelCapabilityOverride>,
        rate_limit: Option<&crate::provider::RateLimitConfig>,
    ) -> Self {
        Self {
            client,
            api_key,
            base_url: DEFAULT_BASE_URL.to_string(),
            list_priced: true,
            rate_limiter: rate_limit.map(crate::rate_limit::RateLimiter::new),
            capability_overrides: overrides,
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
        }
    }

    /// Return built-in capabilities for a model based on its name pattern.
    fn builtin_capabilities(&self, model: &str) -> ModelCapabilities {
        table_capabilities(model)
    }

    /// Extra headers on every request to the host, after the provider's own:
    /// what a gateway named in `with_base_url` wants of its own.
    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        self.extra_headers = headers;
        self
    }

    /// Point this provider at a different host.
    ///
    /// An enterprise gateway or self-hosted proxy speaks the same API on a
    /// different origin, and every part of that was already here - the struct
    /// holds a `base_url`, and the constructors honour one - except a way for
    /// configuration to reach the constructor the registry actually calls.
    /// a `base_url` constructor would drop the capability overrides;
    /// `with_overrides` does the reverse, and the registry needs the overrides,
    /// so the URL was the half that got lost.
    ///
    /// A builder rather than a fifth constructor parameter, following
    /// `with_cache_ttl`: one field that four providers each gained does not
    /// need to widen three constructors apiece.
    ///
    /// `None` keeps the built-in default, so a config that says nothing is
    /// byte-for-byte the request it was before.
    pub fn with_base_url(mut self, base_url: Option<String>) -> Self {
        if let Some(url) = base_url {
            // Anthropic's list prices are for Anthropic's own endpoint. What
            // any other host charges is its own business.
            self.list_priced = url.trim_end_matches('/') == DEFAULT_BASE_URL;
            self.base_url = url;
        }
        self
    }

    /// Return the `cache_control` JSON value for the configured TTL.
    /// Select the prompt-cache TTL.
    ///
    /// A builder rather than another constructor parameter: this is the only
    /// provider with the setting, and the alternative grows the signature of
    /// all three of its constructors for one field.
    pub fn with_cache_ttl(mut self, ttl: CacheTtl) -> Self {
        self.cache_ttl = ttl;
        self
    }

    fn cache_control_value(&self) -> serde_json::Value {
        match self.cache_ttl {
            CacheTtl::Ephemeral5m => serde_json::json!({ "type": "ephemeral" }),
            CacheTtl::Ephemeral1h => serde_json::json!({ "type": "ephemeral", "ttl": "1h" }),
        }
    }

    /// The headers every Anthropic request carries.
    ///
    /// The one source of truth for the set: every call, the count included,
    /// hands it to the shared `send_chat_request` as pairs. Keeping copies is
    /// how the debug-http log drifted - it hardcoded three headers and silently
    /// omitted `anthropic-beta`, so under `--features debug-http` a 1h-cache
    /// request logged something the wire never carried.
    fn header_pairs(&self) -> Vec<(&str, String)> {
        let mut headers = vec![
            ("x-api-key", self.api_key.clone()),
            ("anthropic-version", "2023-06-01".to_string()),
            ("content-type", "application/json".to_string()),
        ];
        if self.cache_ttl == CacheTtl::Ephemeral1h {
            headers.push((
                "anthropic-beta",
                "extended-cache-ttl-2025-04-11".to_string(),
            ));
        }
        crate::provider::with_extra_header_pairs(headers, &self.extra_headers)
    }

    /// Call Anthropic's exact `/messages/count_tokens` endpoint for `text`.
    ///
    /// Wraps the text as a single user message (the endpoint counts structured
    /// message input). Returns the reported `input_tokens`, or an error the
    /// caller turns into a heuristic fallback.
    ///
    /// Over the pooled side-call client rather than the inference client: the
    /// window guard makes this call before every request large enough to be
    /// worth measuring, and a fresh TLS handshake per count was most of what it
    /// cost. Through the rate limiter like `infer`, because the endpoint is
    /// billed against the same request quota - a run near its quota was being
    /// pushed over it by its own guard. The 429 handling in `send_chat_request`
    /// then backs the limiter off the same way an inference refusal does.
    async fn count_tokens_remote(&self, text: &str, model: &str) -> Result<usize> {
        let url = format!("{}/messages/count_tokens", self.base_url);
        let body = serde_json::json!({
            "model": model,
            "messages": [{ "role": "user", "content": text }],
        });
        let response = crate::openai_compat::send_chat_request(
            crate::provider::side_call_client(),
            "anthropic",
            &url,
            &self.header_pairs(),
            &body,
            self.rate_limiter.as_ref(),
            Some(crate::provider::SIDE_CALL_TIMEOUT_SECS),
        )
        .await?;
        let value: serde_json::Value = crate::provider::decode_json(response).await?;
        value
            .get("input_tokens")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .ok_or_else(|| {
                ProviderError::InvalidResponse("count_tokens missing input_tokens".to_string())
            })
    }

    /// Build the request body for the Anthropic API.
    fn build_request_body(&self, request: &InferenceRequest) -> serde_json::Value {
        // A message's content as the API takes it: a string for plain text,
        // else the blocks, with each stored part written as Anthropic's own
        // `image` or `document` block and every other block as it serialises.
        fn anthropic_content(content: &crate::MessageContent) -> serde_json::Value {
            match content {
                crate::MessageContent::Text(text) => serde_json::Value::String(text.clone()),
                crate::MessageContent::Blocks(blocks) => serde_json::Value::Array(
                    blocks
                        .iter()
                        .map(|block| {
                            crate::mime::anthropic_block(block).unwrap_or_else(|| {
                                serde_json::to_value(block).unwrap_or(serde_json::Value::Null)
                            })
                        })
                        .collect(),
                ),
            }
        }
        // Anthropic allows at most 4 `cache_control` blocks per request, counted
        // across BOTH system blocks and message content. System blocks get first
        // claim on that budget (they're the most stable, most valuable prefix to
        // cache); messages get whatever remains.
        const MAX_BREAKPOINTS: usize = 4;

        // Consolidate system-block cache breakpoints so a blueprint with many
        // pinned/cached regions stays within the limit: one
        // `cache_control` per contiguous run of same-hint cacheable blocks,
        // capped at the total budget.
        let system_breakpoints: std::collections::HashSet<usize> =
            system_cache_breakpoints(&request.system, MAX_SYSTEM_BREAKPOINTS)
                .into_iter()
                .collect();

        // Build system blocks from request.system, annotating only the chosen
        // breakpoint indices with cache_control.
        let system_parts: Vec<serde_json::Value> = request
            .system
            .iter()
            .enumerate()
            .map(|(i, block)| {
                let mut obj = serde_json::json!({
                    "type": "text",
                    "text": block.text,
                });
                if system_breakpoints.contains(&i) {
                    obj["cache_control"] = self.cache_control_value();
                }
                obj
            })
            .collect();

        // Build conversation messages
        let mut messages: Vec<serde_json::Value> = Vec::new();

        // Messages get whatever the system blocks did not claim, and this layer
        // decides where they go.
        //
        // The assembler decides *whether* the conversation may be cached at all,
        // because it is the half that knows what changed - it withholds its flag
        // when the system prefix moved, since a marker in the messages sits
        // behind every system block and could not be read back. This layer then
        // decides *where*, because the placement rule is Anthropic's: a stride
        // in content blocks, bounded by how far its lookup will search.
        let messages_may_cache = request.messages.iter().any(|m| m.cache_breakpoint);
        let message_breakpoint_budget = MAX_BREAKPOINTS - system_breakpoints.len();
        let message_breakpoints: std::collections::HashSet<usize> = match messages_may_cache {
            true => {
                let block_counts: Vec<usize> = request
                    .messages
                    .iter()
                    .map(|m| match &m.content {
                        crate::MessageContent::Blocks(blocks) => blocks.len().max(1),
                        crate::MessageContent::Text(_) => 1,
                    })
                    .collect();
                message_cache_breakpoints(&block_counts, message_breakpoint_budget)
                    .into_iter()
                    .collect()
            }
            false => std::collections::HashSet::new(),
        };

        for (index, msg) in request.messages.iter().enumerate() {
            if message_breakpoints.contains(&index) {
                // Wrap content with cache_control
                match &msg.content {
                    crate::MessageContent::Text(text) => {
                        let mut block = serde_json::json!({
                            "type": "text",
                            "text": text,
                        });
                        block["cache_control"] = self.cache_control_value();
                        messages.push(serde_json::json!({
                            "role": msg.role,
                            "content": [block],
                        }));
                    }
                    crate::MessageContent::Blocks(_) => {
                        // The marker goes on the last content block. The API
                        // takes `cache_control` there, and in an agent run
                        // nearly every message is a tool turn - so serializing
                        // these "normally" spent a breakpoint from a budget of
                        // four and wrote nothing, leaving the tail uncached.
                        // The breakpoint is chosen by index
                        // (`assemble_with_meta`), so it lands here most of the
                        // time.
                        let mut message = serde_json::json!({
                            "role": msg.role,
                            "content": anthropic_content(&msg.content),
                        });
                        // Nothing to mark leaves the message unannotated; it
                        // is still sent.
                        if let Some(last) = message["content"]
                            .as_array_mut()
                            .and_then(|blocks| blocks.last_mut())
                        {
                            last["cache_control"] = self.cache_control_value();
                        }
                        messages.push(message);
                    }
                }
            } else {
                messages.push(serde_json::json!({
                    "role": msg.role,
                    "content": anthropic_content(&msg.content),
                }));
            }
        }

        let caps = self.capabilities(&request.model);

        let mut body = if caps.supports_temperature {
            serde_json::json!({
                "model": request.model,
                "max_tokens": request.max_tokens,
                "temperature": crate::provider::json_number(request.temperature),
                "messages": messages,
            })
        } else {
            serde_json::json!({
                "model": request.model,
                "max_tokens": request.max_tokens,
                "messages": messages,
            })
        };

        // Add system blocks as top-level field. Use the plain-string form only
        // for a single *uncached* block; anything carrying cache_control must
        // stay in the array form or the annotation would be dropped.
        if system_parts.len() == 1 && system_breakpoints.is_empty() {
            body["system"] = system_parts[0]["text"].clone();
        } else if !system_parts.is_empty() {
            body["system"] = serde_json::Value::Array(system_parts);
        }

        // Add tools if present
        if !request.tools.is_empty() {
            let tools: Vec<serde_json::Value> = request
                .tools
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters,
                    })
                })
                .collect();
            body["tools"] = serde_json::Value::Array(tools);
        }

        // Pass through extra model parameters (top_p, top_k, stop_sequences, …).
        crate::openai_compat::merge_extra_params(
            body.as_object_mut()
                .expect("an Anthropic request body is always a JSON object"),
            &request.extra,
        );
        body
    }

    /// Parse a stop reason string into a FinishReason.
    fn parse_stop_reason(reason: &str) -> FinishReason {
        match reason {
            "end_turn" => FinishReason::Complete,
            "tool_use" => FinishReason::ToolCall,
            "max_tokens" => FinishReason::TokenLimit,
            "stop_sequence" => FinishReason::Stop,
            other => {
                tracing::debug!(reason = other, "unrecognised stop_reason from Anthropic");
                FinishReason::Unknown(other.to_string())
            }
        }
    }

    /// Parse the API response body.
    fn parse_response(&self, body: &serde_json::Value) -> Result<InferenceResponse> {
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        // The thinking blocks' text, as a stream shows it while it is written.
        let mut thinking = String::new();

        if let Some(content_blocks) = body.get("content").and_then(|c| c.as_array()) {
            for block in content_blocks {
                match block.get("type").and_then(|t| t.as_str()) {
                    Some("thinking") => {
                        thinking
                            .push_str(block.get("thinking").and_then(|t| t.as_str()).unwrap_or(""));
                    }
                    // Opaque by design: there is no text in it to show.
                    Some("redacted_thinking") => {}
                    Some("text") => match block.get("text").and_then(|t| t.as_str()) {
                        Some(text) => content.push_str(text),
                        None => {
                            tracing::warn!("a text block from Anthropic carries no text; skipped")
                        }
                    },
                    Some("tool_use") => {
                        let id = crate::provider::tool_call_id(
                            block.get("id").and_then(|v| v.as_str()),
                            "anthropic_call",
                        );
                        let name = crate::provider::tool_call_name(
                            block.get("name").and_then(|v| v.as_str()),
                            "Anthropic",
                        )?;
                        let arguments = block
                            .get("input")
                            .cloned()
                            .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                        tool_calls.push(ToolCall {
                            id,
                            name,
                            arguments,
                            thought_signature: None,
                        });
                    }
                    // Said out loud rather than dropped: a block this build
                    // does not read (a new kind, or one with no type) is how
                    // an answer goes missing with nothing in the log to say
                    // why.
                    other => tracing::warn!(
                        block_type = other.unwrap_or("(none)"),
                        "unrecognised content block from Anthropic; skipped"
                    ),
                }
            }
        }

        let stop_reason = body
            .get("stop_reason")
            .and_then(|v| v.as_str())
            .unwrap_or("end_turn");

        let mut tokens_used =
            stream::usage_of(body.get("usage").unwrap_or(&serde_json::Value::Null));
        tokens_used.terms.model = body
            .get("model")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        // A reply that parsed is a call Anthropic finished: its usage stands
        // whatever is made of the reply after this.
        crate::call_trace::note_whole_usage(&tokens_used);

        Ok(InferenceResponse {
            reasoning_summary: (!thinking.trim().is_empty()).then_some(thinking),
            content,
            tool_calls,
            tokens_used,
            finish_reason: Self::parse_stop_reason(stop_reason),
            reasoning: None,
            parts: Vec::new(),
            content_is_reasoning: false,
        })
    }
}

#[async_trait]
#[cfg(feature = "anthropic")]
impl Provider for AnthropicProvider {
    async fn infer(&self, request: &InferenceRequest) -> Result<InferenceResponse> {
        tracing::debug!(model = %request.model, "Calling Anthropic API");

        if let Some(limiter) = &self.rate_limiter {
            limiter.acquire().await?;
        }

        let body = self.build_request_body(request);
        maybe_dump_request(&body);
        let url = format!("{}/messages", self.base_url);

        let response = crate::openai_compat::send_chat_request(
            &self.client,
            "anthropic",
            &url,
            &self.header_pairs(),
            &body,
            self.rate_limiter.as_ref(),
            request.request_timeout_secs,
        )
        .await?;

        let response_body: serde_json::Value = crate::provider::decode_json(response).await?;

        let result = self.parse_response(&response_body)?;

        if let Some(limiter) = &self.rate_limiter {
            limiter.record_tokens(result.tokens_used.total_tokens);
        }

        Ok(result)
    }

    async fn infer_stream(
        &self,
        request: &InferenceRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        tracing::debug!(model = %request.model, "Calling Anthropic API (streaming)");

        if let Some(limiter) = &self.rate_limiter {
            limiter.acquire().await?;
        }

        let mut body = self.build_request_body(request);
        body["stream"] = serde_json::Value::Bool(true);
        maybe_dump_request(&body);
        let url = format!("{}/messages", self.base_url);

        let response = crate::openai_compat::send_chat_request(
            &self.client,
            "anthropic",
            &url,
            &self.header_pairs(),
            &body,
            self.rate_limiter.as_ref(),
            request.request_timeout_secs,
        )
        .await?;

        let peer = leviath_net::read_caps::peer_of(&response);
        let byte_stream = response.bytes_stream();
        let stream = anthropic_sse_stream(byte_stream).sent_by(peer);

        Ok(crate::rate_limit::meter_stream(
            self.rate_limiter.as_ref(),
            Box::pin(stream),
        ))
    }

    async fn count_tokens(&self, text: &str, model: &str) -> usize {
        // Through the limiter first, the way `infer` is: the count endpoint
        // spends the same request quota. Then prefer the exact
        // `/messages/count_tokens` endpoint, and fall back to the ~3.5
        // chars/token heuristic on any error (network, non-2xx, parse).
        if let Some(limiter) = &self.rate_limiter {
            // Waits for a slot. `acquire` has no failure today, and this
            // method has no error to carry one anyway: the heuristic below is
            // the fallback for the count, not for the wait.
            limiter
                .acquire()
                .await
                .expect("the rate limiter only waits for capacity; it does not fail");
        }
        match self.count_tokens_remote(text, model).await {
            Ok(n) => n,
            Err(e) => {
                tracing::debug!(
                    error = %e,
                    "Anthropic count_tokens endpoint failed; using heuristic"
                );
                crate::tokenizer::count_tokens(text, model)
            }
        }
    }

    fn max_context_tokens(&self, model: &str) -> usize {
        self.capabilities(model).max_context_tokens
    }

    fn name(&self) -> &str {
        "anthropic"
    }

    fn media_limits(&self, _model: &str) -> crate::files::MediaLimits {
        crate::files::provider_limits("anthropic")
    }

    async fn upload_file(
        &self,
        upload: &crate::files::FileUpload,
    ) -> Result<crate::files::RemoteFile> {
        self.upload(upload, &crate::files::provider_limits("anthropic"))
            .await
    }

    async fn delete_file(&self, file: &crate::files::RemoteFile) -> Result<()> {
        self.delete(file).await
    }

    fn serves_model(&self, model_key: &str) -> Option<String> {
        // Anthropic's models are named `claude-*`. See the note on the Gemini
        // provider for why the capability table is the wrong thing to ask.
        self.lists_model(model_key).or_else(|| {
            model_key
                .starts_with("claude")
                .then(|| model_key.to_string())
        })
    }

    /// The listing once read, this build's catalogue, and the operator's
    /// config.
    fn lists_model(&self, model_key: &str) -> Option<String> {
        (self.learned.contains(model_key)
            || CATALOG.iter().any(|(id, _)| *id == model_key)
            || self.capability_overrides.contains_key(model_key))
        .then(|| model_key.to_string())
    }

    fn pricing(&self, model: &str) -> Option<crate::ModelPricing> {
        // Config first: it is the only source that can know a negotiated rate,
        // and the shipped table is a transcription of a public page that may
        // have moved since this build.
        crate::pricing::rates_for(
            "anthropic",
            model,
            self.capability_overrides
                .get(model)
                .and_then(|o| o.pricing()),
            self.list_priced,
        )
    }

    fn learned_models(&self) -> Option<&crate::learned::LearnedModels> {
        Some(&self.learned)
    }

    /// `output_config.effort`: the levels the listing names for the model
    /// when it named any, else the models the id says take one.
    fn effort_extra(&self, model: &str, effort: leviath_core::Effort) -> serde_json::Value {
        match self.learned.listed(model).and_then(|m| m.reasoning_efforts) {
            Some(levels) => effort.clamp(Some(&levels)).map_or(
                serde_json::Value::Null,
                |level| serde_json::json!({ "output_config": { "effort": level } }),
            ),
            None => crate::effort::claude_effort(model, effort),
        }
    }

    fn capabilities(&self, model: &str) -> ModelCapabilities {
        // Three answers, narrowest first: what the user wrote, what the API
        // says, what this build was compiled with.
        let base = self
            .learned
            .corrected(model, self.builtin_capabilities(model));
        // Merged, not swapped: an entry names only what it corrects.
        match self.capability_overrides.get(model) {
            Some(o) => o.apply_to(base),
            None => base,
        }
    }

    fn mime(&self, model: &str) -> crate::capabilities::ModelMime {
        let base = self
            .learned
            .mime_corrected(model, crate::mime_tables::anthropic(model));
        let mime = match self.capability_overrides.get(model) {
            Some(o) => o.apply_mime(base),
            None => base,
        };
        crate::mime::WireShape::Anthropic.carried(mime)
    }

    /// Every id the listing named, once primed.
    ///
    /// `GET /v1/models` carries chat models only, so unlike OpenAI's there is
    /// nothing to filter out.
    fn served_catalog(&self) -> Option<Vec<String>> {
        self.learned.catalog()
    }

    /// Read `GET /v1/models` into `Self::learned`, every page of it.
    ///
    /// What the listing fills, measured against the live endpoint: the
    /// display name, `created_at`, and both limits (`max_input_tokens`,
    /// `max_tokens`). It carries a `capabilities` object about batching,
    /// citations, thinking and effort, but nothing about temperature, so
    /// that flag stays `None` and the compiled table remains the only source
    /// for which models refuse one. Tools are recorded as taken by every
    /// entry, an assumption grounded in every Anthropic chat model taking
    /// them. There is no retirement date. See `catalog::parse_entry`.
    ///
    /// Paginated: the endpoint answers twenty entries by default and reports
    /// `has_more`, and the listing that read one page silently truncated.
    async fn prime_capabilities(&self) -> Result<()> {
        let learned = self.fetch_catalog().await?;
        let count = learned.len();
        self.learned.replace(learned);
        tracing::debug!(models = count, "learned Anthropic model capabilities");
        Ok(())
    }

    /// The listing, answered from `Self::learned` so it cannot disagree
    /// with what an inference is told about the same model.
    ///
    /// Primes first when nothing has been learned yet, so this is the one
    /// fetch.
    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        if self.learned.is_empty() {
            self.prime_capabilities().await?;
        }
        Ok(self
            .learned
            .to_model_infos("anthropic", |id| self.capabilities(id)))
    }
}

#[cfg(feature = "anthropic")]
impl AnthropicProvider {
    /// Every page of `GET /v1/models`, parsed.
    async fn fetch_catalog(&self) -> Result<HashMap<String, crate::learned::LearnedModel>> {
        let mut learned = HashMap::new();
        let mut after_id: Option<String> = None;
        loop {
            let mut url = format!("{}/models?limit={}", self.base_url, catalog::PAGE_LIMIT);
            if let Some(after) = &after_id {
                url.push_str("&after_id=");
                url.push_str(after);
            }
            let body = self.fetch_models_page(url).await?;
            let data = body.get("data").and_then(|d| d.as_array()).ok_or_else(|| {
                ProviderError::RequestFailed("missing 'data' field in /models response".to_string())
                    .after_send()
            })?;
            learned.extend(data.iter().filter_map(catalog::parse_entry));
            match catalog::next_page(&body) {
                Some(last_id) => after_id = Some(last_id),
                None => return Ok(learned),
            }
        }
    }

    /// One page of the listing, as the endpoint answers it.
    async fn fetch_models_page(&self, url: String) -> Result<serde_json::Value> {
        let response = crate::provider::apply_request_timeout(
            crate::provider::with_extra_headers(
                self.client
                    .get(url)
                    .header("x-api-key", &self.api_key)
                    .header("anthropic-version", "2023-06-01"),
                &self.extra_headers,
            ),
            Some(crate::provider::SIDE_CALL_TIMEOUT_SECS),
        )
        .send()
        .await
        .map_err(|e| ProviderError::transport("listing models", &e))?;

        // Shared classification here too. `is_transient` treats
        // `RequestFailed` as retryable, so classifying by status is what keeps
        // a revoked key from looking like a flaky network - the one is only
        // fixable by the operator, the other by waiting.
        let response = crate::provider::check_http_response(response, None).await?;

        // Read through the cap; a body past it is `InvalidResponse` like any
        // other provider's. A listing that arrived and does not parse keeps
        // the classification it always had here (a transport failure, so the
        // caller retries it) rather than picking up `decode_json`'s: this
        // change is about the size of the read, not what a bad listing means.
        let bytes = leviath_net::read_caps::read_body_capped(
            response,
            leviath_net::read_caps::JSON_BODY_CAP,
        )
        .await
        .map_err(ProviderError::from)?;
        serde_json::from_slice(&bytes).map_err(|e| {
            ProviderError::labelled(
                crate::failure::FailureKind::ConnectionDropped,
                "reaching the provider",
                &e.to_string(),
            )
            .after_send()
        })
    }
}

#[cfg(feature = "anthropic")]
#[cfg(test)]
mod mime_tests;

#[cfg(feature = "anthropic")]
#[cfg(test)]
mod tests {
    // The SSE parser lives in `stream`, and its tests stayed here beside the
    // request-building ones they share fixtures with.
    use super::stream::{anthropic_sse_stream, parse_sse_event, stream_error};

    /// Config beats the shipped table, and an unconfigured model still gets the
    /// published rate rather than falling to unpriced.
    #[test]
    fn pricing_prefers_config_then_the_published_table() {
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(
            "claude-opus-5".to_string(),
            crate::ModelCapabilityOverride {
                input_per_mtok: Some(1.0),
                output_per_mtok: Some(2.0),
                ..Default::default()
            },
        );
        let provider = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
            overrides,
            None,
        );
        assert!(provider.learned_models().is_some());

        // Configured: the operator's number, not the table's.
        let configured = provider.pricing("claude-opus-5").expect("configured");
        assert_eq!(configured.input_per_mtok, 1.0);
        assert_eq!(configured.output_per_mtok, 2.0);

        // Not configured: the published rate, with Anthropic's own price for
        // a cache write made to last an hour, twice the input rate.
        let listed =
            crate::pricing::published_rates("anthropic", "claude-sonnet-5").expect("in the table");
        let priced = provider.pricing("claude-sonnet-5").expect("priced");
        assert_eq!(priced.input_per_mtok, listed.input_per_mtok);
        assert_eq!(priced.output_per_mtok, listed.output_per_mtok);
        assert_eq!(
            priced.cache_write_1h_per_mtok,
            Some(2.0 * listed.input_per_mtok)
        );

        // Pointed at another host, the list price is not that host's: only a
        // declared rate prices a call there.
        let elsewhere = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        )
        .with_base_url(Some("https://proxy.example.com/v1".to_string()));
        assert_eq!(elsewhere.pricing("claude-sonnet-5"), None);
        // Named as itself, Anthropic's endpoint keeps its prices.
        let named = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        )
        .with_base_url(Some(DEFAULT_BASE_URL.to_string()));
        assert!(named.pricing("claude-sonnet-5").is_some());

        // Neither: unpriced, so the run reports its cost unavailable.
        assert_eq!(provider.pricing("no-such-model-9"), None);
    }
    use super::*;
    use crate::TokenUsage;
    use crate::provider::LimitsSource;

    // ─── A breakpoint on a tool turn is not thrown away ─────────────────────

    /// The body this provider would send, with a breakpoint on `flagged`.
    fn body_with_breakpoint_on(content: crate::MessageContent) -> serde_json::Value {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "assistant".to_string(),
                content,
                cache_breakpoint: true,
                reasoning: None,
            }],
            model: "claude-sonnet-5".to_string(),
            max_tokens: 100,
            temperature: 0.0,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };
        provider.build_request_body(&request)
    }

    /// A marker has to have a prefix that holds still, not merely a block that
    /// does.
    ///
    /// Assembly sorts `stable` ahead of `grows`, the candidate test admitted
    /// `grows`, and keeping the last candidates then chose exactly the regions
    /// that move. On a real research-agent block list both markers landed on
    /// `sources_index` and `raw_findings` - appended to on nearly every turn -
    /// while `query` and `format` went unmarked, so every write was invalid
    /// before it could be read.
    #[test]
    fn a_marker_lands_on_the_prefix_that_holds_still() {
        use leviath_core::{CacheHint, Volatility};
        let block = |name: &str, v: Volatility, h: CacheHint| crate::provider::SystemBlock {
            // ~1250 tokens each, so a single block clears MIN_CACHEABLE_TOKENS
            // and the token floor is never what decides this test.
            text: "x ".repeat(2500),
            cache_hint: h,
            region: name.to_string(),
            volatility: v,
        };
        // The order assembly produces: stable, then grows, then rewritten.
        let blocks = vec![
            block("query", Volatility::Stable, CacheHint::Always),
            block("format", Volatility::Stable, CacheHint::Always),
            block("sources_index", Volatility::Grows, CacheHint::Always),
            block("raw_findings", Volatility::Grows, CacheHint::UntilChanged),
            block("conversation", Volatility::Rewritten, CacheHint::Never),
        ];

        let picked = system_cache_breakpoints(&blocks, MAX_SYSTEM_BREAKPOINTS);
        let names: Vec<&str> = picked.iter().map(|i| blocks[*i].region.as_str()).collect();

        assert!(
            names.contains(&"format"),
            "the deepest all-stable prefix ends at `format`, and something has \
             to mark it or nothing is reliably cacheable: {names:?}"
        );
        assert!(
            !picked.is_empty() && picked.len() <= MAX_SYSTEM_BREAKPOINTS,
            "within budget: {names:?}"
        );
        // The remaining marker may go deeper - a turn that appended nothing
        // still reads it back - but never at the cost of the reliable one.
        assert!(
            !names.contains(&"conversation"),
            "a block cleared every iteration is never a marker: {names:?}"
        );

        // Assembly's split of the changing tier is a hint this choice does
        // not read: retagging the newest block moves no marker. That is why
        // holding assembly to two system runs costs nothing here.
        let mut split = blocks.clone();
        split[3].cache_hint = CacheHint::RecentlyChanged;
        assert_eq!(
            system_cache_breakpoints(&split, MAX_SYSTEM_BREAKPOINTS),
            picked
        );
        assert_eq!(
            MAX_SYSTEM_BREAKPOINTS,
            leviath_core::context::MAX_SYSTEM_CACHE_RUNS
        );
    }

    #[test]
    fn a_breakpoint_on_a_tool_turn_reaches_the_wire() {
        // In an agent run nearly every message is a tool turn, and the
        // breakpoint is chosen by index, so this is where it usually lands.
        // Decrementing a budget of four and writing nothing is the failure.
        let content = crate::MessageContent::Blocks(vec![
            crate::provider::ContentBlock::Text {
                text: "thinking".to_string(),
            },
            crate::provider::ContentBlock::ToolUse {
                id: "t1".to_string(),
                name: "read_file".to_string(),
                input: serde_json::json!({"path": "x"}),
                thought_signature: None,
            },
        ]);
        let body = body_with_breakpoint_on(content);
        let blocks = body["messages"][0]["content"]
            .as_array()
            .expect("blocks serialize as an array");
        assert!(
            blocks
                .last()
                .is_some_and(|b| b.get("cache_control").is_some()),
            "the marker belongs on the last block: {blocks:?}"
        );
        // And on exactly one block, or the budget is spent several times over.
        let marked = blocks
            .iter()
            .filter(|b| b.get("cache_control").is_some())
            .count();
        assert_eq!(marked, 1, "{blocks:?}");
    }

    #[test]
    fn a_breakpoint_on_a_text_turn_still_reaches_the_wire() {
        let body = body_with_breakpoint_on(crate::MessageContent::Text("hi".to_string()));
        assert!(
            body["messages"][0]["content"][0]
                .get("cache_control")
                .is_some(),
            "{body}"
        );
    }

    /// A flagged message with no blocks at all hands its budget back rather
    /// than spending it on nothing.
    #[test]
    fn an_empty_block_list_does_not_spend_the_budget() {
        let body = body_with_breakpoint_on(crate::MessageContent::Blocks(vec![]));
        let blocks = body["messages"][0]["content"].as_array().expect("array");
        assert!(blocks.is_empty());
    }

    // ─── The 1-hour TTL is reachable ────────────────────────────────────────

    #[test]
    fn the_default_ttl_is_five_minutes_and_sends_no_beta_header() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        );
        assert_eq!(
            provider.cache_control_value(),
            serde_json::json!({"type": "ephemeral"})
        );
        assert!(
            !provider
                .header_pairs()
                .iter()
                .any(|(_, v)| v.contains("extended-cache-ttl")),
            "the beta header is for the extended TTL only"
        );
    }

    #[test]
    fn selecting_the_hour_ttl_marks_it_and_sends_the_beta_header() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        )
        .with_cache_ttl(CacheTtl::Ephemeral1h);
        assert_eq!(
            provider.cache_control_value(),
            serde_json::json!({"type": "ephemeral", "ttl": "1h"})
        );
        assert!(
            provider
                .header_pairs()
                .iter()
                .any(|(_, v)| v.contains("extended-cache-ttl")),
            "the extended TTL needs its beta header or the API ignores it"
        );
    }

    #[test]
    fn the_ttl_spellings_are_the_ones_the_config_accepts() {
        assert_eq!(
            serde_json::from_str::<CacheTtl>("\"1h\"").unwrap(),
            CacheTtl::Ephemeral1h
        );
        assert_eq!(
            serde_json::from_str::<CacheTtl>("\"5m\"").unwrap(),
            CacheTtl::Ephemeral5m
        );
        assert!(serde_json::from_str::<CacheTtl>("\"2h\"").is_err());
    }
    use crate::test_support::always_on_tracing_guard;
    use leviath_testkit::{
        spawn_mock_server,
        spawn_mock_server_truncated_body as spawn_mock_server_truncated_error_body,
        spawn_mock_server_with_headers,
    };

    #[test]
    fn test_provider_creation() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        assert_eq!(provider.name(), "anthropic");
    }

    #[test]
    fn dump_request_none_is_noop() {
        // No dir → only the debug size log runs; must not panic or write.
        dump_request(&serde_json::json!({"model": "x", "messages": []}), None);
    }

    #[test]
    fn dump_request_writes_body_when_dir_set() {
        // Active subscriber so the `info!` on the successful-write path fully
        // evaluates its argument expressions (otherwise the disabled macro
        // short-circuits and llvm-cov reads that line's arg region as uncovered).
        let _guard = always_on_tracing_guard();
        let dir = std::env::temp_dir().join(format!(
            "leviath-dumptest-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let body = serde_json::json!({"model": "claude-sonnet-5", "marker": "unique-body-42"});
        dump_request(&body, Some(dir.to_str().unwrap()));

        let files: Vec<_> = std::fs::read_dir(&dir)
            .expect("dump dir should exist")
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(files.len(), 1, "exactly one dump file expected");
        let contents = std::fs::read_to_string(files[0].path()).unwrap();
        assert!(
            contents.contains("unique-body-42"),
            "dump must contain the body"
        );
        assert!(contents.contains("claude-sonnet-5"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A path that cannot become a private directory (here, an existing
    /// file) means no dump at all, not a dump at the umask.
    #[test]
    fn dump_request_refuses_a_directory_it_cannot_make_private() {
        let dir =
            std::env::temp_dir().join(format!("leviath-dumptest-file-{}", std::process::id()));
        std::fs::write(&dir, b"not a directory").unwrap();
        let _guard = crate::test_support::always_on_tracing_guard();
        dump_request(
            &serde_json::json!({"model": "x"}),
            Some(dir.to_str().unwrap()),
        );
        assert!(dir.is_file(), "the file must be left alone");
        assert_eq!(std::fs::read(&dir).unwrap(), b"not a directory");
        std::fs::remove_file(&dir).unwrap();
    }

    #[test]
    fn maybe_dump_request_reads_env_without_panicking() {
        // Exercises the env-reading wrapper (dir unset in the test env → noop).
        maybe_dump_request(&serde_json::json!({"model": "x", "messages": []}));
    }

    #[test]
    fn test_context_limits() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        assert_eq!(provider.max_context_tokens("claude-sonnet-4-6"), 1_000_000);
    }

    #[test]
    fn test_build_request_body() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![crate::SystemBlock {
                text: "You are helpful. ".repeat(400),
                cache_hint: leviath_core::CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            }],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        assert_eq!(body["model"], "claude-sonnet-4-6");
        // A single *cacheable* system block is emitted in array form so its
        // cache_control annotation survives; the plain-string
        // form is reserved for a single uncached block.
        let system = body["system"]
            .as_array()
            .expect("cached system → array form");
        assert_eq!(system.len(), 1);
        assert_eq!(system[0]["text"], "You are helpful. ".repeat(400));
        assert!(system[0].get("cache_control").is_some());
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn test_build_request_body_passes_through_extra_params() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::json!({ "top_p": 0.9, "top_k": 40 }),
            request_timeout_secs: None,
        };
        let body = provider.build_request_body(&request);
        assert_eq!(body["top_p"], serde_json::json!(0.9));
        assert_eq!(body["top_k"], serde_json::json!(40));
    }

    #[test]
    fn test_parse_response() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "text", "text": "Hello!" }
            ],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 10,
                "output_tokens": 5
            }
        });

        let response = provider.parse_response(&body).unwrap();
        assert_eq!(response.content, "Hello!");
        assert_eq!(response.tokens_used.prompt_tokens, 10);
        assert_eq!(response.tokens_used.completion_tokens, 5);
        assert_eq!(response.finish_reason, FinishReason::Complete);
    }

    /// The same call, billed the same way, whichever provider reported it.
    ///
    /// This is the property that was broken and that no test held: Anthropic
    /// reports its three input counts separately while the OpenAI shape folds
    /// two of them into `prompt_tokens`, so identical usage produced different
    /// `TokenUsage` and any cost arithmetic was wrong for one of them. 100
    /// fresh + 80 cached + 4 written must read the same from both.
    #[test]
    fn the_two_provider_shapes_agree_on_identical_usage() {
        let anthropic = serde_json::json!({
            "content": [{"type": "text", "text": "hi"}],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 100,
                "output_tokens": 25,
                "cache_read_input_tokens": 80,
                "cache_creation_input_tokens": 4
            }
        });
        let openai = serde_json::json!({
            "choices": [{
                "message": {"role": "assistant", "content": "hi"},
                "finish_reason": "stop"
            }],
            "usage": {
                // Same call: the OpenAI shape reports the 184 total inclusive
                // of the 80 cached and 4 written.
                "prompt_tokens": 184,
                "completion_tokens": 25,
                "prompt_tokens_details": {"cached_tokens": 80, "cache_write_tokens": 4}
            }
        });

        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let a = provider
            .parse_response(&anthropic)
            .expect("anthropic parses")
            .tokens_used;
        let o = crate::openai_compat::parse_openai_response(&openai)
            .expect("openai parses")
            .tokens_used;

        assert_eq!(a.prompt_tokens, o.prompt_tokens, "fresh input");
        assert_eq!(a.cached_tokens, o.cached_tokens, "cache reads");
        assert_eq!(a.cache_write_tokens, o.cache_write_tokens, "cache writes");
        assert_eq!(a.total_tokens, o.total_tokens, "total");
        assert_eq!(a.prompt_tokens, 100);
        assert_eq!(a.input_tokens(), 184);
        assert_eq!(a.total_tokens, 209);
    }

    /// One provider's private field must not ride shared history into another
    /// provider's request.
    ///
    /// Gemini attaches a `thought_signature` to its tool calls. That call goes
    /// into the conversation, and with per-stage models the next stage may run
    /// on Anthropic - which rejects the unknown key outright:
    ///
    ///     tool_use.thought_signature: Extra inputs are not permitted
    ///
    /// Observed as a Gemini stage followed by an Anthropic one dying on its
    /// first request, with the failing model not the one under test.
    #[test]
    fn a_foreign_thought_signature_never_reaches_anthropic() {
        // As a Gemini turn left it in history.
        let body = body_with_breakpoint_on(crate::MessageContent::Blocks(vec![
            crate::provider::ContentBlock::ToolUse {
                id: "call_1".to_string(),
                name: "read_file".to_string(),
                input: serde_json::json!({"path": "a.md"}),
                thought_signature: Some("gemini-sig".to_string()),
            },
        ]));
        let json = serde_json::to_string(&body).expect("serializes");
        assert!(
            !json.contains("thought_signature"),
            "Anthropic rejects the key outright; it must not be in the body: {json}"
        );
        assert!(json.contains("call_1"), "the tool call itself still goes");
    }

    #[test]
    fn test_parse_response_with_tool_calls() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "text", "text": "Let me search." },
                {
                    "type": "tool_use",
                    "id": "toolu_123",
                    "name": "search",
                    "input": { "query": "rust" }
                }
            ],
            "stop_reason": "tool_use",
            "usage": { "input_tokens": 20, "output_tokens": 15 }
        });

        let response = provider.parse_response(&body).unwrap();
        assert_eq!(response.content, "Let me search.");
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "search");
        assert_eq!(response.finish_reason, FinishReason::ToolCall);
    }

    #[test]
    fn test_builtin_capabilities_opus48() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-opus-4-8");
        assert!(!caps.supports_temperature);
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_opus5() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-opus-5");
        assert!(!caps.supports_temperature);
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_sonnet46() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-sonnet-4-6");
        assert!(caps.supports_temperature);
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_sonnet5() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-sonnet-5");
        assert!(!caps.supports_temperature);
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn the_claude_5_5_line_is_named_and_sized_as_published() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        for (id, name) in [
            ("claude-opus-5-5", "Claude Opus 5.5"),
            ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
            ("claude-haiku-5-5", "Claude Haiku 5.5"),
        ] {
            assert!(CATALOG.contains(&(id, name)), "{id} is in the catalogue");
            let caps = provider.builtin_capabilities(id);
            assert!(!caps.supports_temperature, "{id} takes no temperature");
            assert!(caps.supports_tools, "{id}");
            assert_eq!(caps.max_context_tokens, 1_000_000, "{id}");
            assert_eq!(caps.max_output_tokens, 128_000, "{id}");
        }
    }

    #[test]
    fn test_builtin_capabilities_fable_and_opus46() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        for m in ["claude-fable-5", "claude-mythos-5", "claude-opus-4-6"] {
            let caps = provider.builtin_capabilities(m);
            assert!(caps.supports_streaming);
            assert!(caps.max_context_tokens >= 200_000);
        }
    }

    #[test]
    fn test_builtin_capabilities_haiku45() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-haiku-4-5-20251001");
        assert!(caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 200_000);
        assert_eq!(caps.max_output_tokens, 64_000);
    }

    #[test]
    fn test_builtin_capabilities_fable5() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-fable-5");
        assert!(!caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_sonnet_46() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-sonnet-4-6");
        assert!(caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_capability_overrides() {
        let mut overrides = HashMap::new();
        overrides.insert(
            "claude-sonnet-4-6".to_string(),
            ModelCapabilities {
                supports_temperature: false,
                supports_streaming: true,
                supports_tools: true,
                supports_system_prompt: true,
                max_context_tokens: 1_000_000,
                max_output_tokens: 32_768,
                limits_source: LimitsSource::Builtin,
            }
            .into(),
        );
        let provider = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
            overrides,
            None,
        );
        let caps = provider.capabilities("claude-sonnet-4-6");
        // Override should take precedence over built-in
        assert!(!caps.supports_temperature);
        assert_eq!(caps.max_output_tokens, 32_768);
    }

    #[test]
    fn test_build_request_body_with_cache_breakpoint() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![crate::SystemBlock {
                text: "You are helpful. ".repeat(400),
                cache_hint: leviath_core::CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            }],
            messages: vec![
                crate::provider::Message {
                    role: "user".to_string(),
                    content: "Hello".into(),
                    cache_breakpoint: true,
                    reasoning: None,
                },
                crate::provider::Message {
                    role: "user".to_string(),
                    content: "World".into(),
                    cache_breakpoint: false,
                    reasoning: None,
                },
            ],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let messages = body["messages"].as_array().unwrap();

        // Exactly one message carries the marker, and it serializes in array
        // form so the annotation survives. Which message is the provider's
        // choice - the assembler's flag is permission, not a position - so this
        // asserts the serialization rather than the placement, which
        // `message_cache_breakpoints` covers on its own.
        let marked: Vec<&serde_json::Value> = messages
            .iter()
            .filter(|m| m["content"].is_array())
            .collect();
        assert_eq!(marked.len(), 1);
        assert_eq!(
            marked[0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        // Every other message stays in the plain string form.
        assert_eq!(
            messages.iter().filter(|m| m["content"].is_string()).count(),
            messages.len() - 1
        );
    }

    #[test]
    fn test_build_request_body_max_4_breakpoints() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let mut messages: Vec<crate::provider::Message> = (0..6)
            .map(|i| crate::provider::Message {
                role: "user".to_string(),
                content: format!("Message {}", i).into(),
                cache_breakpoint: true,
                reasoning: None,
            })
            .collect();
        // Add a system message
        messages.insert(
            0,
            crate::provider::Message {
                role: "system".to_string(),
                content: "System".into(),
                cache_breakpoint: false,
                reasoning: None,
            },
        );

        let request = InferenceRequest {
            system: vec![],
            messages,
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let msgs = body["messages"].as_array().unwrap();

        // Count messages that have content blocks with cache_control
        let bp_count = msgs
            .iter()
            .filter(|m| {
                m.get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|block| block.get("cache_control"))
                    .is_some()
            })
            .count();
        // Placement belongs to the provider, so the exact count is whatever
        // its rule yields. What must hold is the hard API limit, and that a
        // permitted conversation is served at all.
        assert!(bp_count >= 1, "a permitted conversation carries a marker");
        assert!(bp_count <= 4, "never more than the API accepts: {bp_count}");
    }

    // ── system-block cache_control budget ─────────────────────────────────────

    /// Blocks carrying only the hints under test, all eligible - these tests
    /// are about how runs are grouped, not about what held still.
    /// Blocks that hold still, carrying only the hints under test. Volatility
    /// defaults to `Rewritten`, which is never a marker candidate, so a fixture
    /// about *placement* has to say otherwise.
    fn blocks_of(hints: &[leviath_core::CacheHint]) -> Vec<crate::provider::SystemBlock> {
        hints
            .iter()
            .map(|h| crate::provider::SystemBlock {
                // Each block clears `MIN_CACHEABLE_TOKENS` on its own, so these
                // tests exercise how runs are grouped rather than the separate
                // rule that refuses a breakpoint on an uncacheably short prefix.
                text: "word ".repeat(1200),
                cache_hint: *h,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            })
            .collect()
    }

    /// Every block that holds still is a candidate, and the budget is spent
    /// rather than hoarded: the API reads back the longest stored prefix that
    /// still matches, so extra markers are free insurance for the case where the
    /// newest block moved.

    #[test]
    fn markers_spread_across_the_blocks_that_hold_still() {
        use leviath_core::CacheHint;
        assert_eq!(
            system_cache_breakpoints(&blocks_of(&[CacheHint::Always; 5]), 3),
            vec![2, 3, 4],
            "the last three, so the longest prefix is covered and two fall back"
        );
    }

    /// The last candidates, not an even spread. A region of many chunks whose
    /// tail moves wants its markers near the tail: an early marker matches a
    /// prefix so short it saves almost nothing.
    #[test]
    fn the_budget_keeps_the_longest_prefixes() {
        use leviath_core::CacheHint;
        assert_eq!(
            system_cache_breakpoints(&blocks_of(&[CacheHint::Always; 8]), 2),
            vec![6, 7]
        );
    }

    /// A block that changes every turn can never be the end of a readable
    /// prefix, so a marker there is a 1.25x write for an entry nothing reads.
    /// The measured case: the sole marker sits past the churn.
    #[test]
    fn a_rewritten_block_is_never_a_candidate() {
        let mut blocks = blocks_of(&[leviath_core::CacheHint::Always; 3]);
        blocks[2].volatility = leviath_core::Volatility::Rewritten;
        assert_eq!(
            system_cache_breakpoints(&blocks, 3),
            vec![0, 1],
            "the markers stop in front of the churn"
        );
    }

    /// The runtime's knowledge wins where it has some: it clears a `Temporary`
    /// region every iteration whatever the blueprint declared.
    #[test]
    fn a_never_hinted_block_is_never_a_candidate() {
        use leviath_core::CacheHint;
        let hints = [CacheHint::Always, CacheHint::Never, CacheHint::Always];
        assert_eq!(
            system_cache_breakpoints(&blocks_of(&hints), 3),
            vec![0, 2],
            "the uncacheable block is skipped, the ones around it are not"
        );
    }

    /// Nothing holds still, so there is nothing worth marking.
    #[test]
    fn system_cache_breakpoints_all_never_is_empty() {
        use leviath_core::CacheHint;
        assert!(system_cache_breakpoints(&blocks_of(&[CacheHint::Never; 3]), 3).is_empty());
    }

    /// A prefix below the provider's floor cannot be stored, so a marker on it
    /// would spend a slot on nothing.
    #[test]
    fn a_prefix_below_the_cacheable_floor_gets_no_marker() {
        let mut blocks = blocks_of(&[leviath_core::CacheHint::Always; 3]);
        for block in &mut blocks {
            block.text = "tiny".to_string();
        }
        assert!(system_cache_breakpoints(&blocks, 3).is_empty());
    }

    #[test]
    fn system_cache_breakpoints_zero_budget_is_empty() {
        use leviath_core::CacheHint;
        assert!(system_cache_breakpoints(&blocks_of(&[CacheHint::Always]), 0).is_empty());
    }

    /// Total `cache_control` annotations across system blocks + message content.
    fn count_cache_control(body: &serde_json::Value) -> usize {
        let mut n = 0;
        if let Some(arr) = body.get("system").and_then(|s| s.as_array()) {
            n += arr
                .iter()
                .filter(|b| b.get("cache_control").is_some())
                .count();
        }
        if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
            for m in msgs {
                if let Some(blocks) = m.get("content").and_then(|c| c.as_array()) {
                    n += blocks
                        .iter()
                        .filter(|b| b.get("cache_control").is_some())
                        .count();
                }
            }
        }
        n
    }

    #[test]
    fn build_request_body_caps_total_cache_control_at_4_with_many_system_regions() {
        use leviath_core::CacheHint;
        // 5 cacheable system regions (architecture/
        // program_flows/plan/task pinned + files hashmap) must consolidate
        // within the 4-block total `cache_control` budget; emitting 5
        // `cache_control` blocks is a hard Anthropic 400.
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let system = vec![
            crate::SystemBlock {
                text: "architecture ".repeat(400),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "program_flows ".repeat(400),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "plan ".repeat(400),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "task ".repeat(400),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "files ".repeat(400),
                cache_hint: CacheHint::UntilChanged,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
        ];
        let request = InferenceRequest {
            system,
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "go".into(),
                cache_breakpoint: true,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let total = count_cache_control(&body);
        assert!(
            total <= 4,
            "must stay within Anthropic's 4-block cache_control limit; got {total}"
        );
        // The system claims its share and no more, leaving one of the four for
        // the messages - where, when the system prefix has not moved, a marker
        // covers everything ahead of it and is worth more than a fourth system
        // marker could be.
        let sys_bp = body["system"]
            .as_array()
            .expect("system must be array form")
            .iter()
            .filter(|b| b.get("cache_control").is_some())
            .count();
        assert_eq!(sys_bp, MAX_SYSTEM_BREAKPOINTS);
    }

    #[test]
    fn build_request_body_system_blocks_take_priority_over_message_breakpoints() {
        use leviath_core::CacheHint;
        // 3 distinct system tiers claim 3 of the 4 breakpoints; the lone message
        // that requests one gets the last slot - and never more than 4 total.
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let system = vec![
            crate::SystemBlock {
                text: "alpha ".repeat(900),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "bravo ".repeat(900),
                cache_hint: CacheHint::UntilChanged,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
            crate::SystemBlock {
                text: "charlie ".repeat(900),
                cache_hint: CacheHint::Always,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            },
        ];
        let messages: Vec<crate::provider::Message> = (0..3)
            .map(|i| crate::provider::Message {
                role: "user".to_string(),
                content: format!("m{i}").into(),
                cache_breakpoint: true,
                reasoning: None,
            })
            .collect();
        let request = InferenceRequest {
            system,
            messages,
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        assert!(count_cache_control(&body) <= 4);
        let sys_bp = body["system"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b.get("cache_control").is_some())
            .count();
        // Two rather than three: the messages need a pair to anchor a marker
        // where the previous request left one, which is what keeps a growing
        // conversation readable at all.
        assert_eq!(
            sys_bp, MAX_SYSTEM_BREAKPOINTS,
            "the system takes its share and leaves the rest for the messages"
        );
        let msg_bp = body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| {
                m.get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|b| b.get("cache_control"))
                    .is_some()
            })
            .count();
        assert_eq!(msg_bp, 1, "messages get the single remaining breakpoint");
    }

    #[test]
    fn build_request_body_single_uncached_system_block_uses_string_form() {
        use leviath_core::CacheHint;
        // A lone Never block carries no cache_control, so the compact plain-string
        // system form is still used (back-compat).
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![crate::SystemBlock {
                text: "ephemeral".into(),
                cache_hint: CacheHint::Never,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            }],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "hi".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };
        let body = provider.build_request_body(&request);
        assert_eq!(body["system"], "ephemeral");
    }

    #[test]
    fn test_parse_response_with_cache_metrics() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "text", "text": "Hello!" }
            ],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 100,
                "output_tokens": 20,
                "cache_read_input_tokens": 80,
                "cache_creation_input_tokens": 10
            }
        });

        let response = provider.parse_response(&body).unwrap();
        assert_eq!(response.tokens_used.prompt_tokens, 100);
        assert_eq!(response.tokens_used.cached_tokens, 80);
        assert_eq!(response.tokens_used.cache_write_tokens, 10);
    }

    #[test]
    fn test_token_usage_defaults_cache_fields_to_zero() {
        let usage = TokenUsage {
            prompt_tokens: 100,
            completion_tokens: 50,
            total_tokens: 150,
            cached_tokens: 0,
            cache_write_tokens: 0,
            reported_cost_usd: None,
            terms: Default::default(),
        };
        assert_eq!(usage.cached_tokens, 0);
        assert_eq!(usage.cache_write_tokens, 0);
    }

    // ── Additional coverage tests ──────────────────────────────────────────

    /// Build a provider whose count-token endpoint is unreachable, so
    /// `count_tokens` deterministically falls back to the local heuristic
    /// without any real network call.
    fn heuristic_only_provider() -> AnthropicProvider {
        AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: "http://127.0.0.1:19997".to_string(),
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        }
    }

    #[tokio::test]
    async fn test_count_tokens_basic() {
        let provider = heuristic_only_provider();
        let tokens = provider
            .count_tokens("Hello, world!", "claude-sonnet-4-6")
            .await;
        assert!(tokens > 0);
        // ~3.5 chars per token → 13 chars ≈ 3-4 tokens
        assert!(tokens < 10);
    }

    #[tokio::test]
    async fn test_count_tokens_empty() {
        let provider = heuristic_only_provider();
        let tokens = provider.count_tokens("", "claude-sonnet-4-6").await;
        assert_eq!(tokens, 0);
    }

    #[tokio::test]
    async fn test_count_tokens_long_string() {
        let provider = heuristic_only_provider();
        let text = "a".repeat(3500);
        let tokens = provider.count_tokens(&text, "claude-sonnet-4-6").await;
        assert_eq!(tokens, 1000); // heuristic fallback: 3500 / 3.5 = 1000
    }

    #[tokio::test]
    async fn test_count_tokens_uses_exact_endpoint() {
        // The endpoint's `input_tokens` wins over the heuristic when reachable.
        let url = spawn_mock_server(200, "OK", br#"{"input_tokens": 42}"#).await;
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: url,
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let tokens = provider.count_tokens("anything", "claude-sonnet-4-6").await;
        assert_eq!(tokens, 42);
    }

    /// The count call spends the provider's request budget like any other
    /// call to it. A limiter allowing one request a minute lets the first
    /// count through and holds the second, which is the observable difference
    /// between a count that goes through the limiter and one that bypasses it
    /// (as it used to: the endpoint is billed against the same quota, and a
    /// run near its quota was being pushed over it by its own guard).
    #[tokio::test]
    async fn the_count_call_goes_through_the_rate_limiter() {
        let (url, _bodies) = leviath_testkit::spawn_mock_sequence(vec![
            (200, "OK", br#"{"input_tokens": 7}"#.to_vec()),
            (200, "OK", br#"{"input_tokens": 7}"#.to_vec()),
        ])
        .await;
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: url,
            rate_limiter: Some(RateLimiter::new(&crate::provider::RateLimitConfig {
                requests_per_minute: 1,
                tokens_per_minute: 1_000_000,
            })),
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        assert_eq!(provider.count_tokens("first", "claude-sonnet-4-6").await, 7);
        let held = tokio::time::timeout(
            std::time::Duration::from_millis(300),
            provider.count_tokens("second", "claude-sonnet-4-6"),
        )
        .await;
        assert!(
            held.is_err(),
            "the second count waits for the minute the limiter allows one request in"
        );
    }

    #[tokio::test]
    async fn test_count_tokens_falls_back_on_error_status() {
        // A 500 from the endpoint → heuristic fallback (7 chars / 3.5 = 2).
        let url = spawn_mock_server(500, "Internal Server Error", b"boom").await;
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: url,
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let tokens = provider.count_tokens("1234567", "claude-sonnet-4-6").await;
        assert_eq!(tokens, 2);
    }

    #[tokio::test]
    async fn test_count_tokens_falls_back_on_malformed_json() {
        // 200 but a non-JSON body → InvalidResponse on parse → heuristic (7/3.5 = 2).
        let url = spawn_mock_server(200, "OK", b"not json").await;
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: url,
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let tokens = provider.count_tokens("1234567", "claude-sonnet-4-6").await;
        assert_eq!(tokens, 2);
    }

    #[tokio::test]
    async fn test_count_tokens_falls_back_on_missing_field() {
        // 200 but no `input_tokens` → heuristic fallback (7 chars / 3.5 = 2).
        let url = spawn_mock_server(200, "OK", br#"{"unexpected": true}"#).await;
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: url,
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let tokens = provider.count_tokens("1234567", "claude-sonnet-4-6").await;
        assert_eq!(tokens, 2);
    }

    #[test]
    fn test_name() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        assert_eq!(provider.name(), "anthropic");
    }

    #[test]
    fn test_builtin_capabilities_opus46() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-opus-4-6");
        assert!(caps.supports_temperature);
        assert!(caps.supports_streaming);
        assert!(caps.supports_tools);
        assert!(caps.supports_system_prompt);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_opus47() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-opus-4-7");
        assert!(!caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_mythos5() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("claude-mythos-5");
        assert!(!caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 1_000_000);
        assert_eq!(caps.max_output_tokens, 128_000);
    }

    #[test]
    fn test_builtin_capabilities_generic_claude4_fallback() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        // Uses generic claude-4.x fallback (not matching specific model patterns above)
        let caps = provider.builtin_capabilities("claude-haiku-4");
        assert!(!caps.supports_temperature);
        assert_eq!(caps.max_context_tokens, 200_000);
        assert_eq!(caps.max_output_tokens, 32_768);
        for model in ["claude-opus-4-5", "claude-sonnet-4-5-20250929"] {
            let caps = provider.builtin_capabilities(model);
            assert_eq!(caps.max_context_tokens, 200_000, "{model}");
            assert_eq!(caps.max_output_tokens, 64_000, "{model}");
        }
        let preview = provider.builtin_capabilities("claude-mythos-preview");
        assert_eq!(preview.max_context_tokens, 1_000_000);
    }

    #[test]
    fn test_builtin_capabilities_unknown_model() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        );
        let caps = provider.builtin_capabilities("some-unknown-model");
        // Should return ModelCapabilities::default()
        let default = ModelCapabilities::default();
        assert_eq!(caps.max_context_tokens, default.max_context_tokens);
    }

    #[test]
    fn test_capabilities_uses_override_when_present() {
        let mut overrides = HashMap::new();
        overrides.insert(
            "custom-model".to_string(),
            ModelCapabilities {
                supports_temperature: true,
                supports_streaming: false,
                supports_tools: false,
                supports_system_prompt: false,
                max_context_tokens: 42,
                max_output_tokens: 10,
                limits_source: LimitsSource::Builtin,
            }
            .into(),
        );
        let provider = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
            overrides,
            None,
        );
        let caps = provider.capabilities("custom-model");
        assert_eq!(caps.max_context_tokens, 42);
        assert!(!caps.supports_streaming);
    }

    #[test]
    fn test_capabilities_falls_through_to_builtin() {
        let provider = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
            HashMap::new(),
            None,
        );
        let caps = provider.capabilities("claude-sonnet-4-6");
        assert_eq!(caps.max_context_tokens, 1_000_000);
    }

    #[test]
    fn test_max_context_tokens_delegates_to_capabilities() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        assert_eq!(provider.max_context_tokens("claude-haiku-4-5"), 200_000);
        assert_eq!(provider.max_context_tokens("claude-opus-4-8"), 1_000_000);
    }

    #[test]
    fn test_parse_stop_reason_all_variants() {
        assert_eq!(
            AnthropicProvider::parse_stop_reason("end_turn"),
            FinishReason::Complete
        );
        assert_eq!(
            AnthropicProvider::parse_stop_reason("tool_use"),
            FinishReason::ToolCall
        );
        assert_eq!(
            AnthropicProvider::parse_stop_reason("max_tokens"),
            FinishReason::TokenLimit
        );
        assert_eq!(
            AnthropicProvider::parse_stop_reason("stop_sequence"),
            FinishReason::Stop
        );
        assert_eq!(
            AnthropicProvider::parse_stop_reason("unknown_reason").unrecognised(),
            Some("unknown_reason")
        );
    }

    #[test]
    fn test_parse_response_empty_content_blocks() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 5, "output_tokens": 0 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.content, "");
        assert!(resp.tool_calls.is_empty());
    }

    #[test]
    fn test_parse_response_no_content_field() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 5, "output_tokens": 0 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.content, "");
    }

    #[test]
    fn test_parse_response_no_usage_field() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [{ "type": "text", "text": "Hello" }],
            "stop_reason": "end_turn"
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.tokens_used.prompt_tokens, 0);
        assert_eq!(resp.tokens_used.completion_tokens, 0);
    }

    #[test]
    fn test_parse_response_unknown_content_type_is_skipped_with_a_warning() {
        let _guard = always_on_tracing_guard();
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "image", "data": "abc" },
                { "data": "no type at all" },
                { "type": "text", "text": "Hello" }
            ],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 10, "output_tokens": 5 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.content, "Hello");
    }

    /// A call that arrives with no id is given one, and an empty id is
    /// treated as none: either would pair with every result.
    #[test]
    fn test_parse_response_tool_call_without_an_id_is_given_one() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "tool_use", "name": "read_file" },
                { "type": "tool_use", "id": "", "name": "read_file", "input": { "path": "a" } }
            ],
            "stop_reason": "tool_use",
            "usage": { "input_tokens": 10, "output_tokens": 5 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.tool_calls.len(), 2);
        let ids: Vec<&str> = resp.tool_calls.iter().map(|c| c.id.as_str()).collect();
        assert!(
            ids.iter().all(|id| id.starts_with("anthropic_call_")),
            "{ids:?}"
        );
        assert_ne!(ids[0], ids[1]);
        assert_eq!(resp.tool_calls[0].name, "read_file");
        assert_eq!(resp.tool_calls[0].arguments, serde_json::json!({}));
    }

    /// A call that names no tool is a malformed reply, not a call to `''`.
    #[test]
    fn test_parse_response_tool_call_without_a_name_is_malformed() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "tool_use", "id": "toolu_1" }
            ],
            "stop_reason": "tool_use",
            "usage": { "input_tokens": 10, "output_tokens": 5 }
        });
        let err = provider.parse_response(&body).unwrap_err();
        assert_eq!(
            err.failure_kind(),
            Some(crate::failure::FailureKind::MalformedResponse)
        );
        assert!(err.to_string().contains("names no tool"), "{err}");
    }

    #[test]
    fn test_parse_response_total_tokens_computed() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [{ "type": "text", "text": "ok" }],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 100, "output_tokens": 50 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.tokens_used.total_tokens, 150);
    }

    #[test]
    fn test_build_request_body_with_tools() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Use the tool".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![crate::provider::Tool {
                name: "search".to_string(),
                description: "Search the web".to_string(),
                parameters: serde_json::json!({"type": "object"}),
            }],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let tools = body["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "search");
        assert_eq!(tools[0]["input_schema"]["type"], "object");
    }

    #[test]
    fn test_build_request_body_no_temperature_for_opus48() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hi".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-opus-4-8".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        // Opus 4.8 doesn't support temperature, so it should NOT be in the body
        assert!(body.get("temperature").is_none());

        // Nor do the 5.5 defaults: a compaction's 0.2 is left out for them.
        for model in ["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"] {
            let request = InferenceRequest {
                model: model.to_string(),
                temperature: 0.2,
                ..request.clone()
            };
            let body = provider.build_request_body(&request);
            assert!(body.get("temperature").is_none(), "{model}");
        }
    }

    #[test]
    fn test_build_request_body_temperature_for_sonnet46() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hi".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.5,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        assert_eq!(body["temperature"], 0.5);
    }

    #[test]
    fn test_build_request_body_multiple_system_messages() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![
                crate::SystemBlock {
                    text: "System part 1".to_string(),
                    cache_hint: leviath_core::CacheHint::Always,
                    volatility: leviath_core::Volatility::Stable,
                    region: String::new(),
                },
                crate::SystemBlock {
                    text: "System part 2".to_string(),
                    cache_hint: leviath_core::CacheHint::Always,
                    volatility: leviath_core::Volatility::Stable,
                    region: String::new(),
                },
            ],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        // Multiple system messages → should be an array
        assert!(body["system"].is_array());
        assert_eq!(body["system"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn test_build_request_body_no_system_messages() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        assert!(body.get("system").is_none());
    }

    #[test]
    fn test_build_request_body_system_block_never_hint_omits_cache_control() {
        // A system block with CacheHint::Never exercises the false branch of
        // the `cache_hint != Never` guard, so no cache_control is attached.
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![crate::SystemBlock {
                text: "No caching here.".to_string(),
                cache_hint: leviath_core::CacheHint::Never,
                volatility: leviath_core::Volatility::Stable,
                region: String::new(),
            }],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        // Single system block → serialized as its plain text, never as a
        // block carrying cache_control.
        assert_eq!(body["system"], "No caching here.");
    }

    #[test]
    fn test_build_request_body_cache_breakpoint_with_block_content() {
        // A message with cache_breakpoint = true AND block (non-Text) content
        // exercises the MessageContent::Blocks arm of the breakpoint handling,
        // which serializes the content normally rather than wrapping it.
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "assistant".to_string(),
                content: crate::MessageContent::Blocks(vec![crate::ContentBlock::Text {
                    text: "block text".to_string(),
                }]),
                cache_breakpoint: true,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1);
        // Block content is serialized normally (an array of content blocks),
        // not wrapped in a synthetic cache_control text block.
        assert_eq!(messages[0]["role"], "assistant");
        assert!(messages[0]["content"].is_array());
        assert_eq!(messages[0]["content"][0]["type"], "text");
        assert_eq!(messages[0]["content"][0]["text"], "block text");
    }

    // ── SSE parsing tests ──────────────────────────────────────────────────

    #[test]
    fn test_parse_sse_event_text_delta() {
        let mut buffer = "event: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "Hello");
        assert!(chunk.tool_calls.is_empty());
        assert!(buffer.is_empty());
    }

    /// CRLF line endings and fields written without the optional space are
    /// both SSE; a gateway in front of the API may send either. The event
    /// name still decides what the event is: an `error` read this way is
    /// still the stream's error.
    #[test]
    fn test_parse_sse_event_crlf_and_fields_without_a_space() {
        let mut buffer = "event:content_block_delta\r\n\
                          data:{\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\r\n\r\n\
                          event:error\r\ndata:{\"error\":{\"type\":\"api_error\",\"message\":\"x\"}}\r\n\r\n"
            .to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "Hi");
        let err = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap_err();
        assert!(err.to_string().contains("api_error"), "{err}");
        assert!(buffer.is_empty());
    }

    #[test]
    fn test_parse_sse_event_input_json_delta() {
        let mut buffer = "event: content_block_delta\ndata: {\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"key\\\"\"}}\n\n".to_string();
        let mut tool_index = Some(1usize);
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "");
        assert_eq!(chunk.tool_calls.len(), 1);
        assert_eq!(chunk.tool_calls[0].index, 1);
        assert_eq!(chunk.tool_calls[0].arguments_delta, "{\"key\"");
    }

    #[test]
    fn test_parse_sse_event_content_block_start_tool_use() {
        let mut buffer = "event: content_block_start\ndata: {\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"search\"}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.tool_calls.len(), 1);
        assert_eq!(chunk.tool_calls[0].id, Some("toolu_1".to_string()));
        assert_eq!(chunk.tool_calls[0].name, Some("search".to_string()));
        assert_eq!(chunk.tool_calls[0].index, 0);
        // The block stays open: the argument deltas that follow are this
        // call's, and they are filed under this index.
        assert_eq!(tool_index, Some(0));
    }

    #[test]
    fn test_parse_sse_event_content_block_start_text_returns_none() {
        let mut buffer = "event: content_block_start\ndata: {\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    /// A buffered reply's thinking blocks are its reasoning summary; a redacted
    /// block has no text, and a reply with none has no summary.
    #[test]
    fn test_parse_response_thinking_blocks_are_the_reasoning_summary() {
        let provider = AnthropicProvider::new(reqwest::Client::new(), "k".to_string());
        let body = serde_json::json!({
            "content": [
                { "type": "thinking", "thinking": "Let me ", "signature": "s" },
                { "type": "redacted_thinking", "data": "EmwK" },
                { "type": "thinking", "signature": "s2" },
                { "type": "thinking", "thinking": "see." },
                { "type": "text", "text": "Done." }
            ],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 1, "output_tokens": 1 }
        });
        let parsed = provider.parse_response(&body).unwrap();
        assert_eq!(parsed.reasoning_summary.as_deref(), Some("Let me see."));
        assert_eq!(parsed.content, "Done.");
        let plain = serde_json::json!({
            "content": [{ "type": "text", "text": "Hi" }],
            "usage": { "input_tokens": 1, "output_tokens": 1 }
        });
        assert!(
            provider
                .parse_response(&plain)
                .unwrap()
                .reasoning_summary
                .is_none()
        );
    }

    /// A thinking block streams its text as `thinking_delta`s, which are the
    /// thinking line; the block's start, its signature and a redacted block say
    /// nothing to show.
    #[test]
    fn test_parse_sse_event_thinking_deltas_are_reasoning_text() {
        let mut tool_index: Option<usize> = None;
        let mut next = |event: &str, data: serde_json::Value| {
            let mut buffer = format!("event: {event}\ndata: {data}\n\n");
            parse_sse_event(&mut buffer, &mut tool_index)
        };
        assert!(
            next(
                "content_block_start",
                serde_json::json!({ "index": 0, "content_block": { "type": "thinking", "thinking": "" } })
            )
            .is_none()
        );
        let chunk = next(
            "content_block_delta",
            serde_json::json!({ "index": 0, "delta": { "type": "thinking_delta", "thinking": "Let me see" } }),
        )
        .expect("an item")
        .expect("not an error");
        assert_eq!(chunk.reasoning_delta.as_deref(), Some("Let me see"));
        assert_eq!(chunk.delta, "");
        assert!(
            next(
                "content_block_delta",
                serde_json::json!({ "index": 0, "delta": { "type": "thinking_delta", "thinking": "" } })
            )
            .is_none()
        );
        assert!(
            next(
                "content_block_delta",
                serde_json::json!({ "index": 0, "delta": { "type": "signature_delta", "signature": "EqQB" } })
            )
            .is_none()
        );
        assert!(
            next(
                "content_block_start",
                serde_json::json!({ "index": 1, "content_block": { "type": "redacted_thinking", "data": "EmwK" } })
            )
            .is_none()
        );
    }

    /// A block kind this build does not stream is skipped with a warning
    /// rather than in silence.
    #[test]
    fn test_parse_sse_event_content_block_start_of_an_unknown_kind_returns_none() {
        let _guard = always_on_tracing_guard();
        let mut buffer =
            "event: content_block_start\ndata: {\"content_block\":{\"type\":\"server_tool_use\"}}\n\n"
                .to_string();
        let mut tool_index: Option<usize> = None;
        assert!(parse_sse_event(&mut buffer, &mut tool_index).is_none());
        let mut buffer = "event: content_block_start\ndata: {\"content_block\":{}}\n\n".to_string();
        assert!(parse_sse_event(&mut buffer, &mut tool_index).is_none());
    }

    /// Anthropic reports a failure mid-stream as an `error` event. It is the
    /// stream's error, with the API's own words, not a dropped connection.
    #[test]
    fn test_parse_sse_event_error_event_is_the_streams_error() {
        let mut buffer = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let err = parse_sse_event(&mut buffer, &mut tool_index)
            .expect("an error event is an item")
            .unwrap_err();
        let text = err.to_string();
        assert!(text.contains("overloaded_error"), "{text}");
        assert!(text.contains("Overloaded"), "{text}");
        assert!(err.retry_advice().capacity, "{text}");
        assert!(err.is_transient(), "{text}");

        // One with nothing inside still names itself.
        let mut buffer = "event: error\ndata: {\"type\":\"error\"}\n\n".to_string();
        let err = parse_sse_event(&mut buffer, &mut tool_index)
            .expect("an error event is an item")
            .unwrap_err();
        assert!(err.to_string().contains("(no message)"), "{err}");
    }

    /// Every kind Anthropic documents reads as the HTTP status it stands for,
    /// so the retry loop treats a streamed refusal like a buffered one.
    #[test]
    fn every_stream_error_kind_reads_as_its_status() {
        let limit = stream_error("rate_limit_error", "slow down");
        assert_eq!(
            limit.retry_advice(),
            crate::provider::RetryAdvice {
                capacity: true,
                retry_after_secs: None
            }
        );
        let busy = stream_error("overloaded_error", "Overloaded").to_string();
        assert!(
            busy.contains("529") && busy.contains("server-error"),
            "{busy}"
        );
        let fault = stream_error("api_error", "Internal").to_string();
        assert!(
            fault.contains("500") && fault.contains("server-error"),
            "{fault}"
        );
        let ours = stream_error("invalid_request_error", "bad field").to_string();
        assert!(
            ours.contains("400") && ours.contains("bad-request"),
            "{ours}"
        );
        assert!(ours.contains("bad field"), "{ours}");
    }

    #[test]
    fn test_parse_sse_event_message_delta() {
        let mut buffer = "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":42}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.finish_reason, Some(FinishReason::ToolCall));
        let tokens = chunk.tokens.unwrap();
        assert_eq!(tokens.completion_tokens, 42);
    }

    #[test]
    fn test_parse_sse_event_message_start_with_usage() {
        let mut buffer = "event: message_start\ndata: {\"message\":{\"usage\":{\"input_tokens\":100,\"cache_read_input_tokens\":50,\"cache_creation_input_tokens\":10}}}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        let tokens = chunk.tokens.unwrap();
        assert_eq!(tokens.prompt_tokens, 100);
        assert_eq!(tokens.cached_tokens, 50);
        assert_eq!(tokens.cache_write_tokens, 10);
    }

    #[test]
    fn test_parse_sse_event_message_start_zero_usage_returns_none() {
        let mut buffer =
            "event: message_start\ndata: {\"message\":{\"usage\":{\"input_tokens\":0}}}\n\n"
                .to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_sse_event_message_stop_returns_none() {
        let mut buffer = "event: message_stop\ndata: {}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_sse_event_ping_returns_none() {
        let mut buffer = "event: ping\ndata: {}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_sse_event_unknown_event_returns_none() {
        let _guard = always_on_tracing_guard();
        let mut buffer = "event: some_future_event\ndata: {\"foo\":\"bar\"}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_sse_event_incomplete_buffer() {
        let mut buffer = "event: content_block_delta\ndata: {\"delta\":".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
        // Buffer should be unchanged
        assert!(buffer.contains("content_block_delta"));
    }

    #[test]
    fn test_parse_sse_event_empty_data_returns_none() {
        let mut buffer = "event: content_block_delta\n\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_sse_event_comment_line_does_not_set_event_or_data() {
        // A line that doesn't start with "event: " or "data: " (e.g. SSE comment)
        // exercises the else-if's None branch in the for-loop.
        let mut buffer =
            ": this is a comment\nevent: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n"
                .to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.delta, "hi");
    }

    #[test]
    fn test_parse_sse_event_content_block_delta_without_delta_field_returns_none() {
        // content_block_delta event where the JSON has no "delta" key → the ?
        // at json.get("delta")? returns None.
        let mut buffer = "event: content_block_delta\ndata: {\"no_delta\": true}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_response_text_block_missing_text_field_is_skipped() {
        // A text block with no "text" key is skipped, with a warning.
        let _guard = always_on_tracing_guard();
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [
                { "type": "text" },
                { "type": "text", "text": "hello" }
            ],
            "stop_reason": "end_turn",
            "usage": { "input_tokens": 5, "output_tokens": 2 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.content, "hello");
    }

    // ─── HTTP error paths (connection refused) ───────────────────────────

    #[tokio::test]
    async fn test_infer_connection_refused_returns_error() {
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: "http://127.0.0.1:19997".to_string(),
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 100,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };
        let result = provider.infer(&request).await;
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .starts_with("Request failed:")
        );
    }

    #[tokio::test]
    async fn test_infer_stream_connection_refused_returns_error() {
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: "http://127.0.0.1:19997".to_string(),
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "Hello".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 100,
            temperature: 0.7,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };
        assert!(provider.infer_stream(&request).await.is_err());
    }

    #[tokio::test]
    async fn test_list_models_connection_refused_returns_error() {
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "test-key".to_string(),
            base_url: "http://127.0.0.1:19997".to_string(),
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::default(),
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        let result = provider.list_models().await;
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .starts_with("Request failed:")
        );
    }

    // ─── parse_sse_event: message_delta without usage ─────────────────────

    #[test]
    fn test_parse_sse_event_message_delta_no_usage() {
        let mut buffer =
            "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n"
                .to_string();
        let mut tool_index: Option<usize> = None;
        let chunk = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.finish_reason, Some(FinishReason::Complete));
        // No usage → tokens default to 0
        let tokens = chunk.tokens.unwrap();
        assert_eq!(tokens.completion_tokens, 0);
    }

    // ─── parse_sse_event: multiple events in buffer ───────────────────────

    #[test]
    fn test_parse_sse_event_multiple_events_consumed_one_at_a_time() {
        let mut buffer = concat!(
            "event: content_block_delta\n",
            "data: {\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"delta\":{\"type\":\"text_delta\",\"text\":\" world\"}}\n\n"
        )
        .to_string();
        let mut tool_index: Option<usize> = None;

        // First event
        let chunk1 = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk1.delta, "Hello");

        // Second event
        let chunk2 = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap();
        assert_eq!(chunk2.delta, " world");

        // Buffer now empty
        assert!(parse_sse_event(&mut buffer, &mut tool_index).is_none());
    }

    // ─── parse_sse_event: content_block_start non-tool type ──────────────

    #[test]
    fn test_parse_sse_event_content_block_start_no_content_block() {
        // content_block_start with no "content_block" key
        let mut buffer = "event: content_block_start\ndata: {\"index\":0}\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    // ─── parse_sse_event: invalid JSON returns None ───────────────────────

    #[test]
    fn test_parse_sse_event_invalid_json_data_returns_none() {
        let _guard = always_on_tracing_guard();
        let mut buffer = "event: content_block_delta\ndata: not-valid-json\n\n".to_string();
        let mut tool_index: Option<usize> = None;
        let result = parse_sse_event(&mut buffer, &mut tool_index);
        assert!(result.is_none());
    }

    // ─── parse_response: stop_reason default end_turn ─────────────────────

    #[test]
    fn test_parse_response_no_stop_reason_defaults_to_complete() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        let body = serde_json::json!({
            "content": [{ "type": "text", "text": "hi" }],
            "usage": { "input_tokens": 5, "output_tokens": 2 }
        });
        let resp = provider.parse_response(&body).unwrap();
        assert_eq!(resp.finish_reason, FinishReason::Complete);
    }

    // ─── build_request_body: cache breakpoints at max limit ───────────────

    #[test]
    fn test_build_request_body_exactly_4_cache_breakpoints() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "key".to_string(),
        );
        // Exactly 4 messages with cache_breakpoint = true
        let messages: Vec<crate::provider::Message> = (0..4)
            .map(|i| crate::provider::Message {
                role: "user".to_string(),
                content: format!("Message {}", i).into(),
                cache_breakpoint: true,
                reasoning: None,
            })
            .collect();

        let request = InferenceRequest {
            system: vec![],
            messages,
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 512,
            temperature: 0.5,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);
        let msgs = body["messages"].as_array().unwrap();

        // All 4 should have cache_control
        let bp_count = msgs
            .iter()
            .filter(|m| {
                m.get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|block| block.get("cache_control"))
                    .is_some()
            })
            .count();
        // Placement belongs to the provider, so the exact count is whatever
        // its rule yields. What must hold is the hard API limit, and that a
        // permitted conversation is served at all.
        assert!(bp_count >= 1, "a permitted conversation carries a marker");
        assert!(bp_count <= 4, "never more than the API accepts: {bp_count}");
    }

    // ─── HTTP-call-level tests via a raw-TCP mock server ───────────────────
    //
    // No mocking crate - bind to an OS-assigned localhost port, accept one
    // connection, write back a fixed HTTP/1.1 response. Enough to exercise
    // infer()/infer_stream()/list_models()'s response-handling branches
    // without a real network call.

    fn provider_with_url(url: String) -> AnthropicProvider {
        AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        )
        .with_base_url(Some(url))
    }

    #[test]
    fn with_base_url_keeps_the_default_when_none_is_given() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        )
        .with_base_url(None);
        assert_eq!(provider.base_url, "https://api.anthropic.com/v1");
    }

    #[test]
    fn with_base_url_replaces_the_default() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        )
        .with_base_url(Some("https://custom.example.com".to_string()));
        assert_eq!(provider.base_url, "https://custom.example.com");
    }

    #[test]
    fn with_overrides_installs_a_rate_limiter_when_given_one() {
        let provider = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
            HashMap::new(),
            Some(&crate::provider::RateLimitConfig {
                requests_per_minute: 10,
                tokens_per_minute: 50_000,
            }),
        );
        assert!(provider.rate_limiter.is_some());
    }

    fn simple_request() -> InferenceRequest {
        InferenceRequest {
            system: vec![],
            messages: vec![crate::provider::Message {
                role: "user".to_string(),
                content: "hi".into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 100,
            temperature: 0.0,
            tools: vec![],
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        }
    }

    /// The operator's extra headers reach the wire on an inference, after
    /// the provider's own.
    #[tokio::test]
    async fn extra_headers_ride_every_request() {
        let body = br#"{"content":[{"type":"text","text":"hi"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}"#;
        let (url, seen) = leviath_testkit::spawn_mock_recorder(200, "OK", body.to_vec()).await;
        let provider = provider_with_url(url)
            .with_headers(vec![("X-Gateway-Token".to_string(), "t-1".to_string())]);
        provider.infer(&simple_request()).await.unwrap();
        let request = leviath_core::sync::lock(&seen)[0].to_ascii_lowercase();
        assert!(request.contains("x-gateway-token: t-1"), "{request}");
        let own = request.find("x-api-key").expect("the key is sent");
        let extra = request.find("x-gateway-token").expect("the extra is sent");
        assert!(
            own < extra,
            "the provider's own header comes first: {request}"
        );
    }

    #[tokio::test]
    async fn infer_success_parses_response() {
        // Registers a real Subscriber so the tracing::debug! call's field
        // arguments at the top of infer() are actually exercised.
        let _guard = always_on_tracing_guard();
        let body = br#"{
            "content": [{"type": "text", "text": "hello there"}],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 10, "output_tokens": 5}
        }"#;
        let url = spawn_mock_server(200, "OK", body).await;
        let provider = provider_with_url(url);
        let resp = provider.infer(&simple_request()).await.unwrap();
        assert_eq!(resp.content, "hello there");
        assert_eq!(resp.tokens_used.prompt_tokens, 10);
        assert_eq!(resp.tokens_used.completion_tokens, 5);
    }

    #[tokio::test]
    async fn infer_rate_limited_returns_rate_limit_error() {
        let url = spawn_mock_server(429, "Too Many Requests", b"{}").await;
        let provider = provider_with_url(url);
        let err = provider.infer(&simple_request()).await.unwrap_err();
        assert_eq!(
            std::mem::discriminant(&err),
            std::mem::discriminant(&ProviderError::RateLimitExceeded {
                retry_after_secs: None,
            })
        );
    }

    #[tokio::test]
    async fn infer_rate_limited_with_retry_after_header() {
        let url =
            spawn_mock_server_with_headers(429, "Too Many Requests", "retry-after: 5\r\n", b"{}")
                .await;
        let provider = provider_with_url(url);
        let err = provider.infer(&simple_request()).await.unwrap_err();
        assert_eq!(
            std::mem::discriminant(&err),
            std::mem::discriminant(&ProviderError::RateLimitExceeded {
                retry_after_secs: None,
            })
        );
    }

    #[tokio::test]
    async fn infer_non_success_status_returns_api_error() {
        let url = spawn_mock_server(500, "Internal Server Error", b"boom").await;
        let provider = provider_with_url(url);
        let msg = provider
            .infer(&simple_request())
            .await
            .unwrap_err()
            .to_string();
        assert!(msg.contains("500"));
        assert!(msg.contains("boom"));
    }

    fn assert_contains_500(msg: &str) {
        assert!(msg.contains("500"), "expected 500 in: {msg}");
    }

    #[test]
    #[should_panic(expected = "expected 500 in: not the status you're looking for")]
    fn assert_contains_500_panics_when_missing() {
        assert_contains_500("not the status you're looking for");
    }

    #[tokio::test]
    async fn infer_non_success_status_body_read_error_falls_back_to_unknown_error() {
        let url = spawn_mock_server_truncated_error_body(500, "Internal Server Error").await;
        let provider = provider_with_url(url);
        let msg = provider
            .infer(&simple_request())
            .await
            .unwrap_err()
            .to_string();
        assert_contains_500(&msg);
    }

    #[tokio::test]
    async fn infer_malformed_json_returns_invalid_response() {
        let url = spawn_mock_server(200, "OK", b"not json").await;
        let provider = provider_with_url(url);
        let err = provider.infer(&simple_request()).await.unwrap_err();
        assert!(err.to_string().starts_with("Invalid response:"));
    }

    #[tokio::test]
    async fn infer_stream_rate_limited_returns_error() {
        let url = spawn_mock_server(429, "Too Many Requests", b"{}").await;
        let provider = provider_with_url(url);
        assert!(provider.infer_stream(&simple_request()).await.is_err());
    }

    #[tokio::test]
    async fn infer_stream_rate_limited_with_retry_after_header() {
        let url =
            spawn_mock_server_with_headers(429, "Too Many Requests", "retry-after: 5\r\n", b"{}")
                .await;
        let provider = provider_with_url(url);
        assert!(provider.infer_stream(&simple_request()).await.is_err());
    }

    #[tokio::test]
    async fn infer_stream_non_success_status_returns_api_error() {
        let url = spawn_mock_server(503, "Service Unavailable", b"down").await;
        let provider = provider_with_url(url);
        let result = provider.infer_stream(&simple_request()).await;
        assert!(result.is_err());
        assert!(result.err().unwrap().to_string().contains("503"));
    }

    #[tokio::test]
    async fn infer_stream_non_success_status_body_read_error_falls_back_to_unknown_error() {
        let url = spawn_mock_server_truncated_error_body(503, "Service Unavailable").await;
        let provider = provider_with_url(url);
        let result = provider.infer_stream(&simple_request()).await;
        assert!(result.is_err());
        assert!(result.err().unwrap().to_string().contains("503"));
    }

    #[tokio::test]
    async fn infer_stream_success_yields_chunks() {
        // Registers a real Subscriber so the tracing::debug! call's field
        // arguments at the top of infer_stream() are actually exercised.
        let _guard = always_on_tracing_guard();
        let sse_body = b"event: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n";
        let url = spawn_mock_server(200, "OK", sse_body).await;
        let provider = provider_with_url(url);
        let mut stream = provider.infer_stream(&simple_request()).await.unwrap();
        use tokio_stream::StreamExt;
        let chunk = stream.next().await.unwrap().unwrap();
        assert_eq!(chunk.delta, "hi");
    }

    #[tokio::test]
    async fn list_models_success_returns_models() {
        let body = br#"{"data": [{"id": "claude-sonnet-4-6", "display_name": "Sonnet"}]}"#;
        let url = spawn_mock_server(200, "OK", body).await;
        let provider = provider_with_url(url);
        let models = provider.list_models().await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "claude-sonnet-4-6");
        assert_eq!(models[0].display_name.as_deref(), Some("Sonnet"));
        assert_eq!(models[0].provider, "anthropic");
    }

    #[tokio::test]
    async fn list_models_non_success_status_returns_error() {
        let url = spawn_mock_server(401, "Unauthorized", b"bad key").await;
        let provider = provider_with_url(url);
        let err = provider.list_models().await.unwrap_err();
        // A rejected key is the provider's problem, not a flaky connection:
        // it must not classify as transient.
        assert_eq!(
            err.unavailable_reason(),
            Some(crate::provider::UnavailableReason::AuthFailed)
        );
        assert!(!err.is_transient());
        let msg = err.to_string();
        assert!(msg.contains("401"), "{msg}");
        assert!(msg.contains("bad key"), "{msg}");
    }

    #[tokio::test]
    async fn list_models_non_success_status_body_read_error_still_reports_the_status() {
        let url = spawn_mock_server_truncated_error_body(401, "Unauthorized").await;
        let provider = provider_with_url(url);
        let msg = provider.list_models().await.unwrap_err().to_string();
        assert!(msg.contains("401"), "{msg}");
    }

    #[tokio::test]
    async fn list_models_body_that_stops_early_is_a_transport_failure() {
        let url = spawn_mock_server_truncated_error_body(200, "OK").await;
        let provider = provider_with_url(url);
        let err = provider.list_models().await.unwrap_err();
        assert!(err.is_transient(), "{err}");
        assert!(err.to_string().starts_with("Request failed:"), "{err}");
    }

    #[tokio::test]
    async fn list_models_malformed_json_returns_error() {
        let url = spawn_mock_server(200, "OK", b"not json").await;
        let provider = provider_with_url(url);
        let err = provider.list_models().await.unwrap_err();
        assert!(err.to_string().starts_with("Request failed:"));
    }

    #[tokio::test]
    async fn list_models_missing_data_field_returns_error() {
        let url = spawn_mock_server(200, "OK", b"{}").await;
        let provider = provider_with_url(url);
        let err = provider.list_models().await.unwrap_err();
        assert!(err.to_string().contains("data"));
    }

    #[tokio::test]
    async fn list_models_skips_entries_without_id() {
        let body = br#"{"data": [{"display_name": "No ID"}, {"id": "valid-model"}]}"#;
        let url = spawn_mock_server(200, "OK", body).await;
        let provider = provider_with_url(url);
        let models = provider.list_models().await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "valid-model");
    }

    // ─── anthropic_sse_stream parser (no HTTP needed) ──────────────────────

    struct StaticByteStream {
        data: Vec<Vec<u8>>,
        idx: usize,
    }

    impl futures_core::Stream for StaticByteStream {
        type Item = std::result::Result<bytes::Bytes, reqwest::Error>;
        fn poll_next(
            mut self: Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            if self.idx < self.data.len() {
                let chunk = bytes::Bytes::from(self.data[self.idx].clone());
                self.idx += 1;
                std::task::Poll::Ready(Some(Ok(chunk)))
            } else {
                std::task::Poll::Ready(None)
            }
        }
    }

    #[tokio::test]
    async fn sse_stream_parses_input_json_delta() {
        use tokio_stream::StreamExt;
        let data = b"event: content_block_delta\ndata: {\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"a\\\":1}\"}}\n\n".to_vec();
        let stream = StaticByteStream {
            data: vec![data],
            idx: 0,
        };
        let mut sse = anthropic_sse_stream(stream);
        let chunk = sse.next().await.unwrap().unwrap();
        assert_eq!(chunk.tool_calls.len(), 1);
        assert_eq!(chunk.tool_calls[0].arguments_delta, "{\"a\":1}");
    }

    #[tokio::test]
    async fn sse_stream_unknown_delta_type_is_skipped() {
        use tokio_stream::StreamExt;
        let _guard = always_on_tracing_guard();
        // An unknown delta type is warned about and produces None from
        // parse_sse_event, so the stream keeps polling the inner stream until
        // it ends.
        let data =
            b"event: content_block_delta\ndata: {\"delta\":{\"type\":\"unknown_delta\"}}\n\n"
                .to_vec();
        let stream = StaticByteStream {
            data: vec![data],
            idx: 0,
        };
        let mut sse = anthropic_sse_stream(stream);
        assert!(sse.next().await.is_none());
    }

    /// An `error` event ends the whole collection with the API's message,
    /// where before it was dropped and the stream then ended without a stop
    /// reason, which read as a dropped connection.
    #[tokio::test]
    async fn an_anthropic_error_frame_ends_the_stream_with_its_message() {
        let sse = concat!(
            "event: message_start\ndata: {\"message\":{\"usage\":{\"input_tokens\":7}}}\n\n",
            "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n",
        );
        let stream = anthropic_sse_stream(StaticByteStream {
            data: vec![sse.as_bytes().to_vec()],
            idx: 0,
        });
        let err = crate::collect_stream(Box::pin(stream)).await.unwrap_err();
        let text = err.to_string();
        assert!(text.contains("overloaded_error"), "{text}");
        assert!(text.contains("Overloaded"), "{text}");
        assert!(!text.contains("connection-dropped"), "{text}");
    }

    #[tokio::test]
    async fn sse_stream_ends_with_incomplete_buffer_returns_none() {
        use tokio_stream::StreamExt;
        // No trailing "\n\n", so the event never completes.
        let data = b"event: content_block_delta\ndata: {\"delta\":{}}".to_vec();
        let stream = StaticByteStream {
            data: vec![data],
            idx: 0,
        };
        let mut sse = anthropic_sse_stream(stream);
        assert!(sse.next().await.is_none());
    }

    #[tokio::test]
    async fn infer_stream_body_error_propagates_as_stream_item_error() {
        // Send a Content-Length larger than the actual body and close the
        // connection early - reqwest's body stream then yields a real
        // Err(reqwest::Error) mid-stream, exercising the framed stream's
        // Poll::Ready(Some(Err(e))) branch with a genuine error (not a
        // hand-built one - reqwest::Error has no public constructor).
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = leviath_testkit::bind_local().await;
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buf = [0u8; 8192];
            let _ = socket.read(&mut buf).await;
            let response =
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nshort";
            let _ = socket.write_all(response).await;
            let _ = socket.flush().await;
            let _ = socket.shutdown().await;
        });

        let provider = provider_with_url(format!("http://{}", addr));
        let mut stream = provider.infer_stream(&simple_request()).await.unwrap();
        use tokio_stream::StreamExt;
        let result = stream.next().await;
        assert!(result.is_some());
        assert!(result.unwrap().is_err());
    }

    #[tokio::test]
    async fn sse_stream_parses_trailing_event_left_in_buffer_after_stream_end() {
        use tokio_stream::StreamExt;
        // Two complete "\n\n"-terminated events arrive in a single byte
        // chunk: the first has no "data:" line (parse_sse_event consumes it
        // but returns None), the second is a real content_block_delta. The
        // top-of-loop parse_sse_event check consumes+discards the first
        // event, then polls the inner stream again for more data - which
        // immediately reports the stream as ended (this is the only chunk).
        // That exercises the "stream ended, try to parse any remaining
        // data" fallback, which finds the still-buffered second event.
        let data = b"event: ping\n\nevent: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n".to_vec();
        let stream = StaticByteStream {
            data: vec![data],
            idx: 0,
        };
        let mut sse = anthropic_sse_stream(stream);
        let chunk = sse.next().await.unwrap().unwrap();
        assert_eq!(chunk.delta, "hi");
        assert!(sse.next().await.is_none());
    }

    /// A character the transport cut in two arrives whole, and bytes that
    /// could never be UTF-8 are marked rather than dropped with their frame.
    #[tokio::test]
    async fn sse_stream_keeps_a_split_character_and_marks_bad_bytes() {
        use tokio_stream::StreamExt;
        let mut first =
            b"event: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"o"
                .to_vec();
        first.extend_from_slice(&[0xFF, 0xE5, 0xAE]);
        let mut second = vec![0x8C];
        second.extend_from_slice(b"k\"}}\n\n");
        let stream = StaticByteStream {
            data: vec![first, second],
            idx: 0,
        };
        let mut sse = anthropic_sse_stream(stream);
        let chunk = sse.next().await.unwrap().unwrap();
        assert_eq!(chunk.delta, "o\u{FFFD}\u{5B8C}k");
    }

    #[test]
    fn cache_ttl_ephemeral_1h_value_and_beta_header() {
        // A provider configured for a 1-hour cache TTL emits the extended-TTL
        // cache_control value and the extended-cache beta header.
        let provider = AnthropicProvider {
            client: reqwest::Client::new(),
            api_key: "k".to_string(),
            base_url: "http://localhost".to_string(),
            rate_limiter: None,
            capability_overrides: HashMap::new(),
            cache_ttl: CacheTtl::Ephemeral1h,
            learned: Default::default(),
            extra_headers: Vec::new(),
            list_priced: true,
        };
        assert_eq!(
            provider.cache_control_value(),
            serde_json::json!({ "type": "ephemeral", "ttl": "1h" })
        );
        let beta = provider
            .header_pairs()
            .into_iter()
            .find(|(name, _)| *name == "anthropic-beta")
            .map(|(_, value)| value);
        assert_eq!(beta.as_deref(), Some("extended-cache-ttl-2025-04-11"));
    }

    #[test]
    fn count_cache_control_handles_body_without_system_or_messages() {
        // Exercises both `if let Some(..)` false paths (no "system"/"messages"
        // arrays present).
        assert_eq!(count_cache_control(&serde_json::json!({})), 0);
    }

    #[test]
    fn dump_request_ignores_write_failure_when_dir_is_a_file() {
        // Point `dir` at an existing regular file so `create_dir_all` and the
        // subsequent `fs::write` both fail, exercising the write-failure
        // (skip) branch of dump_request.
        let file =
            std::env::temp_dir().join(format!("lev-dump-not-a-dir-{}.tmp", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        dump_request(&serde_json::json!({ "a": 1 }), Some(file.to_str().unwrap()));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn with_overrides_wires_the_rate_limiter() {
        // The daemon path constructs providers exclusively through
        // with_overrides, so a rate limit that stops here is a rate limit
        // nobody gets.
        let cfg = crate::provider::RateLimitConfig {
            requests_per_minute: 5,
            tokens_per_minute: 1_000,
        };
        let limited = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
            HashMap::new(),
            Some(&cfg),
        );
        assert!(limited.rate_limiter.is_some());
        let unlimited = AnthropicProvider::with_overrides(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
            HashMap::new(),
            None,
        );
        assert!(unlimited.rate_limiter.is_none());
    }

    /// Message roles are passed through untouched, including ones this API
    /// rejects. That is the contract callers have to build against: Anthropic
    /// accepts only `user` and `assistant` in `messages`, and nothing here
    /// rescues a `system` role by lifting it into the top-level field.
    ///
    /// Worth pinning because a caller did exactly that. Run titling put its
    /// instruction in a `role: "system"` message, which every OpenAI-shaped
    /// provider accepts and this one 400s, so no run on the default provider
    /// was ever titled - and the failure was swallowed as a best-effort miss.
    #[test]
    fn build_request_body_passes_message_roles_through_untouched() {
        let provider = AnthropicProvider::new(reqwest::Client::new(), "k".to_string());
        let request = InferenceRequest {
            system: vec![],
            messages: vec![crate::Message {
                role: "system".to_string(),
                content: "be brief".to_string().into(),
                cache_breakpoint: false,
                reasoning: None,
            }],
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 16,
            temperature: 0.0,
            tools: Vec::new(),
            extra: serde_json::Value::Null,
            request_timeout_secs: None,
        };

        let body = provider.build_request_body(&request);

        assert_eq!(body["messages"][0]["role"], "system");
        assert!(
            body.get("system").is_none(),
            "a system *message* is not promoted to the system field: {body}"
        );
    }

    // ─── message markers ────────────────────────────────────────────────────

    /// The property the whole thing rests on: a marker sits at the same place
    /// next request, so the entry it wrote is looked up exactly where it was
    /// left rather than relying on how far back the provider will search.
    ///
    /// A marker placed relative to the *end* fails this - it moves every turn by
    /// however much the turn appended, and once that step exceeds the lookback
    /// the lookup can never reach the previous entry again. That is absorbing,
    /// because the step does not shrink, and it is what the anchoring avoids.
    #[test]
    fn a_growing_conversation_keeps_a_marker_where_the_last_one_was() {
        // Each turn appends a dozen-plus content blocks, as a parallel read
        // does: one assistant turn plus six two-block tool exchanges.
        let mut counts: Vec<usize> = vec![1, 1];
        let mut previous: Vec<usize> = Vec::new();
        let mut misses = 0usize;
        for turn in 0..10 {
            counts.push(1);
            counts.extend(std::iter::repeat_n(2, 6));
            let at: Vec<usize> = message_cache_breakpoints(&counts, 2)
                .iter()
                .map(|i| counts[..=*i].iter().sum::<usize>())
                .collect();
            if turn > 0 && !previous.is_empty() && !at.iter().any(|p| previous.contains(p)) {
                misses += 1;
            }
            previous = at;
        }
        // The failure this guards against is *absorbing*: once the marker
        // outruns the lookback it never gets back inside it, so every later call
        // misses. One miss is the handover from the short-conversation fallback
        // to the first anchor and costs a single write.
        assert!(misses <= 1, "{misses} turns found no previous marker");
    }

    /// Consecutive markers stay within the lookback of one another, so even the
    /// newest one is reachable from the entry behind it.
    #[test]
    fn markers_are_never_further_apart_than_the_lookback() {
        let counts: Vec<usize> = (0..60).map(|_| 2).collect();
        let at: Vec<usize> = message_cache_breakpoints(&counts, 4)
            .iter()
            .map(|i| counts[..=*i].iter().sum::<usize>())
            .collect();
        for pair in at.windows(2) {
            assert!(
                pair[1] - pair[0] <= CACHE_LOOKBACK_BLOCKS + 1,
                "{pair:?} is further apart than the lookback"
            );
        }
    }

    /// A single message can be larger than the stride. It is indivisible, so it
    /// takes one marker and the anchor advances past every multiple it covers -
    /// rather than trying to place several markers on one message.
    #[test]
    fn one_message_larger_than_the_stride_takes_one_marker() {
        let counts = vec![1, 200, 1];
        assert_eq!(message_cache_breakpoints(&counts, 4), vec![1]);
    }

    /// A conversation too short to reach the first anchor still gets a marker at
    /// its end. Blocks are what the lookback counts, but tokens are what make
    /// content worth caching, and two messages holding a large file read are
    /// only two blocks.
    #[test]
    fn a_short_conversation_still_gets_one_marker() {
        assert_eq!(message_cache_breakpoints(&[1, 1, 1], 4), vec![2]);
    }

    #[test]
    fn message_markers_respect_a_zero_budget() {
        let counts: Vec<usize> = (0..60).map(|_| 2).collect();
        assert!(message_cache_breakpoints(&counts, 0).is_empty());
    }

    /// This vendor claims the models it serves, and declines the rest.
    ///
    /// `serves_model` is what decides where a bare model name resolves, so a
    /// provider that over-claims wins a model it cannot run. Deciding it from
    /// the capability table did exactly that: the table answers how big a
    /// context window to assume, its fallback for an unknown model is a guess,
    /// and a guess is indistinguishable from a real entry. Measured, `google`
    /// claimed `claude-opus-5`.
    #[test]
    fn it_claims_its_own_models_and_no_one_elses() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        );
        assert_eq!(
            provider.serves_model("claude-opus-5"),
            Some("claude-opus-5".to_string()),
            "its own model"
        );
        assert!(
            provider.serves_model("gemini-3.1-pro-preview").is_none(),
            "gemini-3.1-pro-preview belongs to another vendor"
        );
        assert!(
            provider.serves_model("gpt-5.5").is_none(),
            "gpt-5.5 belongs to another vendor"
        );
        assert!(
            provider.serves_model("grok-4.6").is_none(),
            "grok-4.6 belongs to another vendor"
        );
        assert!(
            provider.serves_model("not-a-real-model-xyz").is_none(),
            "a model nobody has"
        );
        // A Claude the catalogue names is listed; a newer one is a guess
        // until the listing names it.
        let (known, _) = CATALOG[0];
        assert_eq!(provider.lists_model(known).as_deref(), Some(known));
        assert_eq!(provider.lists_model("claude-opus-99"), None);
        assert_eq!(
            provider.serves_model("claude-opus-99").as_deref(),
            Some("claude-opus-99")
        );
        provider.learned.replace(
            [("claude-opus-99".to_string(), Default::default())]
                .into_iter()
                .collect(),
        );
        assert_eq!(
            provider.lists_model("claude-opus-99").as_deref(),
            Some("claude-opus-99")
        );
    }

    /// A streamed tool call arrives as one call, with its id and its arguments
    /// on the same call.
    ///
    /// Regression: `content_block_start` numbered the call and then advanced
    /// the counter, so the `input_json_delta` events that followed - the
    /// call's own arguments - were filed under the *next* index. One tool_use
    /// block came back as two calls: the id and the name with no arguments,
    /// and the arguments with no id. The empty id went into the conversation
    /// and Anthropic rejected the following turn with
    /// `messages.0.content.1.tool_use.id: String should match pattern
    /// ^[a-zA-Z0-9_-]+$`, which killed every streamed run that used a tool.
    #[tokio::test]
    async fn a_streamed_tool_call_keeps_its_id_and_its_arguments_together() {
        let sse = concat!(
            "event: content_block_start\ndata: {\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
            "event: content_block_delta\ndata: {\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Checking.\"}}\n\n",
            "event: content_block_start\ndata: {\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_01ABC\",\"name\":\"current_time\"}}\n\n",
            "event: content_block_delta\ndata: {\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"tz\\\":\"}}\n\n",
            "event: content_block_delta\ndata: {\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"utc\\\"}\"}}\n\n",
            "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":9}}\n\n",
        );
        let stream = anthropic_sse_stream(StaticByteStream {
            data: vec![sse.as_bytes().to_vec()],
            idx: 0,
        });
        let response = crate::collect_stream(Box::pin(stream)).await.unwrap();

        assert_eq!(response.content, "Checking.");
        assert_eq!(
            response.tool_calls.len(),
            1,
            "one tool_use block is one tool call, got {:?}",
            response.tool_calls
        );
        assert_eq!(response.tool_calls[0].id, "toolu_01ABC");
        assert_eq!(response.tool_calls[0].name, "current_time");
        assert_eq!(
            response.tool_calls[0].arguments,
            serde_json::json!({ "tz": "utc" })
        );
    }

    /// Two tool calls in one reply keep their own ids and their own arguments.
    ///
    /// The single-call case would also pass with the counter simply never
    /// advancing, which would merge a parallel pair into one call.
    #[tokio::test]
    async fn two_streamed_tool_calls_stay_apart() {
        let sse = concat!(
            "event: content_block_start\ndata: {\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_first\",\"name\":\"web_search\"}}\n\n",
            "event: content_block_delta\ndata: {\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"q\\\":\\\"a\\\"}\"}}\n\n",
            "event: content_block_start\ndata: {\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_second\",\"name\":\"web_fetch\"}}\n\n",
            "event: content_block_delta\ndata: {\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"url\\\":\\\"b\\\"}\"}}\n\n",
            "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":9}}\n\n",
        );
        let stream = anthropic_sse_stream(StaticByteStream {
            data: vec![sse.as_bytes().to_vec()],
            idx: 0,
        });
        let response = crate::collect_stream(Box::pin(stream)).await.unwrap();

        assert_eq!(response.tool_calls.len(), 2);
        assert_eq!(response.tool_calls[0].id, "toolu_first");
        assert_eq!(
            response.tool_calls[0].arguments,
            serde_json::json!({ "q": "a" })
        );
        assert_eq!(response.tool_calls[1].id, "toolu_second");
        assert_eq!(
            response.tool_calls[1].arguments,
            serde_json::json!({ "url": "b" })
        );
    }

    /// An event stream that numbers nothing still keeps two calls apart.
    ///
    /// Anthropic numbers every content block, so this is the defensive arm:
    /// the fix may not lean on the `index` field being there.
    #[tokio::test]
    async fn unnumbered_events_still_keep_two_calls_apart() {
        let sse = concat!(
            "event: content_block_start\ndata: {\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_first\",\"name\":\"web_search\"}}\n\n",
            "event: content_block_delta\ndata: {\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"q\\\":\\\"a\\\"}\"}}\n\n",
            "event: content_block_start\ndata: {\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_second\",\"name\":\"web_fetch\"}}\n\n",
            "event: content_block_delta\ndata: {\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"url\\\":\\\"b\\\"}\"}}\n\n",
            "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":9}}\n\n",
        );
        let stream = anthropic_sse_stream(StaticByteStream {
            data: vec![sse.as_bytes().to_vec()],
            idx: 0,
        });
        let response = crate::collect_stream(Box::pin(stream)).await.unwrap();

        assert_eq!(response.tool_calls.len(), 2);
        assert_eq!(response.tool_calls[0].id, "toolu_first");
        assert_eq!(
            response.tool_calls[0].arguments,
            serde_json::json!({ "q": "a" })
        );
        assert_eq!(response.tool_calls[1].id, "toolu_second");
        assert_eq!(
            response.tool_calls[1].arguments,
            serde_json::json!({ "url": "b" })
        );
    }
}

#[cfg(feature = "anthropic")]
#[cfg(test)]
mod learned_tests {
    use super::*;
    use crate::provider::LimitsSource;
    use leviath_testkit::{spawn_mock_sequence, spawn_mock_server};

    fn provider_at(url: String) -> AnthropicProvider {
        AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "test-key".to_string(),
        )
        .with_base_url(Some(url))
    }

    /// The endpoint pages at twenty by default, so reading one page leaves a
    /// catalogue past that silently short. Both pages have to land, and the
    /// limits the listing reports outrank the table's.
    #[tokio::test]
    async fn priming_reads_every_page_and_what_each_says() {
        let page_one = br#"{"data":[
            {"type":"model","id":"claude-opus-5","display_name":"Claude Opus 5",
             "created_at":"2026-07-24T00:00:00Z","max_input_tokens":2000000,"max_tokens":256000}
        ],"has_more":true,"first_id":"claude-opus-5","last_id":"claude-opus-5"}"#;
        let page_two = br#"{"data":[
            {"type":"model","id":"claude-sonnet-5","display_name":"Claude Sonnet 5",
             "max_input_tokens":0,"max_tokens":null}
        ],"has_more":false}"#;
        let (url, _bodies) = spawn_mock_sequence(vec![
            (200, "OK", page_one.to_vec()),
            (200, "OK", page_two.to_vec()),
        ])
        .await;
        let provider = provider_at(url);
        assert_eq!(provider.served_catalog(), None, "unprimed: cannot say");
        let table = provider.capabilities("claude-opus-5");

        provider.prime_capabilities().await.expect("primes");

        let mut catalog = provider.served_catalog().expect("primed");
        catalog.sort();
        assert_eq!(catalog, ["claude-opus-5", "claude-sonnet-5"]);

        let opus = provider.capabilities("claude-opus-5");
        assert_eq!(opus.max_context_tokens, 2_000_000);
        assert_eq!(opus.max_output_tokens, 256_000);
        assert_eq!(opus.limits_source, LimitsSource::Api);
        assert_eq!(
            opus.supports_temperature, table.supports_temperature,
            "the listing says nothing about temperature, so the table's answer stands"
        );

        let sonnet = provider.capabilities("claude-sonnet-5");
        assert_eq!(
            sonnet.limits_source,
            LimitsSource::Builtin,
            "zero and null are the listing not saying"
        );
    }

    /// One fetch feeds both the runtime and the picker, and the picker sees
    /// what the listing carried beyond capabilities.
    #[tokio::test]
    async fn the_listing_is_answered_from_what_priming_read() {
        let body = br#"{"data":[
            {"type":"model","id":"claude-haiku-4-5","display_name":"Claude Haiku 4.5",
             "created_at":"2025-10-15T00:00:00Z","max_input_tokens":200000,"max_tokens":64000}
        ],"has_more":false}"#;
        // One response only: a second fetch would be answered with a 500.
        let (url, _bodies) = spawn_mock_sequence(vec![(200, "OK", body.to_vec())]).await;
        let provider = provider_at(url);

        let listed = provider.list_models().await.expect("lists");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "claude-haiku-4-5");
        assert_eq!(listed[0].provider, "anthropic");
        assert_eq!(listed[0].display_name.as_deref(), Some("Claude Haiku 4.5"));
        assert_eq!(listed[0].released, Some(1_760_486_400));
        assert!(listed[0].learned);
        assert_eq!(listed[0].capabilities.max_context_tokens, 200_000);

        let again = provider
            .list_models()
            .await
            .expect("answered from the store");
        assert_eq!(again.len(), 1);
    }

    /// A page without a `data` array is the listing being wrong, not empty.
    #[tokio::test]
    async fn a_page_without_data_is_an_error() {
        let url = spawn_mock_server(200, "OK", br#"{"has_more":false}"#).await;
        let provider = provider_at(url);
        let err = provider.prime_capabilities().await.unwrap_err();
        assert!(err.to_string().contains("data"), "{err}");
        assert_eq!(provider.served_catalog(), None);
    }

    /// A stage's effort reaches Claude as `output_config.effort`: at a level
    /// the listing names when it named the model, else by the id's rule.
    #[test]
    fn effort_follows_the_listing_then_the_id() {
        use leviath_core::Effort;
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        );
        assert_eq!(
            provider.effort_extra("claude-opus-5", Effort::Low),
            serde_json::json!({ "output_config": { "effort": "low" } })
        );
        assert!(
            provider
                .effort_extra("claude-haiku-4-5", Effort::Low)
                .is_null()
        );
        let listed = |levels: Vec<&str>| crate::learned::LearnedModel {
            reasoning_efforts: Some(levels.into_iter().map(str::to_string).collect()),
            ..Default::default()
        };
        provider.learned.replace(std::collections::HashMap::from([
            (
                "claude-sonnet-5".to_string(),
                listed(vec!["medium", "high"]),
            ),
            ("claude-haiku-4-5".to_string(), listed(vec![])),
        ]));
        assert_eq!(
            provider.effort_extra("claude-sonnet-5", Effort::Low),
            serde_json::json!({ "output_config": { "effort": "medium" } })
        );
        assert!(
            provider
                .effort_extra("claude-haiku-4-5", Effort::Low)
                .is_null()
        );
    }
}

#[cfg(test)]
mod billing_tests {
    use super::stream::{parse_sse_event, usage_of};
    use super::*;
    use crate::TokenUsage;
    use leviath_core::cost::{CallCost, CostUnknown};
    use serde_json::json;

    #[test]
    fn a_usage_object_says_how_the_call_is_billed() {
        let usage = usage_of(&json!({
            "input_tokens": 100,
            "cache_read_input_tokens": 30,
            "cache_creation_input_tokens": 20,
            "output_tokens": 7,
            "cache_creation": { "ephemeral_5m_input_tokens": 5, "ephemeral_1h_input_tokens": 15 },
            "service_tier": "standard",
            "inference_geo": "global",
            "speed": "standard"
        }));
        assert_eq!(
            (
                usage.prompt_tokens,
                usage.cached_tokens,
                usage.cache_write_tokens,
                usage.completion_tokens
            ),
            (100, 30, 20, 7)
        );
        assert_eq!(usage.terms.cache_write_1h_tokens, 15);
        assert_eq!(usage.terms.service_tier.as_deref(), Some("standard"));
        assert!(usage.terms.extra_terms.is_empty());
        assert!(!usage.terms.whole);
    }

    #[test]
    fn a_server_tool_a_region_or_a_speed_is_a_term_the_rates_do_not_cover() {
        let usage = usage_of(&json!({
            "input_tokens": 10,
            "output_tokens": 2,
            "server_tool_use": { "web_search_requests": 2, "web_fetch_requests": 1 },
            "inference_geo": "us",
            "speed": "fast"
        }));
        assert_eq!(
            usage.terms.extra_terms,
            [
                "web_search_requests",
                "web_fetch_requests",
                "inference_geo:us",
                "speed:fast"
            ]
        );
        let rates = crate::ModelPricing::flat(1.0, 1.0);
        assert_eq!(
            usage.cost(Some(&rates)),
            CallCost::Unknown(CostUnknown::UnmodelledTerms)
        );
        // No searches made, and a region the reply could not name: ordinary.
        let plain = usage_of(&json!({
            "input_tokens": 10,
            "server_tool_use": { "web_search_requests": 0 },
            "inference_geo": "not_available"
        }));
        assert!(plain.terms.extra_terms.is_empty());
    }

    #[test]
    fn the_closing_event_is_the_running_total_once_it_repeats_the_input() {
        let mut tool_index: Option<usize> = None;
        // The output count alone: the slice `message_start` left out.
        let mut buffer = "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":42}}\n\n".to_string();
        let slice = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap()
            .tokens
            .unwrap();
        assert!(!slice.terms.whole);
        // With the input counts repeated, it replaces what came before.
        let mut buffer = "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"input_tokens\":90,\"cache_read_input_tokens\":10,\"output_tokens\":42}}\n\n".to_string();
        let total = parse_sse_event(&mut buffer, &mut tool_index)
            .unwrap()
            .unwrap()
            .tokens
            .unwrap();
        assert!(total.terms.whole);
        let started = TokenUsage::new(80, 10, 0, 0);
        let call = started.merged(total);
        assert_eq!(
            (
                call.prompt_tokens,
                call.cached_tokens,
                call.completion_tokens
            ),
            (90, 10, 42)
        );
    }

    /// The closing event may repeat the input count and leave the cache
    /// counts out, or send them as `null`. What it leaves out stands as the
    /// message opened with it: a cache read that was billed stays billed.
    #[test]
    fn the_closing_event_replaces_only_the_counts_it_carries() {
        use super::stream::{Turn, parse_turn_event};
        let opening = "event: message_start\ndata: {\"message\":{\"id\":\"msg_1\",\"usage\":{\"input_tokens\":80,\"cache_read_input_tokens\":1000,\"cache_creation_input_tokens\":200,\"output_tokens\":1,\"cache_creation\":{\"ephemeral_1h_input_tokens\":200}}}}\n\n";
        for closing in [
            "{\"input_tokens\":95,\"output_tokens\":42}",
            "{\"input_tokens\":95,\"cache_read_input_tokens\":null,\"cache_creation_input_tokens\":null,\"output_tokens\":42}",
        ] {
            let mut turn = Turn::default();
            let mut buffer = opening.to_string();
            let started = parse_turn_event(&mut buffer, &mut turn)
                .unwrap()
                .unwrap()
                .tokens
                .unwrap();
            let mut buffer = format!(
                "event: message_delta\ndata: {{\"delta\":{{\"stop_reason\":\"end_turn\"}},\"usage\":{closing}}}\n\n"
            );
            let total = parse_turn_event(&mut buffer, &mut turn)
                .unwrap()
                .unwrap()
                .tokens
                .unwrap();
            let call = started.merged(total);
            assert_eq!(
                (
                    call.prompt_tokens,
                    call.cached_tokens,
                    call.cache_write_tokens,
                    call.completion_tokens,
                    call.terms.cache_write_1h_tokens,
                ),
                (95, 1000, 200, 42, 200),
                "{closing}"
            );
        }
        // A closing event whose input count is `null` repeats nothing.
        let mut turn = Turn::default();
        let mut buffer = "event: message_delta\ndata: {\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"input_tokens\":null,\"output_tokens\":7}}\n\n".to_string();
        let slice = parse_turn_event(&mut buffer, &mut turn)
            .unwrap()
            .unwrap()
            .tokens
            .unwrap();
        assert!(!slice.terms.whole);
        assert_eq!(slice.completion_tokens, 7);
    }

    /// A trailing slash on the base URL names the same endpoint, so
    /// Anthropic's list prices still apply.
    #[test]
    fn a_trailing_slash_on_the_base_url_is_still_anthropics_endpoint() {
        let client = crate::provider::build_http_client(None).expect("a test client builds");
        let slashed = AnthropicProvider::new(client.clone(), "k".to_string())
            .with_base_url(Some(format!("{DEFAULT_BASE_URL}/")));
        assert!(slashed.list_priced);
        let proxied = AnthropicProvider::new(client, "k".to_string())
            .with_base_url(Some("https://gw.corp/v1".to_string()));
        assert!(!proxied.list_priced);
    }

    #[tokio::test]
    async fn the_opening_event_names_the_call_and_the_model_and_drops_its_output_count() {
        let trace = crate::CallTrace::new();
        let chunk = trace
            .scope(async {
                let mut tool_index: Option<usize> = None;
                let mut buffer = "event: message_start\ndata: {\"message\":{\"id\":\"msg_1\",\"model\":\"claude-sonnet-5-20260115\",\"usage\":{\"input_tokens\":25,\"cache_creation_input_tokens\":5,\"output_tokens\":3,\"cache_creation\":{\"ephemeral_1h_input_tokens\":5}}}}\n\n".to_string();
                parse_sse_event(&mut buffer, &mut tool_index)
                    .unwrap()
                    .unwrap()
            })
            .await;
        assert_eq!(trace.seen().call_id.as_deref(), Some("msg_1"));
        let tokens = chunk.tokens.unwrap();
        assert_eq!(tokens.completion_tokens, 0, "the call's own comes later");
        assert_eq!((tokens.prompt_tokens, tokens.cache_write_tokens), (25, 5));
        assert_eq!(tokens.terms.cache_write_1h_tokens, 5);
        assert_eq!(
            tokens.terms.model.as_deref(),
            Some("claude-sonnet-5-20260115")
        );
    }

    #[tokio::test]
    async fn a_reply_that_parsed_keeps_its_usage_whatever_comes_of_it() {
        let provider = AnthropicProvider::new(
            crate::provider::build_http_client(None).expect("a test client builds"),
            "k".to_string(),
        );
        let trace = crate::CallTrace::new();
        let response = trace
            .scope(async {
                provider
                    .parse_response(&json!({
                        "model": "claude-sonnet-5-20260115",
                        "content": [{ "type": "text", "text": "hi" }],
                        "stop_reason": "end_turn",
                        "usage": { "input_tokens": 9, "output_tokens": 4, "service_tier": "priority" }
                    }))
                    .unwrap()
            })
            .await;
        assert_eq!(
            response.tokens_used.terms.model.as_deref(),
            Some("claude-sonnet-5-20260115")
        );
        assert_eq!(
            response.tokens_used.terms.service_tier.as_deref(),
            Some("priority")
        );
        let seen = trace.seen();
        assert!(seen.whole);
        assert_eq!(seen.usage.map(|u| u.prompt_tokens), Some(9));
    }
}
