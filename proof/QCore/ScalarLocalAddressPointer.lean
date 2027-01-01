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

import QCore.ScalarStatementForms
import QCore.VerdictSemigroup

/-!
# Frame-local scalar-address pointer (`T *_vp = &_uva;`) (card SCALAR-FORMS-LOCAL-ADDRESS-POINTER)

Formalizes the admission and lowering implemented by
`crates/qcore-c-gateway/src/scalar_local_address_pointer.rs` and wired into
`typed_access_path.rs`, `legacy_scalar_statement_forms.rs`,
`legacy_classify.rs`, `legacy_scalar_return_value.rs`,
`legacy_condition_routes.rs`, and `legacy_call_argument_access.rs`.

## What is proved

* **Whole-function admission invariant.** A local pointer `vp` is admitted
  only when it has automatic storage, is non-volatile/non-atomic, unshadowed,
  initialized at declaration to `&target` through at most a qualifier-only
  (non-const-stripping) pointer conversion, `target` is an automatic scalar
  local of the same frame (`Destination.scalarObject`), no jump bypasses
  initialization, and every use of `vp` in the function is a direct,
  non-addressed dereference `*vp` (`admit_characterization`).
* **Fail-closed negative controls.** Reassignment, pointer arithmetic,
  subscripting, return/call/store/address-of/`&(*vp)` escapes, `volatile` or
  `_Atomic` qualification, static/file-scope storage, pointer/custody or
  aggregate targets, type-punning/byte-view/`void *`/const-stripping casts,
  jump-bypassed initialization, and shadowed names are all refused
  (`reassigned_refused`, `pointer_arith_refused`, `escape_use_refused`,
  `addr_of_deref_refused`, `volatile_refused`, `non_local_storage_refused`,
  `non_scalar_target_refused`, `bad_cast_refused`, `jump_bypass_refused`,
  `shadowed_refused`).
* **Sound lowering and frame preservation.** The declaration `T *_vp = &_uva;`
  lowers to `Instr.noop` (leaving state, pointer bindings, and owed custody
  unchanged); a store `*_vp = v` lowers to `Instr.forget target` (refining the
  concrete scalar store to `target` with no dereference obligation); a read
  `*_vp` reads `target` with no dereference obligation; every admitted
  sequence preserves pointer bindings and owed custody
  (`decl_is_noop`, `store_through_admitted_refines_forget`,
  `admitted_sequence_preserves_frame`, `owed_custody_preserved`).
* **Never `Safe` on refusal.** A refused declaration or use keeps its
  `Unknown` verdict (`refused_never_safe`).
-/

namespace QCore.ScalarLocalAddressPointer

open QCore.ScalarStatementForms
open QCore.VerdictSemigroup (V fold)

/-- Storage duration of the pointer local itself. -/
inductive LocalStorage where
  | automatic
  | staticOrThread
  | parameter
  deriving DecidableEq, Repr

/-- Pointer conversion applied to `&_uva` at initialization. -/
inductive InitCast where
  | identity
  | qualifierOnly
  | constRemoved
  | volatileOrAtomic
  | typePunning
  | byteView
  | voidPtr
  | other
  deriving DecidableEq, Repr

/-- Every syntactic occurrence of `vp` in the function body. -/
inductive UseKind where
  | directDerefRead
  | directDerefWrite
  | addrOfDeref
  | reassign
  | ptrArith
  | subscript
  | escapeReturn
  | escapeCall
  | escapeStore
  | addrOfPointer
  | castUse
  | compareUse
  deriving DecidableEq, Repr

/-- Summary of a candidate `VarDecl` `T *_vp = &_uva;` and all its uses in
the enclosing function. -/
structure Candidate where
  vpStorage : LocalStorage
  vpVolatileOrAtomic : Bool
  vpShadowed : Bool
  hasInitAddr : Bool
  initCast : InitCast
  targetClass : Destination
  initBypassedByJump : Bool
  uses : List UseKind
  deriving DecidableEq, Repr

/-- Whether an initializer cast preserves the exact unqualified scalar pointee
type without touching `volatile`/`_Atomic` or stripping `const`. -/
def initCastAdmitted : InitCast → Bool
  | .identity | .qualifierOnly => true
  | _ => false

/-- Whether a single occurrence of `vp` is an admitted direct dereference
`*vp` (not `&(*vp)` and not any escaping/mutating/arithmetic use). -/
def useAdmitted : UseKind → Bool
  | .directDerefRead | .directDerefWrite => true
  | _ => false

/-- Whole-function admission predicate matching
`scalar_local_address_pointer::verify_candidate`. -/
def admitted (c : Candidate) : Bool :=
  c.vpStorage == .automatic &&
  !c.vpVolatileOrAtomic &&
  !c.vpShadowed &&
  c.hasInitAddr &&
  initCastAdmitted c.initCast &&
  c.targetClass == .scalarObject &&
  !c.initBypassedByJump &&
  c.uses.all useAdmitted

/-- Lowering of the declaration `T *_vp = &_uva;`. -/
def lowerDecl (c : Candidate) : Option Instr :=
  if admitted c then some .noop else none

