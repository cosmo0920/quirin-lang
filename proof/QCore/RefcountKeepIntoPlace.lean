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

import QCore.ReferenceCount

/-!
# Reference-count keep into non-plain place conformance boundary
(card REFCOUNT-KEEP-INTO-PLACE, gateway rule 13b)

Formalizes the fail-closed conformance boundary for reference-count `keep`
destinations and operands, corresponding to:

* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`is_plain`,
  `actual_name`, `Parser::reference_operands`, `apply`, `report_exit`)
* `crates/qcore-c-gateway/src/reference_count.rs` (`decide_keep`, `decide_drop`,
  `owed`, `decide_exit`)
* `crates/qcore-c-gateway/src/may_alias.rs` (`place_root`)

Key invariants proved:
1. **Non-plain destination refusal**: storing a refcount `keep` result straight
   into a non-plain place (`owner->item = ref_keep(p);`, `owner.item = ...`,
   `*out = ...`, `arr[0] = ...`, where `place_root(place) ≠ Some(place)`) is
   immediately refused (`Unknown`, never `Safe`) before `decide_keep` runs,
   regardless of the operand or any subsequent `ref_drop`.
2. **Non-plain operand refusal**: calling `ref_keep` on a non-plain-name
   operand (`ref_keep(owner->item)`) produces `actual_name = None`, which maps
   to `Binding.other` and refuses in `QCore.ReferenceCount.decideKeep`
   (`Unknown`, never `Safe`), even when stored into a local and followed by
   `ref_drop(q)`.
3. **Discarded keep without drop**: calling `ref_keep(p);` with discarded
   result and no matching `ref_drop` mints a live family with `owed = 1` and
   reports a leak (`Unsafe`, never `Safe`).
4. **Positive controls**: `void *q = ref_keep(p); ref_drop(q);` (and
   `ref_keep(p); ref_drop(p);`) on an unbound formal `p` mints a family held
   once and discharges it on the matching drop, certifying `Safe`.
5. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   the destination is not a non-plain place, the operand is a plain name, the
   kept reference is dropped, and concrete execution is balanced.
-/

namespace QCore.RefcountKeepIntoPlace

open QCore.ReferenceCount

/-! ## Verdict, destination, operand, and exit classes -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Classification of the assignment destination of a `ref_keep(...)` call,
    matching `legacy_reference_count.rs` (`is_plain` via `may_alias::place_root`). -/
inductive DestinationKind where
  /-- Plain local variable (`void *q = ref_keep(p);`, `is_plain("q") == true`). -/
  | plainLocal
  /-- Discarded return value (`ref_keep(p);`, `destination == None`). -/
  | discarded
  /-- Non-plain place (`owner->item = ref_keep(p);`, `owner.item = ...`,
      `arr[0] = ...`, `*out = ...`, `is_plain(place) == false`). -/
  | nonPlainPlace
  deriving DecidableEq, Repr

/-- Classification of the operand passed to `ref_keep(...)`, matching
    `legacy_reference_count.rs` (`actual_name` and `binding`). -/
inductive OperandKind where
  /-- Plain identifier or pointer cast of one (`p` or `(void *)p`), whose
      abstract state binding is `b`. -/
  | plainName (b : Binding)
  /-- Any other expression (`owner->item`, `&x`, `arr[i]`), for which
      `actual_name` returns `None`. -/
  | nonPlainOperand
  deriving DecidableEq, Repr

/-- Whether the function balances the kept reference with a matching `ref_drop`
    before exit. -/
inductive ExitDisposition where
  | dropped
  | notDropped
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of the keep-and-exit pattern. -/
inductive ConcreteOutcome where
  | balanced
  | leaked
  | untrackedPlaceStore
  | untrackedOperand
  | invalidKeep
  deriving DecidableEq, Repr

/-! ## Gateway decision model -/

/-- Mapping from an operand to its `QCore.ReferenceCount.Binding`, matching
    `operand.name.as_deref().map_or((Binding::Other, None), |name| binding(state, name))`. -/
def operandBinding : OperandKind → Binding
  | .plainName b => b
  | .nonPlainOperand => .other

/-- Decision at the `ref_keep` call site in `legacy_reference_count::apply`. -/
inductive KeepIntoPlaceDecision where
  | mint (bindDest : Bool)
  | add (bindDest : Bool)
  | refuseNonPlainPlace
  | refuseOperand (reason : Reason)
  deriving DecidableEq, Repr

/-- Call-site decision for `ref_keep` matching `legacy_reference_count.rs`:
    non-plain destinations refuse first (`UNDECIDED`), before `decide_keep` is
    consulted on the operand's binding. -/
def decideKeepIntoPlace (dest : DestinationKind) (op : OperandKind) : KeepIntoPlaceDecision :=
  match dest with
  | .nonPlainPlace => .refuseNonPlainPlace
  | .plainLocal =>
      match decideKeep (operandBinding op) with
      | .mint => .mint true
      | .add => .add true
      | .refuse r => .refuseOperand r
  | .discarded =>
      match decideKeep (operandBinding op) with
      | .mint => .mint false
      | .add => .add false
      | .refuse r => .refuseOperand r

