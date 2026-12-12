# GLP-1: Gateway Lean parity for rules 5, 5a, 5d, 5e, 5f, 6, 7, 9

**Card:** GLP-1 · **Branch:** `card/glp-1` · **Base:** `ffdbb3ca4cf30669fba413c50d98efa277315ada` · **Measured tip:** `73307c873371d05eaeb2cef09c1aa8154f130ecb`

## Increment paragraph

**Card GLP-1 (gateway Lean parity: rules 5, 5a, 5d, 5e, 5f, 6, 7, 9).** Audited the eight early C-route gateway rules from the 20-rule Lean-parity census: gave rules 5, 5a, 5d, 5e and 5f full Lean parity with single-source `decision-vectors/1` bindings exercised against the real Rust gateway functions (`QCore.ScalarNoOpAliasRead`, new `QCore.TypeQueryAndScalarForget`, `QCore.BranchConditionCall`, `QCore.LoopSwitchCallEvaluation`, `QCore.ReturnExpressionEvaluation`, `QCore.VariadicNested` + new `QCore.VariadicNestedSiblings`; 56 rows across 8 tables in `crates/qcore-c-gateway/tests/unit/legacy_c.rs`, zero changes under `crates/*/src` or `compiler/src`, `VariadicNested.lean` digest preserved byte-identically), cited the amending rules' existing audited Lean modules on rule 6 (`QCore.NullableGuardedRelease`, `QCore.SettledLeakJoined`, `QCore.SettledLeakLeafless`, `QCore.ForgetPublishedJoin`), classified rules 7 and 9 as process/measurement rules `(P)`, updated all six rule files and regenerated `docs/agents/gateway.md` and `proof/QCore.lean`, and added the fail-closed meta-test `scripts/tests/test_gateway_lean_parity.py` holding the frozen exemption list for `(P)` and pending GLP-2/GLP-3 rule IDs. Report: `docs/reports/glp-1-gateway-lean-parity/README.md`.

## Census and rule classifications

Re-running the census over tracked `docs/agents/rules/*.md` with `topic: gateway` reproduced the supervisor's count exactly: **268 gateway rules**, **20** naming no `QCore.*` module (`5, 5a, 5d, 5e, 5f, 6, 7, 9, 10, 10a, 11-series, 12p, 12q, 13c, 13i, 13y, 13z, 14g, 15u, 110`).

