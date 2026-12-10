# R134-2: `return c ? a : b;` CFG desugaring (gateway rule 114)

- **Branch:** `card/r134-2-return-ternary`
- **Base:** `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9`
- **Measured implementation tip:** `06d7c67b5` (scoped gate and after-change probes ran on this tree)
- **Rule:** gateway rule **114** (`docs/agents/rules/114.md`, rendered into `docs/agents/gateway.md#constraint-114` and `docs/agents/README.md`)
- **Lean module:** `proof/QCore/ReturnTernary.lean` (audited by `proof/AuditReturnTernary.lean`)

## Increment paragraph

**R134-2** (batch r134, `flb_json.c` Group C2; gateway rule 114; [report](../../reports/r134-2-return-ternary/README.md)). Adds direct, fail-closed CFG desugaring of top-level `return C ? E1 : E2;` into `if (C) { return E1; } else { return E2; }` in `crates/qcore-c-gateway/src/legacy_return_ternary.rs` (wired via a thin hook in `legacy_c.rs`'s `parse_statement` `return` arm). The route fires only when `C` is syntactically side-effect-free (no calls, assignments, increments/decrements, commas, braces, nested `?`, or tracked descriptor names) and admitted by the `if` branch routes (carrying `C`'s exact `null_condition`, `distinct_condition`, `element_condition`, `condition_access`, `condition_plan`, or `condition_supported` into the generated `Statement::If`), and both `E1` and `E2` are non-empty (excluding GNU `X ?: B`) and lower to admitted return statements (nested up to depth 4); any refusal restores the full `ParserProbeState` (rule 15x) unchanged. Closes the pre-existing `supported_neutral_expression` `NoOp` bypass on call-free, access-free ternaries such as `return (p != NULL) ? p : NULL;` (which previously accused a false `Leak` on owned locals instead of escaping `p` on the non-null branch) and lowers `return C ? E1 : E2;` without requiring Clang AST matching. Lean `QCore.ReturnTernary` (11 audited theorems in `AuditReturnTernary.lean`, 591/591 Lean audits pass) proves return-semantics equivalence against `QCore.ValueConnectives.exec`, exclusive arm evaluation, complementary null-refinement equivalence with explicit `if`, custody preservation against `QCore.ReturnCallCustody.admitted_modes_discharge_nothing_prior`, and fail-closed refusal for impure/unadmitted conditions and refused arms. On `src/flb_json.c` at Fluent Bit `1a9b0d532`, verdicts are unchanged (`Safe=11 Pending=0 Unknown=50 Unsafe=0`) as predicted, because `flb_json_doc_get_root` (`&document->root`), `flb_json_mut_obj` (`mut_value_create`), and `flb_json_mut_arr` (`mut_value_create`) still have unmodeled `then` arms; reduced fixtures verify exact equivalence with hand-desugared `if` (`cg06_value_connectives` 7/7, `derived_result_returned` 25/25, `qcore-c-gateway --lib` 1710/1710).

## Probe and prediction

- Base probe: [PROBE.md](PROBE.md) (committed before implementation at `5537d2020`).
- Prediction: [PREDICTION.md](PREDICTION.md) (committed before implementation at `0f6a26d19`, `route system` / `none`).

Key base-probe findings at `7d7f585b2`:

1. Single-file `src/flb_json.c` audit at Fluent Bit `1a9b0d532`: `verdict=Unknown [Safe=11 Pending=0 Unknown=50 Unsafe=0]`; `flb_json_doc_get_root` (:1210), `flb_json_mut_obj` (:1569), and `flb_json_mut_arr` (:1574) all report `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }`.
2. Rule 10z (`legacy_value_connective.rs::connective_return`) already lowers `return (doc != NULL) ? contracted_fn(doc) : NULL;` when Clang AST is present, but:
   - Call-free, access-free ternaries such as `void *p = q_alloc(); return (p != NULL) ? p : NULL;` bypassed rule 10z entirely because `supported_neutral_expression` accepted `?` as a neutral `NoOp` return (`returned_place = None`), dropping the escape of `p` and accusing a false `Unsafe (Leak)` where hand-desugared `if (p != NULL) return p; else return NULL;` is `Safe`.
   - Rule 10z requires Clang's `typed_positions_index()` and `elaboration_node` match and runs only after `return_statement` refuses.

## What changed and soundness argument

