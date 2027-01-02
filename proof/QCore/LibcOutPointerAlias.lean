-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

/-!
# Libc out-pointer alias custody boundary (card `W43-LIBC-OUT-POINTER-ALIAS`)

Formalizes the fail-closed conformance boundary for functions such as
`strtol(s, &endptr, 10)`, `strtoll`, `strtoul`, `strtoull`, `strtod`,
`getpwnam_r`, `getgrnam_r`, and uncontracted out-pointer writers (e.g.
`backtrace` or an uncontracted `my_strtol`) that write an interior or
non-custody alias pointer through a pointer-to-pointer out-parameter
(`char **endptr` / `void **out`).

Corresponds to:
* `providers/quirin-provider-libc/contracts/libc/stdlib.qv` (`strtol`,
  `strtoll`, `strtoul`, `strtoull`, `strtod` with `resource_out_derived`)
* `providers/quirin-provider-libc/contracts/libc/process.qv` (`getpwnam_r`,
  `getgrnam_r` with `resource_out_derived` + `resource_retained_by`)
* `crates/qcore-c-gateway/src/slot_move_borrow.rs` (`decide_out`)
* `crates/qcore-c-gateway/src/legacy_slot_move_borrow.rs` (`SlotOperand::Out`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`derived_custody_refusal`
  refusing custody release of any non-identity derived pointer, and fail-closed
  `Unknown` on uncontracted calls)

Key invariants proved:
1. **Uncontracted out-pointer calls stay fail-closed (`Unknown`):**
   * Calling an uncontracted `my_strtol(s, &end, 10)` stays `Unknown` (never
     `Safe`).
   * Passing `&p` (the address of a live `q_alloc()` pointer) to an
     uncontracted out-pointer call before `q_free(p)` stays non-`Safe`
     (`Unknown`).
2. **Derived out-pointer aliases own nothing and never overwrite live slots:**
   * A contracted `resource_out_derived(endptr, nptr, nullable)` call binds an
     untracked slot `&end` to a non-owning derived alias of `nptr`.
   * Passing that derived alias `end` to `q_free(end)` is always refused
     (`Unknown`, never `Safe`).
   * Passing `&p` where `p` holds a live owned allocation to a
     `resource_out_derived` call is refused (`Unknown`, never `Safe`) so live
     custody is never silently overwritten.
   * Passing `NULL` to a `nonnull` `resource_out_derived` slot is refused
     (`Unknown`, never `Safe`).
   * Using `end` after `q_free(s)` (releasing the base buffer) is refused
     (`Unknown`, never `Safe`).
3. **Positive controls certify `Safe`:**
   * Passing `NULL` as `endptr` to a contracted borrowed parse
     (`my_parse_borrowed(s, 0, 10)`) or a nullable `resource_out_derived` parse
     on a live `q_alloc()` buffer followed by `q_free(s)` certifies `Safe`.
   * Binding `&end` via `resource_out_derived(endptr, nptr, nullable)`, using
     `end` safely while `s` is live (without freeing `end`), and then calling
     `q_free(s)` certifies `Safe`.
-/

namespace QCore.LibcOutPointerAlias

/-! ## 1. Verdicts and monotone join -/

