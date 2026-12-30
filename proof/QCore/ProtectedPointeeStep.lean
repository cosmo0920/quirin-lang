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

/-!
# A write of what a protected name designates (cards W43-INDIRECT-PROTECTED-FORMAL-INCREMENT and FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE, gateway rule 41 amended)

The abstract rule of `crates/qcore-c-gateway/src/protected_pointee_step.rs`,
asked for a `for` clause the formal-mutation gate refused, and for a statement
`(P->F = E);` it refused.

## What is proved

* **The decision.** `reconsidered` accepts a clause only when each operand
  names no protected name or is a step of exactly `*P` or `P->F`, and one is
  such a step (`reconsidered_operands`,
  `a_clause_without_a_pointee_step_keeps_its_refusal`). A write of the name
  itself, or a protected name anywhere else, keeps the refusal
  (`a_name_operand_keeps_the_refusal`,
  `an_elsewhere_operand_keeps_the_refusal`). The Rust decision shares the
  generated table (`QCore.Vectors.ProtectedPointeeStepVectors`).
* **Types stay rule 41's.** `admitted` also needs rule 41's own decision, so
  a pointer-typed or `volatile` place refuses
  (`a_pointer_place_is_never_admitted`, `a_volatile_place_is_never_admitted`).
* **Identity.** A step of `*P` or `P->F` is rule 41's path write
  (`a_pointee_step_refines_the_write`), needs a live object
  (`a_released_pointee_has_no_step`), and leaves every binding and the owed
  set as they were, over a whole clause (`an_admitted_clause_keeps_identities`).
  A step of the name does change its binding (`a_name_step_moves_the_name`),
  which is why the gate stays.
* **A parenthesised statement.** `statementReconsidered` accepts only a plain
  assignment of a scalar `P->F` whose value writes nothing
  (`a_reconsidered_statement_is_a_member_assignment` and the refusals after
  it). Parentheses change neither an expression's value nor its effects
  (`parentheses_change_nothing`), the store is rule 41's path write and keeps
  every binding and the owed set
  (`a_reconsidered_member_write_keeps_identities`), a released base has no
  store (`a_released_base_has_no_member_write`), and an assignment of the name
  rebinds it (`a_name_assignment_rebinds_the_name`).

## What is not proved

That Clang's node is the C text's meaning, and that the Rust reader classifies
a place correctly. Those are trust boundary 28's premises, pinned by
`crates/qcore-c-gateway/tests/protected_pointee_step.rs`. This is a model of
the decision and its lowering, not a refinement proof of the gateway.
-/

namespace QCore.ProtectedPointeeStep

open QCore.ScalarStatementForms
  (Destination ValueClass Refusal State Instr Run Runs upd pathStore decide
   path_store_refines_write run_preserves_frame runs_preserve_frame)

abbrev Form := QCore.ScalarStatementForms.Form

/-- How a clause operand reaches a protected name (Rust `Reach`). -/
inductive Reach where
  | absent | name | pointee | arrow | elsewhere
  deriving DecidableEq, Repr

def Reach.designated : Reach → Bool
  | .pointee | .arrow => true
  | _ => false

def operandOk (operand : Form × Reach) : Bool :=
  operand.2 == .absent || (operand.1 == .step && operand.2.designated)

/-- Rust `protected_pointee_step::reconsidered`. -/
def reconsidered (operands : List (Form × Reach)) : Bool :=
  operands.any (fun o => o.2.designated) && operands.all operandOk

/-- The generated table's call: the operands as two columns. -/
def reconsideredClause (forms : List Form) (reaches : List Reach) : Bool :=
  reconsidered (forms.zip reaches)

theorem reconsidered_operands {operands : List (Form × Reach)}
    (h : reconsidered operands = true) :
    ∀ o ∈ operands, o.2 = .absent ∨ (o.1 = .step ∧ o.2.designated = true) := by
  intro o mem
  simp only [reconsidered, Bool.and_eq_true, List.all_eq_true] at h
  have ok := h.2 o mem
  simpa [operandOk] using ok

