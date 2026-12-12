# TA-2 & TA-3 Pilot Side-by-Side Parity Evidence

**Base revision:** `1ed54d354`  
**Card:** `TEST-ARCH-5-MATRIX-LEAN-AND-PARITY` (Hard Invariant 3: parity archived before any deletion)

## Baseline verification commands on `1ed54d354` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test indirect_chain_access --test return_position_pointer_leaf --test cg06_value_connectives --test return_expression_families --test slot_move_interior_borrow` | 0 | 100 passed, 0 failed (9 + 17 + 13 + 14 + 47) | `private/gate-slot/20261211T091157Z-251422-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- borrowed_actual_decay_cast derived_null_premise_literal custody_free_copy file_scope_scalars` | 0 | 19 passed, 0 failed | `private/gate-slot/20261211T091207Z-252555-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 627 Lean audits passed | `private/gate-slot/20261211T091217Z-253325-lean.json` |

## Part A: TA-2 verdict-lock pilot parity (5 suites, 152 locked cases, 0 diffs)

`declared_member_release_and_registry_nested.rs` is not a pilot and is excluded.

| Pilot suite | Test file | Locked cases | Safe | Unsafe | Unknown | Pending | Diffs | Baseline binary |
|---|---|---:|---:|---:|---:|---:|---:|---|
| `indirect_chain_access` | `crates/qcore-c-gateway/tests/indirect_chain_access.rs` | 32 | 21 | 2 | 9 | 0 | 0 | 17 passed, 0 failed |
| `return_position_pointer_leaf` | `crates/qcore-c-gateway/tests/return_position_pointer_leaf.rs` | 25 | 13 | 2 | 10 | 0 | 0 | 14 passed, 0 failed |
| `cg06_value_connectives` | `crates/qcore-c-gateway/tests/cg06_value_connectives.rs` | 54 | 32 | 9 | 13 | 0 | 0 | 9 passed, 0 failed |
| `return_expression_families` | `crates/qcore-c-gateway/tests/return_expression_families.rs` | 32 | 17 | 5 | 10 | 0 | 0 | 13 passed, 0 failed |
| `slot_move_interior_borrow` | `crates/qcore-c-gateway/tests/slot_move_interior_borrow/chunk_lifecycle_contracts.rs` | 9 | 3 | 1 | 5 | 0 | 0 | 47 passed, 0 failed |
| **Total** | **5 pilot suites** | **152** | **86** | **19** | **47** | **0** | **0** | **100 passed, 0 failed** |

### Per-case verdict and diagnostic inventory (0 diffs between inline pins and lock)

#### `indirect_chain_access` (32 cases)

| Case ID | Verdict | Diagnostics |
|---|---|---|
| `chain_in_if_condition` | `Safe` | *(none)* |
| `chain_in_while_condition` | `Safe` | *(none)* |
| `chain_read_beside_deref` | `Safe` | *(none)* |
| `chain_read_beside_member` | `Safe` | *(none)* |
| `chain_read_to_chain_store` | `Safe` | *(none)* |
| `chain_store_formal_2hop` | `Safe` | *(none)* |
| `chain_store_formal_3hop` | `Safe` | *(none)* |
| `chain_store_formal_4hop` | `Safe` | *(none)* |
| `chain_store_formal_add_assign` | `Safe` | *(none)* |
| `chain_store_formal_post_inc_dec` | `Safe` | *(none)* |
| `deref_dot_arrow_read_bound_untracked` | `Safe` | *(none)* |
| `deref_dot_arrow_store_bound_untracked` | `Safe` | *(none)* |
| `descriptor_stored_through_chain_refused` | `Unknown` | `unknown_alias:fd`, `unsupported:tracked descriptor `fd` read by a custody-neutral scalar route is outside the resource projection` |
| `extended_five_selections_certifies` | `Safe` | *(none)* |
| `extended_nested_aggregate_scalar_certifies` | `Safe` | *(none)* |
| `extended_pointer_final_member_refuses` | `Unknown` | `unsupported:indirect memory access is outside the resource projection` |
| `extended_union_pointee_certifies` | `Safe` | *(none)* |
| `extended_void_ptr_link_view_certifies` | `Safe` | *(none)* |
| `leak_beside_admitted_chain_accused` | `Unsafe` | `leak` |
| `ordinary_int_stored_through_chain_certifies` | `Safe` | *(none)* |
| `prefix_decrement_chain_bound_untracked` | `Safe` | *(none)* |
| `record_object_root_addressed_refuses` | `Unknown` | `unknown_alias:s`, `unsupported:unsupported assignment expression` |
| `record_object_root_certifies` | `Safe` | *(none)* |
| `released_root_accused` | `Unsafe` | `unknown_alias:b`, `use_after_release` |
| `tracked_owner_past_first_link_refuses` | `Unknown` | `unknown_alias:b->item->leaf` |
| `tracked_root_mixed_path_live_certifies` | `Safe` | *(none)* |
| `tracked_root_mixed_path_released_refuses` | `Unknown` | `unknown_alias:b->item` |
| `tracked_root_mixed_path_unlinked_refuses` | `Unknown` | `unknown_alias:b->item` |
| `tracked_root_released_child_refuses` | `Unknown` | `unknown_alias:b->item` |
| `tracked_root_stored_live_child_certifies` | `Safe` | *(none)* |
| `tracked_root_unstored_member_refuses` | `Unknown` | `unknown_alias:b->item` |
| `unguarded_nullable_root_refuses` | `Unknown` | `unknown_alias:b` |

#### `return_position_pointer_leaf` (25 cases)

