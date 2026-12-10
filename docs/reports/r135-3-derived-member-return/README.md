# R135-3: Derived pointer-member, array-member decay, and `&local->field` returns (Rule 119)

Card **R135-3** (batch r135, branch `card/r135-3-derived-member-return`, base `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`, gateway rule **119**).

## Increment paragraph

**R135-3** (batch r135, gateway rule 119; [report](../../reports/r135-3-derived-member-return/README.md)). Admits Clang-AST-confirmed non-union `base->field` (pointer member or fixed-size scalar array decay), `base->field1->field2`, and non-null `&base->field` returns on the derived-return CFG (`build_derived_return_cfg`, `admit_derived_returns`), publishing `ResourceReturnMode::Derived { parameter: F, extent: Borrowed, nullable: true }` (never `Owned`) only when every non-NULL exit traces to the same single name-only borrowed formal `F` and zero unescaped local allocations exist. Ordinary CFGs (`admit_derived_returns = false`), tracked local allocations (`p = q_alloc(); return &p->x;`), multi-formal joins (`c ? a->x : b->x`), `&stack_local.x`, unguarded `&local->field`, union members, and callers freeing the returned pointer stay refused. Implemented in `crates/qcore-c-gateway/src/derived_member_return.rs` with thin hooks in `legacy_c.rs`, `legacy_classify.rs`, `legacy_cfg_builder.rs`, `legacy_derived_summary.rs`, `legacy_list_iteration.rs`, `legacy_summary.rs`, and `legacy_transfer.rs`. Lean `QCore.DerivedMemberReturn` (`AuditDerivedMemberReturn.lean`, 10 audited theorems; 596/596 Lean audits pass) proves fail-closed refusal on ordinary CFGs, stack-local `.` addresses, union members, non-pointer returns, tracked allocations, unguarded `&local->field`, null-joined bases, multi-formal exits, and caller `free` of the published `Derived(Borrowed, nullable)` result. On Fluent Bit `1a9b0d532` (`src/flb_output.c`, `src/flb_input_chunk.c`, `src/flb_input.c`), all five target functions (`flb_output_name`, `get_input_chunk_source_name`, `flb_input_name`, `flb_input_event_loop_get`, `flb_input_collector_get_event`) move `Unknown` → `Safe` with 0 regressions (`Safe` 60 → 65, `Unknown` 133 → 128, `Pending` 0, `Unsafe` 0), matching `PREDICTION.md`.

## Probe and prediction

- Base probe (`6ac9abc02`): [PROBE.md](PROBE.md). Scoped 3-file `quirin-audit current --function-linker` on `src/flb_output.c`, `src/flb_input_chunk.c`, and `src/flb_input.c` at Fluent Bit `1a9b0d532` (`private/probe-base/diag.json`, exit 0): `functions=193 [Safe=60 Pending=0 Unknown=133 Unsafe=0]`. All five target functions were the sole return-expression `Unknown`s across the three files.
- Prediction (committed before implementation): [PREDICTION.md](PREDICTION.md). Predicted all five target functions move `Unknown` → `Safe` (`Safe` 60 → 65, `Unknown` 133 → 128).

## What changed and soundness argument

1. **Pure decision and AST-confirmation module (`crates/qcore-c-gateway/src/derived_member_return.rs`):**
   - `parse_return_shape` parses only the three exact shapes: `base->field` (`Member1`), `base->field1->field2` (`Member2`), and `&base->field` (`AddressOfMember`). `&stack_local.field`, 3-hop chains, and arbitrary expressions return `None`.
   - `confirm_in_ast` checks the Clang AST (`StatementIndex`) at the return statement's line (including rule 114 ternary arms): requires `isArrow == true`, non-union base pointer (`is_pointer_type`), overall pointer return type (excluding scalar returns like `return p->count;`), and for `Member1`/`Member2` either a non-union pointer member or a fixed-size scalar array member (`is_fixed_scalar_array_type`, e.g. `char[64]`; rejecting pointer arrays like `char *[8]`, VLAs, and struct/union arrays).
   - `clean_derived_base` admits a variable only when `!state.unmodeled && !state.widened`, `!pointer.unknown`, `pointer.targets.len() == 1`, the sole target `site` is in `derived_bases` AND **not** in `state.resources` (never a tracked local allocation or tracked formal), has no unresolved effect, invalidation, or field links, and has `Identity` or `Derived(Borrowed)` derivation.
   - `classify` / `apply` additionally require `!null_joined` (`null_join_route::refuses_premise`) for all three shapes and `!pointer.may_be_null` for `AddressOfMember`.
   - `read_view`, `borrowed_member_binding`, and `member_actual_derived_base` propagate clean name-only derived bases transparently through read-only `IndirectScalarAccess` (`frame.is_none()`), borrowed-destination member assignments (`thi = ins->thi;`, `chunk = (struct cio_chunk *) input_chunk->chunk;`, and `mk_list_entry` over `&in->collectors`), and `Derived(Borrowed)` calls taking a member actual (`flb_input_name(input_chunk->in)`).
