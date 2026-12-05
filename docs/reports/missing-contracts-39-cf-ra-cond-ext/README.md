# MISSING-CONTRACTS-39-CF-RA-COND-EXT

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r128, rows #37-#41). Queue row **#39** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `99e33064a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (provider contract modules only).

## Increment

**MISSING-CONTRACTS-39-CF-RA-COND-EXT** (USER DECISION 2026-12-04; queue row #39; [report](README.md)). The row's candidates span three Fluent Bit source directories, so per the 2026-12-04 placement decision three new provider modules share the base name: `quirin-provider-fluent-bit:fluent_bit/cf_ra_cond_ext.qv` (`src/`), `fluent_bit/config_format/cf_ra_cond_ext.qv` and `fluent_bit/record_accessor/cf_ra_cond_ext.qv`. They declare six of the eight row-39 candidates in resource contract v1, each body read at `1a9b0d532`: `flb_cf_create` returns an owned nullable context (released by the already declared, unconditional `flb_cf_destroy`); `flb_cf_key_translate` returns an owned nullable `flb_sds_t` (released by `flb_sds_destroy`); `flb_cf_group_create` returns a group borrowed from its section `s` (linked into `s->groups` before return and freed with the section); `flb_ra_parser_destroy` and `flb_cfl_ra_destroy` each release a non-NULL argument on every path; `flb_condition_evaluate` borrows both arguments (its callback is the fixed static `default_get_record_variant`). Two candidates are omitted fail-closed: `flb_upstream_queue_get` (in thread-safe mode it returns the queue of another upstream reached through a thread-local list) and `flb_cf_create_from_file` (it returns the caller's `cf` when that is non-NULL, and a fresh owned context only when it is `NULL`). Call sites re-measured at `1a9b0d532`: 9/2, 8/3, 8/8, 6/2, 6/2, 6/4, 5/5, 5/3; none is a macro or static inline. Pinned with 0 flexible (374 pinned); `contracts.py sync`/`check` exit 0. Not measured by this card (batch brief: the fluent-bit-system route stalls on this host, and the integrator measures the batch once), so no moved row and no Unknown -> Safe is claimed. The prediction (no system row can move, because no system unit names a row-39 candidate) rests on the probe.

## Declarations

The eight candidates are defined in three Fluent Bit source directories, so
the row is split into three modules with the same base name (USER DECISION
2026-12-04 on module placement):

| Function | Module | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|---|
| `flb_cf_create` | `fluent_bit/config_format/cf_ra_cond_ext.qv` | `src/config_format/flb_config_format.c:104-149` | none | `resource_return_owned(nullable)`; release `flb_cf_destroy` (declared, `mp_pack_aws_sqldb.qv`, unconditional `flb_free(cf)`, `:151-174`) |
| `flb_cf_key_translate` | `fluent_bit/config_format/cf_ra_cond_ext.qv` | `src/config_format/flb_config_format.c:38-102` | `cf`, `key`, `len` borrowed | `resource_return_owned(nullable)`; release `flb_sds_destroy` (declared, `resource_memory.qv`) |
| `flb_cf_group_create` | `fluent_bit/config_format/cf_ra_cond_ext.qv` | `src/config_format/flb_config_format.c:640-680`, `:813-839` | `cf`, `s`, `name`, `len` borrowed | `resource_return_borrowed_from(s, nullable)` |
| `flb_ra_parser_destroy` | `fluent_bit/record_accessor/cf_ra_cond_ext.qv` | `src/record_accessor/flb_ra_parser.c:347-365` | `resource_released(rp, nonnull)` | none |
| `flb_cfl_ra_destroy` | `fluent_bit/cf_ra_cond_ext.qv` | `src/flb_cfl_record_accessor.c:231-247` | `resource_released(cra, nonnull)` | none |
| `flb_condition_evaluate` | `fluent_bit/cf_ra_cond_ext.qv` | `src/flb_conditionals.c:440-452`, `:363-438`, `:280-361`, `:28-55` | `cond`, `record` borrowed | none |

`flb_cf_group_create` is the container-owned case: the group is linked into
`s->groups` (`:677`) before it is returned and is freed by
`flb_cf_section_destroy` (`:826-829`), so it is a child borrowed from the
section `s` (C04.3.4 rule 4), as row 36 declared `flb_ml_parser_create`. A
caller release of it refuses (Unknown), never accuses; in
`flb_config_format.c` itself gateway rule 13a withdraws the borrowed-from
declaration (the body returns a local, not a member read of `s`).
`flb_condition_evaluate` passes a callback, but it is the fixed static
`default_get_record_variant` (`:28-55`), which only returns a pointer to a
variant already held by `record`; the internal translated string is created
and destroyed within `evaluate_rule` (`:359`), so the declaration states only
borrows. The two owned results each have a declared unconditional release;
no owned result is declared without one (the r126 `flb_downstream_create`
lesson).

Each module header cites every custody fact by file:line and lists what is
NOT CLAIMED (holder unlinks before the destroys, borrowed validity beyond the
borrow rule, string contents and truth values, log reach, nullability beyond
the cited guards).

Already declared and not redeclared: `flb_cf_destroy`
(`mp_pack_aws_sqldb.qv`), `flb_cf_section_create`,
`flb_cf_section_property_add`, `flb_cf_section_property_get_string`
(`cf_env_kv_parser.qv`), `flb_ra_create`, `flb_ra_destroy`,
`flb_ra_key_value_destroy` (`ra_decoder_regex.qv`), `flb_condition_destroy`
(`io_hash_metrics_fstore.qv`). None of the eight candidates was declared
before.

## Omissions

- `flb_upstream_queue_get` (`src/flb_upstream.c:226-270`), fail-closed as a
  TLS pointer: when the upstream is thread-safe it walks the thread-local list
  `flb_upstream_list_get()` (`FLB_TLS_GET(flb_upstream_list_key)`, `:277-280`)
  and returns `&th_u->queue` of a different upstream whose `parent_upstream`
  is `u` (or `NULL` when none is found), falling back to `&u->queue` when the
  list is absent; otherwise `&u->queue`. The result is not unconditionally
  borrowed from `u`.
- `flb_cf_create_from_file` (`src/config_format/flb_config_format.c:998-1032`),
  fail-closed as conditional ownership: it forwards `cf` to
  `flb_cf_fluentbit_create` (`src/config_format/flb_cf_fluentbit.c:819-861`) or
  `flb_cf_yaml_create` (`src/config_format/flb_cf_yaml.c:4224-4273`), which
  create a fresh owned context only when `cf` is `NULL` (destroying it on
  their own failure arms) and otherwise return the caller's `cf` unchanged (or
  `NULL`, without releasing it). Whether the result is owned depends on an
  argument; six call sites pass `NULL`, two (`src/flb_reload.c:600`,
  `src/fluent-bit.c:855`) pass an existing context.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_upstream_queue_get` 9/2 (10/2), `flb_ra_parser_destroy` 8/3 (9/3),
`flb_cf_create_from_file` 8/8 (9/9), `flb_cf_key_translate` 6/2 (7/2),
`flb_cfl_ra_destroy` 6/2 (7/2), `flb_condition_evaluate` 6/4 (7/5),
`flb_cf_create` 5/5 (6/6), `flb_cf_group_create` 5/3 (6/4). No candidate is a
macro or a static inline; each has one definition.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`96dcce287`) before the semantic commit. The probe
([scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt)) finds no row-39
candidate in any of the eight fluent-bit-system units.

**Not measured by this card**, per the batch brief: the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and the
integrator measures the batch once; opt-in current is likewise left to the
integrator. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear: only in units calling the six declared functions
(`src/config_format/*.c`, `src/record_accessor/flb_ra_parser.c`,
`src/flb_record_accessor.c`, `src/flb_cfl_record_accessor.c`,
`src/flb_conditionals.c`, `src/flb_mp.c`, `src/flb_processor.c`,
`src/flb_config.c`, `src/flb_reload.c`, `src/fluent-bit.c`,
`plugins/processor_fts/fts_logs.c`,
`plugins/processor_journald_otel/journald_otel.c`).

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 374 pinned, 0 flexible (368 before),
  the six new entries added, no existing entry changed (the lock diff is
  insertions only). Its first attempt, before `contracts.py sync` had
  regenerated `providers/contract-load-path.json`, refused with `QI014`
  (the three modules unlisted), as designed.
- `python3 providers/contracts.py sync`: exit 1 before the pin (asking for
  it, as designed), exit 0 after. `contracts.py check`: see the gate table.
  `contract-inventory.lock`: `fluent_bit/cf_ra_cond_ext.qv` 2 declarations,
  7 clauses; `fluent_bit/config_format/cf_ra_cond_ext.qv` 3 declarations, 13
  clauses; `fluent_bit/record_accessor/cf_ra_cond_ext.qv` 1 declaration, 3
  clauses; all six load into the ordinary `functions` table. The crate's
  `src/lib.rs` `CONTRACTS` table and the root `cycle19-resource-contracts.json`
  gain the three modules by hand in sorted position (neither is written by
  sync).
- No host path added under `providers/`.
- Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited
  revisions"): `quirin-audit pin --source-root <tree> --check --crate
  quirin-provider-fluent-bit` (read only) at `66910c10` (corpus/twelve-home),
  `046accf6` (system) and `6d12f29c` (slice) reports all six new declarations
  **in force** at each revision, through the identity reviewed at
  `1a9b0d532` (the audited sites are identical there). None of the six is
  among the crate's "not in force" entries at any revision (48, 41 and 41
  respectively; those belong to other modules), so no `--function` pin was
  needed, no revision-specific omission arises, and the lock is unchanged.
  Each check exits 1 because of those other entries. Logs:
  `private/mc39/pincheck-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` and any
other inventory `contracts.py sync` regenerates (sorted insertions or
generated: resolve by re-running pin and sync), `docs/reports/INDEX.md`
(regenerate) and the queue row #39 line of `missing-contracts-queue.md`. No
hook point in any analyser crate.

## Follow-ups

None registered: row #39 has no matrix follow-up. The two omissions are
recorded in the queue row. Observed, outside this card's scope:
`src/fluent-bit.c:855` assigns `cf = flb_cf_create_from_file(cf, file)`, so a
`NULL` result overwrites the caller's existing context pointer (a
caller-side custody question for a reader of that unit, not a claim here);
declaring `flb_cf_create_from_file` would need a vocabulary form for "result
aliases a nullable argument, else owned".

## Gate

Every command ran through `private/toolchain/env.sh`, with builds and tests under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc39/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 99e33064a --out private/gate` (scoped; run on `7c3ffd1b8`) | 0 | 17 steps passed: fmt, clippy (5 targets), `rust-suite` 279 units / 3,536 passed / 0 failed / 10 ignored (43 selected test targets incl. `neighbours`, `prod_contracts`), both re-evaluation probes, Python 861 tests, provider package build/verify, provider workspace tests 190 passed / 1 ignored (8,612 s), provider fmt, provider clippy (6,388 s) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 + 0 passed |
| `providers/contracts.py check` | 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1 each | all six new declarations in force at each; the exit reflects other modules' entries not in force there (see Pin and provider checks) |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | the index rewrote `docs/reports/INDEX.md` and `docs/reports/README.md` (committed); the generators changed no file |

No Rust code changed apart from the `src/lib.rs` `CONTRACTS` entries, so
Windows-target Clippy was not run. No test fixture changed, so no LLP64 scan
was needed. No Lean change.
