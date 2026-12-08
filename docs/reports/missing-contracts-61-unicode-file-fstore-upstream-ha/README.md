# MISSING-CONTRACTS-61-UNICODE-FILE-FSTORE-UPSTREAM-HA

USER DECISION 2026-12-04, restated 2026-12-08 (work the queue five rows at a
time; batch r133, rows #57-#61). Queue row **#61** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R133-61. Base `035b4637c`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. There is no analyser code, rule
or Lean change, only two provider contract modules.

## Increment

**MISSING-CONTRACTS-61-UNICODE-FILE-FSTORE-UPSTREAM-HA** (USER DECISION 2026-12-04; batch r133, card R133-61; queue row #61; [report](../../reports/missing-contracts-61-unicode-file-fstore-upstream-ha/README.md)). Two new `quirin-provider-fluent-bit` modules, split by source directory, declare all eight row-61 candidates in resource contract v1. Each body was read at `1a9b0d532`. `fluent_bit/unicode/unicode_file_fstore_ha.qv` declares `flb_convert_to_local_internal` and `flb_convert_to_utf_internal`: every argument is borrowed, and the converter is called during the call only, with an internal code point, as `resource_callback_invoked_or_default(conv_func, _)`. Ten of the twelve callers pass a literal `NULL`, which invokes nothing. The two gb18030 callers pass static scalar maps. `fluent_bit/unicode_file_fstore_ha.qv` declares six functions. `flb_file_read` returns an owned nullable sds, released by `flb_sds_destroy`. `flb_fstore_create` returns an owned nullable store, released by `flb_fstore_destroy`; `path` is borrowed because chunkio copies it. `flb_fstore_file_inactive` releases `fsf` (nonnull), the reading of the landed `flb_fstore_file_delete`. `flb_upstream_ha_node_get` returns a node borrowed from `ctx` (nullable). `flb_hash_table_create_with_ttl` returns an owned nullable table with the custody of the landed `flb_hash_table_create`. `flb_hash_table_set_case_sensitivity` only borrows. Nothing is omitted. Call sites re-measured at `1a9b0d532`: 6/6, 6/6, 5/5, 5/4, 5/4, 5/4, 5/2 and 5/2. None is a macro or a static inline. Pinned with 0 flexible: 463 entries, 455 before, additions only. `contracts.py sync` and `check` exit 0. All eight are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. This card did not measure: the integrator measures the batch once. Prediction: `route system` / `none`, `route slice` / `none`.

## Declarations

The row spans two source directories, so it is split by directory under one
base name (module placement mirrors the source directory):

- `fluent_bit/unicode_file_fstore_ha.qv`: the six functions defined directly
  in `src/`;
- `fluent_bit/unicode/unicode_file_fstore_ha.qv`: the two defined in
  `src/unicode/flb_conv.c`.

Each module header cites every body by file:line and lists what is NOT
CLAIMED.

| Function | Body (`1a9b0d532`) | Clauses |
|---|---|---|
| `flb_convert_to_local_internal` | `src/unicode/flb_conv.c:376-461` | every argument borrowed; `resource_callback_invoked_or_default(conv_func, _)`; `resource_return_none()` |
| `flb_convert_to_utf_internal` | `src/unicode/flb_conv.c:467-546` | the same |
| `flb_fstore_create` | `src/flb_fstore.c:479-525` | `path`, `store_type` borrowed; `resource_return_owned(nullable)` |
| `flb_file_read` | `src/flb_file.c:52-97` | `path` borrowed; `resource_return_owned(nullable)` |
| `flb_fstore_file_inactive` | `src/flb_fstore.c:238-256` | `fs` borrowed; `resource_released(fsf, nonnull)`; `resource_return_none()` |
| `flb_upstream_ha_node_get` | `src/flb_upstream_ha.c:87-110` | `ctx` borrowed; `resource_return_borrowed_from(ctx, nullable)` |
| `flb_hash_table_create_with_ttl` | `src/flb_hash_table.c:139-152` | scalars borrowed; `resource_return_owned(nullable)` |
| `flb_hash_table_set_case_sensitivity` | `src/flb_hash_table.c:217-224` | `ht`, `status` borrowed; `resource_return_none()` |

- **The two converters.** Each walks its input and writes converted bytes
  and a NUL into the caller's output buffer. It reads the radix tree and the
  combined map (`bsearch` with a static comparator). It calls `conv_func`
  only as `(*conv_func)(char_code)` with a code point it computed, and only
  when `conv_func` is non-NULL. It never stores the pointer, and it
  allocates, frees and retains nothing. The form is
  `resource_callback_invoked_or_default` (contract spec C04.19), not
  `resource_callback_invoked`, because 10 of the 12 callers pass a literal
  `NULL`: under the plain form a `NULL` actual is an open set and refuses.
  The other two (`flb_utf8_and_gb18030.c:191`, `:207`) pass the static
  scalar maps `flb_conv_18030_to_utf8` / `flb_conv_utf8_to_18030`. A
  designator actual stands only where its candidate has a contract in force
  (an in-unit summary), and the declaration is withdrawn in `flb_conv.c`, the
  defining unit (`callback-withdrawn`). This is the first `_or_default`
  declaration outside `quirin-provider-openssl`.
- **`flb_fstore_create`.** `cio_create` copies `path` (`strdup`,
  `lib/chunkio/src/chunkio.c:162`) and keeps no pointer to the stack options,
  so `path` is borrowed. The file's static `log_cb` (`flb_fstore.c:27-44`,
  log calls only) is registered into the internal chunkio context, not into
  caller state. Every failure returns `NULL` after destroying what it made.
  A `load_references` failure is ignored, and `fs` is still returned with
  what it mapped reachable from `fs`. The owned result is released by the
  declared `flb_fstore_destroy` (`kv_fstore_lock_engine.qv`).
- **`flb_file_read`.** The `FILE *` is closed on every path after `fopen`.
  The result is a fresh sds or `NULL`, released by the declared
  `flb_sds_destroy`. `src/flb_file_win32.c` defines no `flb_file_read`.
- **`flb_fstore_file_inactive`.** It is the body of the landed
  `flb_fstore_file_delete` (`io_hash_metrics_fstore.qv`) with `CIO_FALSE`:
  it closes the chunk reference when linked, then unconditionally unlinks
  and frees `fsf` and its members. It returns 0 and reads nothing of `fs`.
  It has the same declaration.
- **`flb_upstream_ha_node_get`.** It returns `NULL` on an empty list,
  otherwise an element of `ctx->nodes` (round-robin through
  `mk_list_entry_next`), and records it in `ctx->last_used_node`. Nodes are
  freed only by `flb_upstream_ha_destroy(ctx)`.
- **Hash table helpers.** `flb_hash_table_create_with_ttl` returns `NULL`
  exactly when the landed `flb_hash_table_create` (`http_upstream_tls_ht.qv`,
  owned nullable) does. Otherwise it writes `cache_ttl` and returns that
  table, released by the declared `flb_hash_table_destroy`. The custody is
  identical to the landed constructor's (the brief's "vs the landed
  constructors" note). `flb_hash_table_set_case_sensitivity` writes one flag.

## Omissions

None. All eight candidates have unconditional custody on every path. No
vocabulary follow-up is needed. Custody traits (C04.23), `RefinesView` and
`resource_return_owned_unless` were considered and do not apply: no
candidate registers into a registry, refines a view, or selects an arm by
an argument. None of the eight is non-returning.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) produces
[run/probe-call-sites.txt](run/probe-call-sites.txt). It excludes
definitions, prototypes and comment lines. The figures reproduce the queue
row.