| Case ID | Verdict | Diagnostics |
|---|---|---|
| `acquired_base_return_refused` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `admitted_return_discharged_obligation_safe` | `Safe` | *(none)* |
| `admitted_return_reports_live_obligation` | `Unsafe` | `Leak { acquisition_line: 2 }` |
| `adversarial_address_of_return_refused` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `adversarial_explicit_deref_return_refused` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `adversarial_past_bound_chain_return_safe` | `Safe` | *(none)* |
| `adversarial_subscript_return_safe` | `Safe` | *(none)* |
| `adversarial_uncontracted_call_return_refused` | `Unknown` | `call to uncontracted function `z_unknown`` |
| `adversarial_void_ptr_member_return_safe` | `Safe` | *(none)* |
| `bound_base_3hop_condition_control` | `Safe` | *(none)* |
| `bound_base_addressed_return` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression`, `unsupported assignment expression` |
| `bound_base_call_arg_return` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `bound_base_condition_control` | `Safe` | *(none)* |
| `bound_base_written_return` | `Unknown` | `UnknownAlias { variable: "other" }`, `unmodeled call, aggregate or indirect access in return expression` |
| `bound_opaque_getter_refused` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `conditional_opaque_pointer_result_safe` | `Safe` | *(none)* |
| `plain_canonical_place_escapes_safe` | `Safe` | *(none)* |
| `plain_canonical_place_not_returned_leaks` | `Unsafe` | `Leak { acquisition_line: 2 }` |
| `pointer_leaf_depth_1` | `Safe` | *(none)* |
| `pointer_leaf_depth_2` | `Safe` | *(none)* |
| `pointer_leaf_depth_3` | `Safe` | *(none)* |
| `protected_opaque_getter_refused` | `Unknown` | `UnknownAlias { variable: "getter" }`, `unmodeled call, aggregate or indirect access in return expression` |
| `released_base_return_refused` | `Unknown` | `unmodeled call, aggregate or indirect access in return expression` |
| `scalar_leaf_return_unchanged_safe` | `Safe` | *(none)* |
| `untracked_opaque_getter_safe` | `Safe` | *(none)* |

#### `cg06_value_connectives` (54 cases)

| Case ID | Verdict | Diagnostics |
|---|---|---|
| `connective_in_if_condition_safe` | `Safe` | *(none)* |
| `each_edge_releases_one_other_leaks` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `each_edge_releases_one_then_flipped_free_refused` | `Unknown` | `Unsupported { description: "arguments do not match resource contract for `q_free`" }` |
| `gnu_elvis_borrow_then_free_safe` | `Safe` | *(none)* |
| `gnu_elvis_impure_lhs_refused` | `Unknown` | `Unsupported { description: "unmodeled expression may mutate a formal resource identity" }` |
| `gnu_elvis_release_on_zero_leaks` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `gnu_elvis_release_then_free_double_release` | `Unsafe` | `DoubleRelease { acquisition_line: 14 }` |
| `lean_merge_vector_1` | `Unknown` | `UnknownAlias { variable: "r" }` |
| `lean_merge_vector_2` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `lean_merge_vector_3` | `Safe` | *(none)* |
| `lean_merge_vector_4` | `Unsafe` | `DoubleRelease { acquisition_line: 14 }` |
| `lean_merge_vector_5` | `Safe` | *(none)* |
| `merged_owned_identities_release_refused` | `Unknown` | `UnknownAlias { variable: "r" }` |
| `parenthesised_comma_middle_safe` | `Safe` | *(none)* |
| `region_inside_statement_expr_refused` | `Unknown` | `Unsupported { description: "braced initializer, expression, or declaration is not modeled" }` |
| `release_on_nonnull_edge_safe` | `Safe` | *(none)* |
| `release_one_edge_assigned_leaks` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `release_one_edge_discarded_leaks` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `rule114_115_realloc_wrapper_if` | `Safe` | *(none)* |
| `rule114_115_realloc_wrapper_ternary` | `Safe` | *(none)* |
| `rule114_119_doc_interior_if` | `Safe` | *(none)* |
| `rule114_119_doc_interior_ternary` | `Safe` | *(none)* |
| `rule114_flb_json_mut_obj_contracted_owned_if` | `Safe` | *(none)* |
| `rule114_flb_json_mut_obj_contracted_owned_ternary` | `Safe` | *(none)* |
| `rule114_flb_json_mut_obj_uncontracted_arm` | `Unknown` | `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` |
| `rule114_impure_pointer_store_in_condition_refused` | `Unknown` | `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` |
| `rule114_impure_uncontracted_call_in_condition_refused` | `Unknown` | `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` |
| `rule114_leak_on_false_arm_if` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `rule114_leak_on_false_arm_ternary` | `Unsafe` | `Leak { acquisition_line: 14 }` |
| `rule114_nested_ternary_return_if` | `Safe` | *(none)* |
| `rule114_nested_ternary_return_ternary` | `Safe` | *(none)* |
| `rule114_null_refined_nullable_consumed_if` | `Safe` | *(none)* |
| `rule114_null_refined_nullable_consumed_ternary` | `Safe` | *(none)* |
| `rule114_null_refined_owned_local_if` | `Safe` | *(none)* |
| `rule114_null_refined_owned_local_ternary` | `Safe` | *(none)* |
| `rule114_reallocated_local_call_arm_refused` | `Unknown` | `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` |
| `rule114_stack_local_interior_address_arm_refused` | `Unknown` | `Unsupported { description: "unmodeled call, aggregate or indirect access in return expression" }` |
| `sibling_effect_beside_region_refused` | `Unknown` | `Unsupported { description: "unmodeled increment or decrement expression" }` |
| `uncontracted_call_on_one_edge_refused` | `Unknown` | `Unsupported { description: "nested call `opaque` inside a modeled call is outside the resource projection" }` |
| `unparenthesised_comma_middle_refused` | `Unknown` | `Unsupported { description: "local declaration may shadow a formal resource identity" }` |
| `value_region_01_decl_and` | `Safe` | *(none)* |
| `value_region_02_assign_or` | `Safe` | *(none)* |
| `value_region_03_member_store_cond` | `Safe` | *(none)* |
| `value_region_04_decl_null_guard_cond` | `Safe` | *(none)* |
| `value_region_05_compound_assign_cond` | `Safe` | *(none)* |
| `value_region_06_call_actual_ptr_cond` | `Safe` | *(none)* |
| `value_region_07_call_actual_nested_str_cond` | `Safe` | *(none)* |
| `value_region_08_return_borrow_cond` | `Safe` | *(none)* |
| `value_region_09_return_cast_member_cond` | `Safe` | *(none)* |
| `value_region_10_return_guard_member_cond` | `Safe` | *(none)* |
| `value_region_11_place_base_cond` | `Safe` | *(none)* |
| `value_region_12_discarded_release_or_consume` | `Safe` | *(none)* |
| `value_region_13_chained_assign_cond` | `Safe` | *(none)* |
| `value_region_14_arith_borrow_cond` | `Safe` | *(none)* |

#### `return_expression_families` (32 cases)

| Case ID | Verdict | Diagnostics |
|---|---|---|
| `accessor_read_then_release_safe` | `Safe` | *(none)* |
| `accessor_release_then_read_not_safe` | `Unknown` | `unknown_alias:b` |
| `bound_base_live_owned_leaks` | `Unsafe` | `leak` |
| `bound_base_released_uar` | `Unsafe` | `UseAfterRelease`, `unknown_alias:b` |
| `cast_owned_call_caller_drops_leaks` | `Unsafe` | `leak` |
| `cast_owned_call_caller_frees_safe` | `Safe` | *(none)* |
| `cast_owned_call_char_ptr_safe` | `Safe` | *(none)* |
| `cast_owned_call_integer_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `cast_owned_call_nested_struct_ptr_safe` | `Safe` | *(none)* |
| `cast_owned_call_parenthesised_safe` | `Safe` | *(none)* |
| `cast_owned_call_plain_safe` | `Safe` | *(none)* |
| `cast_scalar_call_integer_safe` | `Safe` | *(none)* |
| `derived_uncast_caller_frees_not_safe` | `Unsafe` | `InvalidRelease` |
| `derived_under_cast_caller_frees_not_safe` | `Unknown` | `unknown_alias:r`, `unsupported:call to uncontracted function `find`` |
| `derived_under_cast_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `descriptor_control_plain_int_safe` | `Safe` | *(none)* |
| `descriptor_tracked_read_as_data_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `pointer_result_interior_borrowed_safe` | `Safe` | *(none)* |
| `pointer_result_interior_released_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `refused_call_uncast_blocker` | `Unknown` | `unsupported:call to uncontracted function `z_unknown`` |
| `refused_call_under_cast_blocker` | `Unknown` | `unsupported:call to uncontracted function `z_unknown`` |
| `scalar_read_and_ternary` | `Safe` | *(none)* |
| `scalar_read_bitmask_cmp` | `Safe` | *(none)* |
| `scalar_read_deep_chain_cmp` | `Safe` | *(none)* |
| `scalar_read_enum_typedef_member` | `Safe` | *(none)* |
| `scalar_read_member_through_cast` | `Safe` | *(none)* |
| `scalar_read_null_guard_ternary` | `Safe` | *(none)* |
| `scalar_read_sizeof_record` | `Safe` | *(none)* |
| `scalar_shape_address_of_member_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `scalar_shape_call_inside_expr_refused` | `Unknown` | `unsupported:unmodeled call, aggregate or indirect access in return expression` |
| `skipped_pos_conditional_bound_base_uar` | `Unsafe` | `UseAfterRelease`, `unknown_alias:b` |
| `skipped_pos_conditional_deref_formal_safe` | `Safe` | *(none)* |

