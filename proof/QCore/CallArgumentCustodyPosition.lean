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

import QCore.CallArgumentAccess

/-!
# Indirect actuals at custody-taking positions stay refused by design
(card W44-CALL-ARGUMENT-CUSTODY-POSITION)

The abstract boundary implemented by `crates/qcore-c-gateway/src/legacy_call_argument_access.rs`
(`Position`, `Position::of`, `Position::admits`, `candidate_arguments`) and
`crates/qcore-c-gateway/src/call_instantiation.rs` (`custody_taking`, `substitute`).

A read through an indirection handed to a custody-taking parameter position
(`Owned`, `Consumed`, `Released`, `Out`, `Stored`, `Removed`, plus the
origin-dispatched `ReleasedIfHeap`) would give the callee custody of an object
the projection cannot name (`free(p->buf)`, `consume(a[i])`, `store(c, p->item)`,
`produce(p->slot)`). The call-argument access widening therefore refuses every
indirect actual form — member reads (`p->buf`, `s.buf`), chain reads
(`p->next->buf`), derefs (`*pp`), subscripts (`arr[i]`), and member addresses
(`&p->sub`, `&arr[i]`) — at every custody-taking position, and admits them only
at declared `Borrowed` positions or declared variadic data tails.

Similarly, `call_instantiation::substitute` refuses every indirect place (and
every address of a place) at every custody-taking formal, including `Out`
(where only `&directName` is a sanctioned slot).

## What this is not

A model of the **position boundary**, complementary to `QCore.CallArgumentAccess`
and `QCore.CallInstantiation`. Dedicated routes that explicitly model a
structured place effect (member release under rule 1 / rule 5k / rule 38j,
declared descriptor-cell close under rule 38d, field-link / collection routes)
are modelled in their own modules; this module proves the fail-closed boundary
of the general call-argument access widening and call instantiation. Faithful
C token/type extraction and Rust-Lean correspondence are review premises
(trust boundary 28).
-/

namespace QCore.CallArgumentCustodyPosition

/-! ## Parameter modes, positions, and indirect actual forms -/

/-- Every parameter mode of `ResourceParameterMode` in `qcore-schemas`. -/
inductive ParameterMode where
  | borrowed
  | owned
  | consumed
  | released
  | releasedIfHeap
  | out
  | stored
  | removed
  deriving DecidableEq, Repr

/-- The six core custody-taking parameter modes named by
`W44-CALL-ARGUMENT-CUSTODY-POSITION`. -/
def coreCustodyModes : List ParameterMode :=
  [.owned, .consumed, .released, .out, .stored, .removed]

/-- All non-`Borrowed` parameter modes (the six core custody modes plus
`ReleasedIfHeap`). -/
def allCustodyModes : List ParameterMode :=
  [.owned, .consumed, .released, .releasedIfHeap, .out, .stored, .removed]

/-- `call_instantiation::custody_taking`: every mode other than `Borrowed`
takes custody or writes a custody slot. -/
def ParameterMode.takesCustody : ParameterMode → Bool
  | .borrowed => false
  | _ => true

/-- Where an actual sits relative to the callee's contract in force
(`legacy_call_argument_access::Position`). -/
inductive ArgumentPosition where
  | declared (mode : ParameterMode)
  | variadicTail
  | beyond
  | uncontracted
  deriving DecidableEq, Repr

/-- Bridge to `QCore.CallArgumentAccess.Position`. -/
def ArgumentPosition.toAccessPosition : ArgumentPosition → QCore.CallArgumentAccess.Position
  | .declared .borrowed => .borrowed
  | .declared .owned => .owned
  | .declared .consumed => .consumed
  | .declared .released => .released
  | .declared .releasedIfHeap => .released
  | .declared .out => .out
  | .declared .stored => .stored
  | .declared .removed => .removed
  | .variadicTail => .tail
  | .beyond => .beyond
  | .uncontracted => .uncontracted

/-- Whether an argument position is eligible for indirect-actual read widening
(`Position::admits`). -/
def ArgumentPosition.eligible : ArgumentPosition → Bool
  | .declared .borrowed => true
  | .variadicTail => true
  | _ => false

/-- The five indirect actual forms governed by the call-argument access gate. -/
inductive IndirectActualForm where
  /-- `p->buf` or `s.buf`. -/
  | memberRead
  /-- `p->next->buf` or `p->next.buf`. -/
  | chainRead
  /-- `*pp`. -/
  | deref
  /-- `arr[i]`. -/
  | subscript
  /-- `&p->sub`, `&s.sub`, or `&arr[i]`. -/
  | memberAddress
  deriving DecidableEq, Repr

