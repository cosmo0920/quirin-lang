import QCore.CastTypeWordNestedDeclarator

/-! Card **CAST-TYPE-WORD-NESTED-DECLARATOR**: words of a nested abstract
declarator group that `cast_semantics::type_group_open` reads as a type
(specifier words and pointer qualifiers, never expression operands inside
`[ … ]`, `typeof ( … )`, `__attribute__ ( ( … ) )` or parameter suffixes)
are read as no root in family S (sharing `cast_semantics`' single parser),
and rule 74x's cast arm reads through nested type groups while preserving
all operand roots and refusing non-type groups and unclassifiable operands. -/

-- Exact agreement with QCore.TypeGroupNestedDeclarator (single detector).
#print axioms QCore.CastTypeWordNestedDeclarator.afterStarsHit_fst
#print axioms QCore.CastTypeWordNestedDeclarator.pointerHit_fst
#print axioms QCore.CastTypeWordNestedDeclarator.declaratorHit_fst
#print axioms QCore.CastTypeWordNestedDeclarator.specsHit_fst
#print axioms QCore.CastTypeWordNestedDeclarator.nestedTypeWordAt_implies_accepts
#print axioms QCore.CastTypeWordNestedDeclarator.flat_has_no_nestedTypeWord
#print axioms QCore.CastTypeWordNestedDeclarator.rejected_group_has_no_nestedTypeWord

-- Positive and fail-closed negative witnesses.
#print axioms QCore.CastTypeWordNestedDeclarator.nested_declarator_words_are_marked
#print axioms QCore.CastTypeWordNestedDeclarator.vla_and_expr_operands_are_not_type_words

-- Family S soundness: skipping nested type words preserves all value roots.
#print axioms QCore.CastTypeWordNestedDeclarator.typeWord_skip_preserves_value_roots
#print axioms QCore.CastTypeWordNestedDeclarator.deref_through_nested_keeps_operand_base

-- Rule 74x cast arm through nested groups.
#print axioms QCore.CastTypeWordNestedDeclarator.armCastNested_preserves_flat
#print axioms QCore.CastTypeWordNestedDeclarator.armCastNested_refuses_unclassified_operand
#print axioms QCore.CastTypeWordNestedDeclarator.armCastNested_refuses_non_type_group
#print axioms QCore.CastTypeWordNestedDeclarator.armCastNested_preserves_operand_roots
#print axioms QCore.CastTypeWordNestedDeclarator.armCastNested_witnesses