#### `slot_move_interior_borrow` (9 cases)

| Case ID | Verdict | Diagnostics |
|---|---|---|
| `chunk_lifecycle_caller_read_base` | `Unknown` | `call to uncontracted function `flb_input_name`` |
| `chunk_lifecycle_caller_read_tip` | `Safe` | *(none)* |
| `chunk_lifecycle_copy_body_withdraws_declaration` | `Unsafe` | `Leak { acquisition_line: 8 }` |
| `chunk_lifecycle_pinned_body_keeps_declaration` | `Safe` | *(none)* |
| `chunk_lifecycle_release_borrowed_name_refused` | `Unknown` | `UnknownAlias { variable: "n" }` |
| `chunk_lifecycle_releasing_body_withdraws_declaration` | `Unknown` | `call to `flb_input_name` whose declared contract was withdrawn against the summary derived from its body in this translation unit (mode-parameter-contradiction)` |
| `chunk_lifecycle_source_name_base` | `Unknown` | `call to uncontracted function `flb_input_name``, `unmodeled call, aggregate or indirect access in return expression` |
| `chunk_lifecycle_source_name_tip` | `Safe` | *(none)* |
| `chunk_lifecycle_use_after_instance_release_refused` | `Unknown` | `use of `n` after its object moved or its parent changed (interior-borrow-ended)` |

## Part B: TA-3 single-source decision-vector pilot parity (4 areas, 5 JSON files, 11 tables, 0 diffs)

| Pilot area | JSON file | Table | Legacy Rust rows | Legacy Lean rows | Single-source JSON / Generated Lean rows | Diffs |
|---|---|---|---:|---:|---:|---:|
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `crates/qcore-c-gateway/tests/vectors/borrowed_actual_decay_cast.vectors.json` | `deferred_root` | 8 | 8 | 8 | 0 |
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `crates/qcore-c-gateway/tests/vectors/borrowed_actual_decay_cast.vectors.json` | `void_cast` | 10 | 10 | 10 | 0 |
| `borrowed_actual_decay_cast` (`QCore.BorrowedActualArrayDecayAndScalarCast`) | `crates/qcore-c-gateway/tests/vectors/borrowed_actual_decay_cast.vectors.json` | `scalar_cast_element` | 7 | 7 | 7 | 0 |
| `derived_null_premise_literal` (`QCore.DerivedNullPremiseAndLiteralFallback`) | `crates/qcore-c-gateway/tests/vectors/derived_null_premise_literal.vectors.json` | `premised` | 10 | 10 | 10 | 0 |
| `derived_null_premise_literal` (`QCore.DerivedNullPremiseAndLiteralFallback`) | `crates/qcore-c-gateway/tests/vectors/derived_null_premise_literal.vectors.json` | `fallback_use` | 11 | 11 | 11 | 0 |
| `custody_free_copy` (`QCore.CustodyFreeCopy`) | `crates/qcore-c-gateway/tests/vectors/custody_free_copy.vectors.json` | `decision` | 20 | 20 | 20 | 0 |
| `custody_free_copy` (`QCore.ConstScalarCursor`) | `crates/qcore-c-gateway/tests/vectors/const_scalar_cursor.vectors.json` | `use_admitted` | 0 | 0 | 18 | 0 |
| `custody_free_copy` (`QCore.ConstScalarCursor`) | `crates/qcore-c-gateway/tests/vectors/const_scalar_cursor.vectors.json` | `cursor_admitted` | 0 | 0 | 7 | 0 |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `crates/qcore-c-gateway/tests/vectors/scalar_global_and_member_addr.vectors.json` | `all_file_scope_scalar` | 0 | 0 | 6 | 0 |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `crates/qcore-c-gateway/tests/vectors/scalar_global_and_member_addr.vectors.json` | `admitted_file_scope_scalar` | 0 | 0 | 7 | 0 |
| `file_scope_scalars` (`QCore.ScalarGlobalAndMemberAddr`) | `crates/qcore-c-gateway/tests/vectors/scalar_global_and_member_addr.vectors.json` | `eval_null_guarded_member_addr` | 0 | 0 | 2 | 0 |
| **Total** | **5 JSON files** | **11 tables** | **66** | **66** | **106** | **0** |

## Part C: TA-DMRRN verdict-lock parity (1 suite, 7 locked cases, 0 diffs)

**Base revision:** `89fb56c5d`  
**Card:** `TA-DMRRN` (TA-5 follow-up 1; Hard Invariant 3: parity archived before any deletion)

