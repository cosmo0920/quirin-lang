import QCore.CorrelatedGuard

/-! Card **CB-2** (gateway rule 11qc): an acquisition under a test that a
later outermost test of the same unchanged operands repeats is not live on
the later test's false edge (`crates/qcore-c-gateway/src/correlated_guard.rs`,
route adapter `legacy_correlated_guard.rs`).

The path argument (`no_acquisition_on_the_false_edge`) and the drop's
soundness (`dropping_keeps_the_concrete_states`) are over an abstract
execution; the operand and write readers and Clang's `volatile` facts are
trust boundary 28's. The operator-run reader is pinned to Rust by
`runVectors` (`rule_11qc_run_vectors_hold`), and the route by
`crates/qcore-c-gateway/tests/correlated_guard.rs` and its verdict lock. -/

#print axioms QCore.CorrelatedGuard.Atom.stable
#print axioms QCore.CorrelatedGuard.holds_stable
#print axioms QCore.CorrelatedGuard.entailed_holds
#print axioms QCore.CorrelatedGuard.no_acquisition_on_the_false_edge

#print axioms QCore.CorrelatedGuard.refine_only_removes
#print axioms QCore.CorrelatedGuard.a_declined_pair_is_the_identity
#print axioms QCore.CorrelatedGuard.another_edge_is_the_identity
#print axioms QCore.CorrelatedGuard.dropping_keeps_the_concrete_states
#print axioms QCore.CorrelatedGuard.a_refusal_keeps_unknown
#print axioms QCore.CorrelatedGuard.measured_shape_drops_the_leak

#print axioms QCore.CorrelatedGuard.run_vectors_hold
#print axioms QCore.CorrelatedGuard.an_assignment_never_reads

#print axioms QCore.CorrelatedGuard.the_decider_true_edge_is_the_true_exit
#print axioms QCore.CorrelatedGuard.a_false_exit_edge_is_a_false_exit
#print axioms QCore.CorrelatedGuard.the_decider_true_edge_is_c_true
#print axioms QCore.CorrelatedGuard.a_false_exit_edge_is_c_false
#print axioms QCore.CorrelatedGuard.a_planned_pair_keeps_the_path_argument
#print axioms QCore.CorrelatedGuard.the_probe_conjunction_is_a_planned_guard
#print axioms QCore.CorrelatedGuard.a_negated_last_group_is_a_planned_guard
#print axioms QCore.CorrelatedGuard.a_disjunction_has_no_decider
#print axioms QCore.CorrelatedGuard.planned_vectors_hold
#print axioms QCore.CorrelatedGuard.a_non_deciding_node_declines