theorem a_clause_without_a_pointee_step_keeps_its_refusal {operands : List (Form × Reach)}
    (h : ∀ o ∈ operands, o.2.designated = false) : reconsidered operands = false := by
  have none : operands.any (fun o => o.2.designated) = false := by
    rw [List.any_eq_false]
    intro o mem
    simp [h o mem]
  simp [reconsidered, none]

theorem a_name_operand_keeps_the_refusal {operands : List (Form × Reach)} {form : Form}
    (mem : (form, Reach.name) ∈ operands) : reconsidered operands = false := by
  cases h : reconsidered operands with
  | false => rfl
  | true => have := reconsidered_operands h _ mem; simp [Reach.designated] at this

theorem an_elsewhere_operand_keeps_the_refusal {operands : List (Form × Reach)} {form : Form}
    (mem : (form, Reach.elsewhere) ∈ operands) : reconsidered operands = false := by
  cases h : reconsidered operands with
  | false => rfl
  | true => have := reconsidered_operands h _ mem; simp [Reach.designated] at this

/-! ## Rule 41 still types every place -/

/-- One operand as both decisions read it. -/
structure Operand where
  form : Form
  reach : Reach
  destination : Destination
  value : ValueClass

/-- The clause is lowered only when the gate's refusal is reconsidered and
rule 41 admits every operand. -/
def admitted (operands : List Operand) : Bool :=
  reconsidered (operands.map fun o => (o.form, o.reach)) &&
    operands.all (fun o => decide o.form o.destination o.value == none)

theorem admitted_operand_is_decided {operands : List Operand} (h : admitted operands = true) :
    ∀ o ∈ operands, decide o.form o.destination o.value = none := by
  intro o mem
  simp only [admitted, Bool.and_eq_true, List.all_eq_true] at h
  simpa using h.2 o mem

/-- `(*pp)++` and `p->next++` over a pointer type change an identity. -/
theorem a_pointer_place_is_never_admitted {operands : List Operand} {o : Operand}
    (mem : o ∈ operands) (pointer : o.destination = .pointer) : admitted operands = false := by
  cases h : admitted operands with
  | false => rfl
  | true => have := admitted_operand_is_decided h o mem; simp [pointer, QCore.ScalarStatementForms.decide] at this

theorem a_volatile_place_is_never_admitted {operands : List Operand} {o : Operand}
    (mem : o ∈ operands) (isVolatile : o.destination = .volatile) :
    admitted operands = false := by
  cases h : admitted operands with
  | false => rfl
  | true => have := admitted_operand_is_decided h o mem; simp [isVolatile, QCore.ScalarStatementForms.decide] at this

/-! ## What a step writes -/

/-- A stepped place of a protected name `p`. Field 0 is the whole pointee. -/
inductive Place where
  | name (p : Nat)
  | pointee (p : Nat)
  | arrow (p f : Nat)
  deriving DecidableEq, Repr

def Place.reach : Place → Reach
  | .name _ => .name
  | .pointee _ => .pointee
  | .arrow _ _ => .arrow

/-- `B->F` plus one, through the object `p` is bound to. -/
def memberStep (σ : State) (p f : Nat) : Option State :=
  (σ.bindings p).bind fun b => (σ.heap b).bind fun obj => pathStore σ b f (obj f + 1)

/-- The concrete step. Stepping the name moves its binding to another
object; stepping what it designates writes that object. -/
def stepPlace (σ : State) : Place → Option State
  | .name p => some { σ with bindings := upd σ.bindings p ((σ.bindings p).map (· + 1)) }
  | .pointee p => memberStep σ p 0
  | .arrow p f => memberStep σ p f

theorem member_step_refines_the_write {σ τ : State} {p f : Nat}
    (h : memberStep σ p f = some τ) :
    ∃ b, σ.bindings p = some b ∧ Run (.write b f) σ τ := by
  unfold memberStep at h
  cases hp : σ.bindings p with
  | none => simp [hp] at h
  | some b =>
      cases hb : σ.heap b with
      | none => simp [hp, hb] at h
      | some obj =>
          simp only [hp, hb, Option.bind_some] at h
          exact ⟨b, rfl, path_store_refines_write h⟩