| Function | Calls/files |
|---|---|
| `flb_convert_to_local_internal` | 6/6 |
| `flb_convert_to_utf_internal` | 6/6 |
| `flb_fstore_create` | 5/5 |
| `flb_file_read` | 5/4 |
| `flb_fstore_file_inactive` | 5/4 (one in `flb_fstore_destroy`) |
| `flb_upstream_ha_node_get` | 5/4 |
| `flb_hash_table_create_with_ttl` | 5/2 |
| `flb_hash_table_set_case_sensitivity` | 5/2 |

None is a macro or a static inline. Each has one out-of-line definition and
a prototype under `include/fluent-bit/`. None was declared in resource v1
before this card.

[scripts/unit_refs.sh](scripts/unit_refs.sh): no census unit, system unit or
the slice unit (`plugins/in_tail/tail_config.c`) calls any of the eight, at
`1a9b0d532` ([run/probe-unit-refs.txt](run/probe-unit-refs.txt)), at
`046accf6` ([run/probe-unit-refs-046accf6.txt](run/probe-unit-refs-046accf6.txt))
or at `6d12f29c`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md), committed in `4895eec0e`
before the semantic commit: `route system` / `none`, `route slice` / `none`.
No live route's unit calls a candidate. **Not measured by this card:** the
integrator measures the batch once. No moved row and no Unknown -> Safe is
claimed.

## Pin and provider checks