| Rule | Class | Decision / rationale | Rust implementation | Lean module(s) & audit |
|---|---|---|---|---|
| `5` | **(D)** | Typed scalar-field whitelist premise (`base` never bound to a resource identity) and `LEXICAL-SCALAR-NOOP-ALIAS-READ` checked scalar-read transfer (`B->f` carries base and alias peers; direct `s.f` carries no pointer base). | `typed_field_access::scalar_field_noop_pointer_bases`, `legacy_classify.rs` | `QCore.ScalarNoOpAliasRead` (`AuditScalarNoOpAliasRead.lean`) — extended + `decision-vectors/1` |
| `5a` | **(D)** | Fixed C `sizeof`/`_Alignof` operand-class marker is never a computed value; standalone scalar `++`/`--` and single scalar assignments lower to `ForgetScalar` (never `NoOp`); multiple writes and expression-position mutations stay refused. | `type_query::scalar_operands`, `legacy_classify.rs` | `QCore.TypeQueryAndScalarForget` (`AuditTypeQueryAndScalarForget.lean`) — new + `decision-vectors/1`; also cites `QCore.SizeofOperand` and rule 11b's `QCore.CastRepresentation` |
| `5d` | **(D)** | B01–B03 effectful-call lowering preserves evaluation frequency and CFG successors (unconditional single external contracted call + neutral residual; `if`/loop/`switch`/scalar `return` shapes). | `legacy_condition_call::unconditional_call_span`, `Parser::condition_call_instruction`, `Parser::return_expression_instruction` | `QCore.BranchConditionCall` (`AuditBranchConditionCall.lean`), `QCore.LoopSwitchCallEvaluation` (`AuditLoopSwitchCallEvaluation.lean`), `QCore.ReturnExpressionEvaluation` (`AuditReturnExpressionEvaluation.lean`) — extended + `decision-vectors/1` |
| `5e` | **(D)** | B01 opaque member-read return retains `OpaqueValue` typed-read, untracked-base and alias-read obligations, requires one member selection, checks reserved result-place collision, and uses a `NoOp` exit. | `Parser::return_expression_instruction` (`legacy_return_routes.rs`) | `QCore.ReturnExpressionEvaluation` (`AuditReturnExpressionEvaluation.lean`) — extended + `decision-vectors/1`; refined by rule 74v's `QCore.ReturnStrictMemberNull` |
| `5f` | **(D)** | B04 widens one-level neutral nested-call admission to a complete sibling list admitted or refused together; every inner contract has result `None` and all `Borrowed` parameters, making sibling order unobservable. | `variadic_nested::admitted_nested_calls` | `QCore.VariadicNested` (`AuditVariadicNested.lean`, untouched to keep its pinned digest) + `QCore.VariadicNestedSiblings` (`AuditVariadicNestedSiblings.lean`, new companion) + `decision-vectors/1` |
| `6` | **(D) covered by amendments** | Original sentence records the `C02-P-ALIAS-LEAK-ORDER` worklist-scheduling hazard ("Recorded, not repaired — do not disturb it incidentally"); every decision rule amending it (74c, 84, 43) already has audited Lean parity. | `legacy_settled_leak.rs`, `legacy_joined_leak_witness.rs`, `legacy_mark_leafless.rs`, `legacy_forget_published.rs` | `QCore.NullableGuardedRelease` (`AuditNullableGuardedRelease.lean`), `QCore.SettledLeakJoined` (`AuditSettledLeakJoined.lean`), `QCore.SettledLeakLeafless` (`AuditSettledLeakLeafless.lean`), `QCore.ForgetPublishedJoin` (`AuditForgetPublishedJoin.lean`) |
| `7` | **(P)** | Pinned corpus leak-diagnostic count (34 across the 185-unit corpus) and accusing-vs-deciding re-pin attribution taxonomy; measurement/process discipline, not an analyzer decision. | N/A (corpus measurement pin) | Exempt in `scripts/tests/test_gateway_lean_parity.py` |
| `9` | **(P)** | Fixture-prelude vs production-declaration reporting discipline (`NEIGHBOURS-FIXTURE-PROXY`); reporting process rule, not an analyzer decision. | N/A (reporting discipline) | Exempt in `scripts/tests/test_gateway_lean_parity.py` |

## What changed, file by file

### Production code (`crates/*/src`, `compiler/src`)
- **None.** Zero production files were modified.

### Lean modules and audits (`proof/`)
- `proof/QCore/ScalarNoOpAliasRead.lean` & `proof/AuditScalarNoOpAliasRead.lean`: added `WhitelistOutcome`, `classifyScalarFieldWhitelist`, 6 fail-closed/soundness theorems, and audited `QCore.Vectors.ScalarNoOpAliasReadVectors.whitelist_vectors_hold`.
- `proof/QCore/TypeQueryAndScalarForget.lean` & `proof/AuditTypeQueryAndScalarForget.lean` (new): added `admitTypeQueryOperand`, `QueryResult`, `normalizeTypeQuery`, `ScalarMutationOutcome`, `classifyScalarMutation`, 14 fail-closed/soundness theorems, and audited both generated vector theorems.
- `proof/QCore/ReturnExpressionEvaluation.lean` & `proof/AuditReturnExpressionEvaluation.lean`: added `an_opaque_collision_stays_refused`, `admitScalarReturn`, `admitScalarReturn_iff_Admitted`, `admitOpaqueReturn`, `admitOpaqueReturn_iff_OpaqueAdmitted`, and audited both generated vector theorems.
- `proof/AuditBranchConditionCall.lean`: audited `QCore.Vectors.BranchConditionCallVectors.admits_vectors_hold`.
- `proof/QCore/VariadicNestedSiblings.lean` & `proof/AuditVariadicNestedSiblings.lean` (new): companion module importing `QCore.VariadicNested` (leaving `proof/QCore/VariadicNested.lean` byte-identical to `ffdbb3ca4` because `docs/reports/libc-reading-site-evidence/bindings.json` pins its digest); added `SiblingCheck`, `admitSiblingSet`, `a_refused_sibling_refuses_the_whole_set`, `every_member_of_an_admitted_sibling_set_is_admitted`, `admitsNestedFlat`, and audited both generated vector theorems.
- `proof/QCore/Vectors/{ScalarNoOpAliasRead,TypeQueryAndScalarForget,BranchConditionCall,ReturnExpressionEvaluation,VariadicNestedSiblings}Vectors.lean` (generated via `scripts/gen_decision_vectors.py`).
- `proof/QCore.lean` (regenerated via `scripts/gen_lean_roots.py`).