/-- An accepted step is rule 41's path write through the name's object. -/
theorem a_pointee_step_refines_the_write {σ τ : State} {place : Place}
    (designated : place.reach.designated = true) (h : stepPlace σ place = some τ) :
    ∃ b f, Run (.write b f) σ τ := by
  cases place with
  | name p => simp [Place.reach, Reach.designated] at designated
  | pointee p => exact (member_step_refines_the_write h).elim fun b r => ⟨b, 0, r.2⟩
  | arrow p f => exact (member_step_refines_the_write h).elim fun b r => ⟨b, f, r.2⟩

/-- A step through a released object has no meaning here: the flow reports
the base instead of admitting the clause. -/
theorem a_released_pointee_has_no_step {σ : State} {p f b : Nat}
    (bound : σ.bindings p = some b) (released : σ.heap b = none) :
    stepPlace σ (.pointee p) = none ∧ stepPlace σ (.arrow p f) = none := by
  simp [stepPlace, memberStep, bound, released]

/-- The gate's reason stands for the name itself. -/
theorem a_name_step_moves_the_name {σ τ : State} {p b : Nat} (bound : σ.bindings p = some b)
    (h : stepPlace σ (.name p) = some τ) : τ.bindings p ≠ σ.bindings p := by
  simp only [stepPlace, Option.some.injEq] at h
  subst h
  simp [upd, bound]

/-! ## A whole clause -/

/-- A clause operand's effect: a step of a protected place, or the lowering
rule 41 gives an operand that names no protected name. -/
inductive Effect where
  | step (place : Place)
  | other (lowered : List Instr)

def Effect.reach : Effect → Reach
  | .step place => place.reach
  | .other _ => .absent

/-- The operands in order (C11 6.5.17p2). -/
inductive ClauseRun : List Effect → State → State → Prop where
  | nil (σ : State) : ClauseRun [] σ σ
  | step {place : Place} {rest : List Effect} {σ τ ρ : State} :
      stepPlace σ place = some τ → ClauseRun rest τ ρ → ClauseRun (.step place :: rest) σ ρ
  | other {lowered : List Instr} {rest : List Effect} {σ τ ρ : State} :
      Runs lowered σ τ → ClauseRun rest τ ρ → ClauseRun (.other lowered :: rest) σ ρ

/-- No name is rebound and no custody changes when every operand reaches a
protected name only as `reconsidered` allows. -/
theorem a_reconsidered_clause_keeps_identities {effects : List Effect} {σ τ : State}
    (run : ClauseRun effects σ τ)
    (ok : ∀ e ∈ effects, e.reach = .absent ∨ e.reach.designated = true) :
    τ.bindings = σ.bindings ∧ τ.owed = σ.owed := by
  induction run with
  | nil => exact ⟨rfl, rfl⟩
  | @step place rest σ₁ τ₁ ρ₁ stepped _ ih =>
      have designated : place.reach.designated = true := by
        rcases ok _ (List.mem_cons_self ..) with h | h
        · cases place <;> simp [Effect.reach, Place.reach] at h
        · exact h
      obtain ⟨b, f, write⟩ := a_pointee_step_refines_the_write designated stepped
      have here := run_preserves_frame write
      have after := ih fun e mem => ok e (List.mem_cons_of_mem _ mem)
      exact ⟨after.1.trans here.1, after.2.trans here.2⟩
  | other lowered _ ih =>
      have here := runs_preserve_frame lowered
      have after := ih fun e mem => ok e (List.mem_cons_of_mem _ mem)
      exact ⟨after.1.trans here.1, after.2.trans here.2⟩

/-- The same, from the decision on the clause's operands. -/
theorem an_admitted_clause_keeps_identities {operands : List Operand} {effects : List Effect}
    {σ τ : State} (h : admitted operands = true)
    (reads : operands.map Operand.reach = effects.map Effect.reach)
    (run : ClauseRun effects σ τ) : τ.bindings = σ.bindings ∧ τ.owed = σ.owed := by
  apply a_reconsidered_clause_keeps_identities run
  intro e mem
  have listed : e.reach ∈ operands.map Operand.reach := by
    rw [reads]; exact List.mem_map_of_mem mem
  obtain ⟨o, omem, same⟩ := List.mem_map.mp listed
  simp only [admitted, Bool.and_eq_true] at h
  have := reconsidered_operands h.1 (o.form, o.reach) (List.mem_map_of_mem omem)
  rw [← same]
  exact this.imp id And.right