### Baseline verification commands on `89fb56c5d` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test declared_member_release_and_registry_nested` | 0 | 5 passed, 0 failed | `private/gate-slot/20261211T115329Z-1226297-build.json` |
| `sh .../env.sh python3 scripts/gateway_verdicts.py check --base 89fb56c5d` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=89fb56c5d)` | stdout |

| Suite | Test file | Locked cases | Safe | Unsafe | Unknown | Pending | Diffs | Baseline binary |
|---|---|---:|---:|---:|---:|---:|---:|---|
| `declared_member_release_and_registry_nested` | `crates/qcore-c-gateway/tests/declared_member_release_and_registry_nested.rs` | 7 | 3 | 0 | 4 | 0 | 0 | 5 passed, 0 failed |

### Per-case verdict and diagnostic inventory (0 diffs between inline pins and lock)

Inline tests asserted only `assert_eq!(st, AnalysisStatus::...)` (no inline diagnostic text or count assertions); the lock additionally pins `source_sha256`, `contracts_sha256`, complete sorted/deduped diagnostics, and `Safe` certificate recheck (`check_legacy_safety_certificate`).

#### `declared_member_release_and_registry_nested` (7 cases)

| Case ID | Inline verdict | Lock verdict | Diagnostics (lock) | Diffs |
|---|---|---|---|---:|
| `declared_member_release_covered_reset` | `Safe` | `Safe` | *(none)* | 0 |
| `declared_member_release_partial_reset` | `Unknown` | `Unknown` | `unsupported:release of `s->buf_data`, a member of the formal `s` (member-release-through-formal)`, `unsupported:release of `s->tokens`, a member of the formal `s` (member-release-through-formal)` | 0 |
| `declared_member_release_stale_reset` | `Unknown` | `Unknown` | `unsupported:release of `s->buf_data`, a member of the formal `s` (member-release-through-formal)`, `unsupported:release of `s->tokens`, a member of the formal `s` (member-release-through-formal)` | 0 |
| `nested_pure_data_call_registry_forwarded` | `Safe` | `Safe` | *(none)* | 0 |
| `nested_pure_data_call_registry_unregistered` | `Unknown` | `Unknown` | `unsupported:call to `my_pack_double`: the registry holder `pck` is not one this body tracks (callback-registry-undecided)` | 0 |
| `scalar_implicit_cast_conv` | `Safe` | `Safe` | *(none)* | 0 |
| `scalar_implicit_cast_conv_ptr_to_bool` | `Unknown` | `Unknown` | `unsupported:indirect memory access is outside the resource projection` | 0 |

## Part D: TA-CG06MV `mergeVectors` parity (1 table, 5 rows, 0 diffs)

**Base revision:** `b58a27459`  
**Card:** `TA-CG06MV` (TA-5 follow-up 2; Hard Invariant 3: parity archived before any deletion)

### Baseline verification commands on `b58a27459` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-c-gateway --test cg06_value_connectives` | 0 | 3 passed, 0 failed (`verdict_lock_helper_self_checks`, `lean_merge_vectors_run_through_route_g`, `verdict_lock_matches`) | `private/gate-slot/20261211T132649Z-1477727-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 627 Lean audits passed | `private/gate-slot/20261211T132739Z-1480434-lean.json` |
| `python3 scripts/gateway_verdicts.py check --base b58a27459` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=b58a27459)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `5 vector file(s), 5 generated Lean module(s)` | stdout |

### Side-by-side `mergeVectors` inventory (5 rows, 0 diffs)

Migrates `QCore.ValueConnectives.mergeVectors` (`proof/QCore/ValueConnectives.lean`) to `crates/qcore-c-gateway/tests/vectors/value_connectives.vectors.json` (`call_style: "data"`) and generated `proof/QCore/Vectors/ValueConnectivesVectors.lean`. Lock file `crates/qcore-c-gateway/tests/locks/cg06_value_connectives.verdicts.lock` (54 cases, including `lean_merge_vector_1..5`) remains byte-identical.

| Row | C source | Expected `Safe` | Route-G result | Lock case ID / verdict | Diagnostics (lock) | Diffs |
|---:|---|---:|---|---|---|---:|
| 1 | `void subject(int c) { void *a = q_alloc(); void *b = q_alloc(); void *r = c ? a : b; q_free(r); }` | `false` | `Unknown` (`safe() == false`) | `lean_merge_vector_1` / `Unknown` | `UnknownAlias { variable: "r" }` | 0 |
| 2 | `void subject(int c) { void *p = q_alloc(); int x = c && r_release_code(p); }` | `false` | `Unsafe` (`safe() == false`) | `lean_merge_vector_2` / `Unsafe` | `Leak { acquisition_line: 14 }` | 0 |
| 3 | `void subject(int c) { void *p = q_alloc(); int x = c ? r_release_code(p) : r_consume_code(p); }` | `true` | `Safe` (`safe() == true`) | `lean_merge_vector_3` / `Safe` | *(none)* | 0 |
| 4 | `void subject(int x) { void *p = q_alloc(); int r = x ?: r_release_code(p); q_free(p); }` | `false` | `Unsafe` (`safe() == false`) | `lean_merge_vector_4` / `Unsafe` | `DoubleRelease { acquisition_line: 14 }` | 0 |
| 5 | `void subject(int x) { void *p = q_alloc(); int r = x ?: r_borrow_code(p); q_free(p); }` | `true` | `Safe` (`safe() == true`) | `lean_merge_vector_5` / `Safe` | *(none)* | 0 |

## Part E: TA-VCV remaining `QCore.ValueConnectives` tables parity (6 tables, 39 rows, 0 diffs)

**Base revision:** `0253d0df8`  
**Card:** `TA-VCV` (TA-CG06MV follow-ups; Hard Invariant 3: parity archived before any deletion)

### Baseline verification commands on `0253d0df8` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- value_connective connective_footprints cg06_region_vectors_match_the_elaborator` | 0 | 10 passed, 0 failed (`value_connective::tests::*`, `connective_footprints::tests::*`, `elaboration::tests::cg06_region_vectors_match_the_elaborator`) | `private/gate-slot/20261211T143143Z-1569507-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 627 Lean audits passed | `private/gate-slot/20261211T143245Z-1571815-lean.json` |
| `python3 scripts/gateway_verdicts.py check --base 0253d0df8` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=0253d0df8)` | stdout |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |

### Summary across the 6 migrated tables (39 rows, 0 diffs)

| Table | Lean theorem before | Lean theorem / def after (`QCore.Vectors.ValueConnectivesVectors`) | Legacy Lean rows | Legacy Rust rows | Single-source JSON rows | Diffs |
|---|---|---|---:|---:|---:|---:|
| `admissionVectors` | `QCore.ValueConnectives.admission_vectors_hold` | `admission_vectors_hold` (`call_style: "args"`, `admit`) | 8 | 8 (`ADMISSION_VECTORS`) | 8 | 0 |
| `composedVectors` | `QCore.ValueConnectives.composed_vectors_hold` | `composed_vectors_hold` (`call_style: "args"`, `admitComposed`) | 10 | 10 (`COMPOSED_VECTORS`) | 10 | 0 |
| `footprintVectors` | `QCore.ValueConnectives.footprint_vectors_count` (`= 8`) | `footprintVectors` (`call_style: "data"`) + `footprint_vectors_count` (`= 8`) | 8 | 8 (`FOOTPRINT_VECTORS`) | 8 | 0 |
| `regionVectors` | *(none, data)* | `regionVectors` (`call_style: "data"`) | 5 | *(scraped by `elaboration.rs`)* | 5 | 0 |
| `exclusiveVectors` | *(none, data)* | `exclusiveVectors` (`call_style: "data"`) | 4 | *(scraped by `elaboration.rs`)* | 4 | 0 |
| `controlVectors` | *(none, data)* | `controlVectors` (`call_style: "data"`) | 4 | *(scraped by `elaboration.rs`)* | 4 | 0 |
| **Total** | **3 theorems** | **3 theorems + 4 data defs** | **39** | **26 constants + 13 scraped** | **39** | **0** |

