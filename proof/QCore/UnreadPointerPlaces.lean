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

import QCore.PointerStore
import QCore.TypedPlace

/-!
# Unread pointer-place boundary
(card CG11-UNREAD-POINTER-PLACES, gateway rule 10v / 10t)

Formalizes the fail-closed destination-place boundary implemented in
`crates/qcore-c-gateway/src/pointer_store.rs` (`admitted_destination`,
`read_store`) and `crates/qcore-c-gateway/src/typed_place.rs` (`read_place`,
`decide`).

A pointer-valued store `P = V` is admitted by rule 10v only when the
destination place `P` is read by CG10's place grammar, selects a record member
(`->` or `.`), and is neither an `ElementPlace` nor an `Array` root:

1. **Out-parameter dereference without contract** (`*pp = 0;` or
   `*pp = q_alloc();` on `void **pp`): `steps = [.derefPointer]` selects no
   record member (`hasMember = false`), so `admittedDestination` refuses.
2. **Pointer-array element write through a formal** (`arr[i] = 0;` on
   `void **arr`): `steps = [.indexPointer]` selects no record member
   (`hasMember = false`), so `admittedDestination` refuses.
3. **Double-dereference pointer store** (`**ppp = 0;` on `void ***ppp`):
   `steps = [.derefPointer, .derefPointer]` selects no record member and
   yields `TypedPlace.Decision.elementPlace`, so `admittedDestination` refuses.
4. **Pointer-arithmetic destination** (`*(pp + 1) = 0;` on `void **pp`):
   the `BinaryOperator` base is unlisted in CG10's `read_place` (`Form.other`),
   so `readPlace` returns `none` and `readAndAdmitDestination` refuses.

Positive control:
* A **single-hop formal struct pointer store** (`s->p = 0;` on an untracked
  formal `struct S *s`) has `root = .pointer`, `steps = [.arrow]`
  (`hasMember = true`, `decidePlace = .rootOnly`), and with neutral value
  `.null` on an untracked owner certifies `Safe` while preserving live
  obligations and field links.
-/

namespace QCore.UnreadPointerPlaces

open QCore.TypedPlace (RootKind Step Form readPlace decidePlace)
open QCore.PointerStore (Value OwnerClass Decision decideStore store overwrite oldValueFree Facts)

/-! ## Destination-place admission (`pointer_store::admitted_destination`) -/

/-- Whether a step list selects at least one record member (`->` or `.`). -/
def hasMemberStep (steps : List Step) : Bool :=
  steps.any (fun s => s == .arrow || s == .dot)

/-- `admitted_destination` in `crates/qcore-c-gateway/src/pointer_store.rs`. -/
def admittedDestination (root : RootKind) (steps : List Step) : Bool :=
  if !hasMemberStep steps then
    false
  else
    match root with
    | .pointer =>
      let d := decidePlace .pointer steps
      d != .elementPlace && d != .noRootHop
    | .record => steps.all (fun s => !s.hop)
    | .array => false

/-- Full destination check: CG10 `readPlace` followed by `admittedDestination`. -/
def readAndAdmitDestination (root : RootKind) (forms : List Form) : Bool :=
  match readPlace forms with
  | some steps => admittedDestination root steps
  | none => false

/-! ## Verdict model -/

/-- Four-value-compatible gateway verdict for a pointer-store obligation. -/
inductive StoreVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- The four unread pointer-place refusal classes plus the admitted single-hop
formal struct member store. -/
inductive PlaceCase where
  /-- (1) Out-parameter dereference without contract (`*pp = 0` / `*pp = q_alloc()`). -/
  | outParamDeref
  /-- (2) Pointer-array element write through a formal (`arr[i] = 0` on `void **arr`). -/
  | formalPointerArraySubscript
  /-- (3) Double-dereference pointer store (`**ppp = 0` on `void ***ppp`). -/
  | doubleDeref
  /-- (4) Pointer-arithmetic destination (`*(pp + 1) = 0` on `void **pp`). -/
  | pointerArithmeticDest
  /-- Positive control: single-hop formal struct pointer store (`s->p = 0`). -/
  | formalStructMember
  deriving DecidableEq, Repr

/-- Root kind of each `PlaceCase`. -/
def rootOf : PlaceCase → RootKind
  | .outParamDeref => .pointer
  | .formalPointerArraySubscript => .pointer
  | .doubleDeref => .pointer
  | .pointerArithmeticDest => .pointer
  | .formalStructMember => .pointer