/-! ## A parenthesised member write (card FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE) -/

/-- Rust `protected_pointee_step::statement_reconsidered`. -/
def statementReconsidered (form : Form) (reach : Reach) (scalarPlace valueWrites : Bool) : Bool :=
  form == .assignment && reach == .arrow && scalarPlace && !valueWrites

theorem a_reconsidered_statement_is_a_member_assignment {form : Form} {reach : Reach}
    {scalarPlace valueWrites : Bool}
    (h : statementReconsidered form reach scalarPlace valueWrites = true) :
    form = .assignment ∧ reach = .arrow ∧ scalarPlace = true ∧ valueWrites = false := by
  simpa [statementReconsidered, and_assoc] using h

theorem a_name_assignment_keeps_the_refusal (form : Form) (scalarPlace valueWrites : Bool) :
    statementReconsidered form .name scalarPlace valueWrites = false := by
  simp [statementReconsidered]

/-- `(p->next = q)` changes an identity. -/
theorem a_pointer_member_keeps_the_refusal (form : Form) (reach : Reach) (valueWrites : Bool) :
    statementReconsidered form reach false valueWrites = false := by
  simp [statementReconsidered]

theorem a_writing_value_keeps_the_refusal (form : Form) (reach : Reach) (scalarPlace : Bool) :
    statementReconsidered form reach scalarPlace true = false := by
  simp [statementReconsidered]

/-- The statements of the refused shape. The value `v` is already evaluated:
an accepted value writes nothing. `rebind` is `p = q`. -/
inductive Write where
  | member (p f : Nat) (v : Int)
  | rebind (p : Nat) (target : Option Nat)
  | paren (inner : Write)

/-- C11 6.5.1p5: a parenthesised expression is its operand. -/
def Write.strip : Write → Write
  | .paren inner => inner.strip
  | write => write

def Write.reach : Write → Reach
  | .member _ _ _ => .arrow
  | .rebind _ _ => .name
  | .paren inner => inner.reach

def runWrite (σ : State) : Write → Option State
  | .member p f v => (σ.bindings p).bind fun b => pathStore σ b f v
  | .rebind p target => some { σ with bindings := upd σ.bindings p target }
  | .paren inner => runWrite σ inner

theorem parentheses_change_nothing (σ : State) (write : Write) :
    runWrite σ write = runWrite σ write.strip := by
  induction write with
  | paren inner ih => simpa [runWrite, Write.strip] using ih
  | _ => rfl

theorem a_member_write_refines_the_path_write {σ τ : State} {write : Write}
    (arrow : write.reach = .arrow) (h : runWrite σ write = some τ) :
    ∃ b f, Run (.write b f) σ τ := by
  induction write with
  | member p f v =>
      cases bound : σ.bindings p with
      | none => simp [runWrite, bound] at h
      | some b =>
          simp only [runWrite, bound, Option.bind_some] at h
          exact ⟨b, f, path_store_refines_write h⟩
  | rebind p target => simp [Write.reach] at arrow
  | paren inner ih => exact ih arrow h

/-- An accepted statement rebinds no name and changes no custody. -/
theorem a_reconsidered_member_write_keeps_identities {σ τ : State} {write : Write} {form : Form}
    {scalarPlace valueWrites : Bool}
    (admitted : statementReconsidered form write.reach scalarPlace valueWrites = true)
    (h : runWrite σ write = some τ) : τ.bindings = σ.bindings ∧ τ.owed = σ.owed := by
  obtain ⟨b, f, stored⟩ := a_member_write_refines_the_path_write
    (a_reconsidered_statement_is_a_member_assignment admitted).2.1 h
  exact run_preserves_frame stored

/-- The flow reports a released base instead of admitting the statement. -/
theorem a_released_base_has_no_member_write {σ : State} {p f b : Nat} (v : Int)
    (bound : σ.bindings p = some b) (released : σ.heap b = none) :
    runWrite σ (.paren (.member p f v)) = none := by
  simp [runWrite, bound, QCore.ScalarStatementForms.pathStore, released]

