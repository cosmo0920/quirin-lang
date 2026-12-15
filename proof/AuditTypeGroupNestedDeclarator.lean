import QCore.TypeGroupNestedDeclarator
import QCore.Vectors.TypeGroupNestedDeclaratorVectors

/-! Card **TYPE-GROUP-NESTED-DECLARATOR**: `cast_semantics::type_group_open`
takes the matching `(` and reads C11 6.7.7's direct abstract declarator,
`_Atomic ( T )`, a `typeof` specifier and GNU attributes (gateway rule 74ua).

A flat group is read exactly as rule 74u read it, every group the base read
is read, and every reader of `type_group_open` (rules 12h(4), 74m, 74r, 74t,
74w, 74x's walk, 74y) only refuses more through more groups, and rule 74x's
cast arm reads exactly as at the base.

Each token's class and each walk step (the Rust reader's output, bound by
`crates/qcore-c-gateway/tests/vectors/type_group_nested_declarator.vectors.json`)
is trust boundary 28's. -/

-- The recogniser.
#print axioms QCore.TypeGroupNestedDeclarator.ptrs_no_other
#print axioms QCore.TypeGroupNestedDeclarator.specs_no_other
#print axioms QCore.TypeGroupNestedDeclarator.accepts_no_other
#print axioms QCore.TypeGroupNestedDeclarator.old_is_flat
#print axioms QCore.TypeGroupNestedDeclarator.flat_reads_as_before
#print axioms QCore.TypeGroupNestedDeclarator.old_le_new
#print axioms QCore.TypeGroupNestedDeclarator.the_pointer_to_an_array_is_new
#print axioms QCore.TypeGroupNestedDeclarator.the_other_forms_are_read
#print axioms QCore.TypeGroupNestedDeclarator.an_expression_is_no_group
#print axioms QCore.TypeGroupNestedDeclarator.no_group_is_dropped

-- Each reader is monotone in the recogniser.
#print axioms QCore.TypeGroupNestedDeclarator.count_mono
#print axioms QCore.TypeGroupNestedDeclarator.through_mono
#print axioms QCore.TypeGroupNestedDeclarator.the_fix_only_refuses_more
#print axioms QCore.TypeGroupNestedDeclarator.opened_mono
#print axioms QCore.TypeGroupNestedDeclarator.accessed_mono
#print axioms QCore.TypeGroupNestedDeclarator.result_star_mono
#print axioms QCore.TypeGroupNestedDeclarator.stop_le_walk
#print axioms QCore.TypeGroupNestedDeclarator.walk_mono

-- The card's instances and readings.
#print axioms QCore.TypeGroupNestedDeclarator.nested_only_refuses_more
#print axioms QCore.TypeGroupNestedDeclarator.nested_keeps_74t_accesses
#print axioms QCore.TypeGroupNestedDeclarator.nested_raises_widening_walks
#print axioms QCore.TypeGroupNestedDeclarator.armAccepts_eq_old
#print axioms QCore.TypeGroupNestedDeclarator.the_arm_reads_as_before
#print axioms QCore.TypeGroupNestedDeclarator.old_misses_the_nested_group
#print axioms QCore.TypeGroupNestedDeclarator.a_member_root_through_the_nested_group_refuses

-- The token reader's vectors (single source:
-- crates/qcore-c-gateway/tests/vectors/type_group_nested_declarator.vectors.json).
#print axioms QCore.Vectors.TypeGroupNestedDeclaratorVectors.type_group_nested_declarator_vectors_hold
#print axioms QCore.Vectors.TypeGroupNestedDeclaratorVectors.type_group_nested_declarator_vectors_count
