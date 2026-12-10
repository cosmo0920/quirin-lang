# R134-INTEGRATION: integration decisions for batch r134

This page records what the integrator changed while assembling
`integrate/r134`, beyond merging the cards, and the landing gate.

## Contents

Batch r134 works on the `src/flb_json.c` Unknowns at Fluent Bit
`1a9b0d532`. Every card started from main `7d7f585b2`, and was written by a
headless Antigravity (`agy -p`) session. The batch was rebased with
`--rebase-merges` onto main `97017c1ba`, then onto `d12a41d2e`, and last onto `729ae45b1`.

| Card | Change | Rule | Lean module |
|---|---|---|---|
| [R134-1](../r134-1-flb-json-mut-strncpy/README.md) | contract for `flb_json_mut_strncpy` in `fluent_bit/json_mut.qv` | none | none |
| [R134-2](../r134-2-return-ternary/README.md) | desugars `return C ? E1 : E2;` into an explicit `if` | 114 | `QCore.ReturnTernary` |
| [R134-3](../r134-3-return-derived-realloc/README.md) | admits wrappers that return `Reallocated` (and `Derived`) results | 115 | `QCore.ReallocatedReturnWrapper` |
| [R134-4](../r134-4-neutral-init-summary/README.md) | summaries for neutral struct initialisers | 116 | `QCore.NeutralInitSummary` |
| [R134-5](../r134-5-inout-realloc-slot/README.md) | in-out reallocated buffer slot | 117 | `QCore.InOutReallocSlot` |

USER DECISIONS 2026-12-09 and 2026-12-10: the cards ran only scoped tests
and no full gate. One full gate ran on the merged tip. The user asked for
R134-1 to be part of this landing, and for tip-only failures to be
delegated to Antigravity.

## Decisions

- **Base fixes (`946b28815`).** Two walker entries were added to
  `scripts/gate_scope_walkers.json`. `libc_user_crate_versions.rs` reads
  `providers` and `composable_provider_settings.rs` reads `third_party`, and
  neither literal was declared. The cards' third base fix, for
  `contract_dependencies.rs`, was dropped because main fixed it first.
- **`declared_entry_check` (`c62fa0b42`).** `the_check_is_evidence_only`
  failed on the base because `guard_unit_callees` consults `free` in the
  user's log. The test now compares that log against a run with
  `W_RELEASE_USERS`, and adds a `W_ALLOC` case. An Antigravity card wrote
  this fix.
- **Rules 114 and 115 (`6902cfaf0`).** Once both rules were merged, the
  guarded ternary realloc wrapper
  `return (p != NULL) ? q_realloc(p, 8) : NULL;` became `Safe`, and so did
  its hand-desugared `if`. The `cg06_value_connectives` negative fixture
  now refuses a reallocated *local* allocation instead, and a positive
  check asserts that the ternary and its desugaring agree.
- **Pinned tests changed by R134-3.**
  `return_position_modeled_call.rs` and `return_refused_call_lowering.rs`
  used to expect a formal `Reallocated` wrapper to be refused. Rule 115 now
  certifies that wrapper. The refusal tests use a local allocation, which
  stays refused.
- **Reading-site pin (`13597ef72`).** R134-3 had edited
  `legacy_condition_desugar.rs`, whose whole-file SHA-256 is pinned by the
  frozen `docs/reports/libc-reading-site-evidence/bindings.json`. Four tip
  tests (`libc_reading_site_evidence` ×3, `reading_site_domain` ×1) failed
  with "artifact reference mismatch". The fix keeps that file
  byte-identical to main (`02c929cf…`). It moves R134-3's "do not record
  twice" behaviour into `condition_call_census::suppress`, which wraps the
  re-check parse in `build_function_cfg_with`, only under the
  `indirect-census` feature. An Antigravity card wrote this fix.