/-- Whether `op` is a live, un-handed family with `held = 0` (so adding 1 and
    dropping 1 balances to 0). -/
def isZeroHeld : OperandKind → Bool
  | .plainName (.family (.known 0) false) => true
  | _ => false

/-- Concrete outcome of a single keep-and-exit pattern. -/
def concreteOutcome (dest : DestinationKind) (op : OperandKind)
    (exit : ExitDisposition) : ConcreteOutcome :=
  match dest with
  | .nonPlainPlace => .untrackedPlaceStore
  | .plainLocal | .discarded =>
      match op with
      | .nonPlainOperand => .untrackedOperand
      | .plainName b =>
          match decideKeep b with
          | .refuse _ => .invalidKeep
          | .mint =>
              match exit with
              | .dropped => .balanced
              | .notDropped => .leaked
          | .add =>
              match exit with
              | .dropped => if isZeroHeld (.plainName b) then .balanced else .leaked
              | .notDropped => .leaked

/-- Gateway verdict for a single keep-and-exit pattern, matching
    `legacy_reference_count.rs` (`apply` + `report_exit`) and
    `reference_count.rs` (`decide_keep`, `owed`, `decide_exit`). -/
def gatewayVerdict (dest : DestinationKind) (op : OperandKind)
    (exit : ExitDisposition) : Verdict :=
  match decideKeepIntoPlace dest op with
  | .refuseNonPlainPlace => .unknown
  | .refuseOperand _ => .unknown
  | .mint _ =>
      match exit with
      | .dropped => .safe
      | .notDropped => .unsafe_
  | .add _ =>
      match exit with
      | .dropped => if isZeroHeld op then .safe else .unsafe_
      | .notDropped => .unsafe_

/-! ## Negative fail-closed control theorems -/

/-- Storing a `ref_keep` result straight into a non-plain place
    (`owner->item = ref_keep(p);`) always refuses at the call site and stays
    `Unknown` (never `Safe`), regardless of the operand or any subsequent drop. -/
theorem keep_into_non_plain_place_always_refused
    (op : OperandKind) (exit : ExitDisposition) :
    decideKeepIntoPlace .nonPlainPlace op = .refuseNonPlainPlace ∧
      gatewayVerdict .nonPlainPlace op exit = .unknown ∧
      gatewayVerdict .nonPlainPlace op exit ≠ .safe := by
  simp [decideKeepIntoPlace, gatewayVerdict]

/-- Calling `ref_keep` on a non-plain-name operand (`ref_keep(owner->item)`)
    maps to `Binding.other`, which `QCore.ReferenceCount.decideKeep` refuses
    with `Reason.undecided`. -/
theorem non_plain_operand_maps_to_other_and_refuses :
    operandBinding .nonPlainOperand = .other ∧
      decideKeep (operandBinding .nonPlainOperand) = .refuse .undecided := by
  decide

/-- Calling `ref_keep` on a non-plain-name operand (`void *q = ref_keep(owner->item);
    ref_drop(q);` or any destination/exit) always stays `Unknown` (never `Safe`). -/
theorem keep_of_non_plain_operand_always_refused
    (dest : DestinationKind) (exit : ExitDisposition) :
    gatewayVerdict dest .nonPlainOperand exit = .unknown ∧
      gatewayVerdict dest .nonPlainOperand exit ≠ .safe := by
  cases dest <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep]

/-- Calling `ref_keep(p);` with a discarded result and no matching `ref_drop`
    leaks in concrete execution and reports `Unsafe` (never `Safe`). -/
theorem discarded_keep_without_drop_is_not_safe :
    concreteOutcome .discarded (.plainName .unbound) .notDropped = .leaked ∧
      gatewayVerdict .discarded (.plainName .unbound) .notDropped = .unsafe_ ∧
      gatewayVerdict .discarded (.plainName .unbound) .notDropped ≠ .safe := by
  decide

/-- Storing `ref_keep(p)` into a plain local `q` without dropping it leaks in
    concrete execution and reports `Unsafe` (never `Safe`). -/
theorem keep_into_plain_local_without_drop_is_not_safe :
    concreteOutcome .plainLocal (.plainName .unbound) .notDropped = .leaked ∧
      gatewayVerdict .plainLocal (.plainName .unbound) .notDropped = .unsafe_ ∧
      gatewayVerdict .plainLocal (.plainName .unbound) .notDropped ≠ .safe := by
  decide

/-- Any keep on an already-invalidated, freed, handed-off, or undecided
    plain-name binding stays `Unknown` (never `Safe`). -/
