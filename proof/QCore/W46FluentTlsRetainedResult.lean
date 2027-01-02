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

import QCore.ThreadLocalRead

/-!
# Raw output-thread TLS getter returns retained storage (card `W46-FLUENT-TLS-RETAINED-RESULT`)

Formalizes the fail-closed custody and conformance boundary for raw
output-thread TLS getters returning retained storage (such as
`flb_output_thread_instance_get`, which reads `FLB_TLS_GET(local_thread_instance)`
and returns a thread-local pointer aliasing worker-retained storage):

1. **TLS retained-storage result custody**:
   - Under an explicit retained/non-owned contract (`resource_return_none()`, as
     declared for `flb_output_thread_instance_get` and `pthread_getspecific`),
     the getter drops any prior binding on the destination (`returnNoneCall st d`),
     creates or discharges no obligations, and yields a borrowed/retained view
     with no caller ownership.
   - Similarly, at the getter body itself (`th_ins = local_thread_instance; return th_ins;`),
     gateway rule 54 (`QCore.ThreadLocalRead`) admits a custody-free whole read
     iff every reference to the thread-local object and its automatic copies is
     custody-free, producing the exact same `returnNoneCall` transfer.
2. **Release-of-retained refusal**:
   - Because the destination holds no owned binding after `returnNoneCall st d`
     (or an admitted rule-54 copy), attempting to release (`free`) the
     TLS-returned pointer always refuses (`QCore.ThreadLocalRead.release ... = .refused`),
     discharges no obligation, and never certifies `AnalysisStatus.safe`.
3. **Undeclared TLS getter fail-closed soundness**:
   - Calling an undeclared TLS getter (no contract in force) fails closed to
     `AnalysisStatus.unknown` and blocks `AnalysisStatus.safe` in any enclosing
     caller, regardless of how the caller uses the return value.
4. **Borrowed read and independent local allocation preservation**:
   - A borrowed read (null check, borrowed-only helper call, or returning the
     borrowed pointer without escaping an owned obligation) of a contracted
     retained TLS result certifies `AnalysisStatus.safe` and preserves all
     other bindings and obligations in the caller (`p ≠ d`).
   - A balanced local allocation alongside the TLS getter discharges its own
     obligation and certifies `AnalysisStatus.safe`, while an unbalanced local
     allocation (leak) still fails closed (`AnalysisStatus.unsafe_`).

Corresponds to:
* `crates/qcore-c-gateway/src/thread_local_read.rs` (`decide`, `admitted`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`ResourceReturnMode::None`,
  `thread_local_reads.admits_copy`)
* `crates/qcore-c-gateway/tests/w46_fluent_tls_retained_result.rs`
-/

namespace QCore.W46FluentTlsRetainedResult

open QCore.ThreadLocalRead

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. TLS getter contract and retained-result custody model -/

/-- Contract standing of a raw TLS getter callee. -/
inductive TlsGetterContract where
  /-- No contract in force (undeclared or withdrawn). -/
  | undeclared
  /-- Explicit retained/non-owned contract (`resource_return_none()`):
      returns a pointer aliasing thread-retained storage without transferring
      ownership to the caller. -/
  | retainedNonOwned
  deriving DecidableEq, Repr

/-- Custody disposition of the value returned by a TLS getter call. -/
inductive TlsResultCustody where
  /-- Borrowed view into thread-retained storage (no caller ownership). -/
  | retainedBorrowed
  /-- Unresolved custody from an undeclared TLS getter. -/
  | unresolved
  deriving DecidableEq, Repr

/-- How a caller uses the pointer returned by a TLS getter. -/
inductive TlsResultUse where
  /-- Borrowed read only (null test, passing to a borrowed-only helper). -/
  | borrowedRead
  /-- Returning the borrowed TLS pointer to the caller's caller. -/
  | returnBorrowed
  /-- Attempting to release (`free`) the TLS-returned pointer. -/
  | releaseRetained
  deriving DecidableEq, Repr

/-- Abstract custody disposition produced by a TLS getter call. -/
def resultCustody : TlsGetterContract → TlsResultCustody
  | .undeclared => .unresolved
  | .retainedNonOwned => .retainedBorrowed

/-- Verdict of one TLS getter call and its subsequent use of the returned pointer. -/
def tlsCallStatus (c : TlsGetterContract) (u : TlsResultUse) : AnalysisStatus :=
  match resultCustody c, u with
  | .unresolved, _ => .unknown
  | .retainedBorrowed, .borrowedRead => .safe
  | .retainedBorrowed, .returnBorrowed => .safe
  | .retainedBorrowed, .releaseRetained => .unsafe_