/-- All five indirect actual forms. -/
def allIndirectForms : List IndirectActualForm :=
  [.memberRead, .chainRead, .deref, .subscript, .memberAddress]

/-! ## Decision of the call-argument access boundary -/

/-- Outcome of the call-argument access position boundary for an indirect actual. -/
inductive Decision where
  | admit
  | refuseCustody (mode : ParameterMode)
  | refuseBeyond
  | refuseUncontracted
  deriving DecidableEq, Repr

def Decision.isAdmitted : Decision → Bool
  | .admit => true
  | _ => false

/-- The position-boundary decision for any indirect actual form. -/
def decideIndirectActual (pos : ArgumentPosition) (_form : IndirectActualForm) : Decision :=
  match pos with
  | .declared .borrowed => .admit
  | .variadicTail => .admit
  | .declared m => .refuseCustody m
  | .beyond => .refuseBeyond
  | .uncontracted => .refuseUncontracted

/-! ## Per-mode refusal theorems (all 6 custody modes + `releasedIfHeap`) -/

theorem owned_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .owned) f = .refuseCustody .owned ∧
      (decideIndirectActual (.declared .owned) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem consumed_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .consumed) f = .refuseCustody .consumed ∧
      (decideIndirectActual (.declared .consumed) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem released_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .released) f = .refuseCustody .released ∧
      (decideIndirectActual (.declared .released) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem released_if_heap_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .releasedIfHeap) f = .refuseCustody .releasedIfHeap ∧
      (decideIndirectActual (.declared .releasedIfHeap) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem out_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .out) f = .refuseCustody .out ∧
      (decideIndirectActual (.declared .out) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem stored_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .stored) f = .refuseCustody .stored ∧
      (decideIndirectActual (.declared .stored) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

theorem removed_refuses_every_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual (.declared .removed) f = .refuseCustody .removed ∧
      (decideIndirectActual (.declared .removed) f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

/-! ## General boundary theorems -/

/-- Every custody-taking parameter mode refuses every indirect actual form. -/
theorem every_custody_mode_refuses_every_indirect_actual
    (m : ParameterMode) (f : IndirectActualForm) (h : m.takesCustody = true) :
    decideIndirectActual (.declared m) f = .refuseCustody m ∧
      (decideIndirectActual (.declared m) f).isAdmitted = false := by
  cases m <;> simp_all [ParameterMode.takesCustody, decideIndirectActual, Decision.isAdmitted]

/-- Every custody-taking mode refuses all five indirect actual forms explicitly. -/
theorem custody_mode_refuses_all_five_indirect_forms
    (m : ParameterMode) (h : m.takesCustody = true) :
    (decideIndirectActual (.declared m) .memberRead).isAdmitted = false ∧
      (decideIndirectActual (.declared m) .chainRead).isAdmitted = false ∧
      (decideIndirectActual (.declared m) .deref).isAdmitted = false ∧
      (decideIndirectActual (.declared m) .subscript).isAdmitted = false ∧
      (decideIndirectActual (.declared m) .memberAddress).isAdmitted = false := by
  cases m <;> simp_all [ParameterMode.takesCustody, decideIndirectActual, Decision.isAdmitted]

/-- Only `Borrowed` or declared variadic-tail positions are eligible for
indirect actuals. -/
theorem only_borrowed_or_variadic_tail_admits_indirect_actual
    (pos : ArgumentPosition) (f : IndirectActualForm) :
    (decideIndirectActual pos f).isAdmitted = true ↔
      (pos = .declared .borrowed ∨ pos = .variadicTail) := by
  cases pos with
  | declared m =>
    cases m <;> simp [decideIndirectActual, Decision.isAdmitted]
  | variadicTail =>
    simp [decideIndirectActual, Decision.isAdmitted]
  | beyond =>
    simp [decideIndirectActual, Decision.isAdmitted]
  | uncontracted =>
    simp [decideIndirectActual, Decision.isAdmitted]

/-- `ArgumentPosition.eligible` agrees with `decideIndirectActual` and with
`QCore.CallArgumentAccess.Position.admits`. -/
theorem eligibility_agrees_with_call_argument_access
    (pos : ArgumentPosition) (f : IndirectActualForm) :
    (decideIndirectActual pos f).isAdmitted = pos.eligible ∧
      pos.eligible = pos.toAccessPosition.admits := by
  cases pos with
  | declared m =>
    cases m <;> simp [decideIndirectActual, Decision.isAdmitted, ArgumentPosition.eligible,
      ArgumentPosition.toAccessPosition, QCore.CallArgumentAccess.Position.admits]
  | variadicTail =>
    simp [decideIndirectActual, Decision.isAdmitted, ArgumentPosition.eligible,
      ArgumentPosition.toAccessPosition, QCore.CallArgumentAccess.Position.admits]
  | beyond =>
    simp [decideIndirectActual, Decision.isAdmitted, ArgumentPosition.eligible,
      ArgumentPosition.toAccessPosition, QCore.CallArgumentAccess.Position.admits]
  | uncontracted =>
    simp [decideIndirectActual, Decision.isAdmitted, ArgumentPosition.eligible,
      ArgumentPosition.toAccessPosition, QCore.CallArgumentAccess.Position.admits]

/-- Positions beyond the parameter list (without a variadic tail) and
uncontracted callees refuse every indirect actual. -/
theorem beyond_and_uncontracted_refuse_indirect_actual (f : IndirectActualForm) :
    decideIndirectActual .beyond f = .refuseBeyond ∧
      decideIndirectActual .uncontracted f = .refuseUncontracted ∧
      (decideIndirectActual .beyond f).isAdmitted = false ∧
      (decideIndirectActual .uncontracted f).isAdmitted = false := by
  cases f <;> simp [decideIndirectActual, Decision.isAdmitted]

/-- Positive controls: `Borrowed` and declared variadic-tail positions are
eligible for every indirect actual form. -/
theorem borrowed_and_variadic_tail_are_eligible (f : IndirectActualForm) :
    decideIndirectActual (.declared .borrowed) f = .admit ∧
      decideIndirectActual .variadicTail f = .admit := by
  cases f <;> simp [decideIndirectActual]

/-! ## Parity with `call_instantiation::substitute` -/

/-- `call_instantiation::substitute`'s decision for an indirect actual at a
declared formal: every indirect form (whether a place or an address of a place)
is refused at every custody-taking formal, including `Out`. Only a `Borrowed`
formal may observe a place; `&p->f` (address of a place) is refused at `read_actual`
in `call_instantiation` (CG11) and admitted only via the `Borrowed` member-address
route in `legacy_call_argument_access`. -/
def instantiationAdmitsIndirect (m : ParameterMode) (f : IndirectActualForm) : Bool :=
  match m, f with
  | .borrowed, .memberAddress => false
  | .borrowed, _ => true
  | _, _ => false

theorem instantiation_refuses_indirect_at_every_custody_mode
    (m : ParameterMode) (f : IndirectActualForm) (h : m.takesCustody = true) :
    instantiationAdmitsIndirect m f = false := by
  cases m <;> cases f <;> simp_all [ParameterMode.takesCustody, instantiationAdmitsIndirect]

theorem instantiation_is_contained_in_position_eligibility
    (m : ParameterMode) (f : IndirectActualForm)
    (h : instantiationAdmitsIndirect m f = true) :
    (decideIndirectActual (.declared m) f).isAdmitted = true := by
  cases m <;> cases f <;> simp_all [instantiationAdmitsIndirect, decideIndirectActual,
    Decision.isAdmitted]

/-! ## Exhaustive finite-table verification (non-vacuity) -/

/-- Every pair in `coreCustodyModes × allIndirectForms` is refused. -/
theorem all_core_custody_pairs_refused :
    coreCustodyModes.all (fun m =>
      allIndirectForms.all (fun f => !(decideIndirectActual (.declared m) f).isAdmitted)) = true := by
  decide

/-- Every pair in `allCustodyModes × allIndirectForms` is refused by both the
call-argument access boundary and `call_instantiation`. -/
theorem all_custody_pairs_refused_by_both_routes :
    allCustodyModes.all (fun m =>
      allIndirectForms.all (fun f =>
        !(decideIndirectActual (.declared m) f).isAdmitted &&
          !instantiationAdmitsIndirect m f)) = true := by
  decide

/-- Positive control: `Borrowed` and `variadicTail` admit all five indirect forms. -/
theorem borrowed_and_tail_admit_all_five_forms :
    allIndirectForms.all (fun f =>
      (decideIndirectActual (.declared .borrowed) f).isAdmitted &&
        (decideIndirectActual .variadicTail f).isAdmitted) = true := by
  decide

end QCore.CallArgumentCustodyPosition