### Side-by-side `admissionVectors` inventory (8 rows, 0 diffs)

| Row | `siblings_effect_free` | `decision_effect_free` | `siblings_inert` | `omitted_middle_reads_only` | Lean `admit` | Rust `admit(...).is_ok()` | Diffs |
|---:|---|---|---|---|---|---|---:|
| 1 | `true` | `true` | `true` | `none` | `true` | `true` | 0 |
| 2 | `true` | `true` | `false` | `none` | `true` | `true` | 0 |
| 3 | `true` | `false` | `true` | `none` | `true` | `true` | 0 |
| 4 | `true` | `false` | `false` | `none` | `false` | `false` | 0 |
| 5 | `false` | `true` | `true` | `none` | `false` | `false` | 0 |
| 6 | `true` | `true` | `true` | `some true` | `true` | `true` | 0 |
| 7 | `true` | `true` | `true` | `some false` | `false` | `false` | 0 |
| 8 | `false` | `false` | `false` | `some false` | `false` | `false` | 0 |

### Side-by-side `composedVectors` inventory (10 rows, 0 diffs)

| Row | `siblings_effect_free` | `decision_effect_free` | `siblings_inert` | `omitted_middle_reads_only` | `composed` | Lean `admitComposed` | Rust `admit_composed(...).is_ok()` | Diffs |
|---:|---|---|---|---|---|---|---|---:|
| 1 | `true` | `true` | `true` | `none` | `some false` | `true` | `true` | 0 |
| 2 | `false` | `true` | `true` | `none` | `none` | `false` | `false` | 0 |
| 3 | `false` | `true` | `true` | `none` | `some true` | `true` | `true` | 0 |
| 4 | `false` | `true` | `true` | `none` | `some false` | `false` | `false` | 0 |
| 5 | `true` | `false` | `false` | `none` | `some true` | `true` | `true` | 0 |
| 6 | `true` | `false` | `false` | `none` | `some false` | `false` | `false` | 0 |
| 7 | `false` | `false` | `false` | `none` | `some true` | `true` | `true` | 0 |
| 8 | `true` | `true` | `true` | `some false` | `some true` | `false` | `false` | 0 |
| 9 | `false` | `true` | `true` | `some false` | `some true` | `false` | `false` | 0 |
| 10 | `false` | `true` | `true` | `some true` | `some true` | `true` | `true` | 0 |

### Side-by-side `footprintVectors` inventory (8 rows, 0 diffs)

| Row | C body (`subject`) | Lean expected | Rust `admitted(body)` | Diffs |
|---:|---|---|---|---|
| 1 | `cg_log("%d %d", p ? r_borrow_code(p) : 0, r_release_code(r_wrap(p)));` | `true` | `true` | 0 |
| 2 | `cg_log("%d %d", p ? r_borrow_code(p) : 0, r_release_code(p));` | `false` | `false` | 0 |
| 3 | `void *q = q_alloc(); cg_log("%d %d", p ? r_borrow_code(p) : 0, r_release_code(q));` | `false` | `false` | 0 |
| 4 | `cg_log("%d %d", p ? r_borrow_code(p) : 0, r_borrow_code(p));` | `true` | `true` | 0 |
| 5 | `cg_log("%d %d", p ? r_borrow_code(p) : 0, opaque());` | `false` | `false` | 0 |
| 6 | `int n = 0; cg_log("%d %d", p ? 1 : 0, n++);` | `false` | `false` | 0 |
| 7 | `cg_log("%d %d", p ? r_release_code(p) : 0, r_borrow_code(p));` | `false` | `false` | 0 |
| 8 | `int n = 0; cg_log("%d %d", n ? 1 : 0, cg_count(&n));` | `false` | `false` | 0 |

### Side-by-side `regionVectors` inventory (5 rows, 0 diffs)

| Row | C source | Form | Lean `(cond, arm0, arm1)` | Rust `elaborate` `(cond, arm0, arm1)` | Diffs |
|---:|---|---|---|---|---:|
| 1 | `int subject(int a, int b) { int x = 0; x = (a && b); return x; }` | `value &&` | `(1, 1, 0)` | `(1, 1, 0)` | 0 |
| 2 | `int subject(int a, int b) { int x = 0; x = (a || b); return x; }` | `value \|\|` | `(1, 0, 1)` | `(1, 0, 1)` | 0 |
| 3 | `int subject(int a, int b) { int x = 0; x = a ? b : 1; return x; }` | `conditional` | `(1, 1, 0)` | `(1, 1, 0)` | 0 |
| 4 | `int subject(int a, int b) { int x = 0; x = a ?: b; return x; }` | `omitted-middle conditional` | `(1, 0, 1)` | `(1, 0, 1)` | 0 |
| 5 | `int subject(int a, int b) { int x = 0; x = a ? b++ : b--; return x; }` | `conditional` | `(1, 2, 2)` | `(1, 2, 2)` | 0 |

### Side-by-side `exclusiveVectors` inventory (4 rows, 0 diffs)

| Row | C source | Lean expected | Rust `elaborate(...).is_ok()` | Diffs |
|---:|---|---|---|---|
| 1 | `int subject(int c, int y) { int x = 0; x = c ? y++ : y--; return x; }` | `true` | `true` | 0 |
| 2 | `int subject(int c, int y) { int x = 0; x = (c ? y++ : 0) + y; return x; }` | `false` | `false` | 0 |
| 3 | `int subject(int c, int y) { int x = 0; x = (c && y++) + y; return x; }` | `false` | `false` | 0 |
| 4 | `int subject(int c, int y, int z) { int x = 0; x = (c ? y++ : 0) + z; return x; }` | `true` | `true` | 0 |

### Side-by-side `controlVectors` inventory (4 rows, 0 diffs)

| Row | Event A | Event B | Lean expected | Rust `commutes(a,b)` & `commutes(b,a)` | Diffs |
|---:|---|---|---|---|---:|
| 1 | `branch` | `read` | `true` | `true` | 0 |
| 2 | `branch` | `write` | `true` | `true` | 0 |
| 3 | `merge` | `call` | `true` | `true` | 0 |
| 4 | `merge` | `branch` | `true` | `true` | 0 |

