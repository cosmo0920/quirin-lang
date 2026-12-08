# MISSING-CONTRACTS-55-MPACK-READER

USER DECISION 2026-12-04 (work the queue five rows at a time; batch r132,
rows #52-#56). Queue row **#55** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R132-55. Base `36efb14d0`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. This card adds one provider
contract module and changes no analyser code, rule or Lean.

## Increment

**MISSING-CONTRACTS-55-MPACK-READER** (USER DECISION 2026-12-04; batch r132, card R132-55; queue row #55; [report](../../reports/missing-contracts-55-mpack-reader/README.md)). One new `quirin-provider-mpack` module, `mpack/reader.qv`, sits beside the landed `writer.qv` (mirroring `src/mpack/` of the bundled copies). It declares six of the eight row-55 candidates in resource contract v1. Each body was read at `1a9b0d532` in all four bundled mpack copies: the amalgamation, which Fluent Bit's own units build, and the cmetrics, ctraces and cprofiles copies, which are byte-identical to one another. Five of them borrow `reader` and every scalar and have `resource_return_none()`: `mpack_reader_error` (an external-linkage `MPACK_INLINE` returning the error), `mpack_reader_flag_error`, `mpack_skip_bytes`, `mpack_discard` and `mpack_done_ext` (an `MPACK_INLINE` no-op without tracking). This is the reading of the landed reader primitives, on the same callback boundary. `mpack_reader_init_data` stores `data` and `data + count` in the reader, so it also carries `resource_retained_by(data, reader)` (C04.14) and sits in the retaining table. Two are omitted fail-closed. `mpack_read_tag` returns an `mpack_tag_t` structure by value, which C04.1 does not admit. `mpack_reader_remaining` writes a pointer into the reader's retained buffer through a `const char **` slot. Call sites re-measured at `1a9b0d532`: 21/3, 14/3, 6/2, 5/1, 5/1, 5/1, 4/1, 4/1, the queue's figures. The six new entries were pinned with `--function`: 40 pinned (34 before), 0 flexible, additions only. `contracts.py sync` and `check` exit 0. All six are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. This card measured nothing (the integrator measures the batch once) and claims no moved row. Prediction `route system` / `none`.

## Declarations

| Function | Body (amalgamation / cmetrics copy) | Parameters | Result |
|---|---|---|---|
| `mpack_reader_init_data` | `mpack.c:2823-2836` / `:2124-2137` | `reader`, `data`, `count` borrowed; `resource_retained_by(data, reader)` | `resource_return_none()` |
| `mpack_reader_error` | `mpack.h:4708-4710` / `:3780-3782` (`MPACK_INLINE`) | `reader` borrowed | none (`mpack_error_t`, `u32`) |
| `mpack_reader_flag_error` | `mpack.c:2979-2988` / `:2280-2289` | `reader`, `error` borrowed | none |
| `mpack_skip_bytes` | `mpack.c:3161-3177` / `:2462-2478` (+ straddle `:3130-3159` / `:2431-2460`) | `reader`, `count` borrowed | none |
| `mpack_done_ext` | `mpack.h:5125-5127` / `:4197-4199` (`MPACK_INLINE`) | `reader` borrowed | none |
| `mpack_discard` | `mpack.c:3757-3798` / `:3050-3091` | `reader` borrowed | none |

- `MPACK_INLINE` is `inline`/`extern inline` with external linkage, and
  `mpack.c:33` emits the definitions (`mpack.h:1248-1286`). It is not
  `static inline`. The landed `writer.qv` declares the same kind of
  definition (`mpack_done_array`, the tag accessors), and the pin records the
  `mpack.h` definition sites.
- `mpack_reader_init_data` zeroes the reader, sets `reader->data = data` and
  `reader->end = data + count`, allocates nothing and installs no callback.
  Every later read through the reader reads `data`'s object, so `data` is a
  retained non-owning pointer (C04.14, shape (b)). The holder `reader` is a
  local `&reader` at all five Fluent Bit sites. Under rule 12t, a stack-frame
  holder with an unrebound caller formal at `data` is discharged, and the
  `(const char *) data + offset` actual at `src/flb_mp.c:989` refuses as
  `retention-undecided`. No `resource_holder_reset` is claimed:
  `mpack_reader_destroy` leaves `reader->data` set.
- `mpack_reader_flag_error` stores the error once, clamps `end` to `data`
  and calls `reader->error_fn` if one is installed. `mpack_skip_bytes` and
  `mpack_discard` move only the reader's position and error. Without a fill
  function, which no audited reader has, the straddle path flags
  `mpack_error_invalid` and returns. `mpack_discard` recurses over compound
  elements into a local `mpack_tag_t`.
- Callbacks: the probe finds no `mpack_reader_set_*` call and no
  callback-installing initialiser in Fluent Bit's `src`, `plugins` and
  `include`, nor in the cmetrics, ctraces and cprofiles sources. The
  declarations hold for readers initialised by `mpack_reader_init_data`.
  This is the boundary `writer.qv` already states for its reader primitives
  (W46-METRIC-TRACE-CALLBACK-PREMISES).
- Tracking is off. The only compile-database entry defining
  `DEBUG`/`_DEBUG` is `lib/lwrb/dev/main.c`, which includes no mpack.
  `MPACK_EXTENSIONS` (needed by `mpack_done_ext`) is defined by
  `CMakeLists.txt:730` and the amalgamation's `CMakeLists.txt:6`.

The module header cites these facts by line and lists what it does not claim:
readers with installed callbacks, `count` against `data`'s length,
well-formed input, non-nullness, and thread safety.

## Omissions

| Function | Body | Reason (fail-closed) |
|---|---|---|
| `mpack_read_tag` | `mpack.c:3699-3740` / `:2992-3033` | Returns `mpack_tag_t`, a structure, by value. C04.1 admits only scalar, pointer and `unit` results. Follow-up `MPACK-STRUCT-RESULT-BY-VALUE`, already named in `writer.qv`. With 21 of the row's 64 calls, this is the largest remaining blocker. |
| `mpack_reader_remaining` | `mpack.c:2965-2977` / `:2266-2278` | When `data` is non-NULL, it writes `reader->data` through `const char **data`. That pointer points into the buffer the reader retains, not into `*reader`. A C04.16 derived out slot from `reader` would tie its lifetime to the wrong object and miss a release of the real buffer. A plain borrowed slot would hide the write. All 5 Fluent Bit calls pass NULL, but C04.5.1 does not let a premise select a NULL actual. Follow-up `MPACK-READER-REFERENCED-BUFFER-RESULT`, already named in `writer.qv`. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (comment lines
excluded); every figure matches the queue's.

| Function | Calls/files | Units |
|---|---|---|
| `mpack_read_tag` | 21/3 | `flb_mp.c`, `flb_time.c`, `flb_lua.c` |
| `mpack_reader_error` | 14/3 | same |
| `mpack_discard` | 6/2 | `flb_mp.c`, `flb_time.c` |
| `mpack_done_ext` | 5/1 | `flb_mp.c` |
| `mpack_reader_init_data` | 5/1 | `flb_mp.c` |
| `mpack_reader_remaining` | 5/1 | `flb_mp.c` |
| `mpack_reader_flag_error` | 4/1 | `flb_mp.c` |
| `mpack_skip_bytes` | 4/1 | `flb_mp.c` |

All eight are real functions: six are out-of-line in `mpack.c`, and two are
external-linkage `MPACK_INLINE` definitions in `mpack.h`. All four copies
spell the same prototypes. Before this card, none of the eight was declared
in resource v1 (no `extern fn` anywhere under `providers/` or `contract/`).
The bundled decoders also call five of the names:

- `mpack_read_tag` 22 times and `mpack_reader_error` 46 times;
- `mpack_reader_init_data` 4 times, `mpack_reader_remaining` 4 times and
  `mpack_reader_flag_error` 2 times.

The calling files are `cmt_mpack_utils.c`, `cmt_decode_msgpack.c`,
`cmt_otlp_metadata.c`, `ctr_mpack_utils.c`, `ctr_decode_msgpack.c`,
`cprof_mpack_utils.c` and `cprof_decode_msgpack.c`.

[scripts/unit_refs.sh](scripts/unit_refs.sh) writes
[run/probe-unit-refs.txt](run/probe-unit-refs.txt). None of the r128
lifecycle-census units and none of the r129 system units calls a candidate.

## Measurement

The prediction is in [PREDICTION.md](PREDICTION.md) (`route system` /
`none`), committed in `62e933a5f` before the semantic commit `198b18e5e`. The
system route reads no call of a declared function. Outside it, a cmetrics,
ctraces or cprofiles decoder row whose only uncontracted leaves are
`mpack_reader_error` or `mpack_reader_flag_error` could move Unknown -> Safe.
Most of those rows also call the omitted `mpack_read_tag`.

**Not measured by this card.** Per the batch brief, the integrator measures
the batch once. No moved row is claimed.

## Pin and provider checks

- `python3 providers/contracts.py sync` before the pin exited 1 and asked for
  the pin, as designed.
- The first `quirin-audit pin --source-root <1a9b0d532> --crate
  quirin-provider-mpack` (exit 0) also added a `1a9b0d532` identity to all
  34 landed `writer.qv` entries. Their source at that revision was never
  reviewed for them, and the brief allows no change to existing entries. So
  `contracts.lock` was restored and the pin was rerun with `--function` for
  the six new names only: exit 0, 40 pinned, 0 flexible, and the lock diff
  is 332 added lines and no removed ones. Pinning the writer entries at
  `1a9b0d532` is left as a follow-up.
- `contracts.py sync`, then `check`: exit 0 / 0. `contract-inventory.lock`
  lists `mpack/reader.qv` with 6 declarations and 23 clauses (6 + 3 + 4 + 4
  + 3 + 3, in declaration order): `mpack_reader_init_data` in `retaining`, the other five in
  `functions`. `contract-load-path.json` gained the module.
- `src/lib.rs` `CONTRACTS` gained `mpack/reader.qv` in sorted position, by
  hand. So did `cycle19-resource-contracts.json`, at the end of the mpack
  group (145 to 146 modules). The crate README's module count and both
  descriptions now say "writer and reader".
- No host path appears in the changed files under `providers/`. There is no
  `#view_of`, so neither `views --sync` nor `views --check` was run.

### Live routes' revisions (USER DECISION 2026-12-05)

`quirin-audit pin --source-root <tree> --check --crate quirin-provider-mpack`
(read only):

| Revision | Crate summary | This card's six declarations |
|---|---|---|
| `66910c10` | exit 1: 34 recorded, 6 in force through another revision, 0 not in force, 0 stale | all 6 in force through the `1a9b0d532` identity |
| `046accf6` | exit 1: 34 recorded, 6 in force through another revision, 0 not in force, 0 stale | all 6 in force through the `1a9b0d532` identity |
| `6d12f29c` | exit 1: 0 recorded, 40 in force through another revision, 0 not in force, 0 stale | all 6 in force through the `1a9b0d532` identity |

Each exit 1 comes only from "not recorded" lines. No `--function` pin and no
revision-specific omission was needed. The logs are
`private/r132-55/check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

- `cycle19-resource-contracts.json`: one line after `mpack/writer.qv`. The
  other r132 cards append to their own crates' groups.
- `providers/contract-load-path.json`: regenerate with `contracts.py sync`.
- `docs/reports/INDEX.md`: regenerate.
- The row #55 line of `missing-contracts-queue.md`.

No other r132 card touches `quirin-provider-mpack`.

## Follow-ups

- **`MPACK-STRUCT-RESULT-BY-VALUE`** (vocabulary). `mpack_read_tag` (21
  Fluent Bit calls in 3 files, plus 22 in the bundled decoders) and
  `mpack_peek_tag` return an `mpack_tag_t` by value. A custody-free
  aggregate result, admitted when the record type has no pointer members or
  when its pointer members are declared borrowed, would cover them. It would
  also cover the CTraces and CMetrics helpers that hand a tag on.
- **`MPACK-READER-REFERENCED-BUFFER-RESULT`** (vocabulary).
  `mpack_reader_remaining` (5 calls, all NULL, plus 4 in the decoders) and
  `mpack_read_bytes_inplace` return or write a pointer into the buffer a
  holder retains. Two extensions would cover them: an out slot or result
  derived from the object a declared `resource_retained_by` ties to the
  holder, or a NULL-literal premise on a slot parameter.
- **`writer.qv` entries at `1a9b0d532`.** The 34 landed entries have no
  `1a9b0d532` identity. They are in force at the live revisions through
  their own identities. A `pin` without `--function` would add the
  `1a9b0d532` identity; that needs a review at that revision first.
- **Base test expectation.** `compiler/tests/contract_loader.rs:814` needs
  the guarded `flb_output_task_singleplex_enqueue` exit clauses from
  `83e0c6719` (the scoped gate failure above).
- **Stale comment.** `writer.qv`'s NOT CLAIMED note says
  `mpack_reader_init_data` is undeclared. It is now declared, in
  `reader.qv`. The landed module is left unchanged.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are in the worktree's `private/r132-55/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release --locked -p qcore-audit` (build slot) | 0 | |
| `providers/contracts.py sync` (before the pin) | 1 | asks for the pin, as designed |
| `quirin-audit pin ... --crate quirin-provider-mpack --function` ×6 | 0 | 40 pinned, 0 flexible; +6, no entry changed |
| `providers/contracts.py sync` / `check` | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 / 1 / 1 | the six are in force at each; only "not recorded" lines |
| `scripts/gate_scope.py --base 36efb14d0` (scoped; run on `198b18e5e`) | 1 | 16 of 17 steps exit 0: submodules, fmt, Clippy (5 scoped targets), both reevaluation probes, Python 861 tests, provider package build (483 s), verify-all and verify `qcore.libevent`, provider workspace tests 190 passed / 0 failed / 1 ignored (9,157 s; includes `quirin-provider-mpack`), provider fmt, provider Clippy (13,092 s). `rust-suite` exit 101: 279 units, 3,547 passed, 1 failed, 10 ignored (833 s); the failure is below |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | would write `docs/development/increments/wave-48-part13.md` |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

**The one failure is in the base, not in this card.**
`qcore-compiler::test::contract_loader`
`production_contracts_preserve_the_previous_resource_modes` fails at
`compiler/tests/contract_loader.rs:1465` on `flb_output_task_singleplex_enqueue`.
The loaded contract carries four `dispatch_state`-guarded user-exit clauses,
and the test's expectation (`:814`) still has the two unguarded ones. Main's
`83e0c6719` (counted-users, on the base `36efb14d0`) changed
`output_singleplex.qv` and did not update that expectation. The r131 record
notes that this commit was never gated. This card touches neither the file nor
the function. The fix belongs to the integrator or a follow-up, not to a row
card. Log: `private/gate/rust-suite/qcore-compiler_test_contract_loader.stdout.log`.

The only Rust change is the data-only `CONTRACTS` table in `src/lib.rs`, so
Windows-target Clippy was not run (the precedent of the r131 row cards). No
test fixture changed: the LLP64 scan over `git diff --name-only
36efb14d0...HEAD -- '*tests*'` has no input. There is no Lean change.