/-- Why `((p) = q)` stays refused. -/
theorem a_name_assignment_rebinds_the_name {σ τ : State} {p : Nat} {target : Option Nat}
    (other : target ≠ σ.bindings p) (h : runWrite σ (.paren (.rebind p target)) = some τ) :
    τ.bindings p ≠ σ.bindings p := by
  simp only [runWrite, Option.some.injEq] at h
  subst h
  simpa [upd] using other

/-! ## A cursor step behind a pointer-to-pointer formal (card FORMAL-MUTATION-POINTER-TO-POINTER-STEP) -/

/-- Rust `protected_pointee_step::cursor_step_reconsidered`, paired with the
flow's `PointerStore` untracked-owner gate. -/
def cursorStepReconsidered (form : Form) (reach : Reach)
    (cursorType unownedFormal pureOffset untrackedOwner : Bool) : Bool :=
  (form == .step || form == .compound) &&
    reach == .pointee &&
    cursorType &&
    unownedFormal &&
    pureOffset &&
    untrackedOwner

theorem a_reconsidered_cursor_step_requirements {form : Form} {reach : Reach}
    {cursorType unownedFormal pureOffset untrackedOwner : Bool}
    (h : cursorStepReconsidered form reach cursorType unownedFormal pureOffset untrackedOwner = true) :
    (form = .step ∨ form = .compound) ∧
      reach = .pointee ∧
      cursorType = true ∧
      unownedFormal = true ∧
      pureOffset = true ∧
      untrackedOwner = true := by
  simpa [cursorStepReconsidered, and_assoc] using h

theorem an_assignment_cursor_step_keeps_the_refusal (reach : Reach)
    (cursorType unownedFormal pureOffset untrackedOwner : Bool) :
    cursorStepReconsidered .assignment reach cursorType unownedFormal pureOffset untrackedOwner = false := by
  simp [cursorStepReconsidered]

theorem a_name_cursor_step_keeps_the_refusal (form : Form)
    (cursorType unownedFormal pureOffset untrackedOwner : Bool) :
    cursorStepReconsidered form .name cursorType unownedFormal pureOffset untrackedOwner = false := by
  simp [cursorStepReconsidered]

/-- `volatile`, `_Atomic`, `void **`, `T ***`, and non-cursor types refuse. -/
theorem a_non_cursor_type_keeps_the_refusal (form : Form) (reach : Reach)
    (unownedFormal pureOffset untrackedOwner : Bool) :
    cursorStepReconsidered form reach false unownedFormal pureOffset untrackedOwner = false := by
  simp [cursorStepReconsidered]

/-- Owned, released, reassigned, aliased, address-taken, or non-formal `T **`
slots refuse. -/
theorem an_owned_or_aliased_formal_keeps_the_refusal (form : Form) (reach : Reach)
    (cursorType pureOffset untrackedOwner : Bool) :
    cursorStepReconsidered form reach cursorType false pureOffset untrackedOwner = false := by
  simp [cursorStepReconsidered]

theorem an_impure_offset_keeps_the_refusal (form : Form) (reach : Reach)
    (cursorType unownedFormal untrackedOwner : Bool) :
    cursorStepReconsidered form reach cursorType unownedFormal false untrackedOwner = false := by
  simp [cursorStepReconsidered]

/-- Flow-level `PointerStore` gate: a tracked owner or tracked binding rooted
at `pp` refuses and falls back to the gate's refusal. -/
theorem a_tracked_owner_keeps_the_refusal (form : Form) (reach : Reach)
    (cursorType unownedFormal pureOffset : Bool) :
    cursorStepReconsidered form reach cursorType unownedFormal pureOffset false = false := by
  simp [cursorStepReconsidered]

/-- A pointer value held in a caller's cursor slot `*pp`: an underlying object
identity `obj` and an element offset `off` inside that object (C11 6.5.6p8). -/
structure CursorSlot where
  obj : Nat
  off : Int
  deriving DecidableEq, Repr

/-- Abstract state extended with caller cursor slots, keyed by the object `b`
that `pp` points to. -/
structure CursorState where
  core : State
  slots : Nat → Option CursorSlot