/-- Verdict of an enclosing caller with local custody status `localStatus`
    (e.g. `safe` for a balanced local allocation, `unsafe_` for a leaked local
    allocation) that invokes a TLS getter with contract `c` and use `u`. -/
def callerStatus (localStatus : AnalysisStatus) (c : TlsGetterContract)
    (u : TlsResultUse) : AnalysisStatus :=
  joinStatus localStatus (tlsCallStatus c u)

/-! ## 3. Abstract state transfer for TLS retained-storage results -/

/-- State transfer of a contracted retained/non-owned TLS getter into
    destination `d`: drops any prior binding on `d` (`returnNoneCall st d`),
    creating no new obligation and discharging no existing obligation. -/
def tlsRetainedCallTransfer (st : State) (d : Nat) : State :=
  returnNoneCall st d

/-- A contracted TLS getter drops the destination's binding. -/
theorem tlsRetainedCall_leaves_dest_unbound (st : State) (d : Nat) :
    (tlsRetainedCallTransfer st d).bindings d = none := by
  simp [tlsRetainedCallTransfer, returnNoneCall, unbind]

/-- A contracted TLS getter leaves all other pointer bindings untouched
    (e.g. an independent local allocation `p ≠ d`). -/
theorem tlsRetainedCall_preserves_other_bindings (st : State) (d p : Nat) (h : p ≠ d) :
    (tlsRetainedCallTransfer st d).bindings p = st.bindings p := by
  simp [tlsRetainedCallTransfer, returnNoneCall, unbind, h]

/-- A contracted TLS getter creates or discharges no obligations. -/
theorem tlsRetainedCall_preserves_obligations (st : State) (d : Nat) :
    (tlsRetainedCallTransfer st d).obligations = st.obligations := rfl

/-- Releasing the pointer returned by a contracted TLS getter always refuses
    at the obligation layer (`Outcome.refused`). -/
theorem release_of_tlsRetainedCall_refuses (st : State) (d : Nat) :
    release (tlsRetainedCallTransfer st d) d = .refused := by
  simp [release, tlsRetainedCallTransfer, returnNoneCall, unbind]

/-- Returning the pointer returned by a contracted TLS getter escapes no
    owned obligation (`escapeIfOwned ... = []`). -/
theorem return_of_tlsRetainedCall_escapes_nothing (st : State) (d : Nat) :
    escapeIfOwned (tlsRetainedCallTransfer st d) d = [] := by
  simp [escapeIfOwned, tlsRetainedCallTransfer, returnNoneCall, unbind]

/-- An independent live local allocation `p ≠ d` remains releasable after a
    contracted TLS getter call into `d`. -/
theorem independent_local_alloc_still_discharges (st : State) (d p site : Nat)
    (hne : p ≠ d)
    (hb : st.bindings p = some { targets := [site], unknown := false, mayBeNull := false })
    (hlive : st.obligations site = some true) :
    release (tlsRetainedCallTransfer st d) p = .discharged site := by
  simp [release, tlsRetainedCallTransfer, returnNoneCall, unbind, hne, hb, hlive]

/-- Rule 54 parity: an admitted whole read of a C11 `_Thread_local` pointer
    object into an automatic local `d` yields the exact same state as a
    contracted retained/non-owned TLS getter call (`tlsRetainedCallTransfer`). -/
theorem rule54_body_read_matches_tlsRetainedCall (st : State) (d src : Nat)
    (hsrc : st.bindings src = none) :
    alias true st d src = (tlsRetainedCallTransfer st d, false) := by
  simpa [tlsRetainedCallTransfer] using
    QCore.ThreadLocalRead.the_copy_is_the_return_none_reading st d src hsrc

/-! ## 4. Fail-closed soundness theorems -/

/-- Undeclared TLS getter fails closed to `AnalysisStatus.unknown` for every
    caller use. -/
theorem undeclared_tls_getter_fails_closed (u : TlsResultUse) :
    tlsCallStatus .undeclared u = .unknown := by
  cases u <;> rfl

/-- An undeclared TLS getter prevents any enclosing caller from certifying `safe`. -/
theorem undeclared_tls_getter_caller_never_safe (localStatus : AnalysisStatus)
    (u : TlsResultUse) :
    callerStatus localStatus .undeclared u ≠ .safe := by
  rw [callerStatus, undeclared_tls_getter_fails_closed]
  exact joinStatus_unknown_never_safe localStatus

/-- Releasing a TLS retained-storage result never certifies `safe` (it is
    `unsafe_` under a retained contract, and `unknown` if undeclared). -/
theorem release_of_retained_tls_result_never_safe (c : TlsGetterContract) :
    tlsCallStatus c .releaseRetained ≠ .safe := by
  cases c <;> decide

