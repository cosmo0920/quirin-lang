# R134-3: Wrapper returns of `Derived` and `Reallocated` results (rule 115)

- **Branch:** `card/r134-3-return-derived-realloc`
- **Base:** `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9`
- **Measured implementation commit:** `f99a3ec2c`
- **Rule:** gateway rule **115** ([docs/agents/rules/115.md](../../agents/rules/115.md))
- **Probe / Prediction:** [PROBE.md](PROBE.md) · [PREDICTION.md](PREDICTION.md)

## Increment paragraph

**R134-3** (batch r134, gateway rule 115; [report](README.md)). Admits direct
`return f(args);` wrappers of callees with
`ResourceReturnMode::Reallocated { parameter, nullable: true }`
(`flb_json_yyjson_realloc` in `src/flb_json.c`) through a dedicated
reallocated-return CFG (`admit_reallocated_returns` /
`build_reallocated_return_cfg`) and W4 inference route
(`legacy_reallocated_summary.rs`), while leaving `escapes_only_fresh_custody`
unchanged on ordinary CFGs. Admission requires the replaced argument to be a
bare formal `P` (no cast or expression, no `uncast_returned_call` rewrite), no
other custody event before or beside the return, and validation of the
re-targeted `Reallocated { parameter: P, nullable: true }` summary (`P`:
`Owned { nullable: false }`, all other formals `Borrowed`) under
`observations_match_contract` and `validates_under_reported_premises`. `Derived`
return-call wrappers were already implemented by `W43-RESULT-ALIAS-RETURNED`;
`mutable_value_to_yyjson` and `msgpack_to_yyjson_mut` remain `Unknown` due to
anonymous-union member actuals (`value->data.*`, `object->via.*`) and
recursion/nested calls, recorded as follow-ups. Lean
`QCore.ReallocatedReturnWrapper` (`AuditReallocatedReturnWrapper.lean`, 8
audited theorems; 591/591 Lean audits pass) proves fail-closed refusal on
ordinary CFGs and missing premises, and that the re-targeted summary is the
composition of `f`'s `Reallocated` contract with the identity on formal `P`. On
Fluent Bit `1a9b0d532` `src/flb_json.c`, `flb_json_yyjson_realloc` moves
`Unknown` -> `Safe` (`Safe` 11 -> 12, `Unknown` 50 -> 49, `Pending` 0, `Unsafe`
0), matching `PREDICTION.md`.

## Probe and prediction

Probing `src/flb_json.c` at Fluent Bit `1a9b0d532` on base `7d7f585b2` via
`quirin-audit current --function-linker` with a single-file selection and the
`fluent-bit-core-throttle` provider set (pinned `contracts.lock`,
`private/probe/base-report-pinned.json`) reproduced the baseline:
`Safe=11 Pending=0 Unknown=50 Unsafe=0`.

- **`flb_json_yyjson_realloc` (`flb_json.c:117-124`):** `Unknown` with 1
  diagnostic (`unmodeled call, aggregate or indirect access in return expression`).
  `flb_realloc` carries `Reallocated { parameter: 0, nullable: true }`, which
  `escapes_only_fresh_custody` refuses on ordinary CFGs; no reallocated-return
  CFG route existed.
- **`mutable_value_to_yyjson` (`flb_json.c:515-542`):** `Unknown` with 8
  diagnostics. `Derived` return-call wrappers were **already implemented and
  propagated to the defining row** by `W43-RESULT-ALIAS-RETURNED`
  (`legacy_derived_summary.rs`, `build_derived_return_cfg`, `legacy_c.rs:3912`).
  `mutable_value_to_yyjson` fails `infer_derived_result_summary` because
  `value->data.{string,boolean,sint,uint,real}` reads members of an anonymous
  `union`, refused by `W44-INDIRECT-CALL-ARGUMENT-ACCESS` as `"indirect memory
  access is outside the resource projection"`.
- **`msgpack_to_yyjson_mut` (`flb_json.c:442-507`):** `Unknown` with 13
  diagnostics (same union-member actuals `object->via.*`, plus self-recursion
  and nested `yyjson_mut_strncpy`, explicitly out of scope).

`PREDICTION.md` predicted `flb_json_yyjson_realloc`: `Unknown` → `Safe`
(`Safe` 11 → 12, `Unknown` 50 → 49), and all other 60 functions unchanged.

## What changed and soundness argument