/-- Derived-pointer transfer for `*pp += delta` (including `delta = ±1` for
`(*pp)++` / `(*pp)--`): requires `pp` bound to a live object `b` holding a
cursor slot `slot`, advances only `slot.off` by `delta`, preserves `slot.obj`,
and leaves `core` (all bindings, heap, and owed set) untouched. -/
def stepCursorSlot (σ : CursorState) (pp : Nat) (delta : Int) : Option CursorState :=
  (σ.core.bindings pp).bind fun b =>
    (σ.core.heap b).bind fun _ =>
      (σ.slots b).map fun slot =>
        { core := σ.core
        , slots := fun k => if k = b then some { slot with off := slot.off + delta } else σ.slots k }

/-- Stepping `*pp` keeps the caller's slot an interior pointer of the same
underlying object. -/
theorem cursor_slot_step_preserves_object_identity {σ τ : CursorState} {pp b : Nat} {delta : Int}
    {s : CursorSlot}
    (bound : σ.core.bindings pp = some b) (held : σ.slots b = some s)
    (h : stepCursorSlot σ pp delta = some τ) :
    ∃ s', τ.slots b = some s' ∧ s'.obj = s.obj ∧ s'.off = s.off + delta := by
  unfold stepCursorSlot at h
  cases hb : σ.core.heap b with
  | none => simp [bound, hb] at h
  | some obj =>
      simp only [bound, hb, held, Option.bind_some, Option.map_some, Option.some.injEq] at h
      subst h
      exact ⟨{ s with off := s.off + delta }, by simp, rfl, rfl⟩

/-- Stepping `*pp` leaves every binding and the owed set unchanged. -/
theorem cursor_slot_step_keeps_identities {σ τ : CursorState} {pp : Nat} {delta : Int}
    (h : stepCursorSlot σ pp delta = some τ) :
    τ.core.bindings = σ.core.bindings ∧ τ.core.owed = σ.core.owed := by
  unfold stepCursorSlot at h
  cases hp : σ.core.bindings pp with
  | none => simp [hp] at h
  | some b =>
      cases hb : σ.core.heap b with
      | none => simp [hp, hb] at h
      | some obj =>
          cases hs : σ.slots b with
          | none => simp [hp, hb, hs] at h
          | some slot =>
              simp only [hp, hb, hs, Option.bind_some, Option.map_some, Option.some.injEq] at h
              subst h
              exact ⟨rfl, rfl⟩

/-- A cursor step through a released `pp` fails: the flow reports the base. -/
theorem cursor_slot_step_on_released_base_fails {σ : CursorState} {pp b : Nat} {delta : Int}
    (bound : σ.core.bindings pp = some b) (released : σ.core.heap b = none) :
    stepCursorSlot σ pp delta = none := by
  simp [stepCursorSlot, bound, released]

/-- Any non-zero step changes the pointer value stored in `*pp`, which is why
stepping an owned allocation before freeing it is UB and why `unownedFormal`
and summary suppression are required. -/
theorem cursor_slot_step_moves_nonzero_offset {σ τ : CursorState} {pp b : Nat} {delta : Int}
    {s : CursorSlot}
    (nonzero : delta ≠ 0) (bound : σ.core.bindings pp = some b) (held : σ.slots b = some s)
    (h : stepCursorSlot σ pp delta = some τ) :
    τ.slots b ≠ σ.slots b := by
  obtain ⟨s', hs', _, hoff⟩ := cursor_slot_step_preserves_object_identity bound held h
  intro eq
  rw [hs', held, Option.some.injEq] at eq
  have h1 : s.off + delta = s.off := by rw [← hoff, eq]
  exact nonzero (by omega)

/-- Lowering an admitted cursor step to a rule-10v `PointerStore` withholds
`Borrowed` summary publication (`has_pointer_store = true`). -/
def cursorStepPublishesBorrowedSummary (hasCursorStepStore : Bool) : Bool :=
  !hasCursorStepStore

theorem cursor_step_withholds_borrowed_summary :
    cursorStepPublishesBorrowedSummary true = false := rfl

end QCore.ProtectedPointeeStep