/-- Three-valued custody verdict (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_unknown_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_safe_safe :
    joinVerdict .safe .safe = .safe := rfl

theorem joinVerdict_assoc (a b c : Verdict) :
    joinVerdict (joinVerdict a b) c = joinVerdict a (joinVerdict b c) := by
  cases a <;> cases b <;> cases c <;> rfl

/-! ## 2. Contract forms, slot states, and pointer custody -/

/-- Contract classification for a function taking a pointer-to-pointer
    out-parameter (e.g. `char **endptr` or `void **out`). -/
inductive OutAliasContract where
  /-- No resource contract (e.g. uncontracted `my_strtol` or `backtrace`). -/
  | uncontracted
  /-- All pointer parameters are `resource_borrowed` with no out-slot write
      (e.g. `my_parse_borrowed(s, 0, 10)`). -/
  | borrowedOnly
  /-- `resource_out_derived(endptr, nptr, nullable)` (e.g. `strtol` with
      `nullable = true`, `getpwnam_r` with `nullable = false`). -/
  | outDerived (nullable : Bool)
  deriving DecidableEq, Repr

/-- Shape of the out-pointer slot actual before the call (mirrors
    `slot_move_borrow::OutSlotBefore`). -/
inductive SlotBefore where
  /-- `&end` where `end` holds no tracked identity. -/
  | untracked
  /-- `&p` where `p` currently holds a live tracked identity. -/
  | trackedLive
  /-- `NULL` / `0` passed as the out-pointer slot. -/
  | nullSlot
  /-- A caller-provided slot forwarded unchanged. -/
  | callerSlot
  /-- Any other unmodeled slot expression. -/
  | other
  deriving DecidableEq, Repr

/-- Custody state of a pointer variable in the abstract state. -/
inductive PointerCustody where
  /-- No tracked heap allocation (e.g. `NULL` or uninitialized local). -/
  | untracked
  /-- Live owned allocation created by `q_alloc()`. -/
  | ownedLive
  /-- Allocation previously released by `q_free()`. -/
  | ownedReleased
  /-- Non-owning interior/alias pointer derived from the base buffer;
      `baseLive = true` while the base buffer remains live. -/
  | derivedAlias (baseLive : Bool)
  /-- Poisoned / unmodeled pointer identity. -/
  | unknownAlias
  deriving DecidableEq, Repr

/-- Abstract state tracking one base buffer `buf`, one out-pointer local
    `endp`, and the accumulated custody verdict. -/
structure State where
  buf : PointerCustody
  endp : PointerCustody
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Initial state after `char *s = q_alloc(); char *end = 0;`. -/
def State.afterAlloc : State :=
  { buf := .ownedLive, endp := .untracked, verdict := .safe }

/-- Abstract operations in the out-pointer-alias conformance model. -/
inductive Op where
  /-- Invoke a parser / out-pointer callee with the given contract and slot shape. -/
  | callOut (contract : OutAliasContract) (slot : SlotBefore)
  /-- Read or pass `end` to a borrowed sink (non-releasing use). -/
  | useEnd
  /-- Pass `end` to `q_free(end)`. -/
  | freeEnd
  /-- Pass the base buffer `s` to `q_free(s)`. -/
  | freeBuf
  deriving DecidableEq, Repr

/-! ## 3. Transition semantics -/

/-- Transition for a single out-pointer call (`legacy_slot_move_borrow::apply`
    and `legacy_transfer.rs` uncontracted call refusal). -/
def evalCallOut (st : State) (contract : OutAliasContract) (slot : SlotBefore) : State :=
  match contract with
  | .uncontracted =>
      -- Fail-closed: any uncontracted call poisons the verdict to `Unknown`.
      -- If `&p` (a live tracked pointer) was passed, its custody is unknown.
      let nextBuf :=
        match slot with
        | .trackedLive => .unknownAlias
        | _ => st.buf
      { buf := nextBuf, endp := .unknownAlias, verdict := joinVerdict st.verdict .unknown }
  | .borrowedOnly =>
      match slot with
      | .nullSlot =>
          if st.buf == .ownedLive then
            st
          else
            { st with verdict := joinVerdict st.verdict .unknown }
      | _ =>
          -- Passing a non-null out-slot address to a plain borrowed contract
          -- without an out-slot mode is refused.
          { st with verdict := joinVerdict st.verdict .unknown }
  | .outDerived nullable =>
      match slot with
      | .nullSlot =>
          if nullable && st.buf == .ownedLive then
            st
          else
            { st with verdict := joinVerdict st.verdict .unknown }
      | .untracked =>
          if st.buf == .ownedLive then
            { st with endp := .derivedAlias true }
          else
            { st with endp := .derivedAlias false, verdict := joinVerdict st.verdict .unknown }
      | .callerSlot =>
          if st.buf == .ownedLive then
            st
          else
            { st with verdict := joinVerdict st.verdict .unknown }
      | .trackedLive =>
          -- Overwriting a live tracked pointer through an out-slot is refused.
          { st with verdict := joinVerdict st.verdict .unknown }
      | .other =>
          { st with verdict := joinVerdict st.verdict .unknown }

/-- Transition for a single operation. -/
def step (st : State) : Op → State
  | .callOut contract slot => evalCallOut st contract slot
  | .useEnd =>
      match st.endp with
      | .derivedAlias true => st
      | .untracked => st
      | .ownedLive => st
      | .derivedAlias false => { st with verdict := joinVerdict st.verdict .unknown }
      | .ownedReleased => { st with verdict := joinVerdict st.verdict .unknown }
      | .unknownAlias => { st with verdict := joinVerdict st.verdict .unknown }
  | .freeEnd =>
      -- `derived_custody_refusal` in `legacy_transfer.rs`: a derived alias
      -- owns nothing, so passing it to `q_free` is always refused (`Unknown`).
      match st.endp with
      | .ownedLive => { st with endp := .ownedReleased }
      | .derivedAlias _ => { st with verdict := joinVerdict st.verdict .unknown }
      | .untracked => { st with verdict := joinVerdict st.verdict .unknown }
      | .ownedReleased => { st with verdict := joinVerdict st.verdict .unsafe_ }
      | .unknownAlias => { st with verdict := joinVerdict st.verdict .unknown }
  | .freeBuf =>
      match st.buf with
      | .ownedLive =>
          let nextEnd :=
            match st.endp with
            | .derivedAlias _ => .derivedAlias false
            | other => other
          { st with buf := .ownedReleased, endp := nextEnd }
      | .ownedReleased => { st with verdict := joinVerdict st.verdict .unsafe_ }
      | _ => { st with verdict := joinVerdict st.verdict .unknown }

/-- Execute a sequence of operations from an initial state. -/
def run (st : State) (ops : List Op) : State :=
  ops.foldl step st

/-- Final function-exit verdict: an unreleased live buffer is a leak (`Unsafe`);
    otherwise the accumulated verdict stands. -/
def finalize (st : State) : Verdict :=
  if st.buf == .ownedLive then
    joinVerdict st.verdict .unsafe_
  else
    st.verdict

/-! ## 4. Monotonicity and fail-closed soundness theorems -/

theorem step_never_recovers_from_non_safe (st : State) (op : Op)
    (h : st.verdict ≠ .safe) :
    (step st op).verdict ≠ .safe := by
  cases op with
  | callOut contract slot =>
      cases contract with
      | uncontracted =>
          simp [step, evalCallOut]
          exact joinVerdict_unknown_right st.verdict
      | borrowedOnly =>
          cases slot <;> simp [step, evalCallOut]
          all_goals try exact joinVerdict_unknown_right st.verdict
          split
          · exact h
          · exact joinVerdict_unknown_right st.verdict
      | outDerived nullable =>
          cases slot <;> simp [step, evalCallOut]
          all_goals try exact joinVerdict_unknown_right st.verdict
          all_goals split
          all_goals first | exact h | exact joinVerdict_unknown_right st.verdict
  | useEnd =>
      cases hEnd : st.endp with
      | derivedAlias b =>
          cases b <;> simp [step, hEnd]
          · exact joinVerdict_unknown_right st.verdict
          · exact h
      | untracked => simpa [step, hEnd] using h
      | ownedLive => simpa [step, hEnd] using h
      | ownedReleased =>
          simp [step, hEnd]
          exact joinVerdict_unknown_right st.verdict
      | unknownAlias =>
          simp [step, hEnd]
          exact joinVerdict_unknown_right st.verdict
  | freeEnd =>
      cases hEnd : st.endp with
      | ownedLive => simpa [step, hEnd] using h
      | derivedAlias _ =>
          simp [step, hEnd]
          exact joinVerdict_unknown_right st.verdict
      | untracked =>
          simp [step, hEnd]
          exact joinVerdict_unknown_right st.verdict
      | ownedReleased =>
          cases hv : st.verdict <;> simp [step, hEnd, hv, joinVerdict]
      | unknownAlias =>
          simp [step, hEnd]
          exact joinVerdict_unknown_right st.verdict
  | freeBuf =>
      cases hBuf : st.buf with
      | ownedLive => simpa [step, hBuf] using h
      | ownedReleased =>
          cases hv : st.verdict <;> simp [step, hBuf, hv, joinVerdict]
      | untracked =>
          simp [step, hBuf]
          exact joinVerdict_unknown_right st.verdict
      | derivedAlias _ =>
          simp [step, hBuf]
          exact joinVerdict_unknown_right st.verdict
      | unknownAlias =>
          simp [step, hBuf]
          exact joinVerdict_unknown_right st.verdict

theorem run_never_recovers_from_non_safe (st : State) (ops : List Op)
    (h : st.verdict ≠ .safe) :
    (run st ops).verdict ≠ .safe := by
  induction ops generalizing st with
  | nil => simpa [run] using h
  | cons op rest ih =>
      exact ih (step st op) (step_never_recovers_from_non_safe st op h)

theorem finalize_non_safe_of_verdict_non_safe (st : State)
    (h : st.verdict ≠ .safe) :
    finalize st ≠ .safe := by
  unfold finalize
  split
  · cases hv : st.verdict <;> simp [joinVerdict]
  · exact h

/-! ## 5. Negative fail-closed controls -/

/-- Any uncontracted out-pointer call transitions to a non-`Safe` verdict. -/
theorem uncontracted_call_never_safe (st : State) (slot : SlotBefore) :
    (step st (.callOut .uncontracted slot)).verdict ≠ .safe := by
  simp [step, evalCallOut]
  exact joinVerdict_unknown_right st.verdict

/-- Negative control 1: uncontracted `my_strtol(s, &end, 10)` followed by
    `q_free(s)` stays `Unknown` (never `Safe`). -/
theorem uncontracted_strtol_with_endptr_stays_unknown :
    finalize (run State.afterAlloc [.callOut .uncontracted .untracked, .freeBuf]) = .unknown := rfl

/-- Negative control 2: passing `&end` to a `resource_out_derived` call binds
    `end` to a non-owning derived alias; calling `q_free(end)` stays `Unknown`
    (never `Safe`), regardless of whether `q_free(s)` also runs. -/
theorem outDerived_binds_non_owning_alias (nullable : Bool) :
    (step State.afterAlloc (.callOut (.outDerived nullable) .untracked)).endp =
      .derivedAlias true := rfl

theorem freeing_derived_out_alias_never_safe (st : State) (baseLive : Bool)
    (h : st.endp = .derivedAlias baseLive) :
    (step st .freeEnd).verdict ≠ .safe := by
  simp [step, h]
  exact joinVerdict_unknown_right st.verdict

theorem outDerived_then_free_end_stays_unknown (nullable : Bool) :
    finalize (run State.afterAlloc
      [.callOut (.outDerived nullable) .untracked, .freeEnd, .freeBuf]) = .unknown := by
  cases nullable <;> rfl

/-- Negative control 3: passing `&p` (a live `q_alloc()` pointer) to an
    uncontracted out-pointer call before `q_free(p)` stays `Unknown`
    (never `Safe`). -/
theorem uncontracted_out_on_live_ptr_before_free_stays_unknown :
    finalize (run State.afterAlloc [.callOut .uncontracted .trackedLive, .freeBuf]) = .unknown := rfl

/-- Negative control 4: a contracted `resource_out_derived` call refuses to
    overwrite a slot that already holds a live tracked pointer (`&p`). -/
theorem outDerived_never_overwrites_tracked_live_slot (nullable : Bool) :
    finalize (run State.afterAlloc
      [.callOut (.outDerived nullable) .trackedLive, .freeBuf]) = .unknown := by
  cases nullable <;> rfl

/-- Negative control 5: passing `NULL` to a `nonnull` `resource_out_derived`
    slot is refused (`Unknown`). -/
theorem outDerived_nonnull_refuses_null_slot :
    finalize (run State.afterAlloc
      [.callOut (.outDerived false) .nullSlot, .freeBuf]) = .unknown := rfl

/-- Negative control 6: using the derived out-pointer alias `end` after
    `q_free(s)` (releasing the base buffer) stays `Unknown` (never `Safe`). -/
theorem use_derived_out_alias_after_base_free_stays_unknown (nullable : Bool) :
    finalize (run State.afterAlloc
      [.callOut (.outDerived nullable) .untracked, .freeBuf, .useEnd]) = .unknown := by
  cases nullable <;> rfl

/-! ## 6. Positive controls -/

/-- Positive control 1: clean borrowed parse (`my_parse_borrowed(s, 0, 10)`)
    with `NULL` as `endptr` on a live `q_alloc()` buffer followed by `q_free(s)`
    certifies `Safe`. -/
theorem borrowed_null_endptr_then_free_certifies_safe :
    finalize (run State.afterAlloc [.callOut .borrowedOnly .nullSlot, .freeBuf]) = .safe := rfl

/-- Positive control 2: nullable `resource_out_derived` call with `NULL` as
    `endptr` on a live `q_alloc()` buffer followed by `q_free(s)` certifies
    `Safe`. -/
theorem outDerived_nullable_null_endptr_then_free_certifies_safe :
    finalize (run State.afterAlloc [.callOut (.outDerived true) .nullSlot, .freeBuf]) = .safe := rfl

/-- Positive control 3: `resource_out_derived` call binding `&end`, reading
    `end` safely while `s` is live (without freeing `end`), and then calling
    `q_free(s)` certifies `Safe`. -/
theorem outDerived_endptr_safe_use_then_free_certifies_safe (nullable : Bool) :
    finalize (run State.afterAlloc
      [.callOut (.outDerived nullable) .untracked, .useEnd, .freeBuf]) = .safe := by
  cases nullable <;> rfl

/-- Positive control 4: `resource_out_derived` call binding `&end`, leaving
    `end` unfreed, and calling `q_free(s)` certifies `Safe`. -/
theorem outDerived_endptr_no_free_then_free_buf_certifies_safe (nullable : Bool) :
    finalize (run State.afterAlloc
      [.callOut (.outDerived nullable) .untracked, .freeBuf]) = .safe := by
  cases nullable <;> rfl

/-! ## 7. Concrete conformance witness -/

/-- End-to-end witness summarizing all negative fail-closed controls and
    positive controls for `W43-LIBC-OUT-POINTER-ALIAS`. -/
theorem concrete_libc_out_pointer_alias_witness :
    finalize (run State.afterAlloc [.callOut .uncontracted .untracked, .freeBuf]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut (.outDerived true) .untracked, .freeEnd, .freeBuf]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut .uncontracted .trackedLive, .freeBuf]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut (.outDerived true) .trackedLive, .freeBuf]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut (.outDerived false) .nullSlot, .freeBuf]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut (.outDerived true) .untracked, .freeBuf, .useEnd]) = .unknown ∧
    finalize (run State.afterAlloc [.callOut .borrowedOnly .nullSlot, .freeBuf]) = .safe ∧
    finalize (run State.afterAlloc [.callOut (.outDerived true) .nullSlot, .freeBuf]) = .safe ∧
    finalize (run State.afterAlloc [.callOut (.outDerived true) .untracked, .useEnd, .freeBuf]) = .safe := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.LibcOutPointerAlias