1. **Ordinary CFGs unchanged (`escapes_only_fresh_custody`):**
   `legacy_return_call::escapes_only_fresh_custody` still returns `false` for
   `Reallocated`, `Derived`, and `Removed`. Escaping a `Reallocated` call result
   carries `conditional_replacements[site] = old` out of the body; without a
   matching `Reallocated` summary in force for the wrapper, a caller would not
   receive the old object's obligation.
2. **Dedicated reallocated-return CFG (`admit_reallocated_returns`):**
   - `legacy_c.rs`: adds `Parser::admit_reallocated_returns: bool` (classified
     `FieldClass::FunctionFact` in `legacy_probe_state.rs`),
     `body_calls_reallocated_result`, and `build_reallocated_return_cfg`.
   - `legacy_return_call.rs`: adds `bare_formal_argument(tokens, parameter,
     formal_parameters)` checking syntactically that the replaced actual is a
     single identifier naming a formal (refusing casts, parenthesised
     expressions, locals, member reads, and arithmetic).
   - `legacy_return_routes.rs`: in `return_call_instruction`, admits
     `ResourceReturnMode::Reallocated { parameter, nullable: true }` **only**
     when `self.admit_reallocated_returns` is true, `uncast_returned_call` was
     **not** used, and `bare_formal_argument` holds.
   - `audit_ir_store.rs` / `audit_ir_capture.rs`: records
     `admit_reallocated_returns` on `ConstructionContext` so reallocated CFGs
     never alias ordinary CFGs in the fragment store.
3. **Pure-wrapper W4 inference and defining-row validation
   (`legacy_reallocated_summary.rs`):**
   - Consulted in `legacy_summary::infer_validated_summary` after
     `infer_derived_result`.
   - `pure_reallocated_wrapper_formal` walks reachable CFG nodes from
     `cfg.entry` and requires: no pointer stores, no out-slot writes, at least
     one reallocated-return `ContractCall` (`ResourceKind::Heap`, `nullable:
     true`, no container/retention/nested/aggregate-access effects, all sibling
     parameters `Borrowed`), every such call targeting the **same** wrapper
     formal `P` and flowing directly into `EscapeIfOwned { source:
     RETURN_RESULT_PLACE }`, and every other reachable node being either a
     null-constant exit (`NULL_RETURN_PLACE`) or a pure non-custody instruction
     (`NoOp`, `BranchOnNull`, `BranchOnDistinct`, `ForgetScalar`,
     `IndirectScalarAccess`).
   - Any formal reassignment, pointer store, preceding call/free/alloc, cast, or
     local argument is refused (`None`), leaving the function without a summary
     and keeping the ordinary CFG refusal.
   - The candidate (`P`: `Owned { nullable: false }`, all other formals
     `Borrowed`, result `Reallocated { parameter: P, nullable: true }`) is
     validated by `observations_match_contract` and re-checked by
     `validates_under_reported_premises` (`Route::ReallocatedWrapper`).
   - `analyze_defined_function_unscoped` (`legacy_c.rs`) and
     `legacy_declared_entry_check.rs` use `build_reallocated_return_cfg` only
     when the contract in force has `ResourceReturnMode::Reallocated { .. }`,
     falling back to the ordinary CFG on any validation failure.
   - Because the wrapper passes `P` unmodified to `f`'s replaced parameter with
     no other custody effect (or returns `NULL` on a pure guard, leaving `P`
     live), callers applying the published summary see the exact replacement
     obligations of calling `f` directly.
4. **Pinned test updates (explained parity moves):**
   - `crates/qcore-c-gateway/tests/return_position_modeled_call.rs`
     (`a_reallocated_result_is_refused_at_a_return`) and
     `crates/qcore-c-gateway/tests/return_refused_call_lowering.rs`
     (`a_reallocated_result_keeps_the_return_refusal`) previously used the pure
     bare-formal wrapper `void *subject(void *p) { return q_realloc(p, 8); }` as
     the blanket refusal fixture. Under rule 115 that wrapper moves
     `Unknown` → `Safe`; both tests now pin the non-wrapper local reallocation
     `void *p = q_alloc(); if (!p) { return 0; } return q_realloc(p, 8);` as
     keeping the return refusal, and `return_position_modeled_call.rs` also
     asserts the bare-formal wrapper certifies `Safe`.

## Rule identity and Lean theorems

