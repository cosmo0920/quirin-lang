# FIX-MAIN-TESTS-3: narrow da68f6e89's withdrawals, re-pin the in-scope pins

Base `ee7b6e8ae` (origin/main). `cargo test -p qcore-c-gateway
--no-fail-fast` failed 50 distinct tests across 29 binaries (5,355 passed).
The same 50 failed at `da68f6e89`. All of them passed at its parent,
`704dff641`.

## Cause

`da68f6e89` ("fail-closed destructor field release, offset returns, and
CountedUser line mapping") added two fail-closed rules whose conditions were
broader than the cases the commit names.

1. **Offset return** (`legacy_c.rs`, `Statement::Return`). Any admitted
   return with no returned place and no evaluation was refused when its tokens
   held a `+` or `-` and any may-bind identifier. The tokenizer splits `->`
   into `-` `>`, so every member-chain return (`return other->head->next;`)
   matched. Integer arithmetic (`return j + i;`) matched too, and so did an
   offset over an untracked pointer (`return p + i;` with `p` a borrowed
   formal's alias).
2. **Destructor withdrawal** (`legacy_transfer.rs`, `apply_contract_call`,
   `Released`). Every non-raw destructor withdrew the live children its owner
   field-links. That included destructors whose declarations state member
   custody, through release arms, member-path states or member invocations.
   The callback route decides those paths after the call, so withdrawing
   first turned their `Safe` and `Unsafe` answers into `Unknown`.

## Narrowing (commit `bdccb0629`)

1. **Offset return.** `offset_return_bases` keeps only the operands of a real
   binary `+` or `-`: never the `-` of `->`, never `++` or `--`, never a
   member name, and never a name that is read through or called (`p->`,
   `p[`, `p.`, `p(`). Each operand must be a may-bind name. Such a `return`
   is lowered to the new appended exit `LegacyInstruction::OffsetReturn
   { bases, writes }`, and each transfer entry decides it per path
   (`decide_offset_return`):
   - If a base binds a site whose status has the live bit, the exit is the
     `return` refusal (`Unknown`). It has the same text and writes as in
     da68f6e89, so the refused hand-on withdraws the base.
   - Otherwise the exit is the `NoOp` that this return lowered to at
     `704dff641`.
2. **Destructor withdrawal.** The withdrawal is skipped for every object in
   `callback_route::member_stated_objects`, which collects the objects of the
   call's release arms, member-path states (at a callback invocation or a
   direct call) and member invocations decided at the transfer. Plain
   `resource_released` declarations keep the withdrawal.

This restored 34 tests to their `704dff641` expectations, unchanged.

- **Offset-return narrowing:** clang_gap_phase1 e12; nine
  neutral_expression_positions tests; scalar_statement_forms (4 tests and its
  lock); w48 `every_accepting_return_is_safe_as_its_statement_form_is`;
  const_scalar_cursor; return_family_untracked_arith_access;
  return_position_contract_route (its test and its lock); neutral_frame_recursion;
  neighbours.
- **Destructor narrowing:** member_path_release (5); member_path_invocation_premise;
  `member_path_direct_call::a_guard_decided_by_a_constant_selects_its_arm`;
  cg22_op_callbacks; op_constructor_declarations (2); rule50_consumer_composition;
  callback_member_released_effect_order (3).

## User decision and the re-pins

The other 16 tests and 2 lock cases pinned the cases da68f6e89 deliberately
changed:

- premise P-B08-SHALLOW on a plain non-raw destructor whose declaration
  states no member custody, releasing a live linked child;
- an offset return of a live allocation.

The user chose to re-pin each one to the answer the narrowed rules give, and
to amend P-B08-SHALLOW ([rule 124](../../agents/gateway.md#constraint-124)).
Every re-pinned answer moved from `Unsafe` or `Safe` to `Unknown`. None moved
to `Safe`. Where a test existed to pin the leak finding, a twin that releases
through a raw `free` keeps that finding. A raw `free` still accuses the leak.

| Test or lock case | Destructor | Old → new | Raw `free` twin |
|---|---|---|---|
| field_link_join `the_field_link_join_reports_the_straight_line_leak` (straight, branch) | `k_drop` | Unsafe → Unknown | new test `…_through_a_raw_free`: Unsafe, leak (0, 6) |
| field_link_join `the_pinned_shapes_decide_as_the_model` rows `straight-line-release`, `branch-release` | `k_drop` | unsafe → unknown | new rows `straight-line-raw-free`, `branch-raw-free`: unsafe |
| loop_site_generations `the_field_link_join_sibling_stays_fixed` (straight, branch) | `k_drop` | Unsafe → Unknown | the same three shapes through `free`: Unsafe |
| o04_b08 `a_store_never_manufactures_a_discharge` | `k_drop` | Unsafe → Unknown | `free`: Unsafe, one leak, residual exit |
| o04_b09b10 `an_admitted_member_address_does_not_hide_a_leak` | `m_drop` | Unsafe (1 leak) → Unknown (0 leaks) | `free`: one leak |
| o04_b09b10 `a_link_surviving_the_aggregate_is_reported_not_discharged` | `m_drop` | Unsafe (1 leak) → Unknown (0 leaks) | `free`: one leak |
| alias_aggregate `releasing_the_aggregate_never_discharges_its_opaque_member` | `v_drop` | Unsafe → Unknown | `free`: Unsafe, one leak |
| borrow_residuals_boundary `a_bound_read_through_a_released_owner_keeps_its_whole_answer` | `y_drop` | Unsafe `[leak, unknown_alias:b]` → Unknown `[unknown_alias:b, unsupported]` | `free`: Unsafe `[leak, unknown_alias:b]` |
| refused_store_hand_on `a_store_into_a_released_body_owner_keeps_the_childs_leak` | `q_free` | Unsafe → Unknown | `free`: Unsafe, one leak |
| tracked_self_init `shallow_release_partial_escape_and_later_lifetime_violations_are_not_erased` (`drop_owner(p);`) | `drop_owner` | Unsafe (Leak) → Unknown, no Leak | endings `free(p);` (Leak) and `free(p); inspect(…); drop_child(c);` (not Safe) |
| callback_table `a_table_candidate_stating_nothing_at_the_path_keeps_the_payload` (`lost`) | `c_op_drop` | Unsafe → Unknown | `free(o)`: Unsafe |
| member_path_direct_call `a_direct_call_of_a_destroyer_releases_what_its_stated_paths_hold` (`d_box_free(b); d_item_free(it);`) | `d_box_free` | Safe → Unknown | `free(b); d_item_free(it);`: Safe; `free(b);`: Unsafe |
| detach_lookup_membership `assigned_lookup_uses_existing_head_and_preserves_same_item_transfer` (rows 1–3) | `dt_free` | Safe → Unknown | the same rows through `free(p)`: Safe |
| detach_lookup_membership `retained_lookup_identity_and_transfer_replay_independently` | `dt_free` | Safe → Unknown (the same body as the row above) | the replayed certificate is now built from `free(p)`: Safe |
| detach_wrapper_composition `decimal_constant_callers_transport_the_existing_identity` (row 1) | `dt_free` | Safe → Unknown | `free(p)`: Safe |
| lock `untracked_member_store/control_06_inline_owner_destroyed_keeps_the_shallow_release` | `um_object_destroy` | Unsafe `[leak]` → Unknown `[unsupported:release of obj …]` | none (fixture contracts are hashed into the lock) |
| lock `borrowed_result_summary_conflict/fresh_allocation_offset_m_hash` | offset return `c + 2` | Unsafe `[Leak]` → Unknown `[unsupported:… return expression]` | none (not a destructor) |

The loop shape in `the_field_link_join_sibling_stays_fixed` keeps its answer
through `k_drop`: Unsafe, because the overwritten earlier generations still
leak.

Both locks were rewritten only by `python3 scripts/gateway_verdicts.py sync`.
Each case kept its source and contract digests.

`field_link_join` and `member_path_direct_call` were on the
`LEGACY_UNLOCKED_GATEWAY_TESTS` allowlist, and a flipped pinned expectation
must migrate its suite (`gateway_verdicts.py check`). Both now replay every
case through their central helper (`verdict_lock::replay_suite`), so
`locks/field_link_join.verdicts.lock` pins 20 cases and
`locks/member_path_direct_call.verdicts.lock` pins 18 cases. The sync tool
wrote both locks, and both suites were removed from the allowlist.
`member_path_direct_call` loads its fixture with a Windows `mode` spelling,
but its contract digest is taken over the committed fixture text, so the lock
reads the same on both targets.

## Enrollment

Rule 124 is registered in `tests/support/rule_entry_points.rs`, with three
must-never-be-`Safe` cases in `tests/fixtures/adversarial_never_safe.json`:

- `plain-destructor-linked-live-child`;
- `plain-destructor-then-caller-frees-child`, which was `Safe` under
  P-B08-SHALLOW;
- `offset-return-of-a-live-allocation`.

## Lean

- `QCore.FieldLinkJoin`: adds `Action.plainRelease` and `plainWithdraws`, with
  the theorems `a_plain_release_withdraws_a_linked_live_child`,
  `a_plain_release_never_accuses_a_linked_child`,
  `a_plain_release_without_a_live_link_is_raw` and
  `the_plain_branch_and_straight_line_are_withdrawn`. `shapeVectors` now
  carries the re-pinned rows and the two raw rows, and `the_model_is_sound`
  and `the_model_accuses_only_concrete_leaks` cover the new action.
- `QCore.AggregateStore`: adds `OwnerEvent.plainRelease` (a live child
  becomes `unresolved`), with the theorems
  `a_plain_destructor_withdraws_a_live_child` and
  `no_release_of_the_aggregate_discharges_a_child`. The raw `release` is
  unchanged, so `QCore.ResultConstructors`'s shallow-release theorem still
  holds.
- `QCore.MemberReleaseCallee`: adds
  `the_withdrawal_never_reaches_an_admitted_place`. Rule 5k's admitted place
  is no longer live at `R(B)`, so its admission is unchanged.
- New module `QCore.OffsetReturnRefusal`, with the theorems
  `refuses_iff_a_live_base`, `no_live_base_keeps_the_noop`,
  `the_rule_never_discharges`, `a_live_base_is_withdrawn_not_accused`,
  `the_old_exit_accused_the_live_base` and `the_pinned_rows`.

The Lean changes add no `sorry` and no project axiom.

## Port onto `4e09a6df5` (branch `card/fix-main-tests-4`)

`main` moved past `ee7b6e8ae` before the fix landed. The new commits are:

- `803126990`: fail-closed unresolved and may-published escapes, and
  typedef-cast returns;
- `f2ef01c19`: Fluent Bit OTLP and `flb_hs_buf_acquire` contracts;
- `4e09a6df5`: cast descriptor sentinels and open-coded counter zero checks.

`cargo test -p qcore-c-gateway --no-fail-fast` at `4e09a6df5` exits 101:
5,359 passed, 52 failed (50 distinct tests), 13 ignored. Compared with the 50
da68f6e89 failures:

- **one fewer:** `refusals_are_the_base_premise_and_controls_admit`, because
  `803126990` stops reading the `-` of `->` as arithmetic;
- **one new:** `scalar_statement_forms::a_volatile_object_keeps_its_refusal`.
  `803126990`'s unconditional typedef-cast refusal also refused
  `return (int) val;` over a scalar.

The fix was carried over by cherry-picking `bdccb0629` and `524b22fec`; `main`
was not merged. Three files conflicted:

- **`legacy_c.rs`, the `Statement::Return` block.** Both sides are kept.
  `803126990`'s `->` exclusion was already part of `offset_return_bases`. Its
  typedef-cast return (`return (T) name;` with `name` a may-bind name) is now
  `cast_return_binding`, and its name joins the bases of the same flow-based
  `OffsetReturn`. The exit refuses where the name binds a live tracked
  identity, which keeps `803126990`'s `Unknown` for
  `return (flb_sds_t) encoded;`. Everywhere else it is the `NoOp` this return
  lowered to before `803126990`. That restores `a_volatile_object_keeps_its_refusal`
  with its existing expectation. Rule 124 now names the cast form.
- **`function_fragment.rs`.** `FRAGMENT_SCHEMA_VERSION` is 12: the larger of
  the two sides (11 on `main`, 10 on this branch) plus one.
- **`function_linker.rs`.** The component cache key is 11 (10 on `main`, 9
  on this branch).

`803126990`'s escape change in `legacy_transfer.rs` merged without a
conflict. The user's new tests pass unchanged:
`inout_realloc_slot::declared_struct_destructor_and_offset_return_stay_unknown_while_raw_free_still_leaks`
(including its `cast_return_encoded` row) and
`legacy_summary::returning_unresolved_or_may_published_resource_refuses_unknown_instead_of_custody_conflict`.
No lock digest changed because of the new commits, so no lock was re-synced.
There are no new re-pins. Rule 124 is still free on `main`.

## Cache

`FRAGMENT_SCHEMA_VERSION` is 12 and the component cache key is 11. The
fragments carry the appended `OffsetReturn` variant, and every withdrawal is
narrower, so no object built at an earlier version is reused. No test pins
either number.

## Evidence

| Command | Exit | Count |
|---|---|---|
| `cargo test -p qcore-c-gateway --no-fail-fast` (ported tip) | 0 | 5,416 passed, 0 failed, 13 ignored |
| `cargo test -p qcore-audit --no-fail-fast` | 0 | 583 passed, 0 failed |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` (Linux, `x86_64-pc-windows-msvc`) | 0, 0 | |
| `python3 scripts/gateway_verdicts.py check --base origin/main` | 0 | 69 locks, 356 top-level gateway tests |
| `python3 scripts/check_lean_audits.py` | 0 | 712 audits passed |
| `python3 scripts/gen_decision_vectors.py --check` | 0 | 70 vector files, 70 generated modules |
| LLP64 fixture scan over the changed tests | 1 | one pre-existing hit, `member_path_direct_call.rs:47` (`d_mode_t`; line 44 at `ee7b6e8ae`, where the scan counts it too); nothing added |
| `python3 -m unittest discover -s scripts/tests` | 0 | 938 tests |
| `python3 scripts/build_docs_index.py --check` | 0 | |
| `python3 scripts/gen_rule_docs.py --check` (port) | 0 | |
| `cargo test -p qcore-compiler --test qcore_contract_corpus`, `python3 providers/contracts.py check` (port, f2ef01c19's locks) | 0, 0 | 6 passed |

No verdict lock outside `qcore-c-gateway` pins gateway verdicts. Nothing
moved toward `Safe` except the 34 restorations to their `704dff641` answers.