### Single-source decision vectors and Rust bindings
- `crates/qcore-c-gateway/tests/vectors/scalar_noop_alias_read.vectors.json` (1 table, 5 rows).
- `crates/qcore-c-gateway/tests/vectors/type_query_and_scalar_forget.vectors.json` (2 tables, 13 rows).
- `crates/qcore-c-gateway/tests/vectors/branch_condition_call.vectors.json` (1 table, 8 rows).
- `crates/qcore-c-gateway/tests/vectors/return_expression_evaluation.vectors.json` (2 tables, 16 rows).
- `crates/qcore-c-gateway/tests/vectors/variadic_nested.vectors.json` (2 tables, 14 rows).
- `crates/qcore-c-gateway/tests/unit/legacy_c.rs`: added `mod glp1_decision_vectors` (5 tests exercising all 56 rows through the real Rust gateway functions: `typed_field_access::scalar_field_noop_pointer_bases`, `type_query::scalar_operands`, `legacy_condition_call::unconditional_call_span`, `return_call::place_is_unspelled`, `typed_field_access::is_scalar_operand_expression`, `variadic_nested::admitted_nested_calls`, and `analyze_legacy_c`).

### Rules, generated docs, and meta-test
- `docs/agents/rules/{5,5a,5d,5e,5f,6}.md`: appended `**Lean parity.**` sentences without modifying normative text.
- `docs/agents/gateway.md`: regenerated via `python3 scripts/gen_rule_docs.py`.
- `scripts/tests/test_gateway_lean_parity.py` (new): tracks all `topic: gateway` rules via `listed_files`, enforces that every rule either cites a `QCore.*` module or appears in `EXEMPT_GATEWAY_RULES` with a non-empty reason, and includes 3 fail-closed self-tests (missing module not exempt fails; stale exemption naming `QCore.*` fails; unknown ID or blank reason fails).

## Theorems added

- **`QCore.ScalarNoOpAliasRead`** (6 theorems + 1 vector theorem):
  - `a_bound_base_is_never_admitted`: a base the function may bind is always refused.
  - `a_non_scalar_field_is_never_admitted`: a non-scalar field is always refused.
  - `a_call_statement_is_never_admitted`: a statement carrying a call is always refused.
  - `a_direct_record_value_has_no_pointer_base`: `s.f` admits as `.admittedDirect` (no pointer-base read).
  - `a_record_pointer_access_carries_its_base`: `p->f` admits as `.admittedPointerBase`.
  - `every_admitted_whitelist_access_keeps_all_premises`: any non-refused outcome satisfies `baseNeverBound = true ∧ scalarField = true ∧ hasCall = false`.
  - `QCore.Vectors.ScalarNoOpAliasReadVectors.whitelist_vectors_hold` (`by decide`).