- **Rule:** gateway rule **115** in `docs/agents/rules/115.md` (propagated to
  `docs/agents/gateway.md` and `docs/agents/README.md` via `gen_rule_docs.py`).
  No `registry.toml` ordered placement was added or moved.
- **Lean module:** `proof/QCore/ReallocatedReturnWrapper.lean` and
  `proof/AuditReallocatedReturnWrapper.lean` (registered in `proof/QCore.lean`
  via `gen_lean_roots.py`). Eight audited theorems, zero placeholders, zero
  project axioms:
  1. `ordinary_cfg_refuses_reallocated`
  2. `missing_premise_refuses`
  3. `retarget_summary_mode`
  4. `retarget_pending_is_direct_call`
  5. `retarget_resolved_is_direct_call`
  6. `guarded_null_branch_matches_failure_outcome`
  7. `caller_unhandled_null_keeps_old_live`
  8. `caller_handled_both_outcomes_releases_all`

## `flb_json.c` measurement (before vs after)

Measured with `quirin-audit current --function-linker` on `src/flb_json.c`
(`private/probe/base-report-pinned.json` vs
`private/probe/after-report-pinned.json`):

- **Moved (1):** `flb_json_yyjson_realloc` (`Unknown` → **`Safe`**).
- **Unit total:** `Safe` 11 → **12**, `Pending` 0 → 0, `Unknown` 50 → **49**,
  `Unsafe` 0 → 0. All 30 Monkey units in the same run were unchanged.
- **Still `Unknown` in C1 (2):**
  - `mutable_value_to_yyjson`: anonymous-union member actuals
    `value->data.{string,boolean,sint,uint,real}` (`indirect memory access is
    outside the resource projection`).
  - `msgpack_to_yyjson_mut`: anonymous-union member actuals `object->via.*`,
    self-recursion, nested `yyjson_mut_strncpy`, and `UnknownAlias` on
    `result`/`key`.
- **Other 47 `Unknown`s in `flb_json.c`:** owned by R134-1, R134-2, R134-4,
  R134-5, and the `findings.md` follow-on groups (B1/D pool lists, E alias
  budget, recursion).

## Tests added

In `crates/qcore-c-gateway/tests/unit/legacy_reallocated_summary.rs` (9 tests,
LLP64-clean with `__SIZE_TYPE__`):

- **Positive (3):** `flb_json_yyjson_realloc_shape_is_admitted_and_safe`,
  `guarded_null_early_return_realloc_wrapper_is_admitted`,
  `caller_sees_exact_reallocated_obligations_safe_and_leak` (asserts safe caller
  is `Safe` and null-leaking caller is `Unsafe`).
- **Negative (6):** `refuses_non_bare_formal_local_argument`,
  `refuses_cast_on_replaced_argument`, `refuses_cast_on_return_expression`,
  `refuses_preceding_custody_event`, `refuses_reassigned_formal_before_return`,
  `refuses_fresh_allocation_reallocated_and_returned_without_summary`.

## Gate table (measured on commit `f99a3ec2c`)

Scoped gate (`gate_scope.py --base 7d7f585b2 --out private/gate`) ran on
`f99a3ec2c` (not re-run for this records-only commit).

