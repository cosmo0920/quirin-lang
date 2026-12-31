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
Card **K1-FUNCTION-POINTER-ACTUAL-BESIDE-ACCESS**: admitting a custody-free
function-pointer actual (a direct function identifier, `NULL`, or a typed
function-pointer member/chain read) at an explicitly `Borrowed` parameter
position beside checked memory-reading actuals.

A function pointer holds a code address, never a tracked resource custody
identity. When a contracted, non-withheld callee declares a parameter position
`Borrowed`, passing a function-pointer actual beside memory-reading actuals
(`list_init(&x->l, 0, my_free)`, `insert_q(&x->q, item, x->conf->cmp)`,
`rd_kafka_msgq_insert_msgq(&rktp->rktp_msgq, rkmq, rktp->rktp_rkt->rkt_conf.msg_order_cmp)`)
introduces no custody transfer at the function-pointer position while
preserving every root and intermediate-link dereference obligation on both
the memory-reading actuals and any function-pointer member/chain read.

Uncontracted callees, held/withdrawn/withheld callees, custody-taking
parameter positions (`Owned`, `Consumed`, `Released`, `ReleasedIfHeap`, `Out`,
`Stored`, `Removed`), variadic tails, tracked pointer locals, `volatile`/
`_Atomic` function-pointer members, chains beyond the selection bound, and
unguarded/released roots or intermediate links remain strictly refused
fail-closed.

Lexical token extraction and Rust-to-Lean correspondence are premises (trust
boundary 28), not proved here.
-/
namespace QCore.CallbackActualBesideAccess

/-- Contract availability of the callee at the call site. -/
inductive CalleeContract where
  | contracted
  | withheld
  | uncontracted
  deriving DecidableEq

/-- Parameter position mode in the callee's contract. -/
inductive ParamPosition where
  | borrowed
  | variadicTail
  | owned
  | consumed
  | released
  | releasedIfHeap
  | out
  | stored
  | removed
  | beyond
  deriving DecidableEq

/-- Whether a parameter position takes or transfers resource custody. -/
def ParamPosition.isCustody : ParamPosition → Bool
  | .owned => true
  | .consumed => true
  | .released => true
  | .releasedIfHeap => true
  | .out => true
  | .stored => true
  | .removed => true
  | _ => false

/-- Classification of the callback actual expression. -/
inductive ActualKind where
  | directFunctionIdent
  | nullConst
  | functionPointerMember
  | trackedPointerLocal
  | dataPointerMember
  | qualifiedFunctionPointer
  | other
  deriving DecidableEq

/-- Pure admission predicate for a typed function-pointer member/chain actual,
    matching `legacy_call_argument_access::admits_function_pointer_actual`. -/
def admitsFunctionPointerMember
    (callee : CalleeContract)
    (pos : ParamPosition)
    (actual : ActualKind)
    (withinDepth : Bool) : Bool :=
  (callee == .contracted) && (pos == .borrowed) &&
    (actual == .functionPointerMember) && withinDepth

/-- Pure admission predicate for a callback actual beside memory-reading
    actuals (which must themselves have all obligations checked). -/
def admitsCallbackBesideAccess
    (callee : CalleeContract)
    (pos : ParamPosition)
    (actual : ActualKind)
    (withinDepth : Bool)
    (memoryActualsChecked : Bool) : Bool :=
  (callee == .contracted) && (pos == .borrowed) && memoryActualsChecked &&
    match actual with
    | .directFunctionIdent => true
    | .nullConst => true
    | .functionPointerMember => withinDepth
    | .trackedPointerLocal => false
    | .dataPointerMember => false
    | .qualifiedFunctionPointer => false
    | .other => false

/-- Abstract resolution status of a dereferenced root or intermediate link. -/
inductive PointerStatus where
  | liveNonNull
  | mayBeNull
  | released
  | unknownAlias
  deriving DecidableEq

/-- A dereferenced pointer resolves only when it is live and non-null. -/
def pointerResolves : PointerStatus → Bool
  | .liveNonNull => true
  | .mayBeNull => false
  | .released => false
  | .unknownAlias => false

/-- Combined dereference obligation over the root (when dereferenced) and all
    intermediate pointer links of a function-pointer member/chain read. -/
def chainObligationHolds
    (dereferencedRoot : Bool)
    (rootStatus : PointerStatus)
    (linkStatuses : List PointerStatus) : Bool :=
  (!dereferencedRoot || pointerResolves rootStatus) &&
    linkStatuses.all pointerResolves