- **`QCore.TypeQueryAndScalarForget`** (14 theorems + 2 vector theorems):
  - `unreadable_declarations_refuse_type_query`, `alignof_without_parens_refuses`, `alignof_variable_operand_refuses`, `non_scalar_operand_refuses`: fail-closed refusal theorems for `admitTypeQueryOperand`.
  - `sizeof_scalar_type_admitted`, `sizeof_declared_scalar_admitted`, `alignof_scalar_type_admitted`, `admitted_query_yields_marker_not_refused`: admitted queries yield `.marker` (never a computed numeric value).
  - `multiple_scalar_writes_stay_refused`, `expression_position_mutation_stays_refused`, `non_scalar_mutation_stays_refused`, `every_admitted_scalar_mutation_forgets`, `standalone_scalar_inc_dec_forgets`, `single_scalar_assign_forgets`: every admitted scalar mutation lowers to `.forgetScalar`, never a stale-fact `NoOp`.
  - `QCore.Vectors.TypeQueryAndScalarForgetVectors.{type_query_operand_vectors_hold,scalar_mutation_vectors_hold}` (`by decide`).
- **`QCore.BranchConditionCall`** (1 vector theorem):
  - `QCore.Vectors.BranchConditionCallVectors.admits_vectors_hold` (`by decide`).
- **`QCore.ReturnExpressionEvaluation`** (3 theorems + 2 vector theorems):
  - `an_opaque_collision_stays_refused`: reserved return-place collision refuses B01 opaque return.
  - `admitScalarReturn_iff_Admitted`, `admitOpaqueReturn_iff_OpaqueAdmitted`: equivalence between computable `Bool` decisions and the `Prop` specifications.
  - `QCore.Vectors.ReturnExpressionEvaluationVectors.{scalar_return_vectors_hold,opaque_return_vectors_hold}` (`by decide`).
- **`QCore.VariadicNestedSiblings`** (2 theorems + 2 vector theorems):
  - `a_refused_sibling_refuses_the_whole_set`, `every_member_of_an_admitted_sibling_set_is_admitted`: B04 all-or-nothing sibling-set admission.
  - `QCore.Vectors.VariadicNestedSiblingsVectors.{nested_admission_vectors_hold,sibling_set_vectors_hold}` (`by decide`).

Total: **25 new named theorems + 8 generated `by decide` vector theorems**, audited across **640 Lean audits** (up from 638 on base `ffdbb3ca4`: +`AuditTypeQueryAndScalarForget.lean`, +`AuditVariadicNestedSiblings.lean`).

## Rust binding and self-tests

- All 5 `.vectors.json` files conform to `decision-vectors/1` (no schema extension needed) and pass `python3 scripts/gen_decision_vectors.py --check` and `scripts/tests/test_decision_vectors.py` (23 tests).
- `crates/qcore-c-gateway/tests/unit/legacy_c.rs::glp1_decision_vectors` exercises every table and row through the real Rust functions, asserting both admitted and refused arms (56 rows across 8 tables).
- `scripts/tests/test_gateway_lean_parity.py` enforces the invariant across all 268 tracked `topic: gateway` rules and includes 3 fail-closed negative self-tests.
- `llp64_fixture_scan.py` on `crates/qcore-c-gateway/tests/unit/legacy_c.rs`: exit 0 (`0 counted`).

## What stays open

- None for GLP-1: all 8 rules (`5, 5a, 5d, 5e, 5f, 6, 7, 9`) are classified and discharged.
- The 12 GLP-2 and GLP-3 rule IDs (`10, 10a, 11-series, 12p, 12q, 13c, 13i, 13y, 13z, 14g, 15u, 110`) remain in `EXEMPT_GATEWAY_RULES` in `scripts/tests/test_gateway_lean_parity.py` until GLP-2 and GLP-3 are integrated.

## Findings

