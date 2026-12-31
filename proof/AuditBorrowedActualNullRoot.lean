import QCore.BorrowedActualNullRoot

/-! Card **FQ-05** (`RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT`, gateway rule
74va): a C02-P borrowed call actual (`borrowed_actual::borrowed_actual_spans`
and `variadic_nested::tail_access_spans`) that dereferences a never-bound root
(`ROOT -> FIELD` or chain) records `ROOT` on `ContractCall::borrowed_actual_bases`
so `transfer` checks family S's base obligation before applying the call's
effects.

At the base, every C02-P span was exempted from the lexical gate with no base
obligation. So nothing admits more than at the base. A record-value `.` read
is unchanged. A pointer-rooted read is admitted exactly when family S's base
obligation discharges. Any unexpected spelling declines fail-closed.

Each token's class (the Rust reader's output, bound to `readVectors`) is
trust boundary 28's. It is pinned by
`crates/qcore-c-gateway/src/borrowed_actual.rs` (`rule_74va_read_vectors_hold`)
and by `crates/qcore-c-gateway/tests/borrowed_actual_null_untracked_root.rs`. -/

-- Only refuses more.
#print axioms QCore.BorrowedActualNullRoot.the_fix_only_refuses_more
#print axioms QCore.BorrowedActualNullRoot.outside_c02p_unchanged

-- The three readings.
#print axioms QCore.BorrowedActualNullRoot.a_value_read_is_unchanged
#print axioms QCore.BorrowedActualNullRoot.a_root_read_needs_its_base
#print axioms QCore.BorrowedActualNullRoot.a_declined_read_defers

-- Family S's verdict and chained/record-value-member declines.
#print axioms QCore.BorrowedActualNullRoot.a_single_arrow_actual_gets_family_s_verdict
#print axioms QCore.BorrowedActualNullRoot.a_chained_arrow_actual_declines
#print axioms QCore.BorrowedActualNullRoot.a_record_value_member_deref_declines
#print axioms QCore.BorrowedActualNullRoot.a_discharged_root_keeps_its_admission

-- What the reading names.
#print axioms QCore.BorrowedActualNullRoot.the_root_is_the_dereferenced_name
#print axioms QCore.BorrowedActualNullRoot.a_value_read_starts_with_dot

-- The gap.
#print axioms QCore.BorrowedActualNullRoot.old_misses_the_base

-- The token reader's vectors.
#print axioms QCore.BorrowedActualNullRoot.read_vectors_hold
