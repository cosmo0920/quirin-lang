# MISSING-CONTRACTS-52-COMPRESS-PARSER-REGEX

USER DECISION 2026-12-04: work the queue rows five at a time (this is batch
r132, card R132-52). This card is queue row **#52** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `36efb14d0` and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card changes one provider
contract module only: no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-52-COMPRESS-PARSER-REGEX** (R132-52; USER DECISION 2026-12-04; queue row #52; [report](../../reports/missing-contracts-52-compress-parser-regex/README.md)). The new provider module `quirin-provider-fluent-bit:fluent_bit/compress_parser_strptime.qv` declares seven of the nine row-52 candidates in resource contract v1, each against its body at `1a9b0d532` (all defined directly in `src/`). `flb_gzip_compress` and `flb_zstd_compress` write a fresh non-NULL `flb_malloc` buffer through `out_data` on a `0` return only, released by `flb_free`; `flb_parser_decoder_do` writes its msgpack buffer (`nullable`) through `out_buf` on `0` and leaves it unwritten on -1; `flb_decompression_context_create` returns an owned nullable context, released by the declared `flb_decompression_context_destroy`; `flb_decompress` borrows all its arguments (its three decompressors were each read); `flb_decompression_context_get_append_buffer` returns `resource_return_borrowed_from(context, nullable)`, a pointer into the context's input buffer; `flb_strptime` returns `resource_return_interior(buf, nullable)` (the `strchr` precedent). Two are omitted fail-closed and recorded as vocabulary follow-ups: `flb_parser_do`, whose `>= 0` written / `< 0` unwritten partition fails for inputs over `INT_MAX` bytes because the JSON and CRI back-ends convert a length to `int` after writing the slot (C04.13 admits no size premise), and `flb_regex_parse`, which invokes a callback it stores in `result` itself (the call sites' callbacks allocate and retain, uncontracted) and frees `result->region`. Call sites re-measured at `1a9b0d532` equal the queue's (80 calls / 49 files). The crate was pinned with 0 flexible (451 pinned, 7 added, insertions only); five declarations are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity, and `flb_decompress` and `flb_decompression_context_create` were read at those trees (no snappy arm, custody unchanged) and pinned there with `--function`. The prediction is `route system` / `none`: no system or census unit calls a candidate.

## Declarations

Module `quirin-provider-fluent-bit:fluent_bit/compress_parser_strptime.qv`.
Every declared function is defined directly in `src/` (`flb_gzip.c`,
`flb_zstd.c`, `flb_compression.c`, `flb_parser_decoder.c`,
`flb_strptime.c`), so the module sits at `contracts/fluent_bit/` (one
module per source directory; existing modules are not moved or extended).
The module is named for what it declares; `flb_regex_parse` is omitted.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_gzip_compress` | `src/flb_gzip.c:160-255` | `in_data`, `in_len`, `out_len` borrowed; `out_data`: `resource_out(nonnull)` on `0`, unwritten otherwise | none (`int`) |
| `flb_zstd_compress` | `src/flb_zstd.c:37-61` | as `flb_gzip_compress` | none (`int`) |
| `flb_decompression_context_create` | `src/flb_compression.c:165-237` | `algorithm`, `input_buffer_size` borrowed | `resource_return_owned(nullable)`, released by `flb_decompression_context_destroy` |
| `flb_decompress` | `src/flb_compression.c:239-304` | `context`, `output_buffer`, `output_length` borrowed | none (`int`) |
| `flb_decompression_context_get_append_buffer` | `src/flb_compression.c:71-81` | `context` borrowed | `resource_return_borrowed_from(context, nullable)` |
| `flb_parser_decoder_do` | `src/flb_parser_decoder.c:215-549` | `decoders`, `in_buf`, `in_size`, `out_size` borrowed; `out_buf`: `resource_out(nullable)` on `0`, unwritten otherwise | none (`int`) |
| `flb_strptime` | `src/flb_strptime.c:247-251`, `:254-816` | `buf`, `fmt`, `tm` borrowed | `resource_return_interior(buf, nullable)` |

The module header cites every fact by file and line. The points that
decided the modes:

- **The three out-slot functions** use the return-code disposition
  (C04.13). The compressors are the bodies R131-50 already read as the
  targets of `flb_aws_compression_compress`: every failure returns -1
  without writing `*out_data`, and `0` follows the write of a fresh non-NULL
  `flb_malloc` block. `flb_parser_decoder_do` returns -1 before any write
  (`:256`, `:293`) and 0 after writing its msgpack sbuffer (`:534`) or the
  merged one (`merge_record_and_extra_keys` fails only before writing,
  `:171-174`, and writes at `:205`). The sbuffer may be NULL when every
  pack failed to allocate, so the slot is `nullable`. All three buffers are
  released by `flb_free`.
- **`flb_decompression_context_create`** frees everything it allocated
  through `flb_decompression_context_destroy` on each failure and returns
  NULL (`:193`, `:210`, `:220`); otherwise the fresh unstored context. Its
  release, `flb_decompression_context_destroy`, is already declared
  (`teardown_oauth_pipe_net.qv`, row #17).
- **`flb_decompress`** dispatches on `context->algorithm` to a closed set of
  three decompressors, each read (`flb_gzip_decompressor_dispatch`,
  `flb_zstd_decompressor_dispatch`, static `decompress_snappy_dispatch`).
  The snappy scratch buffer lives and dies in the inner context. The gzip
  body step leaves `output_buffer` in `miniz_stream.next_out`
  (`src/flb_gzip.c:913`); every later use reassigns it first and
  `mz_inflateEnd` frees only the stream state, so the stale value is never
  dereferenced. This is listed under NOT CLAIMED rather than hidden.
- **The append buffer** is a pointer into `context->input_buffer`, a heap
  block the context owns, reached by member reads (`:77`); a later
  `flb_decompression_context_resize_buffer` reallocates it. C04.3.4's
  borrowed result fits: it owns nothing, any later call naming the context
  ends the borrow, and passing it to a release is refused, never accused.
  The rule-13a body check accepts the `return &context->read_buffer[...]`
  shape.
- **`flb_strptime`** only advances a cursor that starts at `buf` and returns
  it or NULL, as `strchr` does. Its writes of static or libc zone names
  into `tm` and its file-static parse state move no custody.

## Omissions

- **`flb_parser_do`** (18 calls / 13 files). It dispatches to five parser
  back-ends (`src/flb_parser.c:1788-1814`). Each returns -1 (or another
  negative value from LTSV/logfmt) before writing `*out_buf`, and a
  non-negative byte count after writing an owned msgpack buffer, so the
  disposition would be `ge 0` written / `lt 0` unwritten. That partition
  fails for inputs longer than `INT_MAX` bytes: the JSON back-end returns
  `(int) consumed` (`src/flb_parser_json.c:128`, `:185`, `:192`, `:246`;
  `consumed` is a `size_t`, unbounded on the yyjson path) and the CRI
  back-end returns `end_of_line - in_buf` as `int` (`src/flb_parser_cri.c:215`),
  both after `*out_buf` was written, so a negative return can carry custody.
  C04.13 invariant 7 admits no size premise beside a disposition, so the
  declaration cannot be bounded. The JSON back-end also writes `NULL` into
  the slot on one -1 arm (`:159`), which the "unwritten" reading tolerates
  (the slot becomes untracked) but is noted. Omitted fail-closed; follow-up
  below.
- **`flb_regex_parse`** (8 calls / 7 files). It stores `cb_match` and `data`
  in the caller's `struct flb_regex_search` (`src/flb_regex.c:304-305`),
  runs `onig_foreach_name` whose static helper calls `result->cb_match`
  synchronously, then frees `result->region` (`:309`), the region
  `flb_regex_do` left there. The callbacks at the call sites allocate and
  retain into `data` (`filter_kubernetes` stores `flb_strndup` copies into
  its metadata, `in_tail` inserts into a hash table, the content modifiers
  insert into a `cfl_kvlist`), and none has a contract, so the effects are
  unproven. The invocation goes through a member the callee itself stored,
  not the `fnptr` parameter `resource_callback_invoked` describes, and the
  region release is a release of a member of a borrowed record that no v1
  clause states. Omitted fail-closed (the brief's "read first").

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (calls/files in Fluent
Bit `src/` and `plugins/`, definition and comment lines dropped). Every
figure equals the queue row's: `flb_gzip_compress` 26/21, `flb_parser_do`
18/13, `flb_regex_parse` 8/7, `flb_strptime` 7/4, `flb_parser_decoder_do`
5/5, `flb_decompress` 4/4, `flb_decompression_context_create` 4/4,
`flb_zstd_compress` 4/4, `flb_decompression_context_get_append_buffer` 4/3
(80 calls / 49 files). Without the comment filter three figures are higher
(20/13, 11/5, 5/3): the extra lines are comments and the definitions of
`flb_strptime` and the append-buffer getter. Each candidate has one
definition in `src/` and a prototype in `include/fluent-bit/`; none is a
macro or static inline, and none was already declared under `providers/`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`dd2faf4e5`) after the probe (`439d8d518`) and before the
semantic commit. [scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt): no fluent-bit-system
unit references a candidate. The lifecycle-census units call none.

**Not measured by this card.** Per the batch brief, this card does not run
the fluent-bit-system route, opt-in current or the full-route audits; the
integrator measures the batch once. No moved row and no Unknown -> Safe
move is claimed.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 451 pinned, 0 flexible (444
  before), the seven new entries added. The first attempt, before any
  sync, refused with `QI014` (the new module was not yet in the inventory);
  the first `contracts.py sync` then exited 1 with "stale lock" lines for
  the seven functions and asked for the pin, as designed.
- Live routes' revisions (USER DECISION 2026-12-05).
  [scripts/live_check.sh](scripts/live_check.sh) runs `quirin-audit pin
  --source-root <tree> --check --crate quirin-provider-fluent-bit` (read
  only). Five of the seven were in force at all three revisions through the
  `1a9b0d532` identity. `flb_decompress` and
  `flb_decompression_context_create` were not (source changed in
  `src/flb_compression.c`). [scripts/revdiff.sh](scripts/revdiff.sh) shows
  that `flb_compression.c`, `flb_gzip.c` and `flb_zstd.c` are byte-identical
  across the three live trees. There the context has no snappy arm,
  `flb_decompress` dispatches only to the gzip and zstd decompressors
  (`flb_compression.c:221-241` at `66910c10`), and the zstd dispatcher
  decompresses one frame with `ZSTD_decompressDCtx` into `output_buffer`.
  The gzip body step has the same stale `next_out` store as at `1a9b0d532`.
  `flb_decompression_context_create` (`:151-219`) allocates and unwinds
  exactly as at `1a9b0d532` minus the snappy arm. Custody is unchanged, so
  both were pinned there with `--function`
  ([scripts/live_pin.sh](scripts/live_pin.sh); exit 0 at each, "new
  identity" at `66910c10`, then recorded beside it at `046accf6` and
  `6d12f29c`). Re-check:

  | Revision | Route | This card's 7 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 5 through the `1a9b0d532` identity, 2 recorded, 0 not in force | 121 recorded, 305 via another revision, 25 not in force, 0 stale |
  | `046accf6` | system | 5 through the `1a9b0d532` identity, 2 recorded, 0 not in force | 180 recorded, 247 via another, 24 not in force, 0 stale |
  | `6d12f29c` | slice | 5 through the `1a9b0d532` identity, 2 recorded, 0 not in force | 36 recorded, 391 via another, 24 not in force, 0 stale |

  Each check exits 1. The not-in-force entries all belong to earlier cards,
  none to this one. Logs:
  `private/mc52/{check,pinfn}-{66910c10,046accf6,6d12f29c}.log`. The final
  `contracts.lock` diff is insertions only (261 lines).
- The module was registered by hand in the module commit:
  `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`, sorted,
  between `cf_ra_cond_ext.qv` and `config_format/cf_ra_cond_ext.qv`) and
  `cycle19-resource-contracts.json` (end of the fluent-bit group).
- No host path was written under `providers/`. No `#view_of` was added, so
  `quirin-audit views --check` does not apply.

## Files likely to conflict

R132-54 also adds a module to `quirin-provider-fluent-bit`:

- `providers/quirin-provider-fluent-bit/contracts.lock` and
  `contract-inventory.lock`: resolve by re-running pin and sync, or by the
  union of `pinned` entries.
- `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`, after
  `cf_ra_cond_ext.qv`) and `cycle19-resource-contracts.json` (end of the
  fluent-bit group): keep every card's line.