- **Rebases onto `d12a41d2e` and `729ae45b1`.** Main's frame-interior custody added
  `report_interior_exit` at the same exit point as rule 117's `report_exit`.
  The two checks are independent, so both are kept. The rule docs, the
  report indexes and the Lean roots were regenerated. Main added no rules,
  so 114–117 keep their numbers.
- **Base test fix (`c79db03c5`).** Main `729ae45b1` fails
  `loader_abi::the_admission_and_refusal_table_decides_row_by_row` and
  `abi_enum_const_pp::a_union_without_the_attribute_or_away_from_a_parameter_stays_unread`.
  Main's `d12a41d2e` deliberately added the parameter-only `record` ABI type
  for struct and union parameters passed by value, so both cases are now
  `Withdrawn(ParameterTypeDisagreement)` where the tests expected
  `Withdrawn(UnreadableDeclaration)`. The declaration is withdrawn either
  way. The fix updates only the two expectations. A union without the
  transparent attribute is still never read as a pointer. An Antigravity
  card wrote this fix.
- **Pin lock.** The fluent-bit pin lock goes from 470 to 471 pins
  (`+ flb_json_mut_strncpy`), with 0 flexible.
  `fluent_bit/json_mut.qv` goes from 7 to 8 declarations and from 32 to 37
  clauses.

## Landing gate

One full landing gate ran on the merged tip, through `gate_scope.py --full --landing` (base `729ae45b1`) and the private toolchain, on `c79db03c5`. 13 of 14 steps exit 0. Rust: 739 units, 10930 passed, 0 failed, 25 ignored. fmt, Clippy and both reevaluation examples exit 0. Lean: `check_lean_audits.py` exits 0 (595 audits; the batch adds 6). Provider package build and verify exit 0. Provider tests: 207 passed, 1 ignored. Provider fmt and Clippy exit 0. Python: 860 of 861 pass. The failure is `test_the_derived_facts_are_recomputed_rather_than_carried`, because the committed matrix still says 589 Lean audits and the tip has 595. The landing sequence regenerates the matrix, and the suite is rerun after the records commit.

Earlier gates on this batch failed on main's own defects, and their logs are under `private/`. Gate 4 (base `d12a41d2e`) failed fmt and Clippy and could not build the Rust suite: `alias_aggregate_probe` did not cover `LegacyInstruction::InteriorMoveOut`. Main fixed that in `729ae45b1`, and the batch was rebased onto it. Gate 5 (base `729ae45b1`) failed two ABI-reading tests, and both fail the same way on plain `729ae45b1`. Commit `c79db03c5` fixes them (below).

## For the user

- **Measured effect on `src/flb_json.c`.** `flb_json_yyjson_realloc` moves
  from Unknown to Safe (rule 115). The callers of
  `flb_json_yyjson_init_alc` lose their "uncontracted" diagnostic (rule
  116) but stay Unknown. Nothing else moves.
- **`flb_json_mut_strncpy` inside its own unit.** Rule 13a withdraws the
  contract inside `src/flb_json.c` until `mut_value_create` (pool-list
  ownership) validates. External callers get it now.
- **OOM leak, provisional.** `json_append_indent` and
  `json_append_escaped_string` write `*buffer = flb_sds_cat(*buffer, …)`.
  That overwrites the live input with NULL on OOM. Reduced fixtures report a
  provisional `Unsafe` (Leak). This is not presented as an upstream defect.
- **Ternaries rule 114 declines.** These still take the older `NoOp` path,
  which can give a false `Unsafe` (Leak). Examples are a nested `?` in the
  condition, or GNU `X ?: B`.
- **Follow-ups:**
  - pool-list ownership (`mut_value_create`);
  - union and pointer-equality traversal (`mutable_value_to_yyjson`, blocked
    by anonymous-union member arguments);
  - recursion summaries (`msgpack_to_yyjson_mut`, `render_*`);
  - yyjson allocator contracts that need a literal 0 `alc`;
  - the loop alias budget, `MAX_SLOT_REALLOCS` = `MAX_ALIAS_TARGETS` = 8.