/-- Lowering of a direct dereference use of `vp` targeting scalar `target`. -/
def lowerUse (c : Candidate) (target : Nat) (u : UseKind) : Option Instr :=
  if admitted c then
    match u with
    | .directDerefWrite => some (.forget target)
    | .directDerefRead => some .noop
    | _ => none
  else
    none

/-- Whether a lowered instruction imposes a heap pointer-dereference
obligation. -/
def hasDerefObligation : Instr → Bool
  | .write _ _ => true
  | .read bases => !bases.isEmpty
  | .forget _ | .noop => false

/-! ## Admission characterization -/

theorem admit_characterization (c : Candidate) :
    admitted c = true ↔
      c.vpStorage = .automatic ∧
      c.vpVolatileOrAtomic = false ∧
      c.vpShadowed = false ∧
      c.hasInitAddr = true ∧
      initCastAdmitted c.initCast = true ∧
      c.targetClass = .scalarObject ∧
      c.initBypassedByJump = false ∧
      ∀ u ∈ c.uses, useAdmitted u = true := by
  simp [admitted, Bool.and_eq_true, List.all_eq_true, and_assoc]

/-! ## Fail-closed negative controls -/

theorem non_local_storage_refused (c : Candidate) (h : c.vpStorage ≠ .automatic) :
    admitted c = false := by
  cases hs : c.vpStorage <;> simp_all [admitted]

theorem volatile_refused (c : Candidate) (h : c.vpVolatileOrAtomic = true) :
    admitted c = false := by
  simp [admitted, h]

theorem shadowed_refused (c : Candidate) (h : c.vpShadowed = true) :
    admitted c = false := by
  simp [admitted, h]

theorem uninitialized_refused (c : Candidate) (h : c.hasInitAddr = false) :
    admitted c = false := by
  simp [admitted, h]

theorem bad_cast_refused (c : Candidate) (h : initCastAdmitted c.initCast = false) :
    admitted c = false := by
  simp [admitted, h]

theorem non_scalar_target_refused (c : Candidate) (h : c.targetClass ≠ .scalarObject) :
    admitted c = false := by
  cases ht : c.targetClass <;> simp_all [admitted]

theorem jump_bypass_refused (c : Candidate) (h : c.initBypassedByJump = true) :
    admitted c = false := by
  simp [admitted, h]

theorem disallowed_use_refused (c : Candidate) (u : UseKind)
    (hmem : u ∈ c.uses) (hbad : useAdmitted u = false) :
    admitted c = false := by
  cases ha : admitted c with
  | false => rfl
  | true =>
      have hall := (admit_characterization c).mp ha
      have hu := hall.2.2.2.2.2.2.2 u hmem
      rw [hbad] at hu
      cases hu

theorem reassigned_refused (c : Candidate) (h : .reassign ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .reassign h rfl

theorem pointer_arith_refused (c : Candidate) (h : .ptrArith ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .ptrArith h rfl

theorem subscript_refused (c : Candidate) (h : .subscript ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .subscript h rfl

theorem escape_return_refused (c : Candidate) (h : .escapeReturn ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .escapeReturn h rfl

theorem escape_call_refused (c : Candidate) (h : .escapeCall ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .escapeCall h rfl

theorem escape_store_refused (c : Candidate) (h : .escapeStore ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .escapeStore h rfl

theorem addr_of_pointer_refused (c : Candidate) (h : .addrOfPointer ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .addrOfPointer h rfl

theorem addr_of_deref_refused (c : Candidate) (h : .addrOfDeref ∈ c.uses) :
    admitted c = false :=
  disallowed_use_refused c .addrOfDeref h rfl

/-! ## Sound lowering and frame preservation -/

theorem decl_is_noop (c : Candidate) (h : admitted c = true) :
    lowerDecl c = some .noop ∧ hasDerefObligation .noop = false := by
  simp [lowerDecl, h, hasDerefObligation]

theorem store_through_admitted_refines_forget (c : Candidate) (target : Nat)
    (h : admitted c = true) (σ : State) (v : Int) :
    lowerUse c target .directDerefWrite = some (.forget target) ∧
    hasDerefObligation (.forget target) = false ∧
    Run (.forget target) σ { σ with scalars := upd σ.scalars target v } :=
  ⟨by simp [lowerUse, h], rfl, Run.forget target σ v⟩

theorem read_through_admitted_is_noop (c : Candidate) (target : Nat)
    (h : admitted c = true) (σ : State) :
    lowerUse c target .directDerefRead = some .noop ∧
    hasDerefObligation .noop = false ∧
    Run .noop σ σ :=
  ⟨by simp [lowerUse, h], rfl, Run.noop σ⟩

theorem admitted_sequence_preserves_frame {is : List Instr} {σ τ : State}
    (h : Runs is σ τ) :
    τ.bindings = σ.bindings ∧ τ.owed = σ.owed :=
  runs_preserve_frame h

theorem owed_custody_preserved {is : List Instr} {σ τ : State}
    (h : Runs is σ τ) (site : Nat) (hOwed : site ∈ σ.owed) :
    site ∈ τ.owed :=
  an_owned_object_stays_owed h site hOwed

theorem refused_never_safe (rest : List V) :
    fold (V.unknown :: rest) ≠ V.safe :=
  a_declined_statement_is_never_safe rest

end QCore.ScalarLocalAddressPointer