- **No disagreement** between any Lean model and the real Rust gateway decision.
- **Pinned digest on `proof/QCore/VariadicNested.lean`:** an initial edit to `proof/QCore/VariadicNested.lean` caused `libc_reading_site_evidence` (3 tests) and `reading_site_domain` (1 test) to fail with `reading-site: artifact reference mismatch: proof/QCore/VariadicNested.lean` (pinned by `docs/reports/libc-reading-site-evidence/bindings.json`). Restoring `VariadicNested.lean` byte-identically to base `ffdbb3ca4` and placing the B04 sibling additions in companion module `QCore.VariadicNestedSiblings` resolved all 4 failures and restored scoped gate selection.
- **Gateway layering on early-route refusals:** several shapes refused by early routes (`5a`, `5d`, `5e`)—such as `flag && b02_probe(p) == 0`, `b01_probe(arg) + b01_probe(arg)`, `n = m = 1`, and `return flag ? a->field : b->field`—are subsequently admitted by later gateway routes (`legacy_condition_desugar`, `return_family`, `chained_assignment`, `typed_scalar_statement`) when run through whole-function `analyze_legacy_c`. Binding directly to each rule's own gate (`unconditional_call_span`, `place_is_unspelled`, `direct_member_read`, `is_scalar_operand_expression`, `scalar_field_noop_pointer_bases`, `scalar_operands`, `admitted_nested_calls`) verified exact parity with every refusal arm.

## Files likely to conflict

- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`)
- `docs/agents/gateway.md` (regenerated by `scripts/gen_rule_docs.py`)
- `docs/reports/INDEX.md` (regenerated by `scripts/build_docs_index.py`)
- `scripts/tests/test_gateway_lean_parity.py` (one rule ID per line in `EXEMPT_GATEWAY_RULES` for clean integrator edits when merging GLP-2 and GLP-3)

## Gate table

| Command | Exit | Counts / result | Log / receipt path |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base ffdbb3ca4 --out private/gate-4` (commit `73307c873`, scoped mode) | `1` (1 stale-index test due to uncommitted draft report before `build_docs_index.py`; all other steps `0`) | `submodules` 0; `fmt` 0; `clippy` (5 targets) 0; `lean` 0 (**640 audits**); `rust-suite` 0 (**14 units, 1,831 passed, 0 failed, 2 ignored**); `python` 921/922 passed (only `test_report_hygiene` stale `docs/reports/INDEX.md`) | `private/gate-4/gate.json`, `private/gate-4/rust-suite/summary.json`, `private/gate-4/lean.log`, `private/gate-4/python.log` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test libc_reading_site_evidence --test reading_site_domain` (commit `73307c873`) | `0` | **7 passed, 0 failed** (6 + 1; confirms `VariadicNested.lean` digest pin holds) | `private/gate-slot/20261212T104400Z-3052572-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --tests -- -D warnings` | `0` | Windows-target Clippy clean | `private/gate-slot/20261212T100302Z-2588937-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py crates/qcore-c-gateway/tests/unit/legacy_c.rs` | `0` | `0 counted, 12 found` | foreground stdout |
| `python3 scripts/gen_decision_vectors.py --check` | `0` | `14 vector file(s), 14 generated Lean module(s)` | foreground stdout |
| `python3 scripts/gen_rule_docs.py --check` | `0` | `Rule pages and router match 309 rule files` | foreground stdout |
| `python3 scripts/apply_amendments.py docs/reports/glp-1-gateway-lean-parity/integration-amendments.json --check` | `0` | `GLP-1: valid` | foreground stdout |
| `python3 scripts/check_report_hygiene.py` & `python3 -m unittest scripts/tests/test_report_hygiene.py` (after `build_docs_index.py`) | `0` | Hygiene and index checks clean | foreground stdout |
| Earlier probe: `gate_scope.py` on `05b86cf0a` (`private/gate-2`, before `VariadicNestedSiblings` split) | `1` | `submodules`/`fmt`/`clippy`/`lean` (639)/`python` (922)/`probes` all `0`; `rust-suite` 11,024 passed, 4 failed (`VariadicNested.lean` digest pin — resolved in `2b8b2115d` / `73307c873`) | `private/gate-2/gate.json`, `private/gate-2/rust-suite/summary.json` |