## Part F: TA-SEAV `StatementExpressions.admissionVectors` parity (1 table, 10 rows, 0 diffs)

**Base revision:** `0253d0df8`  
**Card:** `TA-SEAV` (Hard Invariant 3: parity archived before any deletion)

### Baseline verification commands on `0253d0df8` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- statement_expression` | 0 | 6 passed, 0 failed (`cg07_admission_table`, `cg07_lean_vectors_match`, `escape_and_value_premises`, `hygiene_premises`, plus 2 `legacy_c` tests) | `private/gate-slot/20261211T143724Z-1595381-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 627 Lean audits passed | `private/gate-slot/20261211T143839Z-1633063-lean.json` |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |
| `python3 scripts/gateway_verdicts.py check --base 0253d0df8` | 0 | `OK (6 lock(s), 309 top-level gateway test(s), base=0253d0df8)` | stdout |

### Side-by-side `admissionVectors` inventory (10 rows, 0 diffs)

Migrates `QCore.StatementExpressions.admissionVectors` (`proof/QCore/StatementExpressions.lean`) and `ADMISSION_VECTORS` (`crates/qcore-c-gateway/src/statement_expression.rs`) to `crates/qcore-c-gateway/tests/vectors/statement_expressions.vectors.json` (`call_style: "args"`, `lean_fn: "admit"`) and generated `proof/QCore/Vectors/StatementExpressionsVectors.lean`.

| Row | Vector ID | Inputs (`position_ok, hygienic, automatic, uses_value, address_taken, last_is_value`) | Expected | Lean row (`admissionVectors`) | Rust row (`ADMISSION_VECTORS`) | Rust `admit(...)` | Diffs |
|---:|---|---|---:|---|---|---:|---:|
| 1 | `discarded_clean` | `(true, true, true, false, false, false)` | `true` | `(true, true, true, false, false, false, true)` | `(true, true, true, false, false, false, true)` | `true` | 0 |
| 2 | `discarded_address_taken_admitted` | `(true, true, true, false, true, false)` | `true` | `(true, true, true, false, true, false, true)` | `(true, true, true, false, true, false, true)` | `true` | 0 |
| 3 | `used_value_clean` | `(true, true, true, true, false, true)` | `true` | `(true, true, true, true, false, true, true)` | `(true, true, true, true, false, true, true)` | `true` | 0 |
| 4 | `used_value_address_taken_refused` | `(true, true, true, true, true, true)` | `false` | `(true, true, true, true, true, true, false)` | `(true, true, true, true, true, true, false)` | `false` | 0 |
| 5 | `used_value_no_value_refused` | `(true, true, true, true, false, false)` | `false` | `(true, true, true, true, false, false, false)` | `(true, true, true, true, false, false, false)` | `false` | 0 |
| 6 | `discarded_bad_position_refused` | `(false, true, true, false, false, true)` | `false` | `(false, true, true, false, false, true, false)` | `(false, true, true, false, false, true, false)` | `false` | 0 |
| 7 | `discarded_unhygienic_refused` | `(true, false, true, false, false, true)` | `false` | `(true, false, true, false, false, true, false)` | `(true, false, true, false, false, true, false)` | `false` | 0 |
| 8 | `discarded_non_automatic_refused` | `(true, true, false, false, false, true)` | `false` | `(true, true, false, false, false, true, false)` | `(true, true, false, false, false, true, false)` | `false` | 0 |
| 9 | `used_value_unhygienic_refused` | `(true, false, true, true, false, true)` | `false` | `(true, false, true, true, false, true, false)` | `(true, false, true, true, false, true, false)` | `false` | 0 |
| 10 | `used_value_bad_position_refused` | `(false, true, true, true, false, true)` | `false` | `(false, true, true, true, false, true, false)` | `(false, true, true, true, false, true, false)` | `false` | 0 |

## Part G: TA-CPCA `QCore.CellProtocolCloseActual.admissionVectors` parity (1 table, 10 rows, 0 diffs)

**Base revision:** `0253d0df8`  
**Card:** `TA-CPCA` (Hard Invariant 3: parity archived before any deletion)

### Baseline verification commands on `0253d0df8` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p rule-38-descriptor-cells` | 0 | 30 passed, 0 failed (includes `close_actual::tests::admission_vectors_hold` and `close_actual::tests::the_admission_set_is_exactly_the_stated_one`) | `private/gate-slot/20261211T150618Z-2092912-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 627 Lean audits passed | `private/gate-slot/20261211T150634Z-2093887-lean.json` |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `6 vector file(s), 6 generated Lean module(s)` | stdout |

### Side-by-side `admissionVectors` inventory (10 rows, 0 diffs)

Migrates `QCore.CellProtocolCloseActual.admissionVectors` (`proof/QCore/CellProtocolCloseActual.lean`) and `ADMISSION_VECTORS` (`crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`) to single-source `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` (`call_style: "struct"`) and generated `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean`. `readingVectors` / `READING_VECTORS` stay untouched.

| Row | `id` | `Site` fields (`rule_on`, `statement`, `callee`, `position`, `kind`, `actual`) | Expected | Lean row (`admissionVectors`) | Rust row (`ADMISSION_VECTORS`) | Rust `admits` | Diffs |
|---:|---|---|---:|---|---|---:|---:|
| 1 | `admitted` | `true, protocolClose, functionMap, release, descriptor, cellRead` | `true` | `(admitted, true)` | `(ADMITTED, true)` | `true` | 0 |
| 2 | `departure_rule_on_false` | `false, protocolClose, functionMap, release, descriptor, cellRead` | `false` | `({ admitted with ruleOn := false }, false)` | `(Site { rule_on: false, ..ADMITTED }, false)` | `false` | 0 |
| 3 | `departure_statement_other` | `true, other, functionMap, release, descriptor, cellRead` | `false` | `({ admitted with statement := .other }, false)` | `(Site { statement: Statement::Other, ..ADMITTED }, false)` | `false` | 0 |
| 4 | `departure_callee_withheld` | `true, protocolClose, withheld, release, descriptor, cellRead` | `false` | `({ admitted with callee := .withheld }, false)` | `(Site { callee: Callee::Withheld, ..ADMITTED }, false)` | `false` | 0 |
| 5 | `departure_callee_uncontracted` | `true, protocolClose, uncontracted, release, descriptor, cellRead` | `false` | `({ admitted with callee := .uncontracted }, false)` | `(Site { callee: Callee::Uncontracted, ..ADMITTED }, false)` | `false` | 0 |
| 6 | `departure_position_other_custody` | `true, protocolClose, functionMap, otherCustody, descriptor, cellRead` | `false` | `({ admitted with position := .otherCustody }, false)` | `(Site { position: Position::OtherCustody, ..ADMITTED }, false)` | `false` | 0 |
| 7 | `departure_position_borrowed` | `true, protocolClose, functionMap, borrowed, descriptor, cellRead` | `false` | `({ admitted with position := .borrowed }, false)` | `(Site { position: Position::Borrowed, ..ADMITTED }, false)` | `false` | 0 |
| 8 | `departure_position_beyond` | `true, protocolClose, functionMap, beyond, descriptor, cellRead` | `false` | `({ admitted with position := .beyond }, false)` | `(Site { position: Position::Beyond, ..ADMITTED }, false)` | `false` | 0 |
| 9 | `departure_kind_other` | `true, protocolClose, functionMap, release, other, cellRead` | `false` | `({ admitted with kind := .other }, false)` | `(Site { kind: Kind::Other, ..ADMITTED }, false)` | `false` | 0 |
| 10 | `departure_actual_other` | `true, protocolClose, functionMap, release, descriptor, other` | `false` | `({ admitted with actual := .other }, false)` | `(Site { actual: Actual::Other, ..ADMITTED }, false)` | `false` | 0 |