- Before the pin, `python3 providers/contracts.py sync` exited 1 and
  listed the eight new declarations as missing from the lock. That is the
  designed behaviour.
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit` exited 0: 463 pinned, 0 flexible, against
  455 before. It added exactly the eight row-61 functions. The
  `contracts.lock` diff is additions only (+232 lines), so no existing
  entry changed.
- After the pin, `python3 providers/contracts.py sync` and then `check`
  exited 0 and 0.
- `contract-inventory.lock` lists `fluent_bit/unicode_file_fstore_ha.qv`
  with 6 declarations and 24 clauses in `functions`. It lists
  `fluent_bit/unicode/unicode_file_fstore_ha.qv` with 2 declarations and
  24 clauses. The two converters are in the `retaining` table because
  callback declarations are withheld from the plain function map (C04.19).
- Two lists were updated by hand: `src/lib.rs` `CONTRACTS` (two entries, in
  sorted position after `tls/sched_proxy_hs.qv`) and the end of the
  fluent-bit group in `cycle19-resource-contracts.json` (+2 modules).
- No host path appears under `providers/`. There is no `#view_of`, so
  `providers/contract-views.lock` is unchanged.

### Live routes' revisions (USER DECISION 2026-12-05)

After the `1a9b0d532` pin, `quirin-audit pin --source-root <tree> --check
--crate quirin-provider-fluent-bit` ran at each live revision. It is read
only.

| Revision | Crate summary | This card's eight declarations |
|---|---|---|
| `66910c10` | exit 1: 121 recorded, 316 in force through another revision, 26 not in force, 0 stale | all eight in force through the `1a9b0d532` identity |
| `046accf6` | exit 1: 180 recorded, 258 in force through another revision, 25 not in force, 0 stale | the same |
| `6d12f29c` | exit 1: 36 recorded, 402 in force through another revision, 25 not in force, 0 stale | the same |

No revision-specific omission and no `--function` pin is needed. Each exit 1
has only "not recorded" lines plus not-in-force entries that predate this
card (the same 26/25/25 that R132-54 recorded). A first attempt at these
checks ran while `contracts.py sync` was rewriting
`providers/contract-load-path.json`. It refused with exit 2 ("declares no
resource view to pin") and was discarded and rerun after sync. Logs are at
`private/r133-61/check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

R133-57 also adds a `quirin-provider-fluent-bit` module. Each file below
takes a sorted insertion or is generated. Resolve a conflict by rerunning
pin and sync.

- `providers/quirin-provider-fluent-bit/contracts.lock`
- `providers/quirin-provider-fluent-bit/contract-inventory.lock`
- `providers/quirin-provider-fluent-bit/src/lib.rs` (two entries at the end
  of `CONTRACTS`)
- `providers/contract-load-path.json`
- `cycle19-resource-contracts.json` (two lines at the end of the fluent-bit
  group)
- `docs/reports/INDEX.md` (regenerate)
- the row #61 line of `missing-contracts-queue.md`

## Follow-ups

None registered. This card has no omission. Noted only:

- The converters state no buffer bound for `iso` / `utf`.
- `flb_convert_to_local_internal` passes `&iso` rather than its cursor to
  the combined-character helper (`flb_conv.c:421`). This is not a custody
  question and is not presented as an upstream defect.

## Gate

Builds and gate steps ran through `private/toolchain/env.sh` and
`scripts/gate_slot.py`. Logs are under the worktree's `private/r133-61/` and
`private/gate/`; neither is committed. No full gate ran.

**The scoped gate was stopped by user decision.** USER DECISION 2026-12-09:
"don't run the full gate on each of the implementation cards. If you want
to run the test cases on each cards, you just need to run provider and
quirin-audit related tests and sync the custody task. After merging the r133
tip branch, you're finally able to run the full gate." The scoped gate had
started on tree `945da2051`. It was stopped by its captured task handle
while the provider workspace tests were running (exit 143). The provider
checks the user names were then run on their own.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release --locked -p qcore-audit` (build slot) | 0 | |
| `providers/contracts.py sync` (before the pin) | 1 | lists the eight new declarations for pinning, as designed |
| `quirin-audit pin --source-root <1a9b0d532> --crate quirin-provider-fluent-bit` | 0 | 463 pinned, 0 flexible; +8, no entry changed |
| `providers/contracts.py sync` / `check` (after the pin, tree `945da2051`) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 / 1 / 1 | all eight in force at each (table above) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed, 0 failed |
| `scripts/gate_scope.py --base 035b4637c` (scoped; tree `945da2051`) | stopped | see below |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | would write `docs/development/increments/wave-48-part13.md` |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

Scoped-gate steps that finished before the stop, each with exit 0:

- submodules, fmt, and the five scoped Clippy runs;
- `rust-suite`: 280 units, 3,561 passed, 0 failed, 10 ignored;
- both reevaluation probes;
- Python: 861 tests, OK;
- provider package build, verify-all (5 packages) and verify
  `qcore.libevent`.

The provider workspace tests did not finish. Six test binaries had reported
ok and none had failed.

The only Rust change is the two `src/lib.rs` `CONTRACTS` entries, so
Windows-target Clippy was not run. No test fixture changed, so there was no
LLP64 scan. There is no Lean change. There is no `#view_of`, so `quirin-audit
views --check` does not apply.
