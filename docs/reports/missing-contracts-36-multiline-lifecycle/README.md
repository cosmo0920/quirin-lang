# MISSING-CONTRACTS-36-MULTILINE-LIFECYCLE

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r127, rows #32-#36). Queue row **#36** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `27f1d9c55`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-36-MULTILINE-LIFECYCLE** (USER DECISION 2026-12-04; queue row #36; [report](README.md)). New provider module `quirin-provider-fluent-bit:fluent_bit/multiline/multiline_lifecycle.qv` (all seven candidates are defined under Fluent Bit `src/multiline/`, so the module mirrors that directory per the 2026-12-04 placement decision) declares all seven row-36 candidates in resource contract v1, each body read at `1a9b0d532`: `flb_ml_parser_create` returns a parser borrowed from `ctx` (it is linked into `ctx->multiline_parsers` before return and freed with that registry, so it is not caller-owned; callers' failure-path `flb_ml_parser_destroy` of it refuses, never accuses) and declares `parser_ctx` retained by `ctx` (stored uncopied in the registered parser), which withholds it from the ordinary function map; `flb_ml_destroy` releases a nullable `ml` and `flb_ml_rule_destroy` a non-NULL `rule`, each on every path; `flb_ml_parser_init`, `flb_ml_register_context`, `flb_ml_group_cat` and `flb_ml_stream_group_purge_metadata` borrow every argument. No candidate was omitted. Call sites re-measured at `1a9b0d532` (8/8, 7/2, 7/4 with three in the unbuilt `flb_ml_mode.c`, 6/6, 6/2, 6/2, 6/1; none a macro or static inline). Pinned with 0 flexible (336 pinned); `contracts.py sync`/`check` exit 0. Not measured by this card (batch brief: the fluent-bit-system route stalls on this host; the integrator measures the batch once): no moved row and no Unknown -> Safe is claimed; the prediction (no system row can move: no system unit names any `flb_ml_` symbol) rests on the probe.

## Declarations

Every function is defined under `src/multiline/` of Fluent Bit, so the module
sits at `fluent_bit/multiline/multiline_lifecycle.qv` (USER DECISION
2026-12-04 on module placement).

| Function | Source directory and body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_ml_parser_create` | `src/multiline/flb_ml_parser.c:206-230`, `:46-128` | all borrowed; `parser_ctx` also `resource_retained_by(parser_ctx, ctx)` | `resource_return_borrowed_from(ctx, nullable)` |
| `flb_ml_parser_init` | `src/multiline/flb_ml_parser.c:130-140`; `flb_ml_rule.c:198-243`, `:281-300` | `ml_parser` borrowed | none |
| `flb_ml_rule_destroy` | `src/multiline/flb_ml_rule.c:117-146` | `resource_released(rule, nonnull)` | none |
| `flb_ml_destroy` | `src/multiline/flb_ml.c:1027-1052` | `resource_released(ml, nullable)` | none |
| `flb_ml_register_context` | `src/multiline/flb_ml.c:167-179` | `group`, `tm`, `map` borrowed | none |
| `flb_ml_group_cat` | `src/multiline/flb_ml_group.c:89-122` | `group`, `data`, `len` borrowed | none |
| `flb_ml_stream_group_purge_metadata` | `src/multiline/flb_ml.c:1494-1511` | `group` borrowed | none |

`flb_ml_parser_create` is the one non-trivial custody. The created parser is
linked into `ctx->multiline_parsers` (`flb_ml_parser.c:125`) before it is
returned and is freed with the registry
(`flb_ml_parser_destroy_all(&config->multiline_parsers)`, `flb_ml.c:1857`), so
it is not caller-owned: it is a lazily created child borrowed from `ctx`
(C04.3.4 rule 4). Declaring it owned would have had no matching release on the
success paths (every caller leaves it in the registry) and would be the
`flb_downstream_create` shape r126 withdrew. Its callers do pass it to the
already declared `flb_ml_parser_destroy` on their own failure paths (the
built-in parsers' `rule_error` and `flb_ml_parser_init` failure arms,
`src/flb_parser.c:1683`); a borrowed result at a release position refuses
(`Unknown`), never accuses. `parser_ctx` is stored uncopied in the registered
parser (`ml_parser->parser = p->parser_ctx`, `:84`), so it is declared retained
by `ctx` rather than reduced to a plain borrow (C04.14): the declaration is
withheld from the ordinary function map, and Route G discharges it only where
the actual is a literal `NULL` (the java, go, ruby, python and json built-ins).
In `flb_ml_parser.c` itself rule 13a withdraws the borrowed-from declaration
(the body returns a call result, not a member read of `ctx`).

The module header cites each custody fact and lists what is NOT CLAIMED: the
borrowed parser's validity beyond the borrow rule, the child's back-pointer to
`ctx`, the unbuilt second definition of `flb_ml_parser_create` in
`src/multiline/flb_ml_mode.c:49` (not in `src/multiline/CMakeLists.txt`), the
flush timer `flb_ml_auto_flush_init` registers with `ml` as data and
`flb_ml_destroy` does not remove, `flb_ml_rule_destroy`'s unlink from its
parser and sibling `to_state` entries, the `group` interior state, the
`flb_error` log-callback reach, and nullability beyond the cited guards.

## Omissions

None. `flb_ml_destroy` frees `ml` on every non-NULL path (the embedded decoder
and encoder are initialised in place with `dynamically_allocated = FLB_FALSE`,
so their destroys never free `ml`), and `flb_ml_rule_destroy` frees `rule` on
every path; the other five never take or release a caller resource.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_ml_parser_create` 8/8 (10/10), `flb_ml_group_cat` 7/2 (8/3),
`flb_ml_destroy` 7/4 (8/4; three of the seven are in the unbuilt
`src/multiline/flb_ml_mode.c`, so 4/3 in built units),
`flb_ml_parser_init` 6/6 (7/7), `flb_ml_register_context` 6/2 (7/2),
`flb_ml_stream_group_purge_metadata` 6/2 (7/2), `flb_ml_rule_destroy` 6/1
(7/1). No candidate is a macro or a static inline; none was declared under
`providers/*/contracts` before (rows 17 and 24 declared only
`flb_ml_parser_destroy` and `flb_ml_flush_stream_group`).

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`2982a99fb`) before the semantic commit. The probe
([scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt)) finds no `flb_ml_`
symbol in any of the eight fluent-bit-system units.