/-- CG10 form sequence for each `PlaceCase`. -/
def formsOf : PlaceCase → List Form
  | .outParamDeref => [.step .derefPointer]
  | .formalPointerArraySubscript => [.step .indexPointer]
  | .doubleDeref => [.step .derefPointer, .step .derefPointer]
  | .pointerArithmeticDest => [.other]
  | .formalStructMember => [.step .arrow]

/-- Whether a `PlaceCase` is one of the four unread refusal classes. -/
def isUnreadPlace : PlaceCase → Bool
  | .formalStructMember => false
  | _ => true

/-- Gateway verdict for a pointer store with destination `pc`, value `v`,
identity flag `carries`, and owner class `o`. -/
def decidePlaceStore (pc : PlaceCase) (v : Value) (carries : Bool) (o : OwnerClass) :
    StoreVerdict :=
  if readAndAdmitDestination (rootOf pc) (formsOf pc) && decideStore v carries o == .admit then
    .safe
  else
    .unknown

/-! ## General structural refusal theorems -/

theorem no_member_step_refuses (root : RootKind) (steps : List Step)
    (h : hasMemberStep steps = false) :
    admittedDestination root steps = false := by
  simp [admittedDestination, h]

theorem unlisted_form_refuses (root : RootKind) (forms : List Form)
    (h : Form.other ∈ forms) :
    readAndAdmitDestination root forms = false := by
  simp [readAndAdmitDestination, TypedPlace.every_unlisted_form_refuses forms h]

theorem array_root_refuses (steps : List Step) :
    admittedDestination .array steps = false := by
  unfold admittedDestination
  cases hasMemberStep steps <;> rfl

theorem element_place_refuses (steps : List Step)
    (h : decidePlace .pointer steps = .elementPlace) :
    admittedDestination .pointer steps = false := by
  unfold admittedDestination
  cases hasMemberStep steps <;> simp [h]

/-! ## Case (1): Out-parameter dereference without contract (`*pp = 0` / `*pp = q_alloc()`) -/

theorem out_param_deref_refuses (v : Value) (carries : Bool) (o : OwnerClass) :
    readAndAdmitDestination (rootOf .outParamDeref) (formsOf .outParamDeref) = false ∧
      decidePlaceStore .outParamDeref v carries o = .unknown := by
  have hread : readAndAdmitDestination (rootOf .outParamDeref) (formsOf .outParamDeref) = false := by
    decide
  exact ⟨hread, by simp [decidePlaceStore, hread]⟩

/-! ## Case (2): Pointer-array element write through a formal (`arr[i] = 0`) -/

theorem formal_pointer_array_subscript_refuses (v : Value) (carries : Bool) (o : OwnerClass) :
    readAndAdmitDestination (rootOf .formalPointerArraySubscript)
      (formsOf .formalPointerArraySubscript) = false ∧
      decidePlaceStore .formalPointerArraySubscript v carries o = .unknown := by
  have hread :
      readAndAdmitDestination (rootOf .formalPointerArraySubscript)
        (formsOf .formalPointerArraySubscript) = false := by
    decide
  exact ⟨hread, by simp [decidePlaceStore, hread]⟩

/-! ## Case (3): Double-dereference pointer store (`**ppp = 0`) -/

theorem double_deref_is_element_place :
    decidePlace .pointer [.derefPointer, .derefPointer] = .elementPlace := by
  decide

theorem double_deref_refuses (v : Value) (carries : Bool) (o : OwnerClass) :
    readAndAdmitDestination (rootOf .doubleDeref) (formsOf .doubleDeref) = false ∧
      decidePlaceStore .doubleDeref v carries o = .unknown := by
  have hread : readAndAdmitDestination (rootOf .doubleDeref) (formsOf .doubleDeref) = false := by
    decide
  exact ⟨hread, by simp [decidePlaceStore, hread]⟩

/-! ## Case (4): Pointer-arithmetic destination (`*(pp + 1) = 0`) -/

theorem pointer_arithmetic_dest_refuses (v : Value) (carries : Bool) (o : OwnerClass) :
    readPlace (formsOf .pointerArithmeticDest) = none ∧
      readAndAdmitDestination (rootOf .pointerArithmeticDest)
        (formsOf .pointerArithmeticDest) = false ∧
      decidePlaceStore .pointerArithmeticDest v carries o = .unknown := by
  have hplace : readPlace (formsOf .pointerArithmeticDest) = none := by decide
  have hread :
      readAndAdmitDestination (rootOf .pointerArithmeticDest)
        (formsOf .pointerArithmeticDest) = false := by
    simp [readAndAdmitDestination, hplace]
  exact ⟨hplace, hread, by simp [decidePlaceStore, hread]⟩

