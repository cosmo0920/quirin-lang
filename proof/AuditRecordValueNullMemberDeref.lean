import QCore.RecordValueNullMemberDeref

/-! Card **RECORD-VALUE-NULL-MEMBER-DEREF**: a dereference through a pointer
member of a record value (`r.q->n`) or a null intermediate link (`p->q->n`)
cannot bypass nullness obligations via C02-P's `Value` exemption, family S's
member skip, or `indirect_chain_access::chain_owner`'s untracked record-object
reading. -/

-- Family S monotonicity and concrete cases.
#print axioms QCore.RecordValueNullMemberDeref.family_s_only_refuses_more
#print axioms QCore.RecordValueNullMemberDeref.family_s_refuses_record_member_arrow
#print axioms QCore.RecordValueNullMemberDeref.family_s_refuses_parenthesised_record_member_arrow
#print axioms QCore.RecordValueNullMemberDeref.family_s_keeps_direct_record_member
#print axioms QCore.RecordValueNullMemberDeref.family_s_keeps_untaken_arm

-- Chain obligation monotonicity and fail-closed refusals.
#print axioms QCore.RecordValueNullMemberDeref.chain_only_refuses_more
#print axioms QCore.RecordValueNullMemberDeref.record_value_member_deref_always_refuses
#print axioms QCore.RecordValueNullMemberDeref.record_value_direct_member_keeps_admission
#print axioms QCore.RecordValueNullMemberDeref.null_intermediate_link_always_refuses
#print axioms QCore.RecordValueNullMemberDeref.non_null_formal_chain_keeps_admission

-- Gap witnesses across all three spellings and intermediate links.
#print axioms QCore.RecordValueNullMemberDeref.old_admitted_record_value_null_member_deref
#print axioms QCore.RecordValueNullMemberDeref.tip_refuses_all_three_spellings
