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
# A fetched or created-and-inserted child as a validated borrow (rule 13a amended)

Card BORROW-CREATED-INSERTED-CHILD. Gateway rule 13a validates a
`resource_return_borrowed_from(p, n)` declaration (contract specification
C04.3.4) in its defining unit by the provenance of every returned value. Its
admissions so far were member reads of `p` (through locals every assignment
of which is so reached) and a lazily created child stored into a member of a
reached name. This module states the two admissions the card adds, as the
decision `legacy_slot_move_borrow.rs` (`borrowed_call`, `inserted_child`)
computes, bound to it by the single-source vectors
`crates/qcore-c-gateway/tests/vectors/borrow_inserted_child.vectors.json`:

* **a fetched child**: a local assigned from a call whose declaration in force
  returns a child borrowed from its `i`-th parameter, the `i`-th actual a
  non-null pointer reached from `p` (`borrowedCallAdmitted`);
* **a created and inserted child**: a local assigned from a call, then handed
  to a reached container by a custody-taking insert (C04.14 shape (a), a
  return-code disposition C04.13) whose class on the fall-through edge of
  its immediate test consumes the child and borrows the container, every
  failure statement exiting NULL and the child named nowhere else on the
  success path (`insertedAdmitted`).

A site admitted by neither, nor by the earlier admissions, withdraws the
declaration in that unit (`siteAdmitted`, `declarationStands`). Structural:
the declaration stays a declared assumption, and this validates provenance
only, never C memory safety.
-/

namespace QCore.BorrowInsertedChild

/-- The declaration in force for the callee whose result a local takes. -/
inductive CallResult where
  /-- `resource_return_borrowed_from` at the position of the reached actual. -/
  | borrowedFromBase
  /-- Borrowed from another position. -/
  | borrowedFromOther
  /-- An owned (fresh) result. -/
  | owned
  /-- No declaration in force (never declared, or withdrawn in this unit). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- The actual at the borrowed result's base position. -/
inductive BaseActual where
  /-- The declaration's own parent formal. -/
  | parent
  /-- A member read reached from the parent. -/
  | member
  /-- A name not reached from the parent. -/
  | other
  /-- A null pointer constant: designates no parent object. -/
  | null
  deriving DecidableEq, Repr

/-- `borrowed_call`: a fetched child is reached only through a borrowed
result of a reached, non-null base. -/
def borrowedCallAdmitted : CallResult → BaseActual → Bool
  | .borrowedFromBase, .parent => true
  | .borrowedFromBase, .member => true
  | _, _ => false

/-- What the insert's return-code disposition selects on the edge that falls
through its immediate test. -/
inductive Disposition where
  /-- One class: the child consumed, the container borrowed. -/
  | consumedOnSuccess
  /-- One class that leaves the child with the caller. -/
  | ownedOnSuccess
  /-- Classes that disagree on the edge (the test does not separate them). -/
  | undecided
  /-- No disposition in force. -/
  | none
  deriving DecidableEq, Repr

/-- The insert's actuals reached from the parent, the child excluded. -/
inductive Container where
  | unique
  | absent
  | ambiguous
  deriving DecidableEq, Repr

/-- The statement the insert's failure test governs. -/
inductive Failure where
  /-- Every path through it returns NULL. -/
  | exitsNull
  /-- It returns the child. -/
  | returnsChild
  /-- It may fall through to the success path. -/
  | fallsThrough
  /-- Its last return is conditional. -/
  | conditional
  /-- It may leave by `goto`, `break` or `continue`. -/
  | jumps
  deriving DecidableEq, Repr

/-- The null guards between the creation and the insert. -/
inductive NullGuard where
  | none
  | exitsNull
  | fallsThrough
  deriving DecidableEq, Repr

/-- The child's mentions outside the creation, guards, insert and failure
statements. -/
inductive Later where
  /-- Only declarators, assignments' left-hand sides and `return child ;`. -/
  | confined
  /-- Handed to a call (a release, say) on the success path. -/
  | released
  /-- Copied into another name. -/
  | copied
  deriving DecidableEq, Repr

/-- `inserted_child`. -/
def insertedAdmitted (d : Disposition) (c : Container) (f : Failure) (g : NullGuard)
    (l : Later) : Bool :=
  d == .consumedOnSuccess && c == .unique && f == .exitsNull && g != .fallsThrough &&
    l == .confined

/-- One assignment site of a returned local, by admission. -/
structure Site where
  /-- Reached from the parent by member reads (or NULL). -/
  reached : Bool
  /-- A lazily created child stored into a reached member. -/
  lazyStored : Bool
  /-- A fetched child (`borrowedCallAdmitted`). -/
  fetched : Bool
  /-- A created and inserted child (`insertedAdmitted`). -/
  inserted : Bool
  deriving DecidableEq, Repr

def siteAdmitted (s : Site) : Bool :=
  s.reached || s.lazyStored || s.fetched || s.inserted

/-- Rule 13a's decision for a borrowed result: some return, and every site
and return admitted; otherwise the declaration is withdrawn in the unit. -/
def declarationStands (sites : List Site) (returns : List Bool) : Bool :=
  !returns.isEmpty && sites.all siteAdmitted && returns.all id

