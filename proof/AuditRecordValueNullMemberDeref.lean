import QCore.RecordValueNullMemberDeref

/-! Card **RECORD-VALUE-NULL-MEMBER-DEREF**: a dereference through a null
pointer member of a record value (`r.q->n`) or a null intermediate link of a
pointer chain (`p->q->n`) is never `Safe` in C02-P borrowed call actuals
(return or statement) or in family S scalar returns.

Pinned in Rust by `crates/qcore-c-gateway/src/borrowed_actual.rs`
(`record_value_null_member_deref_prefix_vectors_hold`) and
`crates/qcore-c-gateway/tests/record_value_null_member_deref.rs`. -/

-- C02-P borrowed call actuals.
#print axioms QCore.RecordValueNullMemberDeref.c02p_tip_only_refuses_more
#print axioms QCore.RecordValueNullMemberDeref.c02p_record_ptr_member_declined
#print axioms QCore.RecordValueNullMemberDeref.c02p_plain_record_member_stays_value
#print axioms QCore.RecordValueNullMemberDeref.c02p_value_is_exact_dot_field
#print axioms QCore.RecordValueNullMemberDeref.c02p_chain_checks_intermediate_link
#print axioms QCore.RecordValueNullMemberDeref.c02p_null_intermediate_link_refuses

-- Family S scalar returns.
#print axioms QCore.RecordValueNullMemberDeref.family_s_only_refuses_more
#print axioms QCore.RecordValueNullMemberDeref.family_s_refuses_dot_arrow
#print axioms QCore.RecordValueNullMemberDeref.family_s_refuses_paren_dot_arrow
#print axioms QCore.RecordValueNullMemberDeref.family_s_refuses_dot_subscript
#print axioms QCore.RecordValueNullMemberDeref.family_s_keeps_plain_dot
#print axioms QCore.RecordValueNullMemberDeref.family_s_null_intermediate_link_refuses

-- Gap witness and Rust-bound vectors.
#print axioms QCore.RecordValueNullMemberDeref.old_admits_all_three_spellings_new_refuses
#print axioms QCore.RecordValueNullMemberDeref.prefix_vectors_hold