- **Added:** `crates/qcore-c-gateway/src/legacy_return_ternary.rs` (`split_top_level_ternary`, `condition_is_pure`, `statement_refuses`, `Parser::return_ternary_desugar`).
- **Edited (minimal local hook):** `crates/qcore-c-gateway/src/legacy_c.rs` (module declaration + 3-line hook in `parse_statement`'s `Some("return")` arm right after `pointer_test_return`). Neither `legacy_return_call.rs` nor `legacy_cfg_builder.rs` needed edits, avoiding merge conflicts with Card R134-3.
- **Soundness argument:**
  1. By C11 §6.5.15p4, `C ? E1 : E2` evaluates `C` once, inserts a sequence point, and evaluates only `E1` (when `C != 0`) or only `E2` (when `C == 0`). Returning its value is observationally identical to `if (C) { return E1; } else { return E2; }`.
  2. `split_top_level_ternary` requires `?` to be the top-level operator (outer parentheses stripped, balanced delimiters, no top-level `,` and no top-level assignment before `?`, both arms non-empty so GNU `X ?: B` is excluded).
  3. `condition_is_pure` rejects calls, assignments, `++`/`--`, `,`, `{`/`}`, nested `?`, and tracked descriptor names in `C`, so no side effect can occur outside the arms.
  4. `C` is decided by the exact `if` branch routes (`supported_expression`, `condition_access`, `null_condition`, `element_condition`, `distinct_condition`, `planned_condition`), carrying `null_condition` (e.g. `document != NULL` -> `BranchOnNull`) into the generated `Statement::If` identically to an explicit `if`.
  5. Each arm is lowered through the existing `return` route (`pointer_test_return` / `return_statement`, plus recursive rule 114 up to depth 4) and accepted only when `!return_refused && !statement_refuses`. Any uncontracted call, `Reallocated` call, or unmodeled interior address (`&document->root`) fails this check, restores the full `ParserProbeState` (rule 15x), and returns `None`, preserving today's refusal byte for byte.

## Rule number and Lean theorems

- **Rule:** gateway rule **114** (`docs/agents/rules/114.md`), rendered into `docs/agents/gateway.md` and `docs/agents/README.md` via `scripts/gen_rule_docs.py`.
- **Lean (`proof/QCore/ReturnTernary.lean`, `proof/AuditReturnTernary.lean`, 11 audited theorems, 0 project axioms):**
  - `desugar_preserves_return_semantics`
  - `desugar_true_edge_evaluates_only_then`
  - `desugar_false_edge_evaluates_only_else`
  - `null_refinement_carried_to_arms`
  - `null_eq_refinement_carried_to_arms`
  - `null_refinement_agrees_with_if`
  - `desugar_arms_discharge_nothing_prior`
  - `impure_condition_declines`
  - `unadmitted_condition_declines`
  - `refused_then_arm_declines`
  - `refused_else_arm_declines`

## `src/flb_json.c` functions: predicted vs observed

Measured via single-file `quirin-audit current` (`private/probe-base/resource-diagnostics.json` vs `private/probe-after/resource-diagnostics.json`):

- **Overall unit verdict:** `Unknown [Safe=11 Pending=0 Unknown=50 Unsafe=0]` -> `Unknown [Safe=11 Pending=0 Unknown=50 Unsafe=0]` (0 verdicts moved, matching `PREDICTION.md`).
- **Group C2 functions (still `Unknown`, with reasons):**
  - `flb_json_doc_get_root` (`src/flb_json.c:1210`): `Unknown` (`unmodeled call, aggregate or indirect access in return expression`) — `&document->root` is not an admitted return expression (out of scope for R134-2; derived-return / interior-address territory).
  - `flb_json_mut_obj` (`src/flb_json.c:1569`): `Unknown` (`unmodeled call, aggregate or indirect access in return expression`) — `mut_value_create` is currently uncontracted (`Unknown`, Group B1, outside batch r134), so the `then` arm is refused and rule 114 keeps today's refusal.
  - `flb_json_mut_arr` (`src/flb_json.c:1574`): `Unknown` (`unmodeled call, aggregate or indirect access in return expression`) — same reason (`mut_value_create` uncontracted).
- **Accusing-direction diagnostic refinement (no verdict change):** In 6 `render_*` functions (`render_msgpack_array`, `render_msgpack_map`, `render_msgpack_object`, `render_mutable_array`, `render_mutable_object`, `render_mutable_value`), `return (*buffer != NULL) ? 0 : -1;` now desugars instead of becoming `NoOp`, exposing `UnknownAlias { variable: "buffer" }` on the `*buffer != NULL` branch test (all 6 remain `Unknown`).
- **Reduced-fixture proof of effect:**
  - `cg06_value_connectives::rule_114_return_ternary_equivalence_and_refusals`: proves exact verdict/diagnostic equivalence with hand-desugared `if` on `flb_json_mut_obj` with contracted `Owned` callee (`Safe`), `return (p != NULL) ? p : NULL;` (`Safe`, previously false `Unsafe (Leak)`), `return (p != NULL) ? r_consume_code(p) : 0;` (`Safe`), nested ternary (`Safe`), and one-arm leak (`Unsafe (Leak)`), plus 5 negative controls (`&document->in`, uncontracted call, `Reallocated` call, `opaque()` condition, pointer-store condition) that all remain `Unknown`.
  - `derived_result_returned::rule_114_ternary_derived_matches_if_desugaring`: proves `return (s != NULL) ? d_chr(s, 1) : NULL;` infers `Derived(Interior, nullable, const_dropped)` identically to `if` and preserves caller `use_after_release` detection, while mixed-formal `return c ? d_chr(a, 1) : d_chr(b, 1);` remains refused.

## Gate table (evaluated on implementation commit `06d7c67b5`)

| Check | Command | Exit | Counts / notes | Log / receipt |
|---|---|---|---|---|
| Scoped gate (`gate_scope.py`, no `--full`/`--landing`) | `python3 scripts/gate_scope.py --base 7d7f585b2 --out .../private/gate` | 1 | `submodules` 0; `fmt` 0; `reevaluation_probe` 0; `reevaluation_followup` 0; `lean` 0 (591/591); `clippy` 101 & `rust-suite` 101 (pre-existing base `7d7f585b2` compile error in `tests/contract_dependencies.rs:113`); `python` 1 (860/861 passed; 1 pre-existing base failure `test_every_directory_literal_is_declared` on `libcurl_user_crate_versions.rs:418` and `composable_provider_settings.rs:221`) | `private/gate/gate.json` |
| Gateway lib unit tests | `cargo test -p qcore-c-gateway --lib` | 0 | 1710 passed, 0 failed, 2 ignored | `private/gate-slot/20261209T114711Z-3076087-build.json` |
| Return & connective integration tests | `cargo test -p qcore-c-gateway --test cg06_value_connectives --test return_position_modeled_call --test return_refused_call_lowering --test derived_result_returned` | 0 | 7 + 19 + 14 + 25 = 65 passed, 0 failed | `private/gate-slot/20261209T113713Z-3016412-build.json` |
| Linux Clippy (touched targets) | `cargo clippy -p qcore-c-gateway --lib --test cg06_value_connectives --test derived_result_returned --test return_position_modeled_call --test return_refused_call_lowering -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261209T114704Z-3071478-build.json` |
| Windows-target Clippy (touched targets) | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test cg06_value_connectives --test derived_result_returned -- -D warnings` | 0 | 0 warnings (`--all-targets` fails only on pre-existing base `tests/contract_dependencies.rs:113`) | `private/gate-slot/20261209T113943Z-3033986-build.json` |
| LLP64 fixture scan | `python3 .../llp64_fixture_scan.py crates/qcore-c-gateway/tests/cg06_value_connectives.rs crates/qcore-c-gateway/tests/derived_result_returned.rs` | 0 | 0 counted, 4 found | stdout |
| Lean audits | `python3 scripts/check_lean_audits.py` | 0 | 591/591 passed (650 build jobs) | `private/gate-slot/20261209T113714Z-3017108-lean.json` |
| Base `flb_json.c` probe | `quirin-audit current ... --selection private/probe-base/flb-json-selection.json` | 0 | `flb_json.c`: 11 Safe / 50 Unknown / 0 Unsafe | `private/probe-base/resource-diagnostics.json` |
| After `flb_json.c` probe | `quirin-audit current ... --selection private/probe-base/flb-json-selection.json` | 0 | `flb_json.c`: 11 Safe / 50 Unknown / 0 Unsafe | `private/probe-after/resource-diagnostics.json` |

## Files likely to conflict on `integrate/r134`

- `crates/qcore-c-gateway/src/legacy_c.rs` (only 2 small hunks: module declaration at line 315 and 3-line hook at line 6113; `legacy_return_call.rs` and `legacy_cfg_builder.rs` are untouched).
- Generated files (resolve by rerunning generators): `docs/agents/gateway.md`, `docs/agents/README.md` (`gen_rule_docs.py`), `proof/QCore.lean` (`gen_lean_roots.py`), `docs/reports/INDEX.md` (`build_docs_index.py`).

## Follow-ups

- **Group B1 (`mut_value_create`)**: once `mut_value_create` is summarized or contracted, `flb_json_mut_obj` and `flb_json_mut_arr` will clear their `then` arm and move through rule 114 (+ Card R134-3 for `Derived` wrapper rows).
- **Interior address return (`&document->root`)**: admitting `&formal->field` as a derived return (outside R134-2's scope) is needed to move `flb_json_doc_get_root` from `Unknown` to `Safe`.
- **Rule 36 (`ExactFormalReturn`) inside ternary arms**: `rule-36-exact-formal-return` currently reads `ReturnStmt` directly from Clang AST, so `return (s != NULL) ? s : NULL;` does not yet trigger `ExactFormalReturn`; extending rule 36 to read desugared ternary arms would close that gap.
- **Pre-existing base `7d7f585b2` gate failures**: `crates/qcore-c-gateway/tests/contract_dependencies.rs:113` (missing `characterised_touched` and `member_release_actuals` fields) and `scripts/gate_scope_walkers.json` (2 undeclared directory literals in `libcurl_user_crate_versions.rs:418` and `composable_provider_settings.rs:221`) should be fixed on `integrate/r134` before the landing full gate.
