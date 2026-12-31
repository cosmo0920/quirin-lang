import QCore.LoopCarriedLoadedDeref

/-! Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: preserving a correlated
value-guard loaded pointer binding (`summary = (struct cmt_summary *) map->parent`
under `map->type == CMT_SUMMARY`, NULL otherwise) across loop iterations when
the loop body writes neither the binding nor the guard, while failing closed
whenever the guard is absent, the binding or guard is modified in the loop, or
the state is widened.

The Rust implementation lives in `crates/qcore-c-gateway/src/legacy_c.rs`,
`crates/qcore-c-gateway/src/legacy_null_join.rs`, and
`crates/qcore-c-gateway/src/legacy_transfer.rs`, with unit tests in
`crates/qcore-c-gateway/tests/unit/legacy_null_join.rs` and end-to-end
integration tests in
`crates/qcore-c-gateway/tests/loop_carried_loaded_dereference.rs`. -/

-- Soundness.
#print axioms QCore.LoopCarriedLoadedDeref.holds_on_side_sound
#print axioms QCore.LoopCarriedLoadedDeref.join_sound_left
#print axioms QCore.LoopCarriedLoadedDeref.join_sound_right
#print axioms QCore.LoopCarriedLoadedDeref.refine_guard_true_sound
#print axioms QCore.LoopCarriedLoadedDeref.refine_guard_false_sound
#print axioms QCore.LoopCarriedLoadedDeref.admitted_implies_from_loaded

-- Loop-carried invariance (by induction on iteration count).
#print axioms QCore.LoopCarriedLoadedDeref.loop_preserve_invariant
#print axioms QCore.LoopCarriedLoadedDeref.loop_preserve_admitted_all_iterations
#print axioms QCore.LoopCarriedLoadedDeref.pack_header_loop_admitted_for_all_iterations

-- Fail-closed negative controls and counterexamples.
#print axioms QCore.LoopCarriedLoadedDeref.unguarded_after_first_if_stays_refused
#print axioms QCore.LoopCarriedLoadedDeref.write_binding_breaks_invariant_and_refuses
#print axioms QCore.LoopCarriedLoadedDeref.write_guard_breaks_invariant_and_refuses
#print axioms QCore.LoopCarriedLoadedDeref.write_both_breaks_invariant_and_refuses
#print axioms QCore.LoopCarriedLoadedDeref.refused_after_write_stays_refused
#print axioms QCore.LoopCarriedLoadedDeref.widened_never_clears_null_on_path

-- A member guard across the code between two tests.
#print axioms QCore.LoopCarriedLoadedDeref.quiet_body_keeps_member
#print axioms QCore.LoopCarriedLoadedDeref.aliased_store_changes_member
#print axioms QCore.LoopCarriedLoadedDeref.call_quiet_iff