/-- Under an explicit retained/non-owned contract, releasing the TLS result
    yields `AnalysisStatus.unsafe_`. -/
theorem release_of_retained_tls_result_is_unsafe :
    tlsCallStatus .retainedNonOwned .releaseRetained = .unsafe_ := rfl

/-- Releasing a TLS retained-storage result prevents any enclosing caller
    from certifying `safe`. -/
theorem release_of_retained_tls_caller_never_safe (localStatus : AnalysisStatus)
    (c : TlsGetterContract) :
    callerStatus localStatus c .releaseRetained ≠ .safe := by
  cases c with
  | undeclared =>
      rw [callerStatus, undeclared_tls_getter_fails_closed]
      exact joinStatus_unknown_never_safe localStatus
  | retainedNonOwned =>
      rw [callerStatus, release_of_retained_tls_result_is_unsafe]
      exact joinStatus_unsafe_never_safe localStatus

/-- Borrowed read of a contracted retained TLS result certifies `safe` iff
    the contract is explicitly `retainedNonOwned` (not `undeclared`). -/
theorem borrowed_read_safe_iff_contracted (c : TlsGetterContract) :
    tlsCallStatus c .borrowedRead = .safe ↔ c = .retainedNonOwned := by
  cases c <;> simp [tlsCallStatus, resultCustody]

/-- Returning a contracted retained TLS result certifies `safe` iff the
    contract is explicitly `retainedNonOwned`. -/
theorem return_borrowed_safe_iff_contracted (c : TlsGetterContract) :
    tlsCallStatus c .returnBorrowed = .safe ↔ c = .retainedNonOwned := by
  cases c <;> simp [tlsCallStatus, resultCustody]

/-- A balanced local allocation (`localStatus = .safe`) alongside a contracted
    borrowed read of a TLS getter certifies `safe`. -/
theorem balanced_local_alloc_with_tls_getter_safe :
    callerStatus .safe .retainedNonOwned .borrowedRead = .safe := rfl

/-- A leaked local allocation (`localStatus = .unsafe_`) alongside a contracted
    TLS getter remains `unsafe_` (the TLS getter never masks caller leaks). -/
theorem leaked_local_alloc_with_tls_getter_unsafe (u : TlsResultUse) :
    callerStatus .unsafe_ .retainedNonOwned u = .unsafe_ := by
  cases u <;> rfl

/-- Rule 54 body-level fail-closed soundness: any custody-effectful use of a
    `_Thread_local` copy (such as passing it as a call argument to `free`)
    withholds rule 54 (`admits refs = false`). -/
theorem rule54_copy_call_argument_withholds (refs : List (Subject × Use))
    (h : (Subject.copy, Use.callArgument) ∈ refs) :
    admits refs = false :=
  QCore.ThreadLocalRead.a_use_through_it_withholds refs .copy .callArgument
    (Or.inr (Or.inr (Or.inl rfl))) h

/-- Rule 54 body-level fail-closed soundness: writing to the `_Thread_local`
    object itself withholds rule 54. -/
theorem rule54_object_write_withholds (refs : List (Subject × Use))
    (h : (Subject.object, Use.rebind) ∈ refs) :
    admits refs = false :=
  QCore.ThreadLocalRead.a_write_to_the_object_withholds refs .rebind (Or.inl rfl) h

/-! ## 5. Concrete conformance witness -/

/-- Bundled witness covering the four conformance scenarios of
    `W46-FLUENT-TLS-RETAINED-RESULT`:
    1. Borrowed read of contracted retained TLS getter certifies `safe`.
    2. Releasing the TLS getter result refuses (`unsafe_`, non-`safe`).
    3. Undeclared TLS getter fails closed (`unknown`, non-`safe`).
    4. Balanced local allocation alongside contracted TLS getter certifies
       `safe`, while an unbalanced local allocation remains `unsafe_`. -/
theorem concrete_w46_fluent_tls_retained_result_witness :
    tlsCallStatus .retainedNonOwned .borrowedRead = .safe ∧
    tlsCallStatus .retainedNonOwned .returnBorrowed = .safe ∧
    tlsCallStatus .retainedNonOwned .releaseRetained = .unsafe_ ∧
    tlsCallStatus .undeclared .borrowedRead = .unknown ∧
    callerStatus .safe .retainedNonOwned .borrowedRead = .safe ∧
    callerStatus .unsafe_ .retainedNonOwned .borrowedRead = .unsafe_ ∧
    admits [(.object, .initLocal), (.copy, .return)] = true ∧
    admits [(.object, .initLocal), (.copy, .callArgument)] = false := by
  decide

end QCore.W46FluentTlsRetainedResult
