import QCore.ReturnFamilyResolvedQualifiedCast

/-! Card **RETURN-FAMILY-RESOLVED-QUALIFIED-CAST**:
`legacy_return_family::cast_target` (behind `is_cast_group` and family K's
`cast_call`) admits pointer qualifiers after each `*` (rule 74u's
`POINTER_QUALIFIERS` minus `volatile`, `__volatile`, `__volatile__` and
`_Atomic`, which stay fail-closed).

Proved: `castTarget` extends `oldCastTarget`, agrees with `oldCastTarget` on
the unqualified form (C11 6.5.4p5 & 6.7.3p5), matches C11 6.7.6.1's `pointer`
grammar restricted to admitted qualifiers, refuses `volatile` / `_Atomic` /
non-qualifier words / malformed groups, preserves family S's `mayBeUnary`
refusals, and preserves family K's custody rules (`owned` requires all pointer
casts and an object-pointer declaration; `derived` / `reallocated` / `removed`
/ `arenaOrOwned` stay refused; `volatile` / `_Atomic` stay refused).

Pinned by `crates/qcore-c-gateway/tests/unit/legacy_return_family_resolved_qualified_cast.rs`
and `crates/qcore-c-gateway/tests/return_family_resolved_qualified_cast.rs`. -/

-- Recogniser and C11 6.5.4p5 / 6.7.3p5 equivalence.
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.old_le_new
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castTarget_eq_unqualified
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castTarget_ptr_iff

-- Fail-closed refusals.
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.rejects_empty
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.rejects_leading_star
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.rejects_volatile_atomic
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.rejects_nonqual_after_star
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.rejects_other_after_star

-- Consumer soundness (family S and family K).
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.operator_unary_preserves_mayBeUnary
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castCall_qualified_eq_unqualified
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castCall_owned_requires_all_pointer
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castCall_non_owned_non_none_refused
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.castCall_rejects_volatile_atomic

-- Cross-checked vector table.
#print axioms QCore.ReturnFamilyResolvedQualifiedCast.cast_target_vectors_hold
