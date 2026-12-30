import QCore.ReturnFamilyUntakenArmDirectBases

/-! Card **RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES**: extends rule 74z's
constant-conditional pruning by token position to Family S's direct tests,
rules 74r/74t/74w/74y walks, and may-bind refusal alike.

Every dropped occurrence (and every dropped base / `->` root) lies strictly
inside an unevaluated arm of a conditional whose condition rule 74z decides.
No base, `->` root, or refusal on an evaluated arm (or under an undecided
condition) is ever lost, and syntactic refusals remain fail-closed. Pinned by
`crates/qcore-c-gateway/tests/unit/legacy_return_family_untaken_arm_direct_bases.rs`
and `crates/qcore-c-gateway/tests/return_family_untracked_conditional_access/untaken_arm_direct_bases.rs`. -/

#print axioms QCore.ReturnFamilyUntakenArmDirectBases.keptOccs_eq_evalOccs
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.droppedOccs_eq_untakenOccs
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.allOccs_mem_eval_or_untaken
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.every_dropped_base_is_unevaluated
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.every_evaluated_occ_is_kept
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.undecided_keeps_all_occs
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.no_evaluated_base_is_dropped
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.no_evaluated_arrow_is_dropped
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.no_evaluated_refusal_is_lost
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.undecided_keeps_every_refusal
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.syntactic_refusal_preserved
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.only_untaken_obligations_discharged
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.constant_false_prunes_direct_arrow
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.constant_true_prunes_direct_arrow
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.taken_arm_base_kept
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.undecided_cond_keeps_both
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.may_bind_untaken_pruned_taken_refused
#print axioms QCore.ReturnFamilyUntakenArmDirectBases.untaken_vectors_hold
