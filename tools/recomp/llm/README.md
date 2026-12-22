# llm: name lifted routines with a language model

The lifter names a routine only when the routine map gives a name at confidence 65 or more; every other routine is
`fn_<address>`. `llmnames.py` reads a lifter output directory and, for each routine whose name is missing or below the
threshold, asks a model for a short snake_case name, a one-line summary and the parameter names that are obvious.
The prompt asks for what a firmware author would have written: a subsystem prefix and a verb or noun, usually 1 to 3 words
(`env_get`, `scsi_alloc_cmd`), named for the routine's purpose rather than the mechanics of its body, in the vocabulary of the
neighbours it is shown. Names are ours and need not match SGI's; behaviour is the contract. It reads `manifest.json` and `routines/*.rs`
(the lifter README's "Output" section) and writes a names file. Python 3 standard library only.

## Run

```
export secret-store_BASE_URL=...  secret-store_TOKEN=...      # the secret-store gateway, API mode (the key: see below)
tools/recomp/llm/llmnames.py LIFTED [-o names.llm.json] [--model luna|terra|sol|haiku|sonnet|opus|NAME] [--cap 20] [--jobs 4]
                             [--mode cluster|routine] [--sample N | --only ADDR,...] [--threshold 65] [--applied NAMES] [--dry-run]
tools/recomp/llm/llmnames.py models          # every model id the gateway lists, with the alias and list price known here
```

`--mode cluster` (the default) names each call-graph cluster's missing names in one call, so a group gets one vocabulary and
each routine sees its callers' and callees' names outside the group; a routine in no cluster is named alone. `--mode routine`
makes one call per routine. `--dry-run` counts what would be asked and the worst-case cost and sends nothing.

Model aliases are the newest of each line the gateway lists: `luna` is `gpt-6-luna`, `terra` `gpt-6.1-terra`, `sol`
`gpt-6.2-sol`, `haiku` `claude-haiku-5-5`, `sonnet` `claude-sonnet-5-6`, `opus` `claude-opus-5-6` (run `llmnames.py models`
for the current list; do not guess an id). `claude-*` models use the Anthropic Messages API and the rest the OpenAI Responses
API, both through the gateway's `/v1` paths. The token is never written or printed, and is cut out of error text.

## The key

`secret-store_TOKEN` wins when it is set. Otherwise, if `secret-store_OP_REF` is an `op://VAULT/ITEM/FIELD` reference, the client
runs `op read --no-newline` on it once per run and keeps the value in memory. `op` must already be signed in the way you normally
sign it in (the desktop app integration, or `labhost` in the environment); the tool reads no credential file.
A service-account token avoids a biometric prompt on every call. If `op` fails, its own message is shown, never the value.
`secret-store_BASE_URL` is still needed.

## What the model sees

For each routine: its lifted Rust (without the module header and register-file wrapper, cut at `--max-lines`), its callers
and callees with their current names (and the map's low-confidence candidate, when there is one), and the device registers
whose KSEG0/KSEG1 address appears in the code, named from `regs/IMAGE.json` (`--regs` points elsewhere). `regs/o2.json`
holds the CRIME and MACE blocks at the bases shoji's `crime` and `mace` crates use. `--applied` shows names from an
earlier names file in place of `fn_` names.

## Limits

- Spending cap, `--cap` USD (default 20), enforced from token counts: before a call is sent its worst case (an input
  estimate at 2.5 characters per token plus `--max-output`) is reserved, and a call that would take spent plus reserved
  past the cap is not sent; later routines are left in `unnamed` with the reason. Actual usage replaces the reservation
  when the reply arrives. A call that fails with no reply is charged nothing. The prices (USD per million tokens,
  input and output) are the vendors' published standard-tier list prices, read 2026-12-21, in `PRICES`: luna 0.10 and 0.50,
  terra 1 and 5, sol 2 and 10, haiku 0.10 and 0.50, sonnet 2 and 10, opus 4 and 20. The gateway reports no prices; pass
  `--price-in` and `--price-out` to change them. Any other model needs both. A prompt past the short-price limit
  (272k tokens for the OpenAI models, 100k for haiku 5.5) is billed at a higher rate, so it is refused, not priced wrongly.
- Cache: one file per routine under `llm-cache` beside the names file (`--cache`), keyed by the model, the prompt version and
  the hash of the routine's lifted text with its own name blanked, so applying a name does not change it. A rerun sends
  nothing and costs nothing. The key does not include neighbours' names.
- `--jobs` calls at a time (at most 8). A 429 waits for the gateway's `Retry-After` (at most 60 s, three times); nothing else
  is retried, and a failed routine goes into `unnamed`.
- Output order is by address whatever order the replies came back in. A name the model gives that a routine already has,
  or another routine got, takes the routine's address as a suffix, as the lifter does for clashing map names.

## Names file

```
{"schema": 1, "image": "o2", "model": "gpt-6-luna", "source": "llm",
 "names": {"0x8100a7e4": {"name": "find_value_after_equals", "summary": "...",
                          "params": [{"index": 0, "name": "string_ptr", "type": "*const u8"}]}},
 "unnamed": {"0x81000370": "spending cap reached"}}
```

Keyed by routine address. A name that is not snake_case, is a Rust keyword or looks like `fn_<hex>` is refused, and a
parameter whose index is past the routine's argument count, whose name is a keyword or a placeholder (`a0`, `arg1`), or
whose type is empty is dropped. Beside it, `NAMES.report.json` has the calls, cached count, tokens and cost of the run. The lifter does not read this file
yet.

## Evaluation

```
tools/recomp/llm/llmnames.py eval LIFTED [-o eval.llm.json] [--models luna,sol,...] [--judges opus,sol] [--judge-runs 2]
                             [--modes cluster|routine|cluster,routine] [--sample 100] [--cluster-size 16]
                             [--cap 5] [--ledger FILE] [--dry-run]
```

Names must read coherently across the image, not only one routine at a time, and are checked against SGI's own as a held-out
reference: the manifest's `chips_name` (the chips repository's names, from SGI's PROM). The reference is never shown to the
naming model. The routines under test are blinded first (`Image.blind`): their names, the map's candidate for them and any
mention of either in a routine's text are replaced with `fn_<address>`, and every prompt is checked for the reference names, in any
letter case, before a call is made; a hit stops the run. `--dry-run` does only that, and counts the sample and its input tokens.

Sample: clusters (`context.clusters`) are call-graph neighbourhoods of at most `--cluster-size` routines within `--window` bytes of
their first routine, the PROM being linked in object order. Clusters with at least `--min-held` confident reference names are spread
over the image until `--sample` routines are covered; every routine in them that has a confident name is held out and named blind,
along with the ones that never had one (those are named but not scored). The sample depends only on the image and these options,
so every namer and every rerun gets the same one.

Modes, both naming the same routines:
- `cluster` (the default): one call per cluster, with every member's Rust, the calls inside it and each routine's callers and
  callees outside it, asked for one vocabulary: one word per concept, one verb per kind of action, one subsystem.
- `routine`: the ordinary one-call-per-routine naming, neighbours shown as `fn_` names.

`--models` takes several namers; each is evaluated on the sample under one spending cap, and the report compares them.

Judges: a panel (`--judges`, default the newest Opus and Sol), each answering every question `--judge-runs` times (default 2;
a repeat is a new call, not a cache hit). Judges see only names, summaries and calls, never which model named them. A namer is
left out of the panel when it is a member, so no model judges its own names; a namer from the same family as a judge is not
excluded, so compare the per-judge means too. Scores are the mean over the panel of each judge's mean over its runs, with the
judges' disagreement beside it, and the table gives each judge's own mean too. Judges differ in strictness (in the first
bake-off the Opus judge scored about 0.03 to 0.06 higher than Sol on the same names), so a namer that sits on the panel and
is judged by the other member alone is compared with the rest through the per-judge columns, not the panel mean. The
judges' disagreement: `spread` is the gap between the judges' overall means, `run_spread` the largest gap between one
judge's runs, `clear_disagreement` the share of names two judges scored two verdict steps or more apart.

Scores, per namer, per mode, per cluster and for the image:
- agreement: a judge sees only the reference, our name and our summary and says same, similar, related or unrelated (scored
  1, 2/3, 1/3, 0); the lexical score is the Dice score over name tokens (snake and camel case split, a shared prefix of three letters
  matches). A pair no judge answered is counted as unjudged, not as zero.
- coherence: a judge sees a cluster's held-out names with their summaries and the calls among them, and scores terminology, verbs
  and domain from 1 to 5 (reported as the mean over 5), with the problems it found. The same score is given to SGI's own names for
  the same routines (names only, there being no summaries) as the ceiling to compare against.
- length: characters and words per name over the held-out routines the namer named, beside SGI's names for the same routines
  (`length_all` counts every name given, held out or not).
- cost and latency: dollars for naming and for judging, and seconds per naming call.

The report has a table per namer and mode, five best and five worst pairs, ten held-out routines side by side across namers with
SGI's name, and tokens, cost and seconds by phase. The cap covers every call of the run; replies are cached, so a rerun is free.
`--ledger FILE` keeps the total spent across runs and the cap then covers the total, so a second invocation (the best two
namers in routine mode, say) cannot spend past the same cap. The report's `cap.basis` says where the prices came from.

## Test

```
cd tools/recomp/llm && python3 -m unittest test_llmnames test_evalnames
```

Offline: a fake client covers the prompts, the cap, the cache, the names file, the blinding and the evaluation, and a local HTTP
server covers both wire formats, the 429 handling and the token scrubbing.