/-! ## Unified 4-class fail-closed refusal theorem -/

theorem all_four_unread_place_classes_never_safe
    (pc : PlaceCase) (v : Value) (carries : Bool) (o : OwnerClass)
    (hunread : isUnreadPlace pc = true) :
    readAndAdmitDestination (rootOf pc) (formsOf pc) = false ∧
      decidePlaceStore pc v carries o ≠ .safe := by
  cases pc with
  | outParamDeref =>
    have h := out_param_deref_refuses v carries o
    exact ⟨h.1, by simp [h.2]⟩
  | formalPointerArraySubscript =>
    have h := formal_pointer_array_subscript_refuses v carries o
    exact ⟨h.1, by simp [h.2]⟩
  | doubleDeref =>
    have h := double_deref_refuses v carries o
    exact ⟨h.1, by simp [h.2]⟩
  | pointerArithmeticDest =>
    have h := pointer_arithmetic_dest_refuses v carries o
    exact ⟨h.2.1, by simp [h.2.2]⟩
  | formalStructMember =>
    simp [isUnreadPlace] at hunread

/-! ## Positive control: single-hop formal struct pointer store (`s->p = 0`) -/

theorem formal_struct_member_admits (f : Facts) (hold : oldValueFree f = true) :
    readAndAdmitDestination (rootOf .formalStructMember) (formsOf .formalStructMember) = true ∧
      decidePlaceStore .formalStructMember .null false .untracked = .safe ∧
      store f .null false .untracked = some (overwrite f) := by
  have hread :
      readAndAdmitDestination (rootOf .formalStructMember)
        (formsOf .formalStructMember) = true := by
    decide
  refine ⟨hread, ?_, ?_⟩
  · simp [decidePlaceStore, hread, decideStore, Value.neutral]
  · simp [store, decideStore, Value.neutral, hold]

theorem formal_struct_member_preserves_frame (f g : Facts)
    (h : store f .null false .untracked = some g) :
    g.live = f.live ∧ g.links = f.links := by
  have hf := PointerStore.frame_preserved f g .null false .untracked h
  exact ⟨hf.1, hf.2.1⟩

/-! ## Function-level verdict composition (sticky fail-closed join) -/

/-- Join of two verdicts: `safe < unknown < unsafe_`. -/
def joinVerdict : StoreVerdict → StoreVerdict → StoreVerdict
  | .safe, v => v
  | .unknown, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | .unsafe_, _ => .unsafe_

/-- Function verdict across a list of `(PlaceCase, Value, carries, OwnerClass)` stores. -/
def functionVerdict (stores : List (PlaceCase × Value × Bool × OwnerClass)) : StoreVerdict :=
  stores.foldl
    (fun acc (pc, v, carries, o) => joinVerdict acc (decidePlaceStore pc v carries o))
    .safe

theorem joinVerdict_non_safe_left (a b : StoreVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : StoreVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : StoreVerdict)
    (xs : List (PlaceCase × Value × Bool × OwnerClass)) (h : acc ≠ .safe) :
    xs.foldl
      (fun a (pc, v, carries, o) => joinVerdict a (decidePlaceStore pc v carries o))
      acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
    simp only [List.foldl_cons]
    exact ih (joinVerdict acc (decidePlaceStore x.1 x.2.1 x.2.2.1 x.2.2.2))
      (joinVerdict_non_safe_left acc _ h)

/-- If any pointer store in a function targets an unread pointer place, the
function verdict is never `Safe`. -/
theorem functionVerdict_refuses_on_any_unread_place
    (xs : List (PlaceCase × Value × Bool × OwnerClass))
    (pc : PlaceCase) (v : Value) (carries : Bool) (o : OwnerClass)
    (hmem : (pc, v, carries, o) ∈ xs) (hunread : isUnreadPlace pc = true) :
    functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  suffices ∀ acc,
      xs.foldl
        (fun a (p, val, c, own) => joinVerdict a (decidePlaceStore p val c own))
        acc ≠ .safe from
    this .safe
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
    intro acc
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp hmem with rfl | hrest
    · exact foldl_joinVerdict_non_safe _ rest
        (joinVerdict_non_safe_right acc (decidePlaceStore pc v carries o)
          (all_four_unread_place_classes_never_safe pc v carries o hunread).2)
    · exact ih hrest (joinVerdict acc (decidePlaceStore x.1 x.2.1 x.2.2.1 x.2.2.2))

end QCore.UnreadPointerPlaces
