# GLP-2: Gateway Lean Parity (Rules 10, 10a, 11-series, 110, 12p, 12q, 15u)

**Card:** `GLP-2` (gateway Lean-parity wave)  
**Branch:** `card/glp-2`  
**Base:** `ffdbb3ca4` (`main`)  
**Measured tip:** `ed0f0878b`  
**Scope:** Lean parity modules, audited `Audit*.lean` companions, single-source `decision-vectors/1` JSON tables and Rust test bindings, and rule-doc Lean-parity citations for gateway rules 10, 10a, 110, 12p, and 15u, plus (P) classification of rules 11-series and 12q. No production behaviour, verdicts, locks, digests, or expected outcomes change.

## Increment paragraph

**`GLP-2` (2026-12-12, base `ffdbb3ca4`, tip `ed0f0878b`).** Gateway Lean parity for rules 10, 10a, 11-series, 110, 12p, 12q, and 15u ([report](../../reports/glp-2-gateway-lean-parity/README.md)). Classifies five rules as decision rules (D) and adds audited Lean modules with single-source `decision-vectors/1` Rust bindings (90 total vectors across 14 tables, 0 disagreements): `QCore.OutlivingStoreRefusal` (`AuditOutlivingStoreRefusal.lean`, 17 theorems, 22 vectors bound to `publication.rs` and `legacy_transfer.rs` via `tests/publication_custody.rs`), `QCore.RefusedBindingPoison` (`AuditRefusedBindingPoison.lean`, 14 theorems, 18 vectors bound to `legacy_c.rs` via `tests/unit/legacy_c.rs`), `QCore.FunctionLinkerParity` (`AuditFunctionLinkerParity.lean`, 12 theorems over `QCore.VerdictSemigroup.V`, 21 vectors bound to `linker_parity.rs` and `Verdict::join`), `QCore.FunctionTypedefAbi` (`AuditFunctionTypedefAbi.lean`, 11 theorems, 16 vectors bound to `legacy_declared_abi.rs` via `tests/loader_abi.rs`), and `QCore.CachedMemoryInvalidation` (`AuditCachedMemoryInvalidation.lean`, 7 theorems, 13 vectors bound to `null_deref/witness.rs` via a behaviour-preserving extraction of `retain_memory_entry`). Classifies `11-series` (documentation router header) and `12q` (RAII parity-bookkeeping/drop-guard state-lifetime hygiene) as (P). Appends `**Lean parity.**` citations to the five (D) rule files and regenerates `docs/agents/gateway.md` and `proof/QCore.lean`. Scoped card gate (`gate_scope.py --base ffdbb3ca4`): all 8 steps passed (`submodules`: 1 ok; `fmt`: exit 0; `clippy --all-targets`: exit 0; `lean`: 643 audits, exit 0; `python`: 918 tests / 0 skipped, exit 0; `rust-suite`: 759 units, 805 summaries, 11028 passed / 0 failed / 25 ignored, exit 0; `probe-reevaluation_probe` and `probe-reevaluation_followup`: exit 0); `x86_64-pc-windows-msvc` Clippy on `qcore-c-gateway` and `qcore-audit` exit 0.

## Rule classifications