## Part H: TA-CPCA-READER side-by-side reader retirement parity (10 rows, 4 legacy self-tests + 4 harness checks, 0 diffs)

**Base revision:** `13be7f2d2`  
**Card:** `TA-CPCA-READER` (Hard Invariant 3: parity archived before any deletion)

Retires the hand-written ~480-line zero-dependency JSON parser and reader in `crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs` (`JsonValue`, `JsonParser`, `parse_json`, `parse_admission_vectors`) in favor of the shared serde-based harness `crates/qcore-c-gateway/tests/support/decision_vectors.rs`, called from `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` over the unchanged `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json`.

### Side-by-side verification commands on `13be7f2d2` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p rule-38-descriptor-cells` (old hand-written reader) | 0 | 34 passed, 0 failed (includes `close_actual::tests::admission_vectors_hold` and 4 legacy reader self-tests) | `private/gate-slot/20261212T034955Z-3826124-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- rule_hosts::tests::cell_protocol_close_actual` (new shared-harness path) | 0 | 8 passed, 0 failed (`cell_protocol_close_actual_admission_vectors_hold` + 7 fail-closed self-tests) | `private/gate-slot/20261212T035037Z-3827160-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- custody_free_copy::tests::decision_vectors_harness` (shared harness top-level & unused-table checks) | 0 | 2 passed, 0 failed | `private/gate-slot/20261212T035132Z-3829290-build.json` |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | `9 vector file(s), 9 generated Lean module(s)` | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 20 tests, OK | stdout |

### Side-by-side parsed rows and `admits` results (10 rows, 0 diffs)

Both the legacy `close_actual::tests::parse_admission_vectors` reader and the shared-harness `rule_hosts::tests::check_cpca_admission_vectors` read the identical `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` bytes, decode the identical 10 `(id, Site, expected)` rows, assert `sites[0] == ("admitted", ADMITTED)` with `expected == true`, assert `fields_differing_from_admitted(site) == 1` and `expected == false` for rows 1..10, and obtain identical `rule_38_descriptor_cells::close_actual::admits(site)` results:

| Row | `id` | Decoded `Site` (`rule_on, statement, callee, position, kind, actual`) | Old reader `admits` / expected | Shared harness `admits` / expected | Single-departure count | Diffs |
|---:|---|---|---:|---:|---:|---:|
| 1 | `admitted` | `true, ProtocolClose, FunctionMap, Release, Descriptor, CellRead` | `true` / `true` | `true` / `true` | 0 (`== ADMITTED`) | 0 |
| 2 | `departure_rule_on_false` | `false, ProtocolClose, FunctionMap, Release, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 3 | `departure_statement_other` | `true, Other, FunctionMap, Release, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 4 | `departure_callee_withheld` | `true, ProtocolClose, Withheld, Release, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 5 | `departure_callee_uncontracted` | `true, ProtocolClose, Uncontracted, Release, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 6 | `departure_position_other_custody` | `true, ProtocolClose, FunctionMap, OtherCustody, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 7 | `departure_position_borrowed` | `true, ProtocolClose, FunctionMap, Borrowed, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 8 | `departure_position_beyond` | `true, ProtocolClose, FunctionMap, Beyond, Descriptor, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 9 | `departure_kind_other` | `true, ProtocolClose, FunctionMap, Release, Other, CellRead` | `false` / `false` | `false` / `false` | 1 | 0 |
| 10 | `departure_actual_other` | `true, ProtocolClose, FunctionMap, Release, Descriptor, Other` | `false` / `false` | `false` / `false` | 1 | 0 |

### Side-by-side self-test and rejected-input parity (0 diffs)

| Legacy self-test / check | Mutated input | Old reader outcome | Shared-harness replacement (`rule_hosts::tests` / `custody_free_copy::tests`) | Outcome |
|---|---|---|---|---|
| `admission_vectors_reader_rejects_unknown_field` | Inject `"extra": true` into `input` | `Err` naming `extra` | `cell_protocol_close_actual_vectors_rejects_unknown_field` (`VectorFile::from_json` field set check) + `decision_vectors_harness_rejects_unknown_field` (`#[serde(deny_unknown_fields)]`) | Panics fail-closed (`field mismatch` / `unknown field`) |
| `admission_vectors_reader_rejects_missing_field` | Remove `"rule_on": true,\n` from `input` | `Err` naming `rule_on` | `cell_protocol_close_actual_vectors_rejects_missing_field` (`VectorFile::from_json` field set check) | Panics fail-closed (`field mismatch`) |
| `admission_vectors_reader_rejects_unknown_enum_variant` | Replace `"cellRead"` with `"unknownVariant"` | `Err` naming `unknownVariant` | `cell_protocol_close_actual_vectors_rejects_unknown_enum_variant` (`decode_cpca_actual`) | Panics fail-closed (`unknownVariant`) |
| `admission_vectors_reader_rejects_duplicate_id` | Replace `"departure_rule_on_false"` with `"admitted"` | `Err` naming `duplicate vector id` | `cell_protocol_close_actual_vectors_rejects_duplicate_id` (`VectorFile::from_json` ID uniqueness check) | Panics fail-closed (`duplicate vector id`) |
| JSON-drift mutation test | Replace `"expected": true` with `"expected": false` | Fails `assert_eq!` | `cell_protocol_close_actual_vectors_rejects_json_drift` (`VectorHarness::assert_table`) | Panics fail-closed (`decision vector mismatch`) |
| Schema version check | Replace `"schema_version": 1` with `"schema_version": 99` | `Err` (`unsupported schema_version`) | `cell_protocol_close_actual_vectors_rejects_bad_schema_version` (`VectorFile::from_json`) | Panics fail-closed (`unsupported decision-vectors schema_version`) |
| Bad field type check | Replace `"rule_on": true` with `"rule_on": "true"` | `Err` (`expected JSON bool`) | `cell_protocol_close_actual_vectors_rejects_bad_field_type` (`VectorRow::bool`) | Panics fail-closed (`missing or non-bool field`) |
| Unused table check | Omit a table from `VectorHarness` | Single-table length check | `decision_vectors_harness_rejects_unexercised_table` (`VectorHarness::finish`, called in `check_cpca_admission_vectors`) | Panics fail-closed (`unexercised table`) |