/-- Reading a function-pointer actual transfers no resource custody and
    leaves the abstract custody state unchanged. -/
def callbackReadTransfer {σ : Type} (s : σ) : σ := s

/-! ### Theorems -/

theorem admits_function_pointer_member_iff
    (callee : CalleeContract) (pos : ParamPosition) (actual : ActualKind) (withinDepth : Bool) :
    admitsFunctionPointerMember callee pos actual withinDepth = true ↔
      callee = .contracted ∧ pos = .borrowed ∧
      actual = .functionPointerMember ∧ withinDepth = true := by
  cases callee <;> cases pos <;> cases actual <;> cases withinDepth <;>
    simp [admitsFunctionPointerMember]

theorem uncontracted_callee_never_admitted
    (pos : ParamPosition) (actual : ActualKind) (d m : Bool) :
    admitsCallbackBesideAccess .uncontracted pos actual d m = false := by
  cases pos <;> cases actual <;> rfl

theorem withheld_callee_never_admitted
    (pos : ParamPosition) (actual : ActualKind) (d m : Bool) :
    admitsCallbackBesideAccess .withheld pos actual d m = false := by
  cases pos <;> cases actual <;> rfl

theorem custody_position_never_admitted
    (callee : CalleeContract) (pos : ParamPosition) (actual : ActualKind) (d m : Bool)
    (h : pos.isCustody = true) :
    admitsCallbackBesideAccess callee pos actual d m = false := by
  cases pos <;> simp [ParamPosition.isCustody] at h <;>
    cases callee <;> cases actual <;> rfl

theorem variadic_tail_never_admitted
    (callee : CalleeContract) (actual : ActualKind) (d m : Bool) :
    admitsCallbackBesideAccess callee .variadicTail actual d m = false := by
  cases callee <;> cases actual <;> rfl

theorem tracked_pointer_local_never_admitted
    (callee : CalleeContract) (pos : ParamPosition) (d m : Bool) :
    admitsCallbackBesideAccess callee pos .trackedPointerLocal d m = false := by
  cases callee <;> cases pos <;> cases m <;> rfl

theorem qualified_function_pointer_never_admitted
    (callee : CalleeContract) (pos : ParamPosition) (d m : Bool) :
    admitsCallbackBesideAccess callee pos .qualifiedFunctionPointer d m = false := by
  cases callee <;> cases pos <;> cases m <;> rfl

theorem depth_exceeded_never_admitted
    (callee : CalleeContract) (pos : ParamPosition) (m : Bool) :
    admitsCallbackBesideAccess callee pos .functionPointerMember false m = false := by
  cases callee <;> cases pos <;> cases m <;> rfl

theorem unchecked_memory_actuals_never_admitted
    (callee : CalleeContract) (pos : ParamPosition) (actual : ActualKind) (d : Bool) :
    admitsCallbackBesideAccess callee pos actual d false = false := by
  cases callee <;> cases pos <;> cases actual <;> rfl

theorem released_root_fails_obligation (links : List PointerStatus) :
    chainObligationHolds true .released links = false := by
  simp [chainObligationHolds, pointerResolves]

theorem nullable_root_fails_obligation (links : List PointerStatus) :
    chainObligationHolds true .mayBeNull links = false := by
  simp [chainObligationHolds, pointerResolves]

theorem unguarded_link_fails_obligation
    (deref : Bool) (root : PointerStatus) (pre post : List PointerStatus) :
    chainObligationHolds deref root (pre ++ .mayBeNull :: post) = false := by
  simp [chainObligationHolds, pointerResolves, List.all_append]

theorem released_link_fails_obligation
    (deref : Bool) (root : PointerStatus) (pre post : List PointerStatus) :
    chainObligationHolds deref root (pre ++ .released :: post) = false := by
  simp [chainObligationHolds, pointerResolves, List.all_append]

theorem live_nonnull_chain_satisfies_obligation
    (deref : Bool) (links : List PointerStatus)
    (h : ∀ s ∈ links, s = .liveNonNull) :
    chainObligationHolds deref .liveNonNull links = true := by
  have hall : links.all pointerResolves = true := by
    rw [List.all_eq_true]
    intro s hs
    rw [h s hs]
    rfl
  cases deref <;> simp [chainObligationHolds, pointerResolves, hall]

theorem callback_read_preserves_custody_state {σ : Type} (s : σ) :
    callbackReadTransfer s = s := rfl

end QCore.CallbackActualBesideAccess