| Rule | Class | Quote / Decision | Rust implementation | Lean module & Audit |
|---|---|---|---|---|
| `10` | **(D)** | "A store into an object that outlives the call is refused, not escaped." (`destinations_of`, direct store refusal, `Out` parameter refusal, non-escape verdict withdrawal) | `crates/qcore-c-gateway/src/publication.rs` (`destinations_of`), `crates/qcore-c-gateway/src/legacy_transfer.rs` (`reject_publication`, lines 4143-4239) | `QCore.OutlivingStoreRefusal` (`AuditOutlivingStoreRefusal.lean`) |
| `10a` | **(D)** | "A refused statement invalidates only the bindings it could have written." (`frame_protected_locals`, `may_write_names`, `RefusedWrites::poisons`; amended by 74c/74d) | `crates/qcore-c-gateway/src/legacy_c.rs` (`RefusedWrites::poisons`, `is_plain_name_place`, `may_write_names`, `frame_protected_locals`) | `QCore.RefusedBindingPoison` (`AuditRefusedBindingPoison.lean`) |
| `11-series` | **(P)** | "Gateway rules after 10z continue as the 11 series (`11a`, `11b`, ...) beside [source-identity rule 11]..." | None (documentation router entry) | Exempt (P): Pure documentation router note explaining rule numbering after 10z; decides no verdict, refusal, admission or published fact. |
| `110` | **(D)** | "The function-linker route never publishes a verdict better than the standard per-unit route's." (run-fold demotion, non-verdict row status to `Unknown`, per-function row floor join, summary withdrawal, slow-path relink floor, unit floor join) | `crates/qcore-audit/src/linker_parity.rs` (`gate_from_row`, `refused_gate`), `crates/qcore-c-gateway/src/function_fragment.rs` (`apply_gate`), `crates/qcore-c-gateway/src/function_linker.rs` | `QCore.FunctionLinkerParity` (`AuditFunctionLinkerParity.lean`) |
| `12p` | **(D)** (mixed; decision part) | "The declared-ABI reader (`legacy_declared_abi.rs`, `read_function_typedef`) reads one pointer to a function-type typedef (`typedef R (T)(...)`, `T *callback`) as the same `fnptr` ...; the type itself and a deeper pointer stay unread (`tests/loader_abi.rs`)." | `crates/qcore-c-gateway/src/legacy_declared_abi.rs` (`read_function_typedef`, `TypedefTarget::Function` / `FunctionPointer` projection and alias resolution) | `QCore.FunctionTypedefAbi` (`AuditFunctionTypedefAbi.lean`) |
| `12q` | **(P)** | "State a consultation, scope or lowering sets belongs to it and is gone on every exit... The replaced state never reached a verdict: the decision lists were written only on parity runs and read only into parity rows..." | `crates/qcore-c-gateway/src/consultation_decisions.rs` (`Decisions` stack ownership + RAII drop guards) | Exempt (P): Implementation-hygiene and RAII state-lifetime invariant for parity bookkeeping and drop guards; decides no verdict, refusal, admission or published fact. |
| `15u` | **(D)** | "A cached memory value dies with the variable it spells. ... an assignment or a declaration of a followed variable now also forgets every cached spelling that names it" | `crates/qcore-c-gateway/src/null_deref/witness.rs` (`mentions`, `retain_memory_entry`, `Run::forget_mentions`) | `QCore.CachedMemoryInvalidation` (`AuditCachedMemoryInvalidation.lean`) |

## What changed, file by file

### Production source changes (`crates/*/src`)

- `crates/qcore-c-gateway/src/null_deref/witness.rs`: **behaviour-preserving extraction** of `fn retain_memory_entry(tracked_name: Option<&str>, spelling: &str) -> bool` from `Run::forget_mentions` (identical fail-closed clearing when `tracked.get(id)` is `None` and `!mentions(text, name)` retention when `Some(name)`), plus `#[cfg(test)] #[path = "../../tests/unit/null_deref_witness_vectors.rs"] mod witness_vectors_tests;` so `mentions` and `retain_memory_entry` are directly reachable from the decision-vector unit test. No production behaviour changes.
- `crates/qcore-audit/src/linker_parity.rs`: **`#[cfg(test)]` additions only** (`#[cfg(test)] #[path = "../../qcore-c-gateway/tests/support/decision_vectors.rs"] mod decision_vectors;` and `function_linker_parity_decision_vectors_hold` inside the existing `#[cfg(test)] mod tests`). Zero changes to non-test code.

### Lean modules, generated vector modules, and audits (`proof/`)