theorem borrowed_call_admitted_iff (r : CallResult) (b : BaseActual) :
    borrowedCallAdmitted r b = true ↔
      r = .borrowedFromBase ∧ (b = .parent ∨ b = .member) := by
  cases r <;> cases b <;> decide

/-- **A call result not borrowed from a reached base is refused.** -/
theorem a_call_not_borrowed_from_the_base_is_refused (r : CallResult) (b : BaseActual)
    (h : r ≠ .borrowedFromBase) : borrowedCallAdmitted r b = false := by
  cases r <;> cases b <;> simp_all [borrowedCallAdmitted]

/-- **A base not reached from the parent, or NULL, is refused.** -/
theorem an_unreached_or_null_base_is_refused (r : CallResult) (b : BaseActual)
    (h : b = .other ∨ b = .null) : borrowedCallAdmitted r b = false := by
  rcases h with h | h <;> subst h <;> cases r <;> rfl

/-- **A withdrawn callee admits nothing**: rule 13a's rounds run against the
environment with every withdrawal applied, where it is uncontracted. -/
theorem a_withdrawn_callee_admits_nothing (b : BaseActual) :
    borrowedCallAdmitted .uncontracted b = false := by
  cases b <;> rfl

theorem inserted_admitted_iff (d : Disposition) (c : Container) (f : Failure)
    (g : NullGuard) (l : Later) :
    insertedAdmitted d c f g l = true ↔
      d = .consumedOnSuccess ∧ c = .unique ∧ f = .exitsNull ∧ g ≠ .fallsThrough ∧
        l = .confined := by
  cases d <;> cases c <;> cases f <;> cases g <;> cases l <;> decide

/-- **A failed insert never hands the child back**: unless every failure path
returns NULL, the child is refused. -/
theorem a_failure_path_not_exiting_null_is_refused (d : Disposition) (c : Container)
    (f : Failure) (g : NullGuard) (l : Later) (h : f ≠ .exitsNull) :
    insertedAdmitted d c f g l = false := by
  cases d <;> cases c <;> cases f <;> cases g <;> cases l <;> simp_all [insertedAdmitted]

/-- **Only a success class that consumes the child admits it.** -/
theorem an_insert_not_consuming_on_success_is_refused (d : Disposition) (c : Container)
    (f : Failure) (g : NullGuard) (l : Later) (h : d ≠ .consumedOnSuccess) :
    insertedAdmitted d c f g l = false := by
  cases d <;> cases c <;> cases f <;> cases g <;> cases l <;> simp_all [insertedAdmitted]

/-- **The container is the parent's**: an insert into no reached container,
or into one of two, is refused. -/
theorem an_unreached_or_ambiguous_container_is_refused (d : Disposition) (c : Container)
    (f : Failure) (g : NullGuard) (l : Later) (h : c ≠ .unique) :
    insertedAdmitted d c f g l = false := by
  cases d <;> cases c <;> cases f <;> cases g <;> cases l <;> simp_all [insertedAdmitted]

/-- **A child that may be released or copied after the insert is refused.** -/
theorem a_child_used_after_the_insert_is_refused (d : Disposition) (c : Container)
    (f : Failure) (g : NullGuard) (l : Later) (h : l ≠ .confined) :
    insertedAdmitted d c f g l = false := by
  cases d <;> cases c <;> cases f <;> cases g <;> cases l <;> simp_all [insertedAdmitted]

/-- **A null guard that may fall through is refused.** -/
theorem a_null_guard_falling_through_is_refused (d : Disposition) (c : Container)
    (f : Failure) (l : Later) : insertedAdmitted d c f .fallsThrough l = false := by
  cases d <;> cases c <;> cases f <;> cases l <;> rfl

/-- **A site no admission covers is refused.** -/
theorem a_site_with_no_admission_is_refused (s : Site) (hr : s.reached = false)
    (hl : s.lazyStored = false) (hf : s.fetched = false) (hi : s.inserted = false) :
    siteAdmitted s = false := by
  simp [siteAdmitted, hr, hl, hf, hi]

/-- **Fail-closed**: one refused site withdraws the declaration. -/
theorem a_refused_site_withdraws_the_declaration (sites : List Site) (returns : List Bool)
    (s : Site) (hs : s ∈ sites) (h : siteAdmitted s = false) :
    declarationStands sites returns = false := by
  unfold declarationStands
  have : sites.all siteAdmitted = false := by
    rw [List.all_eq_false]
    exact ⟨s, hs, by simp [h]⟩
  simp [this]

/-- **Fail-closed**: a body with no return withdraws the declaration. -/
theorem a_body_without_return_withdraws_the_declaration (sites : List Site) :
    declarationStands sites [] = false := by
  simp [declarationStands]

/-- The measured shape (`get_or_create_external_metadata_kvlist`): a child
fetched from the parent on one branch, created and inserted on the other. -/
theorem the_measured_shape_stands :
    declarationStands
      [⟨false, false, borrowedCallAdmitted .borrowedFromBase .parent, false⟩,
       ⟨true, false, false, false⟩,
       ⟨false, false, false,
         insertedAdmitted .consumedOnSuccess .unique .exitsNull .exitsNull .confined⟩]
      [true, true, true] = true := by
  decide

end QCore.BorrowInsertedChild