| Check | Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|---|
| Scoped gate: submodules | `gate_scope.py --base 7d7f585b2` (`submodules`) | 0 | 1 submodule clean | `private/gate/submodules.log` |
| Scoped gate: fmt | `cargo fmt --all -- --check` | 0 | clean | `private/gate/fmt.log` |
| Scoped gate: probe 1 | `cargo run -p qcore-compiler --example reevaluation_probe` | 0 | pass | `private/gate/probe-reevaluation_probe.log` |
| Scoped gate: probe 2 | `cargo run -p qcore-compiler --example reevaluation_followup` | 0 | pass | `private/gate/probe-reevaluation_followup.log` |
| Scoped gate: Lean | `python3 scripts/check_lean_audits.py` | 0 | 591/591 audits passed | `private/gate/lean.log` |
| Scoped gate: clippy | `cargo clippy --all-targets -- -D warnings` | 101 | **Pre-existing base `7d7f585b2` error** in `tests/contract_dependencies.rs:113` (missing `characterised_touched`, `member_release_actuals` from `b797e7bf1`) | `private/gate/clippy.log` |
| Scoped gate: rust-suite | `run_test_binaries.py` | 101 | Same pre-existing base compile error in `tests/contract_dependencies.rs:113` | `private/gate/rust-suite.log` |
| Scoped gate: python | `python3 -m unittest discover -s scripts/tests` | 1 | 860/861 passed; 1 **pre-existing base `7d7f585b2` failure** in `test_gate_scope_census::test_every_directory_literal_is_declared` (`libcurl_user_crate_versions.rs:418`, `composable_provider_settings.rs:221`) | `private/gate/python.log` |
| Windows Clippy (touched) | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test ... -- -D warnings` | 0 | 0 warnings, 0 errors | `private/gate-slot/20261209T113202Z-2947593-build.json` |
| LLP64 fixture scan | `llp64_fixture_scan.py <5 touched test files>` | 0 | 0 counted, 4 found | stdout |
| Unit tests (rule 115) | `cargo test -p qcore-c-gateway --lib reallocated::tests` | 0 | 9 passed, 0 failed | `private/gate-slot/20261209T112411Z-2887238-build.json` |
| Unit tests (`audit_ir_store`) | `cargo test -p qcore-c-gateway --lib audit_ir_store::tests` | 0 | 9 passed, 0 failed | `private/gate-slot/20261209T112607Z-2908988-build.json` |
| Integration tests (return/summary) | `cargo test -p qcore-c-gateway --test ...` (6 binaries) | 0 | 75 passed, 0 failed (`derived_result_returned` 24, `return_position_modeled_call` 19, `return_refused_call_lowering` 14, `custody_summary_regression` 7, `gapo_return_correctness` 6, `summary_validation_premises` 5) | `private/gate-slot/20261209T112846Z-2930340-build.json` |
| `flb_json.c` probe (before) | `quirin-audit current --function-linker` (`flb-json-probe`) | 0 | `Safe=11 Pending=0 Unknown=50 Unsafe=0` | `private/probe/base-report-pinned.json` |
| `flb_json.c` probe (after) | `quirin-audit current --function-linker` (`flb-json-probe`) | 0 | `Safe=12 Pending=0 Unknown=49 Unsafe=0` (`flb_json_yyjson_realloc` `Unknown` → `Safe`) | `private/probe/after-report-pinned.json` |

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_return_call.rs` and
  `crates/qcore-c-gateway/src/legacy_return_routes.rs` (shared with R134-2;
  `legacy_cfg_builder.rs` was **not** touched by R134-3).
- `crates/qcore-c-gateway/src/legacy_c.rs`, `legacy_summary.rs`,
  `legacy_summary_premises.rs`, `legacy_probe_state.rs` (small, local additions).
- Generated files (`docs/agents/gateway.md`, `docs/agents/README.md`,
  `docs/reports/INDEX.md`, `proof/QCore.lean`): resolve by rerunning
  `gen_rule_docs.py`, `build_docs_index.py`, and `gen_lean_roots.py`.

## Follow-ups

1. **Union-member call-argument reads (`mutable_value_to_yyjson`):** admit
   borrowed/scalar reads of anonymous-union members (`value->data.*`,
   `object->via.*`) in `W44-INDIRECT-CALL-ARGUMENT-ACCESS` so
   `mutable_value_to_yyjson` can certify through the existing
   `W43-RESULT-ALIAS-RETURNED` derived-return route.
2. **`msgpack_to_yyjson_mut`:** requires union-member actuals, structural
   self-recursion summaries, and nested `yyjson_mut_strncpy` call arguments.
3. **Pre-existing base `7d7f585b2` gate breaks (for the integrator):**
   - `crates/qcore-c-gateway/tests/contract_dependencies.rs:113` is missing
     `characterised_touched` and `member_release_actuals` on
     `LegacyInstruction::ContractCall` (from `b797e7bf1`), blocking workspace
     `clippy --all-targets` and `run_test_binaries.py`.
   - `crates/qcore-c-gateway/tests/declared_entry_check.rs::the_check_is_evidence_only`
     fails on base `7d7f585b2` because `b797e7bf1`'s same-unit borrow-helper
     check inspects `w`'s body (`free`) while analysing `user`.
   - `scripts/tests/test_gate_scope_census.py::test_every_directory_literal_is_declared`
     flags two undeclared directory literals on base `7d7f585b2`
     (`crates/qcore-audit/tests/libcurl_user_crate_versions.rs:418` and
     `crates/qcore-contract/tests/composable_provider_settings.rs:221`).