**Not measured by this card**, per the batch brief: the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and the
integrator measures the batch once; opt-in current is likewise left to the
integrator. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear: only in units calling the seven (`src/multiline/*.c`,
`src/flb_parser.c`, `plugins/in_tail/tail_config.c`,
`plugins/filter_multiline/ml.c`). A caller row blocked only by one of these
calls can move Unknown -> Safe on the declaration it calls; the two releases
can also expose a real double release or use after release of a caller.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 336 pinned, 0 flexible (329 before),
  the seven new entries added, no existing entry changed. The
  `flb_ml_parser_create` entry records both definitions the source tree
  holds (`src/multiline/flb_ml_parser.c` and the unbuilt
  `src/multiline/flb_ml_mode.c`), so a change to either takes it out of
  force.
- `python3 providers/contracts.py sync`, then `check`: exit 0 each (the
  first sync, before the pin, exits 1 asking for the pin, as designed).
  `contract-inventory.lock`: module
  `fluent_bit/multiline/multiline_lifecycle.qv`, 7 declarations, 36 clauses;
  `flb_ml_parser_create` loads into the `retaining` table, the other six into
  `functions`. The nested module loads and syncs without any tool change
  (precedent `quirin-provider-cfl:cfl/lifetime/arena_lifetime.qv`); the
  crate's `src/lib.rs` `CONTRACTS` table gains the entry in sorted position.
- No host path in `providers/`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` and any
other inventory `contracts.py sync` regenerates (one sorted insertion each, or
generated: resolve by re-running pin and sync), `docs/reports/INDEX.md`
(regenerate) and the queue row #36 line of `missing-contracts-queue.md`. No
hook point in any analyser crate.

## Follow-ups

None registered: row #36 has no matrix follow-up and no candidate was omitted.
Observed, outside this card's scope: `flb_ml_destroy` leaves the
`flb_ml_auto_flush_init` timer registered with `ml` as its data (not a
resource-custody claim; a reader of the scheduler would need to show the timer
outlives `ml`), and `src/multiline/flb_ml_mode.c` is an unbuilt file that
redefines `flb_ml_parser_create` with another return type.

## Gate

Every command through `private/toolchain/env.sh`, builds and tests under
`scripts/gate_slot.py`; logs under the worktree's `private/mc36/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 + 0 passed |
| `providers/contracts.py check` | 0 | |
| `scripts/gate_scope.py --base 27f1d9c55` (scoped; run on `02e2cb0bd`) | 1 | failed step `rust-suite` only: 279 units, 3,529 passed, 7 failed, 10 ignored; fmt, clippy, probes, Python (861 tests), provider package build/verify, provider workspace tests (190 passed, 1 ignored), provider fmt and clippy exit 0 |
| the seven `rust-suite` failures | | one cause: `cycle19-resource-contracts.json` did not list the new module, so the selected-module count read 117 against 118 locked resource views (`contract_loader` ×3, `neighbours`, `prod_contracts`, `provider_selection` ×2); fixed in `946d73d20` |
| `cargo test -p qcore-compiler --test contract_loader --test qcore_contract_corpus --test contract_view_census` (after the fix) | 0 | 11 + 2 + 6 passed |
| `cargo test -p qcore-c-gateway --test neighbours --test prod_contracts` (after the fix) | 0 | 20 + 14 passed |
| `cargo test -p qcore-audit --test provider_selection --test source_contract_config` (after the fix) | 0 | 17 + 12 passed |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The scoped gate was not rerun whole after the manifest fix: on this shared
host its provider workspace step alone took 7,609 s, and the fix touches only
the manifest the four rerun binaries read. The batch's full gate covers the
tip. No Rust code changed (the `src/lib.rs` `CONTRACTS` entry aside), so no
Windows-target Clippy; no test fixture changed, so no LLP64 scan. No Lean
change.