## Part I: TA-CPCA-READING `QCore.CellProtocolCloseActual.readingVectors` parity (1 table, 10 rows, 0 diffs)

**Base revision:** `05c74f310`  
**Card:** `TA-CPCA-READING` (discharges `TA-CPCA-READING-VECTORS`; Hard Invariant 3: parity archived before any deletion)

Migrates `QCore.CellProtocolCloseActual.readingVectors` (`proof/QCore/CellProtocolCloseActual.lean`, theorem `reading_vectors_hold`) and `READING_VECTORS` (`crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs`, test `reading_vectors_hold`) to a second table (`reading`, `call_style: "args"`, `output_kind: "ctor"`, `expected_count: 10`) in the existing `crates/gateway-rules/rule-38-descriptor-cells/tests/vectors/cell_protocol_close_actual.vectors.json` and generated `proof/QCore/Vectors/CellProtocolCloseActualVectors.lean`, checked in `crates/qcore-c-gateway/tests/unit/rule_hosts.rs` through the shared `decision_vectors` harness.

### Side-by-side verification commands on `05c74f310` (before any deletion)

| Command | Exit | Result | Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p rule-38-descriptor-cells` (legacy `READING_VECTORS`) | 0 | 29 passed, 0 failed (includes `close_actual::tests::reading_vectors_hold`) | `private/gate-slot/20261212T050226Z-90759-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` (baseline) | 0 | 631 Lean audits passed | `private/gate-slot/20261212T050243Z-91744-lean.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test --lib -p qcore-c-gateway -- rule_hosts::tests` (new shared-harness `reading` table + self-tests) | 0 | 16 passed, 0 failed (includes `cell_protocol_close_actual_admission_vectors_hold` exercising both `admission` and `reading` tables + 5 new `ctor` / reading self-tests) | `private/gate-slot/20261212T050533Z-114331-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.Vectors.CellProtocolCloseActualVectors --audit AuditCellProtocolCloseActual.lean` (both old and generated Lean `readingVectors` compiled side by side) | 0 | Built 2 Lean targets, Passed 1 Lean audit (`reading_vectors_hold` & generated `CellProtocolCloseActualVectors` both compile with 0 warnings) | `private/gate-slot/20261212T050554Z-116152-lean.json` |
| `python3 scripts/gen_decision_vectors.py --check` (before adding `reading` table) | 0 | `9 vector file(s), 9 generated Lean module(s)` — 0 diffs on all existing generated modules | stdout |
| `python3 -m unittest -v scripts/tests/test_decision_vectors.py` | 0 | 23 tests, OK | stdout |

### Side-by-side `readingVectors` inventory (10 rows, 0 diffs)

| Row | `id` | `fact` | `cell` | Legacy Lean row (`CellProtocolCloseActual.readingVectors`) | Generated Lean row (`CellProtocolCloseActualVectors.readingVectors`) | Legacy Rust row (`READING_VECTORS`) | Shared harness `reading(fact, cell)` / decoded expected | Diffs |
|---:|---|---:|---|---|---|---|---|---:|
| 1 | `fact_live_stale` | `true` | `live` | `(true, .live, .stale)` | `(true, .live, .stale)` | `(true, Cell::Live, Reading::Stale)` | `Reading::Stale` / `Reading::Stale` | 0 |
| 2 | `fact_stale_double_release` | `true` | `stale` | `(true, .stale, .refused .doubleRelease)` | `(true, .stale, .refused .doubleRelease)` | `(true, Cell::Stale, Reading::Refused(Refusal::DoubleRelease))` | `Reading::Refused(Refusal::DoubleRelease)` / `Reading::Refused(Refusal::DoubleRelease)` | 0 |
| 3 | `fact_joined_live_undecided` | `true` | `joinedLive` | `(true, .joinedLive, .refused .undecided)` | `(true, .joinedLive, .refused .undecided)` | `(true, Cell::JoinedLive, Reading::Refused(Refusal::Undecided))` | `Reading::Refused(Refusal::Undecided)` / `Reading::Refused(Refusal::Undecided)` | 0 |
| 4 | `fact_maybe_undecided` | `true` | `maybe` | `(true, .maybe, .refused .undecided)` | `(true, .maybe, .refused .undecided)` | `(true, Cell::Maybe, Reading::Refused(Refusal::Undecided))` | `Reading::Refused(Refusal::Undecided)` / `Reading::Refused(Refusal::Undecided)` | 0 |
| 5 | `fact_absent_undecided` | `true` | `absent` | `(true, .absent, .refused .undecided)` | `(true, .absent, .refused .undecided)` | `(true, Cell::Absent, Reading::Refused(Refusal::Undecided))` | `Reading::Refused(Refusal::Undecided)` / `Reading::Refused(Refusal::Undecided)` | 0 |
| 6 | `no_fact_live_gate` | `false` | `live` | `(false, .live, .gate)` | `(false, .live, .gate)` | `(false, Cell::Live, Reading::Gate)` | `Reading::Gate` / `Reading::Gate` | 0 |
| 7 | `no_fact_stale_gate` | `false` | `stale` | `(false, .stale, .gate)` | `(false, .stale, .gate)` | `(false, Cell::Stale, Reading::Gate)` | `Reading::Gate` / `Reading::Gate` | 0 |
| 8 | `no_fact_joined_live_gate` | `false` | `joinedLive` | `(false, .joinedLive, .gate)` | `(false, .joinedLive, .gate)` | `(false, Cell::JoinedLive, Reading::Gate)` | `Reading::Gate` / `Reading::Gate` | 0 |
| 9 | `no_fact_maybe_gate` | `false` | `maybe` | `(false, .maybe, .gate)` | `(false, .maybe, .gate)` | `(false, Cell::Maybe, Reading::Gate)` | `Reading::Gate` / `Reading::Gate` | 0 |
| 10 | `no_fact_absent_gate` | `false` | `absent` | `(false, .absent, .gate)` | `(false, .absent, .gate)` | `(false, Cell::Absent, Reading::Gate)` | `Reading::Gate` / `Reading::Gate` | 0 |