theorem keep_of_invalid_or_undecided_binding_is_refused
    (dest : DestinationKind) (b : Binding) (exit : ExitDisposition)
    (h : ∃ r, decideKeep b = .refuse r) :
    gatewayVerdict dest (.plainName b) exit = .unknown ∧
      gatewayVerdict dest (.plainName b) exit ≠ .safe := by
  rcases h with ⟨r, hr⟩
  cases dest <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, hr]

/-! ## Positive control theorems -/

/-- Positive control: `void *q = ref_keep(p); ref_drop(q);` on an unbound
    formal `void *p` mints a family held once, binds `q`, discharges it on the
    drop, executes cleanly (`balanced`), and certifies `Safe`. -/
theorem keep_into_plain_local_balanced_with_drop_is_safe :
    decideKeepIntoPlace .plainLocal (.plainName .unbound) = .mint true ∧
      concreteOutcome .plainLocal (.plainName .unbound) .dropped = .balanced ∧
      gatewayVerdict .plainLocal (.plainName .unbound) .dropped = .safe := by
  decide

/-- Positive control: `ref_keep(p); ref_drop(p);` (discarded result, balanced
    through the operand name) executes cleanly (`balanced`) and certifies `Safe`. -/
theorem discarded_keep_balanced_by_operand_drop_is_safe :
    decideKeepIntoPlace .discarded (.plainName .unbound) = .mint false ∧
      concreteOutcome .discarded (.plainName .unbound) .dropped = .balanced ∧
      gatewayVerdict .discarded (.plainName .unbound) .dropped = .safe := by
  decide

/-! ## Master fail-closed soundness -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
    the destination is not a non-plain place, the operand is not a non-plain
    expression, the kept reference is dropped, and concrete execution is
    `balanced`. -/
theorem soundness_fail_closed
    (dest : DestinationKind) (op : OperandKind) (exit : ExitDisposition)
    (hsafe : gatewayVerdict dest op exit = .safe) :
    dest ≠ .nonPlainPlace ∧
      op ≠ .nonPlainOperand ∧
      exit = .dropped ∧
      concreteOutcome dest op exit = .balanced := by
  cases dest with
  | nonPlainPlace =>
      simp [gatewayVerdict, decideKeepIntoPlace] at hsafe
  | plainLocal =>
      cases op with
      | nonPlainOperand =>
          simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
      | plainName b =>
          cases b with
          | unbound =>
              cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, concreteOutcome] at hsafe ⊢
          | family held handed =>
              cases held with
              | known n =>
                  cases handed with
                  | true =>
                      simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
                  | false =>
                      cases n with
                      | zero =>
                          cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, concreteOutcome, isZeroHeld] at hsafe ⊢
                      | succ m =>
                          cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, isZeroHeld] at hsafe
              | undecided =>
                  simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | invalid =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | freed =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | other =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
  | discarded =>
      cases op with
      | nonPlainOperand =>
          simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
      | plainName b =>
          cases b with
          | unbound =>
              cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, concreteOutcome] at hsafe ⊢
          | family held handed =>
              cases held with
              | known n =>
                  cases handed with
                  | true =>
                      simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
                  | false =>
                      cases n with
                      | zero =>
                          cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, concreteOutcome, isZeroHeld] at hsafe ⊢
                      | succ m =>
                          cases exit <;> simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep, isZeroHeld] at hsafe
              | undecided =>
                  simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | invalid =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | freed =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe
          | other =>
              simp [gatewayVerdict, decideKeepIntoPlace, operandBinding, decideKeep] at hsafe

/-- Corollary: no concrete leak can ever be certified `Safe`. -/
theorem leak_is_never_safe
    (dest : DestinationKind) (op : OperandKind) (exit : ExitDisposition)
    (hleak : concreteOutcome dest op exit = .leaked) :
    gatewayVerdict dest op exit ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, hbal⟩ := soundness_fail_closed dest op exit hsafe
  rw [hleak] at hbal
  cases hbal

/-- Corollary: no untracked non-plain place store can ever be certified `Safe`. -/
theorem untracked_place_store_is_never_safe
    (dest : DestinationKind) (op : OperandKind) (exit : ExitDisposition)
    (hplace : concreteOutcome dest op exit = .untrackedPlaceStore) :
    gatewayVerdict dest op exit ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, hbal⟩ := soundness_fail_closed dest op exit hsafe
  rw [hplace] at hbal
  cases hbal

/-- Corollary: no untracked non-plain operand keep can ever be certified `Safe`. -/
theorem untracked_operand_is_never_safe
    (dest : DestinationKind) (op : OperandKind) (exit : ExitDisposition)
    (hop : concreteOutcome dest op exit = .untrackedOperand) :
    gatewayVerdict dest op exit ≠ .safe := by
  intro hsafe
  have ⟨_, _, _, hbal⟩ := soundness_fail_closed dest op exit hsafe
  rw [hop] at hbal
  cases hbal

end QCore.RefcountKeepIntoPlace
