import QCore.ReturnFamilyConditionalGroupWalkNested

/-! Card **RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED**: rule 74x's
`conditional_group_access` in family S (`legacy_return_family`) no longer
refuses only because it read an outer parenthesised conditional as the
additive group around a nested conditional group in an outer arm's sum. It
classifies such a crossing within the outer arm as rule 82 does, returning
`Walk.arm`, and `conditional_roots` accepts `Walk.arm` only when rule 74x
already accepted an enclosing outer conditional group.

The only refusal removed is `Walk.arm` on a group covered by an accepted
outer conditional. No refusal is added, every group the base did not refuse
keeps its exact walk and roots, and a nested conditional in an outer
condition or an unclassified outer arm keeps its refusal.

Each group's crossings, context, arms and containment (the Rust reader's
output, bound to `nestedVectors`) are trust boundary 28's. It is pinned by
`crates/qcore-c-gateway/tests/unit/legacy_return_family_arith_walk_conditional.rs`
and by `crates/qcore-c-gateway/tests/return_family_untracked_conditional_access/arith_walk_conditional.rs`. -/

-- The walk: the arm outcome replaces only an arm-delimited refusal.
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.group_walk_off_the_arm
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.an_arm_was_unclassified
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.a_condition_keeps_its_refusal
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.an_unclassified_arm_keeps_its_refusal

-- One group: the only refusal removed, none added, old readings kept.
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.old_refuses_the_arm
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.uncovered_arm_still_refuses
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.no_new_refusal
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.the_only_refusal_removed
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.old_group_roots_kept

-- All groups: fail closed.
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.old_base_kept_when_old_admits
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.old_arrow_kept_when_old_admits
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.names_kept
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.where_the_base_admitted_nothing_admits_more
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.a_relaxed_group_is_covered_by_outer

-- The readings.
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.the_nested_arm_is_read
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.the_nested_condition_still_refuses
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.an_unclassified_outer_arm_still_refuses

-- The token reader's vectors.
#print axioms QCore.ReturnFamilyConditionalGroupWalkNested.nested_vectors_hold