- `proof/QCore/OutlivingStoreRefusal.lean` & `proof/AuditOutlivingStoreRefusal.lean` (rule 10)
- `proof/QCore/RefusedBindingPoison.lean` & `proof/AuditRefusedBindingPoison.lean` (rule 10a)
- `proof/QCore/FunctionLinkerParity.lean` & `proof/AuditFunctionLinkerParity.lean` (rule 110)
- `proof/QCore/FunctionTypedefAbi.lean` & `proof/AuditFunctionTypedefAbi.lean` (rule 12p)
- `proof/QCore/CachedMemoryInvalidation.lean` & `proof/AuditCachedMemoryInvalidation.lean` (rule 15u)
- `proof/QCore/Vectors/{OutlivingStoreRefusal,RefusedBindingPoison,FunctionLinkerParity,FunctionTypedefAbi,CachedMemoryInvalidation}Vectors.lean` (generated by `scripts/gen_decision_vectors.py`)
- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`)

### Single-source decision vectors and Rust test bindings

- `crates/qcore-c-gateway/tests/vectors/outliving_store_refusal.vectors.json` (22 vectors across 3 tables) bound in `crates/qcore-c-gateway/tests/publication_custody.rs` (`outliving_store_refusal_decision_vectors_hold`)
- `crates/qcore-c-gateway/tests/vectors/refused_binding_poison.vectors.json` (18 vectors across 3 tables) bound in `crates/qcore-c-gateway/tests/unit/legacy_c.rs` (`refused_binding_poison_decision_vectors_hold`)
- `crates/qcore-audit/tests/vectors/function_linker_parity.vectors.json` (21 vectors across 3 tables) bound in `crates/qcore-audit/src/linker_parity.rs` (`function_linker_parity_decision_vectors_hold`)
- `crates/qcore-c-gateway/tests/vectors/function_typedef_abi.vectors.json` (16 vectors across 3 tables) bound in `crates/qcore-c-gateway/tests/loader_abi.rs` (`function_typedef_abi_decision_vectors_hold`)
- `crates/qcore-c-gateway/tests/vectors/cached_memory_invalidation.vectors.json` (13 vectors across 2 tables) bound in `crates/qcore-c-gateway/tests/unit/null_deref_witness_vectors.rs` (`cached_memory_invalidation_decision_vectors_hold`)

### Rule docs and records

- `docs/agents/rules/{10,10a,110,12p,15u}.md`: appended `**Lean parity.**` sentences (outside preserved markers on `10.md` and `10a.md`; no normative text altered).
- `docs/agents/gateway.md`: regenerated via `python3 scripts/gen_rule_docs.py`.
- `docs/reports/glp-2-gateway-lean-parity/README.md` & `integration-amendments.json`, `docs/reports/INDEX.md` (regenerated via `python3 scripts/build_docs_index.py`).

## Theorems added (61 rule theorems + 28 generated vector theorems)

### `QCore.OutlivingStoreRefusal` (`AuditOutlivingStoreRefusal.lean`, 17 theorems + 6 vector theorems)
- `static_local_is_destination`, `unshadowed_file_scope_is_destination`, `shadowed_nonstatic_is_not_destination`, `non_static_non_file_is_not_destination`: characterise `publication::destinations_of`.
- `non_outliving_admitted`, `acquire_into_outliving_refused`, `custody_call_into_outliving_refused`, `non_custody_call_admitted`, `tracked_nonscalar_into_outliving_refused`, `tracked_descriptor_scalar_into_outliving_refused`, `untracked_alias_admitted`, `clear_null_admitted`, `opaque_value_admitted`: characterise every arm of direct store publication refusal without provenance exemptions.
- `out_param_into_outliving_refused`, `non_out_or_local_admitted`: characterise `Out` parameter refusal before call effects apply.
- `refusal_never_safe`, `refusal_retires_leak`: prove non-escape verdict withdrawal (never `Safe`, retires residual leak to `Unknown`).

### `QCore.RefusedBindingPoison` (`AuditRefusedBindingPoison.lean`, 14 theorems + 6 vector theorems)
- `non_plain_not_protected`, `undeclared_not_protected`, `static_local_not_protected`, `file_scope_unconditionally_not_protected`, `address_taken_not_protected`: fail-closed exclusions of `frame_protected_locals` (including unconditional file-scope exclusion).
- `prefix_inc_dec_is_write`, `dot_member_is_write`, `postfix_inc_dec_is_write`, `assign_op_is_write`, `comparison_without_prefix_or_dot_is_read`: characterise `may_write_names`.
- `unbounded_always_poisons`, `unprotected_always_poisons`, `written_always_poisons`, `spared_iff_all_three_premises`: prove `RefusedWrites::poisons` spares a binding iff all three positive premises hold.

### `QCore.FunctionLinkerParity` (`AuditFunctionLinkerParity.lean`, 12 theorems + 6 vector theorems)
- `run_fold_never_promotes`, `run_fold_demotes_sensitive_to_at_least_unknown`: fail-closed run-fold demotion of `Safe`/`Pending` functions resting on sensitive declarations.
- `non_verdict_row_is_unknown`, `demoted_safe_or_pending_unit_is_unknown`, `unit_floor_ge_row`: non-verdict rows (`gateway_failure`, `data_only`, unrecognised) yield `Unknown` and unit floors never improve on the row.
- `floored_ge_row`, `floored_ge_typed`, `unprojected_is_at_least_unknown`, `non_safe_exports_no_summary`, `relink_never_promotes`, `relink_ge_row`, `linked_unit_ge_unit_gate`: lattice monotonicity over `QCore.VerdictSemigroup.V` (§L21.2) proving neither per-function gating, token-only relinking, nor unit aggregation can publish a verdict better than the standard per-unit route's.

### `QCore.FunctionTypedefAbi` (`AuditFunctionTypedefAbi.lean`, 11 theorems + 6 vector theorems)
- `one_ptr_to_function_is_fnptr`, `bare_function_type_is_unread`, `deep_ptr_to_function_is_unread`, `bare_function_pointer_is_fnptr`, `ptr_to_function_pointer_is_unread`: exact pointer-depth projection for `TypedefTarget::Function` and `FunctionPointer`.
- `alias_deep_ptr_refused`, `alias_ptr_to_fnptr_refused`, `alias_then_project_matches_direct`: alias-chain resolution agrees with direct projection and refuses deeper pointers.
- `function_typedef_refuses_dirty_head`, `function_typedef_refuses_bad_name`, `function_typedef_refuses_empty_head`: fail-closed syntax checks of `read_function_typedef`.

### `QCore.CachedMemoryInvalidation` (`AuditCachedMemoryInvalidation.lean`, 7 theorems + 4 vector theorems)
- `mentions_empty_false`: empty variable name matches nothing.
- `untracked_forgets_entry`, `untracked_clears_cache`: untracked variable assignment fails closed by clearing the entire cache.
- `mentioned_entry_forgotten`, `mentioned_entry_not_in_cache`, `disjoint_entry_retained`, `forget_mentions_subset`: sound invalidation of mentioned spellings, precision on disjoint spellings, and subset preservation.

## Integration notes (GLP-1 meta-test exemption list)

GLP-1 creates `scripts/tests/test_gateway_lean_parity.py`. When merging GLP-2 with GLP-1, update the frozen exemption list in `scripts/tests/test_gateway_lean_parity.py` as follows:

- **Remove** (now name `QCore.*` modules): `10`, `10a`, `110`, `12p`, `15u`.
- **Keep as (P) exemptions**:
  - `11-series`: `"Pure documentation router note explaining rule numbering after 10z; decides no verdict, refusal, admission or published fact."`
  - `12q`: `"Implementation-hygiene and RAII state-lifetime invariant for parity bookkeeping and drop guards; decides no verdict, refusal, admission or published fact."`

## Open items and findings

- **Open items:** None. All 5 (D) rules in GLP-2 are discharged with audited Lean modules, single-source decision-vectors/1 Rust bindings, and updated rule docs; the remaining 2 rules (`11-series`, `12q`) are classified (P).
- **Findings:** None. All 90 single-source decision vectors across 14 tables matched the real Rust implementations with 0 discrepancies.

## Files likely to conflict

- `proof/QCore.lean` (generated — resolve by rerunning `python3 scripts/gen_lean_roots.py`)
- `docs/agents/gateway.md` (generated — resolve by rerunning `python3 scripts/gen_rule_docs.py`)
- `docs/reports/INDEX.md` (generated — resolve by rerunning `python3 scripts/build_docs_index.py`)

## Gate table (measured tip `ed0f0878b`, base `ffdbb3ca4`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base ffdbb3ca4 --out .../private/gate` | 0 | 8 steps passed (`submodules`: 1 ok; `fmt`: ok; `clippy --all-targets`: ok; `lean`: 643 audits; `python`: 918 tests / 0 skipped; `rust-suite`: 759 units, 805 summaries, 11028 passed / 0 failed / 25 ignored; `probe-reevaluation_probe`: ok; `probe-reevaluation_followup`: ok) | `private/gate/gate.json`, `private/gate/rust-suite/summary.json`, `private/gate/lean.log` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/gate_lean.py --module ... --audit ...` (5 new modules + 5 new vector modules + 5 new audits) | 0 | 10 Lean targets built, 5 audits passed (standard axioms only, 0 warnings) | `private/gate-slot/20261212T093734Z-2226921-lean.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway -p qcore-audit --all-targets -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261212T100233Z-2585686-build.json` |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `14 vector file(s), 14 generated Lean module(s)` | stdout |
| `python3 scripts/gen_rule_docs.py --check` | 0 | `Rule pages and router match 309 rule files` | stdout |
| `python3 -m unittest scripts.tests.test_decision_vectors` | 0 | 23 tests, OK | stdout |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py ...` | 1 (pre-existing) | 0 new hazards (1 pre-existing finding at `loader_abi.rs:1444`) | stdout |