2. **Thin hooks in gateway files:**
   - `legacy_c.rs`: appends `LegacyInstruction::DerivedMemberReturn { base, kind }`; wires `derived_member_return::candidate` into `body_calls_derived_result`; adds `derived_member_return_route` in `return_statement` (gated on `self.admit_derived_returns`, so ordinary CFGs are unchanged).
   - `legacy_classify.rs`: on `admit_derived_returns` only, preserves the root of `local = root->field;` (`is_opaque_field_read`) as a `borrowed_destination` `IndirectScalarAccess` so `thi = ins->thi;` retains its link to `ins`.
   - `legacy_list_iteration.rs`: on `admit_derived_returns` only, records the formal arrow root of `mk_list_entry` over `&in->collectors` so `get_collector` refines to `Derived(Borrowed, nullable)` from `in`.
   - `legacy_cfg_builder.rs`, `legacy_derived_summary.rs`, `legacy_summary.rs`: lowers `DerivedMemberReturn` directly as an exit node, recognizes it in `returns_derived_destination`, and refines `None` summaries to `Derived(Borrowed, nullable)` only when no declared contract is already in force (`environment.contract(function).is_none()`, preserving declared `None` contracts such as `flb_input_chunk_get_name`).
   - `legacy_transfer.rs`: thin `observe_exit`, `transfer`, `IndirectScalarAccess` (guarded on `!context.exact_return_bases.is_empty()` to preserve `lookup_route`'s synthetic unit tests), and `ContractCall` (`Derived(Borrowed)`) hooks.
   - Exhaustive `LegacyInstruction` arms in `audit_ir_store.rs`, `legacy_descriptor_custody.rs`, `legacy_no_return_paths.rs`, `legacy_slot_move_borrow.rs`, `legacy_storage_duration.rs`, and `compiler/examples/alias_aggregate_probe.rs`.
3. **Why soundness closes:**
   - Every admitted return runs inside `build_derived_return_cfg` and must pass `select_base`, `infer_for_base`, `observations_match_contract`, and `validates_under_reported_premises`.
   - Any tracked local allocation has its site in `state.resources` (and not in `derived_bases`), so `clean_derived_base` rejects it and the body fails validation.
   - Any multi-formal return (`c ? a->x : b->x`) produces two distinct formal indices in `select_base` → `DerivedRefusal::SeveralFormals`.
   - Every published summary has `ResourceReturnMode::Derived { parameter: F, extent: Borrowed, nullable: true, const_dropped: false }` (never `Owned`), so callers attempting to free the result are refused (`invalid_release` / `unknown_alias`).
4. **Explained pinned test moves (all `Unknown` → `Safe` under rule 119):**
   - `tests/cg06_value_connectives.rs`: `return (document != NULL) ? &document->in : NULL;` now certifies `Safe` (rule 114 composed with rule 119); kept `&local.in` as the refused stack-local control.
   - `tests/return_expression_families.rs`: `const char *w(const struct k_named * const n) { return n->name; }` (`char name[64]`) now certifies `Safe` under rule 119; released-object `n->name` stays `Unknown`.
   - `tests/return_position_pointer_leaf.rs`: unconditional `view = other; return view->head->next;` and 2-hop `z_hold(view->head); return view->head->next;` now certify `Derived(Borrowed, nullable)` under rule 119; updated the refusal controls to conditional multi-formal `if (c) { view = other; } return view->head->next;` and 3-hop `return view->head->next->next;`.
   - `tests/slot_move_interior_borrow/chunk_lifecycle_contracts.rs`: `the_source_name_shape_trades_its_uncontracted_call` (the reduced `get_input_chunk_source_name` fixture) now certifies `Safe` with 0 diagnostics.

## Rule identity and Lean theorems

- **Rule:** gateway rule **119** in `docs/agents/rules/119.md` (propagated to `docs/agents/gateway.md` and `docs/agents/README.md` via `python3 scripts/gen_rule_docs.py`). No `registry.toml` ordered placement was added or moved.
- **Lean module:** `proof/QCore/DerivedMemberReturn.lean` and `proof/AuditDerivedMemberReturn.lean` (registered in `proof/QCore.lean` and `proof/AuditAll.lean` via `python3 scripts/gen_lean_roots.py`). Ten audited theorems, zero placeholders, zero project axioms:
  1. `ordinary_cfg_refuses_derived_member`
  2. `stack_local_address_refused`
  3. `union_member_refused`
  4. `non_pointer_return_refused`
  5. `tracked_allocation_never_clean`
  6. `unguarded_address_of_member_refused`
  7. `null_joined_refused`
  8. `multi_formal_exits_refused`
  9. `published_summary_is_borrowed_never_owned`
  10. `caller_free_of_derived_member_refused`

## Target functions moved (Fluent Bit `1a9b0d532`, before vs after)

Measured with `quirin-audit current --function-linker` on `src/flb_output.c`, `src/flb_input_chunk.c`, and `src/flb_input.c` (`private/probe-base/diag.json` vs `private/probe-after-2/diag.json`, commit `302745e28`):

| File | Function | Before | After | Summary / Notes |
|---|---|---|---|---|
| `src/flb_output.c` | `flb_output_name` | `Unknown` | **`Safe`** | Validates declared `resource_return_borrowed_from(ins, nullable)` |
| `src/flb_input_chunk.c` | `get_input_chunk_source_name` | `Unknown` | **`Safe`** | Publishes `Derived(Borrowed, nullable)` from formal 0 |
| `src/flb_input.c` | `flb_input_name` | `Unknown` | **`Safe`** | Validates declared `resource_return_borrowed_from(ins, nullable)` |
| `src/flb_input.c` | `flb_input_event_loop_get` | `Unknown` | **`Safe`** | Publishes `Derived(Borrowed, nullable)` from formal 0 |
| `src/flb_input.c` | `flb_input_collector_get_event` | `Unknown` | **`Safe`** | Publishes `Derived(Borrowed, nullable)` from formal 1 via `get_collector` |

- **Scoped 3-file totals:** `Safe` 60 → **65** (`+5`), `Unknown` 133 → **128** (`-5`), `Pending` 0, `Unsafe` 0. **0 regressions** (including `flb_input_chunk_get_name`, which remains `Safe`).
- **Remaining target functions still `Unknown`:** None (5 of 5 target functions moved `Unknown` → `Safe`).

## Tests added

- Unit tests in `crates/qcore-c-gateway/src/derived_member_return.rs` (2 tests): `parses_the_three_admitted_shapes_and_refuses_others`, `fixed_scalar_array_type_accepts_scalar_arrays_and_rejects_pointer_arrays`.
- End-to-end integration tests in `crates/qcore-c-gateway/tests/derived_result_returned.rs` (2 tests, LLP64-clean):
  - **Positive (`rule_119_derived_member_array_decay_and_address_returns_certify`):** covers all 4 distinct shapes reduced from the 5 target functions (`get_name` pointer+array decay, `get_evl` local-from-member + 2-hop chain, `source_name` cast-member + 2-hop + derived call on member, `get_event` non-null `&collector->event`).
  - **Negative (`rule_119_negative_controls_stay_refused`):** tracked local allocation `p = d_alloc(...); return &p->x;`, multi-formal ternary `c ? a->name : b->name` and `c ? a->alias : b->alias`, `&stack_local.x`, unguarded nullable `&c->event`, union member returns (`u->name` and `u->p`), and caller freeing `d_free(get_name(ins))`.

## Gate table

Scoped gate ran on commit `302745e28` (`private/gate-3`); the 5 failures in `rust-suite` (1 synthetic `lookup_route` unit test + 4 pinned `Unknown`→`Safe` moves) were fixed in `922da4bef`/`8f9c4c862` and re-verified individually with exit 0.

| Check | Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|---|
| Scoped gate: submodules | `gate_scope.py --base 6ac9abc02` (`submodules`, on `302745e28`) | 0 | 1 submodule clean | `private/gate-3/submodules.log` |
| Scoped gate: fmt | `cargo fmt --all -- --check` (on `302745e28` and re-run on `8f9c4c862`) | 0 | clean | `private/gate-3/fmt.log` |
| Scoped gate: clippy | `cargo clippy --all-targets -- -D warnings` (on `302745e28`) | 0 | 0 warnings, 0 errors | `private/gate-3/clippy.log` |
| Scoped gate: probe 1 | `cargo run -p qcore-compiler --example reevaluation_probe` | 0 | pass | `private/gate-3/probe-reevaluation_probe.log` |
| Scoped gate: probe 2 | `cargo run -p qcore-compiler --example reevaluation_followup` | 0 | pass | `private/gate-3/probe-reevaluation_followup.log` |
| Scoped gate: Lean | `python3 scripts/check_lean_audits.py` | 0 | 596/596 audits passed | `private/gate-3/lean.log` |
| Scoped gate: python | `python3 -m unittest discover -s scripts/tests` | 0 | 861/861 passed, 0 skipped | `private/gate-3/python.log` |
| Scoped gate: rust-suite | `run_test_binaries.py` (on `302745e28`) | 101 | 739 units, 10929 passed, 5 failed (all 5 fixed & re-verified below) | `private/gate-3/rust-suite/summary.json` |
| Re-verified fixed unit test | `cargo test -p qcore-c-gateway --lib read_obligation_controls` (on `922da4bef`) | 0 | 2 passed, 0 failed | `private/gate-slot/20261210T085718Z-1699330-build.json` |
| Re-verified fixed integration tests | `cargo test -p qcore-c-gateway --test return_position_pointer_leaf --test slot_move_interior_borrow --test cg06_value_connectives --test return_expression_families --test derived_result_returned` (on `922da4bef`) | 0 | 102 passed, 0 failed (12 + 45 + 7 + 11 + 27) | `private/gate-slot/20261210T085735Z-1700205-build.json` |
| Windows Clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test ... -- -D warnings` (on `922da4bef`) | 0 | 0 warnings, 0 errors | `private/gate-slot/20261210T085744Z-1703330-build.json` |
| LLP64 fixture scan | `llp64_fixture_scan.py <5 touched test files>` | 0 | 0 counted, 24 found | stdout |
| Fluent Bit 3-file probe (base) | `quirin-audit current --function-linker` (`private/probe-base/selection.json`) | 0 | `Safe=60 Pending=0 Unknown=133 Unsafe=0` | `private/probe-base/diag.json` |
| Fluent Bit 3-file probe (after) | `quirin-audit current --function-linker` (`private/probe-base/selection.json`, on `302745e28`) | 0 | `Safe=65 Pending=0 Unknown=128 Unsafe=0` (5/5 targets `Unknown` → `Safe`, 0 regressions) | `private/probe-after-2/diag.json` |

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_c.rs` (shared with R135-5; thin hooks only).
- `crates/qcore-c-gateway/src/legacy_transfer.rs` (shared with R135-2 and R135-4; thin hooks only).
- `crates/qcore-c-gateway/src/legacy_classify.rs` (shared with R135-5; thin `admit_derived_returns` guard in `is_opaque_field_read`).
- `crates/qcore-c-gateway/src/legacy_summary.rs` (1-line condition update at line 1017).
- Generated files (`docs/agents/gateway.md`, `docs/agents/README.md`, `docs/reports/INDEX.md`, `proof/QCore.lean`, `proof/AuditAll.lean`): resolve by rerunning `gen_rule_docs.py`, `build_docs_index.py`, and `gen_lean_roots.py`.

## Follow-ups

1. **Contract upgrade for `flb_input_chunk_get_name`:** its provider declaration currently specifies `resource_return_none()` while its body (`ch = (struct cio_chunk *) ic->chunk; return ch->name;`) returns a pointer borrowed from `ic`. Upgrading its declaration to `resource_return_borrowed_from(ic, nullable)` in a separate contract card would let rule 119 validate the stronger borrowed-from relation for its callers.
2. **Route-wide measurement:** full `fluent-bit-system`, `fluent-bit-tail-pause`, `eight-home`, and `twelve-home` route measurements (and `flb_json_doc_get_root` in `src/flb_json.c`, which now also certifies via rule 114 + rule 119) are left to the integrator on `integrate/r135`.