- `providers/contract-load-path.json`, if sync rewrites it.
- `docs/reports/INDEX.md`: regenerate.
- The row #52 line of `missing-contracts-queue.md` (this card's own row
  only).

## Follow-ups

- **Size premise beside a return-code disposition (vocabulary).** A bound
  such as "the length argument is at most `INT_MAX`" that C04.13 would admit
  beside `resource_on_return`, or a disposition over the unconverted
  length. It would admit `flb_parser_do` (18 calls / 13 files: `in_tail`,
  `filter_parser`, `filter_kubernetes`, `in_syslog`, `in_tcp`, `in_udp`,
  `in_exec`, `in_stdin`, `in_docker_events`, `in_exec_wasi`,
  `src/multiline/flb_ml.c`) as `ge 0` written / `lt 0` unwritten.
- **Callee-stored synchronous callback over a search record
  (vocabulary).** `flb_regex_parse` invokes the callback through
  `result->cb_match`, which it stores itself, and releases
  `result->region`, which `flb_regex_do` stored (`flb_regex_do` is
  declared borrowing `result`, so the region is untracked today). Covering
  it needs member custody for `struct flb_regex_search.region` across
  `flb_regex_do` / `flb_regex_parse` / `flb_regex_results_release`, and
  contracts for the seven static callback candidates (8 call sites, listed
  above).
