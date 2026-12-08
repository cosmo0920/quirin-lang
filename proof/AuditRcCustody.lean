import QCore.RcCustody

#print axioms QCore.RcCustody.rcNew_wellFormed
#print axioms QCore.RcCustody.rcClone_preserves_wellFormed
#print axioms QCore.RcCustody.live_handle_read_safe
#print axioms QCore.RcCustody.non_last_drop_preserves_block
#print axioms QCore.RcCustody.last_drop_reclaims_once
#print axioms QCore.RcCustody.freed_block_cannot_free_again
#print axioms QCore.RcCustody.rc_is_not_send
#print axioms QCore.RcCustody.rcScopeExit_preserves_outer
#print axioms QCore.RcCustody.rcScopeExit_reclaims_all
#print axioms QCore.RcCustody.rcReturnHandoff_preserves_returned
#print axioms QCore.RcCustody.branchJoin_iff
