import QCore.NullJoinCorrelatedGuard

/-! Card **NULL-JOIN-CORRELATED-GUARD**: narrowing a null-joined target-free
binding on a non-null test of the name it was copied from on every non-null
path (`f != 0 → p != 0`).

Soundness is proved against concrete nullness `(pNonNull, fNonNull)`: `join`
preserves the concretization `gamma` from either side, and `narrowOnGuard` on
the non-null edge (`assumeNull = false`) preserves `gamma` so any narrowed
`provedNonNull` binding is concretely non-null. Wrong polarity, unguarded null
branches, reassigned `f` or `p`, path reads, and widened states all fail closed.

The Rust join/transfer/narrowing in `crates/qcore-c-gateway/src/legacy_null_join.rs`
is bound to `correlatedVectors` by
`crates/qcore-c-gateway/tests/unit/legacy_null_join.rs`, and the C spellings
end to end by `crates/qcore-c-gateway/tests/untracked_base_null_join.rs`. -/

-- Soundness.
#print axioms QCore.NullJoinCorrelatedGuard.holds_on_side_sound
#print axioms QCore.NullJoinCorrelatedGuard.join_sound_left
#print axioms QCore.NullJoinCorrelatedGuard.join_sound_right
#print axioms QCore.NullJoinCorrelatedGuard.join_comm_correlated
#print axioms QCore.NullJoinCorrelatedGuard.narrow_on_guard_sound
#print axioms QCore.NullJoinCorrelatedGuard.narrow_proved_nonnull_implies_concrete_nonnull

-- Fail-closed negatives.
#print axioms QCore.NullJoinCorrelatedGuard.wrong_polarity_never_narrows
#print axioms QCore.NullJoinCorrelatedGuard.widened_never_narrows
#print axioms QCore.NullJoinCorrelatedGuard.unguarded_null_branch_drops_correlation
#print axioms QCore.NullJoinCorrelatedGuard.rebind_f_drops_correlation
#print axioms QCore.NullJoinCorrelatedGuard.rebind_p_to_null_drops_correlation
#print axioms QCore.NullJoinCorrelatedGuard.path_read_branch_does_not_correlate
#print axioms QCore.NullJoinCorrelatedGuard.wrong_polarity_after_correlated_join_stays_refused

-- Precision.
#print axioms QCore.NullJoinCorrelatedGuard.correlated_guard_discharges

-- Executable vectors bound to the Rust unit test.
#print axioms QCore.NullJoinCorrelatedGuard.correlated_vectors_hold