- **Base `contract_loader` failure (for the integrator).** Base
  `36efb14d0` fails `qcore-compiler::test::contract_loader`
  (`production_contracts_preserve_the_previous_resource_modes`,
  `compiler/tests/contract_loader.rs:1465`). Main's `83e0c6719`
  (counted-users) added `when(dispatch_state == …)` guarded exit clauses to
  `flb_output_task_singleplex_enqueue` in `output_singleplex.qv` without
  updating the test's pinned expectation, which still has the two unguarded
  exits. This card does not touch that module or test. The integrate tip's
  full gate will fail the same way until the pin is updated deliberately
  (invariant 5).
- **Compressor scratch on failure** (`src/flb_gzip.c:226`) is already
  recorded by R131-50; not repeated.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc52/` and
`private/gate/` (`private/gate/gate.json`). The scoped gate ran on tree
`53e1f6112` (module commit `91001294a` plus the records); this table was
committed after it.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 36efb14d0` (scoped; never `--full`/`--landing`) | 1 | 16 of 17 steps exit 0. fmt and Clippy (root, scoped) 0. **rust-suite 101: 279 units, 3,547 passed, 1 failed, 10 ignored** (3,786 s). The failure is `qcore-compiler::test::contract_loader` `production_contracts_preserve_the_previous_resource_modes` on `flb_output_task_singleplex_enqueue`; it comes from the base, see Follow-ups. Probes 0; Python 861 tests OK; provider packages built (26,502 s, mostly queue wait) and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (6,536 s); provider fmt 0; provider Clippy 0 |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed, 0 failed |
| `providers/contracts.py sync` (before pin / after pin) | 1 / 0 | the first asks for the pin, as designed |
| `providers/contracts.py check` | 0 | |
| `quirin-audit pin --crate quirin-provider-fluent-bit` at `1a9b0d532` | 0 | 451 pinned, 0 flexible, 7 added (first attempt before sync: 2, `QI014`) |
| `quirin-audit pin --function flb_decompress --function flb_decompression_context_create` at `66910c10` / `046accf6` / `6d12f29c` | 0 / 0 / 0 | identities recorded |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | this card's 7 in force at each |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

`contracts.py check` and the crate test ran before the scoped gate, so
nothing rebuilt `target/` under its rust-suite. The only Rust change is
the `src/lib.rs` `CONTRACTS` entry and no test fixture changed, so neither
Windows-target Clippy nor the LLP64 scan applies. No Lean change. The
fluent-bit-system route, opt-in current and the pinned routes were not run
(per the batch brief).
