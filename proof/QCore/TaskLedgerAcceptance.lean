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

import QCore.TaskLedgerPaths

/-! Card TASK-TRACE-LEDGER-ACCEPTANCE: the ledger admits every step of every path
of an accepted fragment program, and nothing is outstanding at any exit.

`Holds` says what the ledger contains at a point of the entry's body, in terms
of what the checker knows of each source name. `Match` relates that to the state
of `QCore.SourceTaskFailures.accepts`. Each statement keeps both.

These are theorems about Lean definitions. That the Rust checker takes these
paths, and that the Rust ledger decides like `QCore.TaskLedger.step`, is compared
on shared vectors and not proved. -/

namespace QCore.TaskLedgerPaths

open QCore.TaskLedger
open QCore.SourceTaskFailures (Finish Reply Worker Ret Code Program State Binding bind accepts)

/-! ## Single operations -/

/-- The state of a Buffer the root owns, with these read shares out. -/
def out : List (Holder × Nat) → Resource
  | [] => .live (.task 0)
  | shares => .loaned 0 shares

theorem place_perm (entry : Holder × α) (held : List (Holder × α)) :
    (place entry held).Perm (entry :: held) := by
  induction held with
  | nil => exact .refl _
  | cons first rest ih =>
    unfold place
    split
    · exact .refl _
    · exact (ih.cons first).trans (.swap entry first rest)

theorem place_ne_nil (entry : Holder × α) (held : List (Holder × α)) :
    place entry held ≠ [] := by
  intro none
  have := (place_perm entry held).length_eq
  simp [none] at this

theorem out_place (entry : Holder × Nat) (held : List (Holder × Nat)) :
    out (place entry held) = .loaned 0 (place entry held) := by
  cases shape : place entry held with
  | nil => exact absurd shape (place_ne_nil _ _)
  | cons _ _ => rfl

theorem filter_place (entry : Holder × Nat) (held : List (Holder × Nat))
    (new : entry ∉ held) : (place entry held).filter (· != entry) = held := by
  induction held with
  | nil => simp [place]
  | cons first rest ih =>
    have other : first ≠ entry := fun same => new (same ▸ List.mem_cons_self)
    have later : entry ∉ rest := fun inside => new (List.mem_cons_of_mem _ inside)
    have keep : rest.filter (· != entry) = rest :=
      List.filter_eq_self.mpr fun e inside => by
        simpa using fun same : e = entry => later (same ▸ inside)
    unfold place
    split
    · simp [other, keep]
    · simp [other, ih later]

theorem lend_out {l : Ledger} {r s : Nat} {holder : Holder} {shares : List (Holder × Nat)}
    (state : l.resources.get r = some (out shares)) (positive : 0 < s)
    (few : shares.length < 2) (enough : total shares + s ≤ 1024)
    (new : ∀ entry ∈ shares, entry.1 ≠ holder) :
    l.lend 0 holder (r, s) = .ok (l.put r (out (place (holder, s) shares))) := by
  have valid : ¬ (s = 0 ∨ fullAuthority < s) := by
    simp only [fullAuthority]
    omega
  have notMany : ¬ maxReaders ≤ shares.length := by
    simp only [maxReaders]
    omega
  have within : ¬ fullAuthority < total shares + s := by
    simp only [fullAuthority]
    omega
  have unseen : shares.any (·.1 == holder) = false := by
    simpa using new
  rw [out_place]
  cases shares with
  | nil =>
    simp only [out] at state
    simp [Ledger.lend, valid, state]
    simp_all
  | cons first rest =>
    simp only [out] at state
    simp only [Ledger.lend, valid, state, notMany, within, unseen, ite_false, ite_true]
    simp

theorem reclaim_out {l : Ledger} {r s : Nat} {holder : Holder} {shares : List (Holder × Nat)}
    (state : l.resources.get r = some (out shares)) (inside : (holder, s) ∈ shares) :
    l.reclaim 0 holder (r, s) =
      .ok (l.put r (out (shares.filter (· != (holder, s))))) := by
  cases shares with
  | nil => simp at inside
  | cons first rest =>
    simp only [out] at state
    simp only [Ledger.reclaim, state, inside, and_self, ite_true]
    cases (first :: rest).filter (· != (holder, s)) <;> rfl

theorem set_set (table : Table α) (k : Nat) (a b : α) :
    (table.set k a).set k b = table.set k b := by
  simp [Table.set, List.filter_filter]

theorem put_put (l : Ledger) (r : Nat) (a b : Resource) :
    (l.put r a).put r b = l.put r b := by
  simp [Ledger.put, set_set]

/-! ## What the ledger holds -/

/-- The read share a name's child has of this resource. -/
def Slot.loan (r : Nat) : Slot → Option (Holder × Nat)
  | .handle id worker target share _ =>
      if worker.borrows = true ∧ target = r then some (.borrower id, share) else none
  | _ => none

/-- Every read share out of this resource. -/
def loans (names : List Nat) (env : Nat → Slot) (r : Nat) : List (Holder × Nat) :=
  names.filterMap fun x => (env x).loan r

/-- The resource a name answers for. -/
def Slot.carries : Slot → Option Nat
  | .quiet => none
  | .owned r => some r
  | .held r => some r
  | .handle _ worker r _ exit => if !worker.borrows && returns exit then some r else none

/-- Who has that resource while nothing is lent. -/
def Slot.custody : Slot → Resource
  | .handle id _ _ _ _ => .live (.capsule id)
  | _ => .live (.task 0)

def Slot.child : Slot → Option Nat
  | .handle id _ _ _ _ => some id
  | _ => none

def handleOf (scope id : Nat) (worker : Worker) (r share : Nat) : Handle :=
  ⟨0, scope, id, false, if worker.borrows then [(r, share)] else [], [], false⟩

def taskOf (r : Nat) (exit : Finish) : Task :=
  ⟨.completed, [], some ⟨outcome exit r, keptBy exit r⟩⟩

/-- The ledger at a point of the entry's body: everything in it is dropped,
joined and resolved, but for what a name still answers for. -/
structure Holds (names : List Nat) (env : Nat → Slot) (next scope : Nat) (l : Ledger) : Prop where
  nodup : names.Nodup
  named : ∀ x, env x ≠ .quiet → x ∈ names
  positive : next ≠ 0
  root : l.tasks.get 0 = some ⟨.active, [scope], none⟩
  scopeOpen : l.scopes.get scope = some ⟨0, none, true⟩
  scopeOnly : ∀ k, k ≠ scope → l.scopes.get k = none
  freshTask : ∀ k, next ≤ k → l.tasks.get k = none
  freshResource : ∀ k, next ≤ k → l.resources.get k = none
  freshReservation : ∀ k, next ≤ k → l.reservations.get k = none
  freshHandle : ∀ k, next ≤ k → l.handles.get k = none
  resolved : ∀ k record, l.reservations.get k = some record → record.progress ≠ .pending
  handle : ∀ x id worker r share exit, env x = .handle id worker r share exit →
    id ≠ 0 ∧ l.handles.get id = some (handleOf scope id worker r share) ∧
      l.tasks.get id = some (taskOf r exit) ∧ (worker.borrows = true → returns exit = false)
  handleNamed : ∀ k record, l.handles.get k = some record → record.consumed = false →
    ∃ x, (env x).child = some k
  taskNamed : ∀ k record, l.tasks.get k = some record → k ≠ 0 → record.phase ≠ .joined →
    ∃ x, (env x).child = some k
  childOnce : ∀ x y k, (env x).child = some k → (env y).child = some k → x = y
  lent : ∀ r, loans names env r ≠ [] →
    ∃ shares, shares.Perm (loans names env r) ∧ l.resources.get r = some (out shares)
  whole : ∀ x r, (env x).carries = some r → loans names env r = [] →
    l.resources.get r = some (env x).custody
  carriedNamed : ∀ r state, l.resources.get r = some state → state ≠ .dropped →
    ∃ x, (env x).carries = some r
  carriedOnce : ∀ x y r, (env x).carries = some r → (env y).carries = some r → x = y
  onlyOwnedLent : ∀ x r, (env x).carries = some r → env x ≠ .owned r → loans names env r = []

theorem Holds.owned {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) :
    ∃ shares, shares.Perm (loans names env r) ∧ l.resources.get r = some (out shares) := by
  by_cases none : loans names env r = []
  · refine ⟨[], by simp [none], ?_⟩
    have := h.whole x r (by simp [own, Slot.carries]) none
    simpa [own, Slot.custody, out] using this
  · exact h.lent r none

theorem Holds.below {names env next scope l} (h : Holds names env next scope l) {r : Nat}
    {state : Resource} (found : l.resources.get r = some state) : r < next := by
  rcases Nat.lt_or_ge r next with small | large
  · exact small
  · simp [h.freshResource r large] at found

/-- The share list of a resource nobody has made yet is empty. -/
theorem Holds.no_loans {names env next scope l} (h : Holds names env next scope l) {r : Nat}
    (new : next ≤ r) : loans names env r = [] := by
  by_cases none : loans names env r = []
  · exact none
  · obtain ⟨_, _, found⟩ := h.lent r none
    simp [h.freshResource r new] at found

/-! ## Share lists under a changed name -/

theorem assign_same (env : Nat → Slot) (x : Nat) (slot : Slot) : assign env x slot x = slot := by
  simp [assign]

theorem assign_other (env : Nat → Slot) {x y : Nat} (slot : Slot) (other : y ≠ x) :
    assign env x slot y = env y := by
  simp [assign, other]

theorem filterMap_same {f g : α → Option β} {items : List α}
    (same : ∀ x ∈ items, f x = g x) : items.filterMap f = items.filterMap g := by
  induction items with
  | nil => rfl
  | cons first rest ih =>
    rw [List.filterMap_cons, List.filterMap_cons, same first List.mem_cons_self,
      ih fun x inside => same x (List.mem_cons_of_mem _ inside)]

theorem loans_assign_other {names : List Nat} {x : Nat} (env : Nat → Slot) (slot : Slot) (r : Nat)
    (out : x ∉ names) : loans names (assign env x slot) r = loans names env r := by
  refine filterMap_same fun y inside => ?_
  have other : y ≠ x := by
    rintro rfl
    exact out inside
  rw [assign_other env slot other]

/-- A name bound outside the list adds its own share. -/
theorem loans_cons {names : List Nat} {x : Nat} (env : Nat → Slot) (slot : Slot) (r : Nat)
    (out : x ∉ names) :
    loans (x :: names) (assign env x slot) r = (slot.loan r).toList ++ loans names env r := by
  have rest := loans_assign_other env slot r out
  unfold loans at rest ⊢
  rw [List.filterMap_cons, assign_same, rest]
  cases slot.loan r <;> rfl

/-- A name of the list loses its own share. -/
theorem loans_release {names : List Nat} (nodup : names.Nodup) {x : Nat} (env : Nat → Slot)
    (inside : x ∈ names) (r : Nat) :
    (loans names env r).Perm
      (((env x).loan r).toList ++ loans names (assign env x .quiet) r) := by
  induction names with
  | nil => simp at inside
  | cons first rest ih =>
    rw [List.nodup_cons] at nodup
    by_cases here : first = x
    · subst here
      have same := loans_assign_other env .quiet r nodup.1
      unfold loans at same ⊢
      rw [List.filterMap_cons, List.filterMap_cons, assign_same, same]
      cases (env first).loan r <;> simp [Slot.loan]
    · have later : x ∈ rest := by
        rcases List.mem_cons.mp inside with same | later
        · exact absurd same.symm here
        · exact later
      have := ih nodup.2 later
      unfold loans at this ⊢
      rw [List.filterMap_cons, List.filterMap_cons, assign_other env .quiet here]
      cases (env first).loan r with
      | none => exact this
      | some share =>
        exact (this.cons share).trans List.perm_middle.symm

theorem loans_quiet {names : List Nat} (env : Nat → Slot) (x r : Nat)
    (none : (env x).loan r = none) :
    loans names (assign env x .quiet) r = loans names env r := by
  refine filterMap_same fun y _ => ?_
  by_cases same : y = x
  · subst same
    rw [assign_same, none]
    rfl
  · rw [assign_other env .quiet same]

/-! ## Each statement keeps what the ledger holds -/

theorem Holds.unnamed {names env next scope l} (h : Holds names env next scope l) {x : Nat}
    (new : x ∉ names) : env x = .quiet :=
  Classical.byContradiction fun loud => new (h.named x loud)

theorem assign_quiet {env : Nat → Slot} {x : Nat} (quiet : env x = .quiet) :
    assign env x .quiet = env := by
  funext y
  by_cases same : y = x
  · subst same
    simp [assign_same, quiet]
  · rw [assign_other env .quiet same]

/-- Bind a fresh name to something that owes nothing. -/
theorem Holds.note {names env next scope l} (h : Holds names env next scope l) {y : Nat}
    (new : y ∉ names) : Holds (y :: names) (assign env y .quiet) next scope l := by
  have quiet := h.unnamed new
  have same : ∀ r, loans (y :: names) env r = loans names env r := fun r => by
    have := loans_cons env .quiet r new
    rwa [assign_quiet quiet] at this
  rw [assign_quiet quiet]
  exact { h with
    nodup := List.nodup_cons.mpr ⟨new, h.nodup⟩
    named := fun x loud => List.mem_cons_of_mem _ (h.named x loud)
    lent := fun r => by rw [same]; exact h.lent r
    whole := fun x r => by rw [same]; exact h.whole x r
    onlyOwnedLent := fun x r => by rw [same]; exact h.onlyOwnedLent x r }

/-- An identity is used up and leaves nothing behind. -/
theorem Holds.skip {names env next scope l} (h : Holds names env next scope l) :
    Holds names env (next + 1) scope l :=
  { h with
    positive := by omega
    freshTask := fun k large => h.freshTask k (by omega)
    freshResource := fun k large => h.freshResource k (by omega)
    freshReservation := fun k large => h.freshReservation k (by omega)
    freshHandle := fun k large => h.freshHandle k (by omega) }

/-- Only what the tables answer matters. -/
theorem Holds.congr {names env next scope l m} (h : Holds names env next scope l)
    (tasks : ∀ k, m.tasks.get k = l.tasks.get k) (scopes : ∀ k, m.scopes.get k = l.scopes.get k)
    (handles : ∀ k, m.handles.get k = l.handles.get k)
    (resources : ∀ k, m.resources.get k = l.resources.get k)
    (freshReservation : ∀ k, next ≤ k → m.reservations.get k = none)
    (resolved : ∀ k record, m.reservations.get k = some record → record.progress ≠ .pending) :
    Holds names env next scope m where
  nodup := h.nodup
  named := h.named
  positive := h.positive
  root := by rw [tasks]; exact h.root
  scopeOpen := by rw [scopes]; exact h.scopeOpen
  scopeOnly := fun k => by rw [scopes]; exact h.scopeOnly k
  freshTask := fun k => by rw [tasks]; exact h.freshTask k
  freshResource := fun k => by rw [resources]; exact h.freshResource k
  freshReservation := freshReservation
  freshHandle := fun k => by rw [handles]; exact h.freshHandle k
  resolved := resolved
  handle := fun x id => by rw [handles, tasks]; exact h.handle x id
  handleNamed := fun k => by rw [handles]; exact h.handleNamed k
  taskNamed := fun k => by rw [tasks]; exact h.taskNamed k
  childOnce := h.childOnce
  lent := fun r => by rw [resources]; exact h.lent r
  whole := fun x r => by rw [resources]; exact h.whole x r
  carriedNamed := fun r => by rw [resources]; exact h.carriedNamed r
  carriedOnce := h.carriedOnce
  onlyOwnedLent := h.onlyOwnedLent

/-- A name stops answering for what it had: the change `m` settles exactly that. -/
theorem Holds.remove {names env next scope l m} (h : Holds names env next scope l) {x : Nat}
    (inside : x ∈ names)
    (root : m.tasks.get 0 = l.tasks.get 0)
    (scopes : ∀ k, m.scopes.get k = l.scopes.get k)
    (reservations : ∀ k, m.reservations.get k = l.reservations.get k)
    (tasks : ∀ k, (env x).child ≠ some k → m.tasks.get k = l.tasks.get k)
    (handles : ∀ k, (env x).child ≠ some k → m.handles.get k = l.handles.get k)
    (joined : ∀ k, (env x).child = some k →
      (∃ record, m.tasks.get k = some record ∧ record.phase = .joined) ∧
        ∃ record, m.handles.get k = some record ∧ record.consumed = true)
    (resources : ∀ k, (env x).carries ≠ some k → (env x).loan k = none →
      m.resources.get k = l.resources.get k)
    (released : ∀ k, (env x).carries = some k →
      loans names env k = [] ∧ m.resources.get k = some .dropped)
    (repaid : ∀ k, (env x).loan k ≠ none → ∃ shares,
      shares.Perm (loans names (assign env x .quiet) k) ∧ m.resources.get k = some (out shares)) :
    Holds names (assign env x .quiet) next scope m := by
  have away : ∀ {y : Nat}, assign env x .quiet y ≠ .quiet → y ≠ x := by
    intro y loud eq
    exact loud (by rw [eq, assign_same])
  have carriesAway : ∀ {y k : Nat}, (assign env x .quiet y).carries = some k → y ≠ x := by
    intro y k carries eq
    rw [eq, assign_same] at carries
    simp [Slot.carries] at carries
  have childAway : ∀ {y k : Nat}, (assign env x .quiet y).child = some k → y ≠ x := by
    intro y k child eq
    rw [eq, assign_same] at child
    simp [Slot.child] at child
  have childBelow : ∀ {k : Nat}, (env x).child = some k → k < next := by
    intro k child
    cases slot : env x with
    | handle id worker r share exit =>
      simp only [slot, Slot.child, Option.some.injEq] at child
      subst child
      obtain ⟨_, found, _⟩ := h.handle x id worker r share exit slot
      rcases Nat.lt_or_ge id next with small | large
      · exact small
      · simp [h.freshHandle id large] at found
    | _ => simp [slot, Slot.child] at child
  have loanSome : ∀ {k : Nat}, (env x).loan k ≠ none → loans names env k ≠ [] := by
    intro k some_ none
    have := loans_release h.nodup env inside k
    rw [none] at this
    cases share : (env x).loan k with
    | none => exact some_ share
    | some e => simpa [share] using this.length_eq
  have loansKept : ∀ {k : Nat}, (env x).loan k = none →
      loans names (assign env x .quiet) k = loans names env k :=
    fun none => loans_quiet env x _ none
  have below : ∀ {k : Nat}, next ≤ k → (env x).carries ≠ some k ∧ (env x).loan k = none := by
    intro k large
    have none := h.no_loans large
    refine ⟨fun carries => ?_, Classical.byContradiction fun some_ => loanSome some_ none⟩
    have := h.whole x k carries none
    simp [h.freshResource k large] at this
  exact {
    nodup := h.nodup
    named := fun y loud => h.named y (by rwa [assign_other env _ (away loud)] at loud)
    positive := h.positive
    root := by rw [root]; exact h.root
    scopeOpen := by rw [scopes]; exact h.scopeOpen
    scopeOnly := fun k => by rw [scopes]; exact h.scopeOnly k
    freshTask := fun k large => by
      rw [tasks k fun child => by have := childBelow child; omega]
      exact h.freshTask k large
    freshResource := fun k large => by
      rw [resources k (below large).1 (below large).2]
      exact h.freshResource k large
    freshReservation := fun k => by rw [reservations]; exact h.freshReservation k
    freshHandle := fun k large => by
      rw [handles k fun child => by have := childBelow child; omega]
      exact h.freshHandle k large
    resolved := fun k => by rw [reservations]; exact h.resolved k
    handle := fun y id worker r share exit found => by
      have other : y ≠ x := away (by simp [found])
      rw [assign_other env _ other] at found
      have apart : (env x).child ≠ some id := fun child =>
        other (h.childOnce y x id (by simp [found, Slot.child]) child)
      rw [tasks id apart, handles id apart]
      exact h.handle y id worker r share exit found
    handleNamed := fun k record found open_ => by
      by_cases mine : (env x).child = some k
      · obtain ⟨_, record', found', closed⟩ := joined k mine
        rw [found', Option.some.injEq] at found
        subst found
        simp [closed] at open_
      · rw [handles k mine] at found
        obtain ⟨y, child⟩ := h.handleNamed k record found open_
        have other : y ≠ x := fun eq => mine (eq ▸ child)
        exact ⟨y, by rwa [assign_other env _ other]⟩
    taskNamed := fun k record found nonzero phase => by
      by_cases mine : (env x).child = some k
      · obtain ⟨⟨record', found', closed⟩, _⟩ := joined k mine
        rw [found', Option.some.injEq] at found
        subst found
        exact absurd closed phase
      · rw [tasks k mine] at found
        obtain ⟨y, child⟩ := h.taskNamed k record found nonzero phase
        have other : y ≠ x := fun eq => mine (eq ▸ child)
        exact ⟨y, by rwa [assign_other env _ other]⟩
    childOnce := fun y z k one two => by
      have a := childAway one
      have b := childAway two
      rw [assign_other env _ a] at one
      rw [assign_other env _ b] at two
      exact h.childOnce y z k one two
    lent := fun k some_ => by
      by_cases mine : (env x).loan k = none
      · rw [loansKept mine] at some_ ⊢
        have other : (env x).carries ≠ some k := fun carries => some_ (released k carries).1
        rw [resources k other mine]
        exact h.lent k some_
      · exact repaid k mine
    whole := fun y k carries none => by
      have other := carriesAway carries
      rw [assign_other env _ other] at carries ⊢
      have apart : (env x).carries ≠ some k := fun mine =>
        other (h.carriedOnce y x k carries mine)
      by_cases mine : (env x).loan k = Option.none
      · rw [loansKept mine] at none
        rw [resources k apart mine]
        exact h.whole y k carries none
      · obtain ⟨shares, perm, found⟩ := repaid k mine
        have empty : shares = [] := by
          rw [none] at perm
          exact List.Perm.eq_nil perm
        have owned : env y = .owned k := Classical.byContradiction fun not =>
          loanSome mine (h.onlyOwnedLent y k carries not)
        rw [found, empty, owned]
        rfl
    carriedNamed := fun k state found live => by
      by_cases carried : (env x).carries = some k
      · rw [(released k carried).2, Option.some.injEq] at found
        exact absurd found.symm live
      · have named : ∃ y, (env y).carries = some k := by
          by_cases mine : (env x).loan k = none
          · rw [resources k carried mine] at found
            exact h.carriedNamed k state found live
          · obtain ⟨shares, _, before⟩ := h.lent k (loanSome mine)
            exact h.carriedNamed k _ before (by cases shares <;> simp [out])
        obtain ⟨y, carries⟩ := named
        have other : y ≠ x := fun eq => carried (eq ▸ carries)
        exact ⟨y, by rwa [assign_other env _ other]⟩
    carriedOnce := fun y z k one two => by
      have a := carriesAway one
      have b := carriesAway two
      rw [assign_other env _ a] at one
      rw [assign_other env _ b] at two
      exact h.carriedOnce y z k one two
    onlyOwnedLent := fun y k carries not => by
      have other := carriesAway carries
      rw [assign_other env _ other] at carries not
      have none := h.onlyOwnedLent y k carries not
      have mine : (env x).loan k = Option.none :=
        Classical.byContradiction fun some_ => loanSome some_ none
      rw [loansKept mine]
      exact none }

/-- What the ledger gains when a fresh name takes this slot. -/
inductive Gains (names : List Nat) (env : Nat → Slot) (l m : Ledger) (slot : Slot) : Prop where
  /-- It answers for a resource nobody answered for. -/
  | custody (r : Nat) (carries : slot.carries = some r) (unlent : loans names env r = [])
      (free : ∀ x, (env x).carries ≠ some r) (state : m.resources.get r = some slot.custody)
      (rest : ∀ k, k ≠ r → m.resources.get k = l.resources.get k)
  /-- It is a borrower. -/
  | share (r : Nat) (entry : Holder × Nat) (carries : slot.carries = none)
      (loan : slot.loan r = some entry) (only : ∀ k, k ≠ r → slot.loan k = none)
      (shares : List (Holder × Nat)) (perm : shares.Perm (entry :: loans names env r))
      (state : m.resources.get r = some (out shares)) (owner : ∃ x, env x = .owned r)
      (rest : ∀ k, k ≠ r → m.resources.get k = l.resources.get k)
  | nothing (carries : slot.carries = none) (loan : ∀ k, slot.loan k = none)
      (rest : ∀ k, m.resources.get k = l.resources.get k)

theorem carries_no_loan {slot : Slot} {r : Nat} (carries : slot.carries = some r) (k : Nat) :
    slot.loan k = none := by
  cases slot with
  | handle id worker target share exit =>
    cases borrowed : worker.borrows <;> simp_all [Slot.carries, Slot.loan]
  | _ => rfl

theorem Holds.add {names env next scope l m} (h : Holds names env next scope l) {y : Nat}
    (new : y ∉ names) {slot : Slot}
    (root : m.tasks.get 0 = l.tasks.get 0)
    (scopes : ∀ k, m.scopes.get k = l.scopes.get k)
    (reservations : ∀ k, m.reservations.get k = l.reservations.get k)
    (tasks : ∀ k, slot.child ≠ some k → m.tasks.get k = l.tasks.get k)
    (handles : ∀ k, slot.child ≠ some k → m.handles.get k = l.handles.get k)
    (child : ∀ k, slot.child = some k → k < next ∧ l.tasks.get k = none)
    (handle : ∀ id worker r share exit, slot = .handle id worker r share exit →
      id ≠ 0 ∧ m.handles.get id = some (handleOf scope id worker r share) ∧
        m.tasks.get id = some (taskOf r exit) ∧ (worker.borrows = true → returns exit = false))
    (bounded : ∀ r, slot.carries = some r → r < next)
    (gains : Gains names env l m slot) :
    Holds (y :: names) (assign env y slot) next scope m := by
  have quiet := h.unnamed new
  have at_ : ∀ z, (z = y ∧ assign env y slot z = slot) ∨ (z ≠ y ∧ assign env y slot z = env z) := by
    intro z
    by_cases same : z = y
    · exact .inl ⟨same, by rw [same, assign_same]⟩
    · exact .inr ⟨same, assign_other env slot same⟩
  have old : ∀ {z : Nat}, env z ≠ .quiet → assign env y slot z = env z := by
    intro z loud
    exact assign_other env slot fun same => loud (same ▸ quiet)
  have childOld : ∀ {z k : Nat}, (env z).child = some k → assign env y slot z = env z := by
    intro z k some_
    exact old fun none => by simp [none, Slot.child] at some_
  have carriesOld : ∀ {z k : Nat}, (env z).carries = some k → assign env y slot z = env z := by
    intro z k some_
    exact old fun none => by simp [none, Slot.carries] at some_
  have freshChild : ∀ {z k : Nat}, (env z).child = some k → slot.child ≠ some k := by
    intro z k some_ mine
    cases found : env z with
    | handle id worker r share exit =>
      simp only [found, Slot.child, Option.some.injEq] at some_
      subst some_
      have := (h.handle z id worker r share exit found).2.2.1
      simp [(child id mine).2] at this
    | _ => simp [found, Slot.child] at some_
  have loansAre : ∀ k, loans (y :: names) (assign env y slot) k =
      (slot.loan k).toList ++ loans names env k := fun k => loans_cons env slot k new
  have resourceBelow : ∀ {r : Nat}, (∃ x, env x = .owned r) → r < next := by
    rintro r ⟨x, own⟩
    obtain ⟨_, _, found⟩ := h.owned own
    exact h.below found
  exact {
    nodup := List.nodup_cons.mpr ⟨new, h.nodup⟩
    named := fun z loud => by
      rcases at_ z with ⟨same, _⟩ | ⟨_, eq⟩
      · exact same ▸ List.mem_cons_self
      · exact List.mem_cons_of_mem _ (h.named z (eq ▸ loud))
    positive := h.positive
    root := by rw [root]; exact h.root
    scopeOpen := by rw [scopes]; exact h.scopeOpen
    scopeOnly := fun k => by rw [scopes]; exact h.scopeOnly k
    freshTask := fun k large => by
      rw [tasks k fun mine => by have := (child k mine).1; omega]
      exact h.freshTask k large
    freshResource := fun k large => by
      have before := h.freshResource k large
      cases gains with
      | custody r carries _ _ _ rest =>
        have := bounded r carries
        rw [rest k (by omega)]
        exact before
      | share r _ _ _ _ _ _ _ owner rest =>
        have := resourceBelow owner
        rw [rest k (by omega)]
        exact before
      | nothing _ _ rest =>
        rw [rest]
        exact before
    freshReservation := fun k => by rw [reservations]; exact h.freshReservation k
    freshHandle := fun k large => by
      rw [handles k fun mine => by have := (child k mine).1; omega]
      exact h.freshHandle k large
    resolved := fun k => by rw [reservations]; exact h.resolved k
    handle := fun z id worker r share exit found => by
      rcases at_ z with ⟨_, eq⟩ | ⟨_, eq⟩
      · exact handle id worker r share exit (eq ▸ found)
      · rw [eq] at found
        have apart : slot.child ≠ some id := freshChild (z := z) (by simp [found, Slot.child])
        rw [tasks id apart, handles id apart]
        exact h.handle z id worker r share exit found
    handleNamed := fun k record found open_ => by
      by_cases mine : slot.child = some k
      · exact ⟨y, by rw [assign_same]; exact mine⟩
      · rw [handles k mine] at found
        obtain ⟨z, some_⟩ := h.handleNamed k record found open_
        exact ⟨z, by rw [childOld some_]; exact some_⟩
    taskNamed := fun k record found nonzero phase => by
      by_cases mine : slot.child = some k
      · exact ⟨y, by rw [assign_same]; exact mine⟩
      · rw [tasks k mine] at found
        obtain ⟨z, some_⟩ := h.taskNamed k record found nonzero phase
        exact ⟨z, by rw [childOld some_]; exact some_⟩
    childOnce := fun a b k one two => by
      rcases at_ a with ⟨sa, ea⟩ | ⟨_, ea⟩ <;> rcases at_ b with ⟨sb, eb⟩ | ⟨_, eb⟩ <;>
        rw [ea] at one <;> rw [eb] at two
      · rw [sa, sb]
      · exact absurd one (freshChild two)
      · exact absurd two (freshChild one)
      · exact h.childOnce a b k one two
    lent := fun k some_ => by
      rw [loansAre] at some_ ⊢
      cases gains with
      | custody r carries unlent _ _ rest =>
        simp only [carries_no_loan carries, Option.toList_none, List.nil_append] at some_ ⊢
        rw [rest k fun eq => some_ (eq ▸ unlent)]
        exact h.lent k some_
      | share r entry _ loan only shares perm state _ rest =>
        by_cases here : k = r
        · subst here
          exact ⟨shares, by simpa [loan] using perm, state⟩
        · simp only [only k here, Option.toList_none, List.nil_append] at some_ ⊢
          rw [rest k here]
          exact h.lent k some_
      | nothing _ loan rest =>
        simp only [loan, Option.toList_none, List.nil_append] at some_ ⊢
        rw [rest]
        exact h.lent k some_
    whole := fun z k carries none => by
      rw [loansAre, List.append_eq_nil_iff] at none
      cases gains with
      | custody r mine _ free state rest =>
        rcases at_ z with ⟨_, eq⟩ | ⟨_, eq⟩ <;> rw [eq] at carries ⊢
        · have : k = r := by
            rw [mine] at carries
            simpa using carries.symm
          rw [this]
          exact state
        · rw [rest k fun same => free z (same ▸ carries)]
          exact h.whole z k carries none.2
      | share r entry quiet_ loan only _ _ _ _ rest =>
        have here : k ≠ r := fun same => by simp [same, loan] at none
        rcases at_ z with ⟨_, eq⟩ | ⟨_, eq⟩ <;> rw [eq] at carries ⊢
        · simp [quiet_] at carries
        · rw [rest k here]
          exact h.whole z k carries none.2
      | nothing quiet_ _ rest =>
        rcases at_ z with ⟨_, eq⟩ | ⟨_, eq⟩ <;> rw [eq] at carries ⊢
        · simp [quiet_] at carries
        · rw [rest]
          exact h.whole z k carries none.2
    carriedNamed := fun k state found live => by
      have before : (∃ z, (env z).carries = some k) → ∃ z, (assign env y slot z).carries = some k :=
        fun ⟨z, carries⟩ => ⟨z, by rw [carriesOld carries]; exact carries⟩
      cases gains with
      | custody r mine _ _ _ rest =>
        by_cases here : k = r
        · exact ⟨y, by rw [assign_same, here]; exact mine⟩
        · rw [rest k here] at found
          exact before (h.carriedNamed k state found live)
      | share r _ _ _ _ _ _ _ owner rest =>
        by_cases here : k = r
        · obtain ⟨x, own⟩ := owner
          exact before ⟨x, by simp [own, Slot.carries, here]⟩
        · rw [rest k here] at found
          exact before (h.carriedNamed k state found live)
      | nothing _ _ rest =>
        rw [rest] at found
        exact before (h.carriedNamed k state found live)
    carriedOnce := fun a b k one two => by
      have never : ∀ {z : Nat}, (env z).carries = some k → slot.carries ≠ some k := by
        intro z carries mine
        cases gains with
        | custody r mine' _ free _ _ =>
          rw [mine', Option.some.injEq] at mine
          exact free z (mine ▸ carries)
        | share _ _ none => simp [none] at mine
        | nothing none => simp [none] at mine
      rcases at_ a with ⟨sa, ea⟩ | ⟨_, ea⟩ <;> rcases at_ b with ⟨sb, eb⟩ | ⟨_, eb⟩ <;>
        rw [ea] at one <;> rw [eb] at two
      · rw [sa, sb]
      · exact absurd one (never two)
      · exact absurd two (never one)
      · exact h.carriedOnce a b k one two
    onlyOwnedLent := fun z k carries not => by
      rw [loansAre]
      rcases at_ z with ⟨_, eq⟩ | ⟨_, eq⟩ <;> rw [eq] at carries not
      · rw [carries_no_loan carries]
        cases gains with
        | custody r mine unlent _ _ _ =>
          rw [mine, Option.some.injEq] at carries
          subst carries
          simpa using unlent
        | share _ _ none => simp [none] at carries
        | nothing none => simp [none] at carries
      · have none := h.onlyOwnedLent z k carries not
        cases gains with
        | custody r mine _ _ _ _ => simpa [carries_no_loan mine] using none
        | share r _ _ _ only _ _ _ owner _ =>
          have here : k ≠ r := by
            rintro rfl
            obtain ⟨x, own⟩ := owner
            have := h.carriedOnce x z k (by simp [own, Slot.carries]) carries
            exact not (this ▸ own)
          simpa [only k here] using none
        | nothing _ loan _ => simpa [loan] using none }

/-! ## The steps of each statement -/

theorem Holds.custodian {names env next scope l} (h : Holds names env next scope l) {k id : Nat}
    (nonzero : id ≠ 0) : l.resources.get k ≠ some (.live (.task id)) := by
  intro found
  obtain ⟨x, carries⟩ := h.carriedNamed k _ found (by simp)
  by_cases none : loans names env k = []
  · have := h.whole x k carries none
    rw [found] at this
    cases slot : env x <;> simp_all [Slot.custody]
  · obtain ⟨shares, perm, state⟩ := h.lent k none
    rw [found] at state
    cases shares with
    | nil => simp [out, nonzero] at state
    | cons _ _ => simp [out] at state

/-- An identity spent on a resolved creation. -/
theorem Holds.resolve {names env next scope l} (h : Holds names env next scope l)
    {record : Reservation} (settled : record.progress ≠ .pending) :
    Holds names env (next + 1) scope
      { l with reservations := l.reservations.set next record } := by
  refine h.skip.congr (fun _ => rfl) (fun _ => rfl) (fun _ => rfl) (fun _ => rfl) ?_ ?_
  · intro k large
    have other : k ≠ next := by omega
    simp only [Table.get_set, other, ite_false]
    exact h.freshReservation k (by omega)
  · intro k found
    simp only [Table.get_set]
    split
    · intro same
      simp only [Option.some.injEq] at same
      exact same ▸ settled
    · exact h.resolved k found

theorem Holds.whole_state {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) (unlent : loans names env r = []) :
    l.resources.get r = some (.live (.task 0)) := by
  simpa [own, Slot.custody] using h.whole x r (by simp [own, Slot.carries]) unlent

theorem use_ok {l : Ledger} {r : Nat} {scopes : List Nat}
    (root : l.tasks.get 0 = some ⟨.active, scopes, none⟩)
    (state : l.resources.get r = some (.live (.task 0))) : l.use 0 r = .ok () := by
  simp [Ledger.use, Ledger.active, root, state, Bind.bind, Except.bind]

theorem Holds.dropped {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (carries : (env x).carries = some r) (child : (env x).child = none)
    (unlent : loans names env r = []) :
    Holds names (assign env x .quiet) next scope (l.put r .dropped) := by
  have none := fun k => carries_no_loan carries k
  refine h.remove (h.named x fun quiet => by simp [quiet, Slot.carries] at carries) rfl
    (fun _ => rfl) (fun _ => rfl) (fun _ _ => rfl) (fun _ _ => rfl)
    (fun k mine => by simp [child] at mine) ?_ ?_ (fun k some_ => absurd (none k) some_)
  · intro k other _
    have apart : k ≠ r := fun same => other (same ▸ carries)
    simp [Ledger.put, Table.get_set, apart]
  · intro k mine
    rw [carries, Option.some.injEq] at mine
    subst mine
    exact ⟨unlent, by simp [Ledger.put, Table.get_set]⟩

/-- `drop x;` -/
theorem Holds.drop {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) (unlent : loans names env r = []) :
    ∃ m, replay l [.use 0 r, .drop 0 r] = .ok (m, []) ∧
      Holds names (assign env x .quiet) next scope m := by
  refine ⟨l.put r .dropped, ?_, h.dropped (by simp [own, Slot.carries])
    (by simp [own, Slot.child]) unlent⟩
  simp [replay, step, Ledger.release, use_ok h.root (h.whole_state own unlent), Except.map,
    Bind.bind, Except.bind]

/-- A resource a name answered for, now under a fresh name. -/
theorem Holds.rename {names env next scope l m} (h : Holds names env next scope l) {y r : Nat}
    (new : y ∉ names) {slot : Slot} (is : slot = .owned r ∨ slot = .held r) (small : r < next)
    (unlent : loans names env r = []) (free : ∀ x, (env x).carries ≠ some r)
    (tasks : ∀ k, m.tasks.get k = l.tasks.get k) (scopes : ∀ k, m.scopes.get k = l.scopes.get k)
    (reservations : ∀ k, m.reservations.get k = l.reservations.get k)
    (handles : ∀ k, m.handles.get k = l.handles.get k)
    (state : m.resources.get r = some (.live (.task 0)))
    (rest : ∀ k, k ≠ r → m.resources.get k = l.resources.get k) :
    Holds (y :: names) (assign env y slot) next scope m := by
  have carries : slot.carries = some r := by rcases is with rfl | rfl <;> rfl
  have custody : slot.custody = .live (.task 0) := by rcases is with rfl | rfl <;> rfl
  have child : slot.child = none := by rcases is with rfl | rfl <;> rfl
  refine h.add new (tasks 0) scopes reservations (fun k _ => tasks k) (fun k _ => handles k)
    (fun k mine => by simp [child] at mine) ?_ ?_
    (.custody r carries unlent free (by rw [custody]; exact state) rest)
  · intro id worker target share exit eq
    rcases is with rfl | rfl <;> simp at eq
  · intro k mine
    rw [carries, Option.some.injEq] at mine
    exact mine ▸ small

/-- `match qcore_buffer_new(v) { Ok x => … }` -/
theorem Holds.allocate {names env next scope l} (h : Holds names env next scope l) {x : Nat}
    (new : x ∉ names) :
    ∃ m, replay l [.acquire 0 next] = .ok (m, []) ∧
      Holds (x :: names) (assign env x (.owned next)) (next + 1) scope m := by
  have none := h.freshResource next (Nat.le_refl _)
  refine ⟨l.put next (.live (.task 0)), ?_, ?_⟩
  · simp [replay, step, Ledger.acquire, Ledger.active, h.root, none, Except.map,
      Bind.bind, Except.bind]
  · refine h.skip.rename new (.inl rfl) (by omega) (h.no_loans (Nat.le_refl _)) ?_ (fun _ => rfl)
      (fun _ => rfl) (fun _ => rfl) (fun _ => rfl) (by simp [Ledger.put, Table.get_set]) ?_
    · intro y carries
      have := h.whole y next carries (h.no_loans (Nat.le_refl _))
      simp [none] at this
    · intro k other
      simp [Ledger.put, Table.get_set, other]

/-- `let y = qcore_error_payload(e);` -/
theorem Holds.take {names env next scope l} (h : Holds names env next scope l) {y e r : Nat}
    (new : y ∉ names) (held : env e = .held r) :
    Holds (y :: names) (assign (assign env e .quiet) y (.owned r)) next scope l := by
  have carries : (env e).carries = some r := by simp [held, Slot.carries]
  have unlent := h.onlyOwnedLent e r carries (by simp [held])
  have state : l.resources.get r = some (.live (.task 0)) := by
    simpa [held, Slot.custody] using h.whole e r carries unlent
  have gone := h.dropped carries (by simp [held, Slot.child]) unlent
  refine gone.rename new (.inl rfl) (h.below state) ?_ ?_ (fun _ => rfl) (fun _ => rfl)
    (fun _ => rfl) (fun _ => rfl) state ?_
  · rw [loans_quiet env e r (carries_no_loan carries r)]
    exact unlent
  · intro x mine
    by_cases same : x = e
    · simp [same, assign_same, Slot.carries] at mine
    · rw [assign_other env _ same] at mine
      exact same (h.carriedOnce x e r mine carries)
  · intro k other
    simp [Ledger.put, Table.get_set, other]

/-! ## Creations -/

def reservationOf (scope : Nat) (moves : List Nat) (lending : List (Nat × Nat))
    (progress : Progress) : Reservation :=
  ⟨0, scope, moves, lending, [], progress⟩

/-- The ledger with a creation in flight. -/
def inFlight (l : Ledger) (scope id : Nat) (moves : List Nat) (lending : List (Nat × Nat))
    (r : Nat) (state : Resource) : Ledger :=
  { l.put r state with
    reservations := l.reservations.set id (reservationOf scope moves lending .pending) }

/-- The ledger with the child running. -/
def running (l : Ledger) (scope id : Nat) (moves : List Nat) (lending : List (Nat × Nat))
    (r : Nat) (state : Resource) : Ledger :=
  { l.put r state with
    reservations := l.reservations.set id (reservationOf scope moves lending (.committed id id))
    tasks := l.tasks.set id ⟨.active, [], none⟩
    handles := l.handles.set id ⟨0, scope, id, false, lending, [], false⟩ }

theorem complete_ok {m : Ledger} {id : Nat} {result : Outcome} {resources : List Nat}
    (nonzero : id ≠ 0) (task : m.tasks.get id = some ⟨.active, [], none⟩)
    (label : result.emptyLabel = false)
    (resolved : ∀ k record, m.reservations.get k = some record → record.progress ≠ .pending)
    (childless : ∀ k record, m.handles.get k = some record → record.consumed = false →
      record.creator ≠ id)
    (names : result.names resources = true) (distinct : unique resources = .ok ())
    (exact_ : m.holdsExactly id resources = true) :
    m.complete id result resources =
      .ok ((m.give resources (.capsule id)).setTask id
        ⟨.completed, [], some ⟨result, resources⟩⟩) := by
  have scopes : m.openScopes id = [] := by simp [Ledger.openScopes, task]
  have quiet : m.reservations.count (fun r => r.creator == id && r.progress == .pending) = 0 :=
    Table.count_eq_zero.mpr fun k record found => by simp [resolved k record found]
  have alone : m.handles.count (fun h => h.creator == id && !h.consumed) = 0 :=
    Table.count_eq_zero.mpr fun k record found => by
      cases consumed : record.consumed with
      | true => simp
      | false => simp [childless k record found consumed]
  simp [Ledger.complete, Ledger.active, task, nonzero, label, scopes, quiet, alone,
    NestedTaskWorkers.canComplete, names, distinct, exact_, Bind.bind, Except.bind]

/-- What the running child sees of the ledger. -/
theorem Holds.running_child {names env next scope l} (h : Holds names env next scope l)
    {moves : List Nat} {lending : List (Nat × Nat)} {r : Nat} {state : Resource} :
    (running l scope next moves lending r state).tasks.get next = some ⟨.active, [], none⟩ ∧
      (∀ k record, (running l scope next moves lending r state).reservations.get k = some record →
        record.progress ≠ .pending) ∧
      ∀ k record, (running l scope next moves lending r state).handles.get k = some record →
        record.consumed = false → record.creator ≠ next := by
  refine ⟨by simp [running, Table.get_set], ?_, ?_⟩
  · intro k record found
    simp only [running, Table.get_set] at found
    split at found
    · simp only [Option.some.injEq] at found
      subst found
      simp [reservationOf]
    · exact h.resolved k record found
  · intro k record found open_
    simp only [running, Table.get_set] at found
    split at found
    · simp only [Option.some.injEq] at found
      subst found
      exact fun same => h.positive same.symm
    · obtain ⟨x, child⟩ := h.handleNamed k record found open_
      cases slot : env x with
      | handle id worker target share exit =>
        simp only [slot, Slot.child, Option.some.injEq] at child
        subst child
        rw [(h.handle x id worker target share exit slot).2.1, Option.some.injEq] at found
        subst found
        exact fun same => h.positive same.symm
      | _ => simp [slot, Slot.child] at child

theorem outcome_label (exit : Finish) (r : Nat) : (outcome exit r).emptyLabel = false := by
  cases exit <;> rfl

theorem outcome_names (exit : Finish) (r : Nat) :
    (outcome exit r).names (keptBy exit r) = true := by
  cases exit <;> simp [outcome, Outcome.names, keptBy, returns]

theorem step_one {l m : Ledger} {next : Step} {caps : List Capsule}
    (one : step l next = .ok (m, caps)) : replay l [next] = .ok (m, caps) := by
  simp [replay, one]

/-- `match spawn s w(move x) { … }`: the creation in flight, refused, or done
with the child completed by one of its exits. -/
theorem Holds.spawn {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) (unlent : loans names env r = []) :
    ∃ m, replay l [.use 0 r, .reserve 0 scope next [r] [] []] = .ok (m, []) ∧
      (∃ n, replay m [.rollback 0 next] = .ok (n, []) ∧ Holds names env (next + 1) scope n) ∧
      ∀ y, y ∉ names → ∀ worker exit, worker.borrows = false →
        ∃ n, replay m (.commit 0 next next next :: childSteps false exit next r) = .ok (n, []) ∧
          Holds (y :: names) (assign (assign env x .quiet) y (.handle next worker r 0 exit))
            (next + 1) scope n := by
  have state := h.whole_state own unlent
  have small := h.below state
  have carries : (env x).carries = some r := by simp [own, Slot.carries]
  have unspent := h.freshReservation next (Nat.le_refl _)
  refine ⟨inFlight l scope next [r] [] r (.live (.reservation next)), ?_, ?_, ?_⟩
  · simp [replay, step, use_ok h.root state, Ledger.reserve, Ledger.ownedScope, Ledger.active,
      Ledger.openScopes, h.root, h.scopeOpen, unspent, unique, repeated, Ledger.give, Except.map,
      Bind.bind, Except.bind, Pure.pure, Except.pure, inFlight, reservationOf, Ledger.put]
  · refine ⟨{ l.put r (.live (.task 0)) with
      reservations := l.reservations.set next (reservationOf scope [r] [] .rolledBack) }, ?_, ?_⟩
    · simp [replay, step, Ledger.rollback, Ledger.pending, Ledger.ownedScope, Ledger.active,
        h.root, h.scopeOpen, Ledger.give, Except.map, Table.get_set, set_set,
        Bind.bind, Except.bind, Pure.pure, Except.pure, inFlight, reservationOf, Ledger.put]
    · have base := h.resolve (record := reservationOf scope [r] [] .rolledBack)
        (by simp [reservationOf])
      refine base.congr (fun _ => rfl) (fun _ => rfl) (fun _ => rfl) ?_ base.freshReservation
        base.resolved
      intro k
      simp only [Ledger.put, Table.get_set]
      split
      · next same => rw [same, state]
      · rfl
  · intro y new worker exit owning
    have commit : step (inFlight l scope next [r] [] r (.live (.reservation next)))
        (.commit 0 next next next) =
        .ok (running l scope next [r] [] r (.live (.task next)), []) := by
      simp [step, Ledger.commit, Ledger.pending, Ledger.ownedScope, Ledger.active,
        h.root, h.scopeOpen, Ledger.give, Except.map, Table.get_set, set_set,
        h.freshTask next (Nat.le_refl _), h.freshHandle next (Nat.le_refl _),
        Bind.bind, Except.bind, Pure.pure, Except.pure, inFlight, running, reservationOf,
        Ledger.put]
    obtain ⟨task, resolved, childless⟩ := h.running_child (moves := [r]) (lending := [])
      (r := r) (state := .live (.task next))
    have gone := (h.dropped carries (by simp [own, Slot.child]) unlent).resolve
      (record := reservationOf scope [r] [] (.committed next next)) (by simp [reservationOf])
    have nowhere : ∀ z, (assign env x .quiet z).carries ≠ some r := by
      intro z mine
      by_cases same : z = x
      · simp [same, assign_same, Slot.carries] at mine
      · rw [assign_other env _ same] at mine
        exact same (h.carriedOnce z x r mine carries)
    have empty : loans names (assign env x .quiet) r = [] := by
      rw [loans_quiet env x r (carries_no_loan carries r)]
      exact unlent
    have rootApart : (0 : Nat) ≠ next := fun same => h.positive same.symm
    have noTask := h.freshTask next (Nat.le_refl _)
    cases kept : returns exit with
    | true =>
      refine ⟨((running l scope next [r] [] r (.live (.task next))).give [r]
        (.capsule next)).setTask next ⟨.completed, [], some ⟨outcome exit r, [r]⟩⟩, ?_, ?_⟩
      · have whole : (running l scope next [r] [] r (.live (.task next))).holdsExactly next [r]
            = true := by
          have : (running l scope next [r] [] r (.live (.task next))).resources.any
              (fun k state => state == .live (.task next) && ![r].contains k) = false := by
            refine Table.any_eq_false.mpr fun k state' found => ?_
            simp only [running, Ledger.put, Table.get_set] at found
            split at found
            · next same => simp [same]
            · have : state' ≠ .live (.task next) := fun eq =>
                h.custodian h.positive (eq ▸ found)
              simp [this]
          rw [Ledger.holdsExactly, this]
          simp [running, Ledger.put, Table.get_set]
        have done := complete_ok (result := outcome exit r) (resources := [r]) h.positive task
          (outcome_label exit r) resolved childless
          (by simpa [keptBy, kept] using outcome_names exit r) (by simp [unique, repeated]) whole
        have last := replay_step commit (step_one (next := .complete next (outcome exit r) [r])
          (by simp only [step, done]; rfl))
        simpa [childSteps, kept] using last
      · refine gone.add new ?_ (fun _ => rfl) (fun _ => rfl) ?_ ?_ ?_ ?_ ?_
          (.custody r (by simp [Slot.carries, owning, kept]) empty nowhere ?_ ?_)
        · simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, rootApart]
        · intro k other
          have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
          simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, apart]
        · intro k other
          have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
          simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, apart]
        · intro k mine
          simp only [Slot.child, Option.some.injEq] at mine
          subst mine
          exact ⟨by omega, noTask⟩
        · intro id worker' target share exit' eq
          cases eq
          simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, handleOf, taskOf,
            owning, keptBy, kept, h.positive]
        · intro k mine
          simp only [Slot.carries, owning, kept, Bool.not_false, Bool.and_self, ite_true,
            Option.some.injEq] at mine
          omega
        · simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, Slot.custody]
        · intro k other
          simp [Ledger.setTask, Ledger.give, Ledger.put, running, Table.get_set, other]
    | false =>
      refine ⟨((running l scope next [r] [] r (.live (.task next))).put r .dropped).setTask next
        ⟨.completed, [], some ⟨outcome exit r, []⟩⟩, ?_, ?_⟩
      · have drop : step (running l scope next [r] [] r (.live (.task next))) (.drop next r) =
            .ok ((running l scope next [r] [] r (.live (.task next))).put r .dropped, []) := by
          have here : (running l scope next [r] [] r (.live (.task next))).resources.get r =
              some (.live (.task next)) := by simp [running, Ledger.put, Table.get_set]
          simp [step, Ledger.release, Ledger.use, Ledger.active, task, here, Except.map,
            Bind.bind, Except.bind]
        have whole : ((running l scope next [r] [] r (.live (.task next))).put r
            .dropped).holdsExactly next [] = true := by
          have : ((running l scope next [r] [] r (.live (.task next))).put r
              .dropped).resources.any
              (fun k state => state == .live (.task next) && !([] : List Nat).contains k)
                = false := by
            refine Table.any_eq_false.mpr fun k state' found => ?_
            simp only [running, Ledger.put, set_set, Table.get_set] at found
            split at found
            · simp only [Option.some.injEq] at found
              simp [← found]
            · have : state' ≠ .live (.task next) := fun eq =>
                h.custodian h.positive (eq ▸ found)
              simp [this]
          simp only [Ledger.holdsExactly, this]
          rfl
        have done := complete_ok (m := (running l scope next [r] [] r (.live (.task next))).put r
          .dropped) (result := outcome exit r) (resources := []) h.positive task
          (outcome_label exit r) resolved childless
          (by simpa [keptBy, kept] using outcome_names exit r) (by simp [unique, repeated]) whole
        have last := replay_step commit (replay_step drop
          (step_one (next := .complete next (outcome exit r) []) (by simp only [step, done]; rfl)))
        simpa [childSteps, kept, Ledger.give] using last
      · refine gone.add new ?_ (fun _ => rfl) (fun _ => rfl) ?_ ?_ ?_ ?_ ?_
          (.nothing (by simp [Slot.carries, kept]) (by simp [Slot.loan, owning]) ?_)
        · simp [Ledger.setTask, Ledger.put, running, Table.get_set, rootApart]
        · intro k other
          have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
          simp [Ledger.setTask, Ledger.put, running, Table.get_set, apart]
        · intro k other
          have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
          simp [Ledger.setTask, Ledger.put, running, Table.get_set, apart]
        · intro k mine
          simp only [Slot.child, Option.some.injEq] at mine
          subst mine
          exact ⟨by omega, noTask⟩
        · intro id worker' target share exit' eq
          cases eq
          simp [Ledger.setTask, Ledger.put, running, Table.get_set, handleOf, taskOf,
            owning, keptBy, kept, h.positive]
        · intro k mine
          simp [Slot.carries, kept] at mine
        · intro k
          simp [Ledger.setTask, Ledger.put, running, set_set, Table.get_set]

theorem loan_entry {names env next scope l} (h : Holds names env next scope l) {r : Nat}
    {entry : Holder × Nat} (inside : entry ∈ loans names env r) :
    ∃ x id worker exit, env x = .handle id worker r entry.2 exit ∧ entry.1 = .borrower id ∧
      worker.borrows = true ∧ id < next := by
  obtain ⟨x, _, found⟩ := List.mem_filterMap.mp inside
  cases slot : env x with
  | handle id worker target share exit =>
    simp only [slot, Slot.loan] at found
    split at found
    · next both =>
      simp only [Option.some.injEq] at found
      subst found
      refine ⟨x, id, worker, exit, by rw [slot, both.2], rfl, both.1, ?_⟩
      have := (h.handle x id worker target share exit slot).2.1
      rcases Nat.lt_or_ge id next with small | large
      · exact small
      · simp [h.freshHandle id large] at this
    · simp at found
  | _ => simp [slot, Slot.loan] at found

theorem total_perm {a b : List (Holder × Nat)} (same : a.Perm b) : total a = total b := by
  induction same with
  | nil => rfl
  | cons _ _ ih => simpa [total] using ih
  | swap _ _ _ => simp [total, Nat.add_left_comm]
  | trans _ _ one two => exact one.trans two

/-- `match spawn s w(read x share S) { … }`, in the same three parts. -/
theorem Holds.share {names env next scope l} (h : Holds names env next scope l) {x r share : Nat}
    (own : env x = .owned r) (positive : 0 < share) (few : (loans names env r).length < 2)
    (enough : total (loans names env r) + share ≤ 1024) :
    ∃ m, replay l [.reserve 0 scope next [] [(r, share)] []] = .ok (m, []) ∧
      (∃ n, replay m [.rollback 0 next] = .ok (n, []) ∧ Holds names env (next + 1) scope n) ∧
      ∀ y, y ∉ names → ∀ worker exit, worker.borrows = true → returns exit = false →
        ∃ n, replay m (.commit 0 next next next :: childSteps true exit next r) = .ok (n, []) ∧
          Holds (y :: names) (assign env y (.handle next worker r share exit))
            (next + 1) scope n := by
  obtain ⟨shares, perm, state⟩ := h.owned own
  have few' : shares.length < 2 := by rw [perm.length_eq]; exact few
  have enough' : total shares + share ≤ 1024 := by rw [total_perm perm]; exact enough
  have notPending : ∀ entry ∈ shares, entry.1 ≠ .pending next := by
    intro entry inside same
    obtain ⟨_, _, _, _, _, holder, _⟩ := loan_entry h (perm.mem_iff.mp inside)
    simp [holder] at same
  have notChild : ∀ entry ∈ shares, entry.1 ≠ .borrower next := by
    intro entry inside same
    obtain ⟨_, _, _, _, _, holder, _, small⟩ := loan_entry h (perm.mem_iff.mp inside)
    rw [holder, Holder.borrower.injEq] at same
    omega
  have small := h.below state
  have unspent := h.freshReservation next (Nat.le_refl _)
  have noTask := h.freshTask next (Nat.le_refl _)
  have noHandle := h.freshHandle next (Nat.le_refl _)
  have rootApart : (0 : Nat) ≠ next := fun same => h.positive same.symm
  have lend := lend_out (holder := .pending next) state positive few' enough' notPending
  have back : ∀ m : Ledger,
      m.resources.get r = some (out (place (.pending next, share) shares)) →
      m.reclaim 0 (.pending next) (r, share) = .ok (m.put r (out shares)) := by
    intro m found
    rw [reclaim_out found ((place_perm _ _).mem_iff.mpr List.mem_cons_self),
      filter_place _ _ fun inside => notPending _ inside rfl]
  refine ⟨inFlight l scope next [] [(r, share)] r (out (place (.pending next, share) shares)),
    ?_, ?_, ?_⟩
  · simp [replay, step, Ledger.reserve, Ledger.ownedScope, Ledger.active,
      Ledger.openScopes, h.root, h.scopeOpen, unspent, unique, repeated, Ledger.give, Except.map,
      lend, Bind.bind, Except.bind, Pure.pure, Except.pure, inFlight, reservationOf, Ledger.put]
  · refine ⟨{ l.put r (out shares) with
      reservations := l.reservations.set next (reservationOf scope [] [(r, share)] .rolledBack) },
      ?_, ?_⟩
    · have return_ := back (inFlight l scope next [] [(r, share)] r
        (out (place (.pending next, share) shares))) (by simp [inFlight, Ledger.put, Table.get_set])
      have pending : (inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares))).pending 0 next =
          .ok (reservationOf scope [] [(r, share)] .pending) := by
        simp [Ledger.pending, Ledger.ownedScope, Ledger.active, h.root, h.scopeOpen,
          Table.get_set, Bind.bind, Except.bind, inFlight, reservationOf, Ledger.put]
      simp [replay, step, Ledger.rollback, pending, reservationOf, return_, Ledger.give,
        Except.map, Bind.bind, Except.bind, Pure.pure, Except.pure]
      simp [inFlight, Ledger.put, set_set]
    · have base := h.resolve (record := reservationOf scope [] [(r, share)] .rolledBack)
        (by simp [reservationOf])
      refine base.congr (fun _ => rfl) (fun _ => rfl) (fun _ => rfl) ?_ base.freshReservation
        base.resolved
      intro k
      simp only [Ledger.put, Table.get_set]
      split
      · next same => rw [same, state]
      · rfl
  · intro y new worker exit borrowing kept
    have commit : step (inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares))) (.commit 0 next next next) =
        .ok (running l scope next [] [(r, share)] r
          (out (place (.borrower next, share) shares)), []) := by
      have pending : (inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares))).pending 0 next =
          .ok (reservationOf scope [] [(r, share)] .pending) := by
        simp [Ledger.pending, Ledger.ownedScope, Ledger.active, h.root, h.scopeOpen,
          Table.get_set, Bind.bind, Except.bind, inFlight, reservationOf, Ledger.put]
      have return_ := back { inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares)) with
          tasks := l.tasks.set next ⟨.active, [], none⟩
          handles := l.handles.set next ⟨0, scope, next, false, [(r, share)], [], false⟩ }
        (by simp [inFlight, Ledger.put, Table.get_set])
      have again := lend_out (l := Ledger.put { inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares)) with
          tasks := l.tasks.set next ⟨.active, [], none⟩
          handles := l.handles.set next ⟨0, scope, next, false, [(r, share)], [], false⟩ } r
          (out shares)) (r := r) (holder := .borrower next)
        (by simp [Ledger.put, Table.get_set]) positive few' enough' notChild
      have noTask' : (inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares))).tasks.get next = none := noTask
      have noHandle' : (inFlight l scope next [] [(r, share)] r
          (out (place (.pending next, share) shares))).handles.get next = none := noHandle
      simp only [step, Ledger.commit, pending, noTask', noHandle', Bind.bind, Except.bind,
        reservationOf, Ledger.give, List.foldl_nil, List.foldlM_cons, List.foldlM_nil,
        Option.isSome_none, Bool.false_eq_true, ite_false, Pure.pure, Except.pure]
      simp only [inFlight] at return_ again ⊢
      simp only [Ledger.put, reservationOf, set_set] at return_ again ⊢
      simp [return_, again, Except.map, running, Ledger.put, set_set, reservationOf]
    obtain ⟨task, resolved, childless⟩ := h.running_child (moves := []) (lending := [(r, share)])
      (r := r) (state := out (place (.borrower next, share) shares))
    have gone := h.resolve (record := reservationOf scope [] [(r, share)] (.committed next next))
      (by simp [reservationOf])
    refine ⟨(running l scope next [] [(r, share)] r
      (out (place (.borrower next, share) shares))).setTask next
        ⟨.completed, [], some ⟨outcome exit r, []⟩⟩, ?_, ?_⟩
    · have whole : (running l scope next [] [(r, share)] r
          (out (place (.borrower next, share) shares))).holdsExactly next [] = true := by
        have : (running l scope next [] [(r, share)] r
            (out (place (.borrower next, share) shares))).resources.any
            (fun k state => state == .live (.task next) && !([] : List Nat).contains k)
              = false := by
          refine Table.any_eq_false.mpr fun k state' found => ?_
          simp only [running, Ledger.put, Table.get_set] at found
          split at found
          · simp only [out_place, Option.some.injEq] at found
            simp [← found]
          · have : state' ≠ .live (.task next) := fun eq =>
              h.custodian h.positive (eq ▸ found)
            simp [this]
        rw [Ledger.holdsExactly, this]
        rfl
      have done := complete_ok (result := outcome exit r) (resources := []) h.positive task
        (outcome_label exit r) resolved childless
        (by simpa [keptBy, kept] using outcome_names exit r) (by simp [unique, repeated]) whole
      have last := replay_step commit
        (step_one (next := .complete next (outcome exit r) []) (by simp only [step, done]; rfl))
      simpa [childSteps, Ledger.give] using last
    · refine gone.add new ?_ (fun _ => rfl) (fun _ => rfl) ?_ ?_ ?_ ?_ ?_
        (.share r (.borrower next, share) (by simp [Slot.carries, borrowing])
          (by simp [Slot.loan, borrowing]) ?_ (place (.borrower next, share) shares)
          ((place_perm _ _).trans (perm.cons _)) ?_ ⟨x, own⟩ ?_)
      · simp [Ledger.setTask, Ledger.put, running, Table.get_set, rootApart]
      · intro k other
        have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
        simp [Ledger.setTask, Ledger.put, running, Table.get_set, apart]
      · intro k other
        have apart : k ≠ next := fun same => other (by simp [Slot.child, same])
        simp [Ledger.setTask, Ledger.put, running, Table.get_set, apart]
      · intro k mine
        simp only [Slot.child, Option.some.injEq] at mine
        subst mine
        exact ⟨by omega, noTask⟩
      · intro id worker' target share' exit' eq
        cases eq
        simp [Ledger.setTask, Ledger.put, running, Table.get_set, handleOf, taskOf,
          borrowing, keptBy, kept, h.positive]
      · intro k mine
        simp [Slot.carries, borrowing] at mine
      · intro k other
        simp [Slot.loan, Ne.symm other]
      · simp [Ledger.setTask, Ledger.put, running, Table.get_set]
      · intro k other
        simp [Ledger.setTask, Ledger.put, running, Table.get_set, other]

/-! ## Joins -/

/-- What a join leaves of the child's resource. -/
theorem Holds.join {names env next scope l} (h : Holds names env next scope l)
    {x id r share : Nat} {worker : Worker} {exit : Finish}
    (slot : env x = .handle id worker r share exit) :
    ∃ m, replay l [.join 0 id] = .ok (m, [⟨outcome exit r, keptBy exit r⟩]) ∧
      ∀ y, y ∉ names → Holds (y :: names)
        (assign (assign env x .quiet) y (result exit r)) next scope m := by
  obtain ⟨nonzero, handle, task, borrowed⟩ := h.handle x id worker r share exit slot
  have inside : x ∈ names := h.named x (by simp [slot])
  have child : (env x).child = some id := by simp [slot, Slot.child]
  have rootApart : (0 : Nat) ≠ id := fun same => nonzero same.symm
  have joinable : l.joinable 0 id = .ok (handleOf scope id worker r share) := by
    simp [Ledger.joinable, Ledger.ownedScope, Ledger.active, h.root, h.scopeOpen, handle,
      handleOf, Bind.bind, Except.bind]
  cases lending : worker.borrows with
  | true =>
    have kept := borrowed lending
    have entry : (env x).loan r = some (.borrower id, share) := by simp [slot, Slot.loan, lending]
    have split_ := loans_release h.nodup env inside r
    rw [entry] at split_
    obtain ⟨shares, perm, state⟩ := h.lent r fun none => by
      simpa [none] using split_.length_eq
    have back := reclaim_out state
      (perm.mem_iff.mpr (split_.mem_iff.mpr (by simp : (Holder.borrower id, share) ∈ _)))
    have others : ∀ e ∈ loans names (assign env x .quiet) r, e ≠ (.borrower id, share) := by
      rintro e there rfl
      obtain ⟨y, _, found⟩ := List.mem_filterMap.mp there
      by_cases same : y = x
      · simp [same, assign_same, Slot.loan] at found
      · rw [assign_other env _ same] at found
        cases other : env y with
        | handle id' worker' target share' exit' =>
          simp only [other, Slot.loan] at found
          split at found
          · simp only [Option.some.injEq, Prod.mk.injEq, Holder.borrower.injEq] at found
            exact same (h.childOnce y x id (by simp [other, Slot.child, found.1]) child)
          · simp at found
        | _ => simp [other, Slot.loan] at found
    have left : (shares.filter (· != (.borrower id, share))).Perm
        (loans names (assign env x .quiet) r) := by
      refine ((perm.trans split_).filter _).trans ?_
      rw [Option.toList_some, List.singleton_append, List.filter_cons]
      simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
      rw [List.filter_eq_self.mpr fun e there => by simpa using others e there]
    refine ⟨{ (l.put r (out (shares.filter (· != (.borrower id, share))))).setTask id
        ⟨.joined, [], none⟩ with
        handles := l.handles.set id { handleOf scope id worker r share with consumed := true } },
      ?_, ?_⟩
    · refine step_one ?_
      simp only [step, Ledger.join, joinable, Bind.bind, Except.bind]
      simp only [handleOf, task, taskOf, lending, ite_true, List.foldlM_cons, List.foldlM_nil,
        back, Bind.bind, Except.bind, Pure.pure, Except.pure]
      simp [keptBy, kept, Ledger.give, Except.map, Ledger.setTask, Ledger.put]
    · intro y new
      have quiet : result exit r = .quiet := by
        cases exit <;> simp_all [result, returns]
      rw [quiet]
      refine Holds.note ?_ new
      refine h.remove inside ?_ (fun _ => rfl) (fun _ => rfl) ?_ ?_ ?_ ?_ ?_ ?_
      · simp [Ledger.setTask, Table.get_set, rootApart, Ledger.put]
      · intro k other
        have apart : k ≠ id := fun same => other (same ▸ child)
        simp [Ledger.setTask, Table.get_set, apart, Ledger.put]
      · intro k other
        have apart : k ≠ id := fun same => other (same ▸ child)
        simp [Table.get_set, apart]
      · intro k mine
        rw [child, Option.some.injEq] at mine
        subst mine
        simp [Ledger.setTask, Table.get_set]
      · intro k _ none
        have apart : k ≠ r := fun same => by simp [same, entry] at none
        simp [Ledger.setTask, Table.get_set, apart, Ledger.put]
      · intro k mine
        simp [slot, Slot.carries, lending] at mine
      · intro k some_
        have here : k = r := Classical.byContradiction fun apart =>
          some_ (by simp [slot, Slot.loan, Ne.symm apart])
        subst here
        exact ⟨_, left, by simp [Ledger.setTask, Table.get_set, Ledger.put]⟩
  | false =>
    have noLoan : ∀ k, (env x).loan k = none := by simp [slot, Slot.loan, lending]
    have joined : ∀ m : Ledger, m = { ((l.setTask id ⟨.joined, [], none⟩).give (keptBy exit r)
          (.task 0)) with
          handles := l.handles.set id { handleOf scope id worker r share with consumed := true } } →
        replay l [.join 0 id] = .ok (m, [⟨outcome exit r, keptBy exit r⟩]) := by
      rintro m rfl
      refine step_one ?_
      simp only [step, Ledger.join, joinable, Bind.bind, Except.bind]
      simp only [handleOf, task, taskOf, lending, Bool.false_eq_true, ite_false,
        List.foldlM_nil, Pure.pure, Except.pure]
      cases kept : returns exit <;>
        simp [keptBy, kept, Ledger.give, Except.map, Ledger.setTask, Ledger.put]
    refine ⟨_, joined _ rfl, fun y new => ?_⟩
    have virtual : Holds names (assign env x .quiet) next scope
        { (if returns exit then l.put r .dropped else l).setTask id ⟨.joined, [], none⟩ with
          handles := l.handles.set id
            { handleOf scope id worker r share with consumed := true } } := by
      refine h.remove inside ?_ ?_ ?_ ?_ ?_ ?_ ?_ ?_ (fun k some_ => absurd (noLoan k) some_)
      · cases returns exit <;> simp [Ledger.setTask, Table.get_set, rootApart, Ledger.put]
      · intro k
        cases returns exit <;> rfl
      · intro k
        cases returns exit <;> rfl
      · intro k other
        have apart : k ≠ id := fun same => other (same ▸ child)
        cases returns exit <;> simp [Ledger.setTask, Table.get_set, apart, Ledger.put]
      · intro k other
        have apart : k ≠ id := fun same => other (same ▸ child)
        simp [Table.get_set, apart]
      · intro k mine
        rw [child, Option.some.injEq] at mine
        subst mine
        simp [Ledger.setTask, Table.get_set]
      · intro k other _
        cases kept : returns exit with
        | false => simp [Ledger.setTask]
        | true =>
          have apart : k ≠ r := fun same => other (by simp [slot, Slot.carries, lending, kept, same])
          simp [Ledger.setTask, Table.get_set, apart, Ledger.put]
      · intro k mine
        have unlent := h.onlyOwnedLent x k mine (by simp [slot])
        simp only [slot, Slot.carries, lending, Bool.not_false, Bool.true_and,
          Option.ite_none_right_eq_some, Option.some.injEq] at mine
        obtain ⟨kept, rfl⟩ := mine
        exact ⟨unlent, by simp [kept, Ledger.setTask, Table.get_set, Ledger.put]⟩
    cases kept : returns exit with
    | false =>
      have quiet : result exit r = .quiet := by
        cases exit <;> simp_all [result, returns]
      rw [quiet]
      simpa [keptBy, kept, Ledger.give] using virtual.note new
    | true =>
      have carries : (env x).carries = some r := by simp [slot, Slot.carries, lending, kept]
      have unlent := h.onlyOwnedLent x r carries (by simp [slot])
      have small := h.below (h.whole x r carries unlent)
      refine virtual.rename new (by cases exit <;> simp_all [result, returns]) small ?_ ?_
        ?_ ?_ ?_ (fun _ => rfl) ?_ ?_
      · rw [loans_quiet env x r (noLoan r)]
        exact unlent
      · intro z mine
        by_cases same : z = x
        · simp [same, assign_same, Slot.carries] at mine
        · rw [assign_other env _ same] at mine
          exact same (h.carriedOnce z x r mine carries)
      · intro k
        simp [kept, keptBy, Ledger.give, Ledger.setTask, Ledger.put]
      · intro k
        simp [kept, keptBy, Ledger.give, Ledger.setTask, Ledger.put]
      · intro k
        simp [kept, keptBy, Ledger.give, Ledger.setTask, Ledger.put]
      · simp [kept, keptBy, Ledger.give, Ledger.setTask, Ledger.put, Table.get_set]
      · intro k other
        simp [kept, keptBy, Ledger.give, Ledger.setTask, Ledger.put, Table.get_set, other]

/-! ## The scope -/

/-- The thread scope opens on a new ledger. -/
theorem holds_at_entry (scope : Nat) :
    ∃ m, replay TaskLedger.initial [.enterScope 0 scope] = .ok (m, []) ∧
      Holds [] (fun _ => .quiet) 1 scope m := by
  refine ⟨⟨[(0, ⟨.active, [scope], none⟩)], [(scope, ⟨0, none, true⟩)], [], [], []⟩, ?_, ?_⟩
  · simp [replay, step, TaskLedger.initial, Ledger.enterScope, Ledger.active, Ledger.setScopes,
      Ledger.openScopes, Table.get, Table.set, Except.map, Bind.bind, Except.bind]
  · constructor <;>
      simp [Table.get, loans, Slot.carries, Slot.child] <;> omega

/-- It closes once no name owes anything, and then nothing is outstanding. -/
theorem Holds.close {names env next scope l} (h : Holds names env next scope l)
    (quiet : ∀ x, env x = .quiet) :
    ∃ m, replay l [.exitScope 0 scope] = .ok (m, []) ∧ m.settled [] = true := by
  have reservations : l.reservations.any (fun _ r => r.progress == .pending) = false :=
    Table.any_eq_false.mpr fun k record found => by simp [h.resolved k record found]
  have handles : ∀ k record, l.handles.get k = some record → record.consumed = true := by
    intro k record found
    cases consumed : record.consumed with
    | true => rfl
    | false =>
      obtain ⟨x, child⟩ := h.handleNamed k record found consumed
      simp [quiet x, Slot.child] at child
  have busy : l.busy scope = false := by
    have one : l.reservations.any (fun _ r => r.scope == scope && r.progress == .pending)
        = false :=
      Table.any_eq_false.mpr fun k record found => by simp [h.resolved k record found]
    have two : l.handles.any (fun _ h => h.scope == scope && !h.consumed) = false :=
      Table.any_eq_false.mpr fun k record found => by simp [handles k record found]
    simp [Ledger.busy, one, two]
  refine ⟨{ l with
    scopes := l.scopes.set scope ⟨0, none, false⟩
    tasks := l.tasks.set 0 ⟨.active, [], none⟩ }, ?_, ?_⟩
  · simp [replay, step, Ledger.exitScope, Ledger.ownedScope, Ledger.active, h.root, h.scopeOpen,
      Ledger.openScopes, busy, Ledger.setScopes, Except.map, Bind.bind, Except.bind]
  · simp only [Ledger.settled, reservations, Bool.and_eq_true, Bool.not_eq_true']
    refine ⟨⟨⟨⟨?_, trivial⟩, ?_⟩, ?_⟩, ?_⟩ <;> refine Table.any_eq_false.mpr fun k record found => ?_
    · simp only [Table.get_set] at found
      split at found
      · simp only [Option.some.injEq] at found
        simp [← found]
      · next other => simp [h.scopeOnly k other] at found
    · simp [handles k record found]
    · simp only [Table.get_set] at found
      split at found
      · next same => simp [same]
      · next nonzero =>
        have : record.phase = .joined := Classical.byContradiction fun phase => by
          obtain ⟨x, child⟩ := h.taskNamed k record found nonzero phase
          simp [quiet x, Slot.child] at child
        simp [this]
    · have : record = .dropped := Classical.byContradiction fun live => by
        obtain ⟨x, carries⟩ := h.carriedNamed k record found live
        simp [quiet x, Slot.carries] at carries
      simp [this]

/-! ## The acceptance state beside the ledger -/

/-- The slot this binding stands for. `f` numbers generations as resources. -/
def Rel (f : Nat → Nat) : Binding → Slot → Prop
  | .buffer generation _, slot => slot = .owned (f generation)
  | .handle _ worker generation _ share, slot => ∃ id exit,
      slot = .handle id worker (f generation) share exit ∧ exit ∈ exits worker ∧
        worker.wellFormed = true
  | .held _ generation _, slot => slot = .held (f generation)
  | _, slot => slot = .quiet

def generationOf : Binding → Option Nat
  | .buffer generation _ => some generation
  | .handle _ _ generation _ _ => some generation
  | .held _ generation _ => some generation
  | _ => none

structure Match (f : Nat → Nat) (st : State) (env : Nat → Slot) (next : Nat) : Prop where
  rel : ∀ x, Rel f (st.env x) (env x)
  bound : ∀ x, x ∈ st.names → st.env x ≠ .unbound
  known : ∀ x generation, generationOf (st.env x) = some generation →
    generation < st.nextGeneration
  small : ∀ g, g < st.nextGeneration → f g < next
  once : ∀ g g', g < st.nextGeneration → g' < st.nextGeneration → f g = f g' → g = g'

theorem Match.new {f st env next} (m : Match f st env next) {y : Nat}
    (fresh : st.fresh y = true) : y ∉ st.names := by
  simp only [State.fresh, decide_eq_true_eq] at fresh
  exact fun inside => m.bound y inside fresh

/-- A state that binds one name, keeps the numbering and may spend a second. -/
theorem Match.rebind {f st env next next'} (m : Match f st env next) (more : next ≤ next')
    {names : List Nat} {x y : Nat} {old value : Binding} {before slot : Slot} {children : Nat}
    (names_ : ∀ z ∈ names, z = y ∨ z ∈ st.names) (spent : old ≠ .unbound) (set_ : value ≠ .unbound)
    (relOld : Rel f old before) (rel : Rel f value slot)
    (knownOld : ∀ g, generationOf old = some g → g < st.nextGeneration)
    (known : ∀ g, generationOf value = some g → g < st.nextGeneration) :
    Match f ⟨names, bind (bind st.env x old) y value, st.nextGeneration, children⟩
      (assign (assign env x before) y slot) next' where
  rel := by
    intro z
    simp only [SourceTaskFailures.bind, assign]
    split
    · exact rel
    · split
      · exact relOld
      · exact m.rel z
  bound := by
    intro z inside
    simp only [SourceTaskFailures.bind]
    split
    · exact set_
    · next other =>
      split
      · exact spent
      · exact m.bound z ((names_ z inside).resolve_left other)
  known := by
    intro z g
    simp only [SourceTaskFailures.bind]
    split
    · exact known g
    · split
      · exact knownOld g
      · exact m.known z g
  small := fun g low => Nat.lt_of_lt_of_le (m.small g low) more
  once := m.once

theorem assign_self (env : Nat → Slot) (x : Nat) : assign env x (env x) = env := by
  funext y
  simp only [assign]
  split
  · next same => rw [same]
  · rfl

/-- The same, with one name changed. -/
theorem Match.bind_one {f st env next next'} (m : Match f st env next) (more : next ≤ next')
    {names : List Nat} {y : Nat} {value : Binding} {slot : Slot} {children : Nat}
    (names_ : ∀ z ∈ names, z = y ∨ z ∈ st.names) (set_ : value ≠ .unbound)
    (rel : Rel f value slot) (known : ∀ g, generationOf value = some g → g < st.nextGeneration) :
    Match f ⟨names, bind st.env y value, st.nextGeneration, children⟩
      (assign env y slot) next' where
  rel := by
    intro z
    simp only [SourceTaskFailures.bind, assign]
    split
    · exact rel
    · exact m.rel z
  bound := by
    intro z inside
    simp only [SourceTaskFailures.bind]
    split
    · exact set_
    · next other => exact m.bound z ((names_ z inside).resolve_left other)
  known := by
    intro z g
    simp only [SourceTaskFailures.bind]
    split
    · exact known g
    · exact m.known z g
  small := fun g low => Nat.lt_of_lt_of_le (m.small g low) more
  once := m.once

/-- The outstanding shares of a generation are the ledger's of its resource. -/
theorem Match.shares {f st env next} (m : Match f st env next) {generation : Nat}
    (low : generation < st.nextGeneration) :
    st.shares generation = (loans st.names env (f generation)).map (·.2) := by
  unfold State.shares loans
  rw [List.map_filterMap]
  refine filterMap_same fun x _ => ?_
  have rel := m.rel x
  have known := m.known x
  cases binding : st.env x with
  | handle child worker g value share =>
    rw [binding] at rel known
    obtain ⟨id, exit, slot, _, _⟩ := rel
    have same : f g = f generation ↔ g = generation :=
      ⟨m.once g generation (known g rfl) low, fun eq => by rw [eq]⟩
    simp only [Binding.shareOf, slot, Slot.loan, same, Bool.and_eq_true, beq_iff_eq]
    split <;> rfl
  | _ =>
    rw [binding] at rel
    simp only [Rel] at rel
    simp [Binding.shareOf, rel, Slot.loan]

theorem Match.unlent {f st env next} (m : Match f st env next) {generation : Nat}
    (low : generation < st.nextGeneration) (quiet : st.unlent generation = true) :
    loans st.names env (f generation) = [] := by
  rw [State.unlent, m.shares low] at quiet
  simpa using quiet

theorem Match.settled {f st env next scope l} (m : Match f st env next)
    (h : Holds st.names env next scope l) (settled : st.settled = true) (x : Nat) :
    env x = .quiet := by
  refine Classical.byContradiction fun loud => ?_
  have dead := List.all_eq_true.mp settled x (h.named x loud)
  have rel := m.rel x
  cases binding : st.env x <;> rw [binding] at rel dead <;>
    first
    | exact loud rel
    | simp [Binding.live] at dead

/-! ## Workers -/

theorem exits_finish {worker : Worker} {exit : Finish} (one : exit ∈ exits worker)
    (tracked : worker.tracked = true) : worker.has exit = true := by
  simp only [exits, tracked, ite_true] at one
  split at one <;> simp at one <;> simp [Worker.has, one]
  rcases one with rfl | rfl <;> simp

theorem exits_untracked {worker : Worker} {exit : Finish} (one : exit ∈ exits worker)
    (tracked : worker.tracked = false) :
    (exit = .yield ∧ worker.has .yield = true) ∨ (exit = .release ∧ worker.has .yield = false) ∨
      (exit = .raise ∧ worker.has .raise = true) := by
  simp only [exits, tracked, Bool.false_eq_true, ite_false, List.mem_cons] at one
  rcases one with one | one
  · cases yields : worker.has .yield <;> simp_all
  · split at one
    · next raises => simp_all
    · simp at one

theorem exits_ne_nil (worker : Worker) : exits worker ≠ [] := by
  unfold exits
  split
  · split <;> simp
  · simp

theorem borrower_untracked {worker : Worker} (borrows : worker.borrows = true) :
    worker.tracked = false := by
  cases worker with
  | reader reads reply => cases reply <;> rfl
  | readerAttempt reads value granted refused => cases granted <;> cases refused <;> rfl
  | _ => simp [Worker.borrows] at borrows

theorem borrower_returns {worker : Worker} {exit : Finish} (borrows : worker.borrows = true)
    (one : exit ∈ exits worker) : returns exit = false := by
  rcases exits_untracked one (borrower_untracked borrows) with ⟨rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;>
    rfl

theorem formed_facts {worker : Worker} (formed : worker.wellFormed = true) :
    (worker.has .keep = true → worker.has .release = false ∧ worker.has .yield = false) ∧
      (worker.has .raise = true → worker.has .surrender = false) := by
  simp only [Worker.wellFormed, Bool.and_eq_true] at formed
  obtain ⟨⟨⟨⟨a, b⟩, _⟩, d⟩, _⟩ := formed
  constructor
  · intro keep
    simp only [keep, Bool.true_and, Bool.not_eq_true'] at a b
    exact ⟨a, b⟩
  · intro raise
    simpa [raise] using d

/-- A normal exit binds what the declared result type says. -/
theorem returned_rel {f : Nat → Nat} {worker : Worker} {exit : Finish} (generation value : Nat)
    (formed : worker.wellFormed = true) (one : exit ∈ exits worker) (normal : exit.fails = false) :
    Rel f (worker.returned generation value) (result exit (f generation)) := by
  obtain ⟨keeps, _⟩ := formed_facts formed
  cases tracked : worker.tracked with
  | false =>
    have noKeep : worker.has .keep = false := by
      cases keep : worker.has .keep <;> simp_all [Worker.tracked]
    rcases exits_untracked one tracked with ⟨rfl, yes⟩ | ⟨rfl, no⟩ | ⟨rfl, _⟩
    · simp [Worker.returned, noKeep, yes, Rel, result]
    · simp [Worker.returned, noKeep, no, Rel, result]
    · simp [Finish.fails] at normal
  | true =>
    have has := exits_finish one tracked
    cases keep : worker.has .keep with
    | true =>
      obtain ⟨a, b⟩ := keeps keep
      cases exit <;> simp_all [Finish.fails, Worker.returned, Rel, result]
    | false =>
      cases yields : worker.has .yield <;> cases exit <;>
        simp_all [Finish.fails, Worker.returned, Rel, result]

/-- A failing exit binds what the declared error row says. -/
theorem raised_rel {f : Nat → Nat} {worker : Worker} {exit : Finish} (generation value : Nat)
    (formed : worker.wellFormed = true) (one : exit ∈ exits worker) (fails : exit.fails = true) :
    Rel f (worker.raised generation value) (result exit (f generation)) := by
  obtain ⟨_, raises⟩ := formed_facts formed
  cases tracked : worker.tracked with
  | false =>
    have noSurrender : worker.has .surrender = false := by
      cases surrender : worker.has .surrender <;> simp_all [Worker.tracked]
    rcases exits_untracked one tracked with ⟨rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩
    · simp [Finish.fails] at fails
    · simp [Finish.fails] at fails
    · simp [Worker.raised, noSurrender, Rel, result]
  | true =>
    have has := exits_finish one tracked
    cases exit <;> simp_all [Finish.fails, Worker.raised, Rel, result]

/-- So does the arm the checker keeps open beside a normal exit. -/
theorem raised_beside {f : Nat → Nat} {worker : Worker} {exit : Finish} (generation value : Nat)
    (open_ : alsoFails worker exit = true) :
    result exit (f generation) = .quiet ∧ Rel f (worker.raised generation value) .quiet := by
  simp only [alsoFails, Bool.and_eq_true, Bool.not_eq_true'] at open_
  obtain ⟨⟨fails, returns_⟩, surrender⟩ := open_
  refine ⟨by cases exit <;> simp_all [returns, result], ?_⟩
  simp [Worker.raised, surrender, Rel]

theorem returned_bound (worker : Worker) (g v : Nat) :
    worker.returned g v ≠ .unbound ∧
      ∀ k, generationOf (worker.returned g v) = some k → k = g := by
  unfold Worker.returned
  split
  · simp [generationOf, eq_comm]
  · split <;> simp [generationOf]

theorem raised_bound (worker : Worker) (g v : Nat) :
    worker.raised g v ≠ .unbound ∧
      ∀ k, generationOf (worker.raised g v) = some k → k = g := by
  unfold Worker.raised
  split <;> simp [generationOf, eq_comm]

/-! ## Paths that are admitted -/

def Good (l : Ledger) (found : Option (List Path)) : Prop :=
  ∃ list, found = some list ∧ ∀ path ∈ list, Admitted l path

theorem Good.prefixed {l m : Ledger} {steps : List Step} {caps : List Capsule}
    {collected : List (List Nat)} {found : Option (List Path)}
    (run : replay l steps = .ok (m, caps)) (same : caps.map (·.resources) = collected)
    (rest : Good m found) : Good l (prefixed steps collected found) := by
  obtain ⟨list, rfl, all⟩ := rest
  refine ⟨_, rfl, fun path inside => ?_⟩
  obtain ⟨later, there, rfl⟩ := List.mem_map.mp inside
  obtain ⟨last, more, runs, matches_, settled⟩ := all later there
  exact ⟨last, caps ++ more, replay_append run runs, by simp [before, same, matches_], settled⟩

theorem Good.both {l : Ledger} {a b : Option (List Path)} (one : Good l a) (two : Good l b) :
    Good l (both a b) := by
  obtain ⟨p, rfl, first⟩ := one
  obtain ⟨q, rfl, second⟩ := two
  refine ⟨p ++ q, rfl, fun path inside => ?_⟩
  exact (List.mem_append.mp inside).elim (first path) (second path)

theorem Good.gather {l : Ledger} {all : List (Option (List Path))} (some_ : all ≠ [])
    (each : ∀ found ∈ all, Good l found) : Good l (gather all) := by
  induction all with
  | nil => exact absurd rfl some_
  | cons first rest ih =>
    cases rest with
    | nil => exact each first List.mem_cons_self
    | cons second more =>
      exact (each first List.mem_cons_self).both
        (ih (by simp) fun found inside => each found (List.mem_cons_of_mem _ inside))

theorem Holds.leaves {names env next scope l} (h : Holds names env next scope l)
    (quiet : ∀ x, env x = .quiet) : Good l (leaves scope) := by
  obtain ⟨m, run, settled⟩ := h.close quiet
  refine ⟨_, rfl, fun path inside => ?_⟩
  simp only [List.mem_singleton] at inside
  subst inside
  exact ⟨m, [], run, rfl, settled⟩

theorem Holds.read {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) : replay l [.read 0 r] = .ok (l, []) := by
  obtain ⟨shares, perm, state⟩ := h.owned own
  have borrowers : ∀ entry ∈ shares, ∃ id, entry.1 = .borrower id := by
    intro entry inside
    obtain ⟨_, id, _, _, _, holder, _⟩ := loan_entry h (perm.mem_iff.mp inside)
    exact ⟨id, holder⟩
  have ok : l.read 0 r = .ok () := by
    cases shares with
    | nil =>
      simp only [out] at state
      simp [Ledger.read, Ledger.active, h.root, state, Bind.bind, Except.bind]
    | cons first rest =>
      simp only [out] at state
      have all : (first :: rest).all (fun entry => entry.1 matches .borrower _) = true := by
        refine List.all_eq_true.mpr fun entry inside => ?_
        obtain ⟨id, holder⟩ := borrowers entry inside
        simp [holder]
      simp only [Ledger.read, Ledger.active, h.root, state, Bind.bind, Except.bind, ite_true]
      split
      · rfl
      · split
        · rfl
        · next no => exact absurd ⟨trivial, all⟩ no
  simp [replay, step, ok, Except.map]

theorem Holds.use {names env next scope l} (h : Holds names env next scope l) {x r : Nat}
    (own : env x = .owned r) (unlent : loans names env r = []) :
    replay l [.use 0 r] = .ok (l, []) := by
  simp [replay, step, use_ok h.root (h.whole_state own unlent), Except.map]

theorem named_cons {y : Nat} {names : List Nat} : ∀ z ∈ y :: names, z = y ∨ z ∈ names :=
  fun _ inside => List.mem_cons.mp inside

theorem Match.note {f st env next next'} (m : Match f st env next) (more : next ≤ next') {y : Nat}
    {value : Binding} (set_ : value ≠ .unbound) (rel : Rel f value .quiet)
    (none : generationOf value = none) : Match f (st.note y value) (assign env y .quiet) next' :=
  m.bind_one more named_cons set_ rel fun g some_ => by simp [none] at some_

/-- The next generation is the next identity. -/
theorem Match.allocate {f st env next} (m : Match f st env next) (x value : Nat) :
    Match (fun g => if g = st.nextGeneration then next else f g) (st.allocate x value)
      (assign env x (.owned next)) (next + 1) where
  rel := by
    intro z
    simp only [State.allocate, SourceTaskFailures.bind, assign]
    split
    · simp [Rel]
    · have rel := m.rel z
      have known := m.known z
      cases binding : st.env z <;> rw [binding] at rel known <;> try exact rel
      all_goals
        have apart := Nat.ne_of_lt (known _ rfl)
        simpa [Rel, apart] using rel
  bound := by
    intro z inside
    simp only [State.allocate, SourceTaskFailures.bind]
    split
    · simp
    · next other => exact m.bound z ((List.mem_cons.mp inside).resolve_left other)
  known := by
    intro z g
    simp only [State.allocate, SourceTaskFailures.bind]
    split
    · simp only [generationOf, Option.some.injEq]
      omega
    · intro found
      have := m.known z g found
      omega
  small := by
    intro g low
    simp only [State.allocate] at low
    show (if g = st.nextGeneration then next else f g) < next + 1
    split
    · omega
    · have := m.small g (by omega)
      omega
  once := by
    intro g g' low low' same
    simp only [State.allocate] at low low'
    by_cases a : g = st.nextGeneration <;> by_cases b : g' = st.nextGeneration <;>
      simp only [a, b, ite_true, ite_false] at same ⊢
    · have := m.small g' (by omega)
      omega
    · have := m.small g (by omega)
      omega
    · exact m.once g g' (by omega) (by omega) same

/-- Every path from an accepted point of the entry is admitted. -/
theorem accepted_code_is_admitted {workers : List Worker} {scope : Nat}
    (formed : workers.all Worker.wellFormed = true) (code : Code) :
    ∀ {f : Nat → Nat} {st : State} {env : Nat → Slot} {next : Nat} {l : Ledger},
      accepts workers st code = true → Match f st env next → Holds st.names env next scope l →
        Good l (paths workers scope env next code) := by
  induction code with
  | ret result =>
    intro f st env next l ok m h
    simp only [accepts, Bool.and_eq_true] at ok
    exact h.leaves (m.settled h ok.1)
  | read y x rest ih =>
    intro f st env next l ok m h
    have rel := m.rel x
    cases binding : st.env x with
    | buffer g v =>
      simp only [accepts, binding, Bool.and_eq_true] at ok
      rw [binding] at rel
      have own : env x = .owned (f g) := rel
      simp only [paths, own]
      exact Good.prefixed (h.read own) rfl
        (ih ok.2 (m.note (Nat.le_refl _) (by simp) rfl rfl) (h.note (m.new ok.1)))
    | _ => simp [accepts, binding] at ok
  | write y x value rest ih =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases binding : st.env x with
    | buffer g v =>
      cases operand : st.operand value with
      | none => simp [accepts, binding, operand] at ok
      | some written =>
        simp only [accepts, binding, operand, Bool.and_eq_true] at ok
        obtain ⟨⟨fresh, quiet⟩, ok⟩ := ok
        rw [binding] at rel known
        have own : env x = .owned (f g) := rel
        simp only [paths, own]
        have after := m.rebind (names := y :: st.names) (x := x) (y := y)
          (old := .buffer g written) (value := .unit) (before := .owned (f g)) (slot := .quiet)
          (children := st.nextChild) (Nat.le_refl _) named_cons (by simp) (by simp) rfl rfl known
          (by simp [generationOf])
        rw [← own, assign_self] at after
        exact Good.prefixed (h.use own (m.unlent (known g rfl) quiet)) rfl
          (ih ok after (h.note (m.new fresh)))
    | _ => simp [accepts, binding] at ok
  | drop x rest ih =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases binding : st.env x with
    | buffer g v =>
      simp only [accepts, binding, Bool.and_eq_true] at ok
      rw [binding] at rel known
      have own : env x = .owned (f g) := rel
      simp only [paths, own]
      obtain ⟨after, run, holds⟩ := h.drop own (m.unlent (known g rfl) ok.1)
      exact Good.prefixed run rfl
        (ih ok.2 (m.bind_one (Nat.le_refl _) (fun _ inside => .inr inside) (by simp) rfl
          (by simp [generationOf])) holds)
    | _ => simp [accepts, binding] at ok
  | take y e rest ih =>
    intro f st env next l ok m h
    have rel := m.rel e
    have known := m.known e
    cases binding : st.env e with
    | held tag g v =>
      simp only [accepts, binding, Bool.and_eq_true] at ok
      rw [binding] at rel known
      have held : env e = .held (f g) := rel
      simp only [paths, held]
      exact ih ok.2 (m.rebind (Nat.le_refl _) named_cons (by simp) (by simp) rfl rfl
        (by simp [generationOf]) known) (h.take (m.new ok.1) held)
    | _ => simp [accepts, binding] at ok
  | alloc x value e failed rest ihf ihr =>
    intro f st env next l ok m h
    simp only [accepts, Bool.and_eq_true] at ok
    obtain ⟨⟨⟨⟨⟨freshX, freshE⟩, _⟩, _⟩, okf⟩, okr⟩ := ok
    simp only [paths]
    obtain ⟨after, run, holds⟩ := h.allocate (m.new freshX)
    exact (Good.prefixed run rfl (ihr okr (m.allocate x value) holds)).both
      (ihf okf (m.note (Nat.le_refl _) (by simp) rfl rfl) (h.note (m.new freshE)))
  | spawn y worker x e failed rest ihf ihr =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases found : workers[worker]? with
    | none => simp [accepts, found] at ok
    | some child =>
    cases binding : st.env x with
    | buffer g v =>
      simp only [accepts, found, binding, Bool.and_eq_true, Bool.not_eq_true'] at ok
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, owning⟩, quiet⟩, okf⟩, okr⟩ := ok
      rw [binding] at rel known
      have own : env x = .owned (f g) := rel
      have wellFormed := List.all_eq_true.mp formed child (List.mem_of_getElem? found)
      simp only [paths, found, own]
      obtain ⟨flight, start, ⟨back, undo, kept⟩, created⟩ :=
        h.spawn own (m.unlent (known g rfl) quiet)
      refine Good.prefixed start rfl (.both (.gather ?_ ?_) (Good.prefixed undo rfl
        (ihf okf (m.note (by omega) (by simp) rfl rfl) (kept.note (m.new freshE)))))
      · simpa using exits_ne_nil child
      · intro branch inside
        obtain ⟨exit, one, rfl⟩ := List.mem_map.mp inside
        obtain ⟨after, run, holds⟩ := created y (m.new freshY) child exit owning
        exact Good.prefixed run rfl (ihr okr (m.rebind (by omega) named_cons (by simp) (by simp)
          rfl ⟨next, exit, rfl, List.mem_reverse.mp one, wellFormed⟩ (by simp [generationOf])
          known) holds)
    | _ => simp [accepts, found, binding] at ok
  | share y worker x share e failed rest ihf ihr =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases found : workers[worker]? with
    | none => simp [accepts, found] at ok
    | some child =>
    cases binding : st.env x with
    | buffer g v =>
      simp only [accepts, found, binding, Bool.and_eq_true] at ok
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, borrowing⟩, lendable⟩, okf⟩, okr⟩ := ok
      rw [binding] at rel known
      have own : env x = .owned (f g) := rel
      have wellFormed := List.all_eq_true.mp formed child (List.mem_of_getElem? found)
      simp only [State.lendable, m.shares (known g rfl), Bool.and_eq_true, decide_eq_true_eq,
        List.length_map] at lendable
      obtain ⟨⟨⟨_, positive⟩, few⟩, enough⟩ := lendable
      simp only [paths, found, own]
      obtain ⟨flight, start, ⟨back, undo, kept⟩, created⟩ := h.share own positive few enough
      refine Good.prefixed start rfl (.both (.gather ?_ ?_) (Good.prefixed undo rfl
        (ihf okf (m.note (by omega) (by simp) rfl rfl) (kept.note (m.new freshE)))))
      · simpa using exits_ne_nil child
      · intro branch inside
        obtain ⟨exit, one, rfl⟩ := List.mem_map.mp inside
        have one := List.mem_reverse.mp one
        obtain ⟨after, run, holds⟩ := created y (m.new freshY) child exit borrowing
          (borrower_returns borrowing one)
        exact Good.prefixed run rfl (ihr okr (m.bind_one (by omega) named_cons (by simp)
          ⟨next, exit, rfl, one, wellFormed⟩ known) holds)
    | _ => simp [accepts, found, binding] at ok
  | join y x rest ih =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases binding : st.env x with
    | handle c child g v share =>
      simp only [accepts, binding, Bool.and_eq_true, Bool.not_eq_true'] at ok
      obtain ⟨⟨⟨fresh, noSurrender⟩, raises⟩, ok⟩ := ok
      rw [binding] at rel known
      obtain ⟨id, exit, slot, one, wellFormed⟩ := rel
      have low := known g rfl
      simp only [paths, slot]
      obtain ⟨after, run, holds⟩ := h.join slot
      have holds := holds y (m.new fresh)
      have moved : ∀ value, value ≠ .unbound → (∀ k, generationOf value = some k → k = g) →
          Rel f value (result exit (f g)) → Match f (st.move x y value)
            (assign (assign env x .quiet) y (result exit (f g))) next :=
        fun value set_ only rel => m.rebind (Nat.le_refl _) named_cons (by simp) set_ rfl rel
          (by simp [generationOf]) fun k some_ => only k some_ ▸ low
      have raised (rel : Rel f (child.raised g v) (result exit (f g)))
          (raise : child.has .raise = true) : Good after (leaves scope) := by
        have settled : (st.move x y (child.raised g v)).settled = true := by
          simpa [raise] using raises
        exact holds.leaves ((moved _ (raised_bound child g v).1 (raised_bound child g v).2
          rel).settled holds settled)
      refine Good.prefixed run rfl ?_
      cases fails : exit.fails with
      | true =>
        have raise : child.has .raise = true := by
          cases tracked : child.tracked with
          | false =>
            rcases exits_untracked one tracked with ⟨rfl, _⟩ | ⟨rfl, _⟩ | ⟨_, yes⟩
            · simp [Finish.fails] at fails
            · simp [Finish.fails] at fails
            · exact yes
          | true =>
            have has := exits_finish one tracked
            cases exit <;> simp_all [Finish.fails]
        exact raised (raised_rel g v wellFormed one fails) raise
      | false =>
        have normal := ih ok (moved _ (returned_bound child g v).1 (returned_bound child g v).2
          (returned_rel g v wellFormed one fails)) holds
        simp only [Bool.false_eq_true, ite_false]
        split
        · next both_ =>
          simp only [Bool.and_eq_true] at both_
          obtain ⟨quiet, rel⟩ := raised_beside (f := f) g v both_.2
          exact normal.both (raised (quiet ▸ rel) both_.1)
        · exact normal
    | _ => simp [accepts, binding] at ok
  | collect y x e failed rest ihf ihr =>
    intro f st env next l ok m h
    have rel := m.rel x
    have known := m.known x
    cases binding : st.env x with
    | handle c child g v share =>
      simp only [accepts, binding, Bool.and_eq_true] at ok
      obtain ⟨⟨⟨⟨⟨freshY, freshE⟩, _⟩, _⟩, okf⟩, okr⟩ := ok
      rw [binding] at rel known
      obtain ⟨id, exit, slot, one, wellFormed⟩ := rel
      have low := known g rfl
      simp only [paths, slot]
      obtain ⟨after, run, holds⟩ := h.join slot
      have moved : ∀ z value, value ≠ .unbound → (∀ k, generationOf value = some k → k = g) →
          Rel f value (result exit (f g)) → Match f (st.move x z value)
            (assign (assign env x .quiet) z (result exit (f g))) next :=
        fun z value set_ only rel => m.rebind (Nat.le_refl _) named_cons (by simp) set_ rfl rel
          (by simp [generationOf]) fun k some_ => only k some_ ▸ low
      have raised (rel : Rel f (child.raised g v) (result exit (f g))) :=
        ihf okf (moved e _ (raised_bound child g v).1 (raised_bound child g v).2 rel)
          (holds e (m.new freshE))
      refine Good.prefixed run rfl ?_
      cases fails : exit.fails with
      | true => exact raised (raised_rel g v wellFormed one fails)
      | false =>
        have normal := ihr okr (moved y _ (returned_bound child g v).1
          (returned_bound child g v).2 (returned_rel g v wellFormed one fails))
          (holds y (m.new freshY))
        simp only [Bool.false_eq_true, ite_false]
        split
        · next open_ =>
          obtain ⟨quiet, rel⟩ := raised_beside (f := f) g v open_
          have := raised (quiet ▸ rel)
          rw [quiet] at this
          exact normal.both this
        · exact normal
    | _ => simp [accepts, binding] at ok

/-! ## Whole programs -/

theorem read_many {l : Ledger} (ok : l.read 0 1 = .ok ()) (count : Nat) :
    replay l (List.replicate count (.read 0 1)) = .ok (l, []) := by
  induction count with
  | zero => rfl
  | succ n ih =>
    rw [List.replicate_succ]
    exact replay_step (a := []) (by simp [step, ok, Except.map]) ih

/-- The ledger of a worker that has its owned parameter. -/
def withParameter : Ledger := ⟨[(0, ⟨.active, [], none⟩)], [], [], [], [(1, .live (.task 0))]⟩

theorem owning_path_is_admitted (reads : Nat) {middle : List Step} (finish : Finish)
    (own : middle = [] ∨ middle = workerPaths.scratch) :
    Admitted TaskLedger.initial (workerPaths.owning reads middle finish) := by
  have tail : ∃ last, replay withParameter (middle ++ finishSteps finish) = .ok (last, []) ∧
      last.settled (keptBy finish 1) = true := by
    rcases own with rfl | rfl <;> cases finish <;> exact ⟨_, rfl, rfl⟩
  obtain ⟨last, run, settled⟩ := tail
  exact ⟨last, [], replay_step (a := []) (m := withParameter) rfl
    (replay_append (a := []) (read_many rfl reads) run), rfl, settled⟩

/-- A worker's own check: every path is admitted, and only a Buffer that its
exit hands back is left. -/
theorem worker_paths_are_admitted (worker : Worker) :
    ∀ path ∈ workerPaths worker, Admitted TaskLedger.initial path := by
  intro path inside
  cases worker with
  | leaf reads finish =>
    simp only [workerPaths, List.mem_singleton] at inside
    exact inside ▸ owning_path_is_admitted reads finish (.inl rfl)
  | attempt reads value first second =>
    simp only [workerPaths, List.mem_cons, List.not_mem_nil, or_false] at inside
    rcases inside with rfl | rfl
    · exact owning_path_is_admitted reads first (.inr rfl)
    · exact owning_path_is_admitted reads second (.inl rfl)
  | reader reads reply =>
    simp only [workerPaths, List.mem_singleton] at inside
    exact inside ▸ ⟨_, [], rfl, rfl, rfl⟩
  | readerAttempt reads value first second =>
    simp only [workerPaths, List.mem_cons, List.not_mem_nil, or_false] at inside
    rcases inside with rfl | rfl <;> exact ⟨_, [], rfl, rfl, rfl⟩

/-- For every program the fragment accepts, the checker has paths to follow, the
ledger admits every step of each of them, every join collects what the checker
recorded, and nothing is outstanding at any exit. -/
theorem accepted_program_paths_are_admitted {program : Program}
    (accepted : program.accepted = true) (scope : Nat) :
    (∀ worker ∈ program.workers, ∀ path ∈ workerPaths worker,
      Admitted TaskLedger.initial path) ∧
    ∃ found, entryPaths program scope = some found ∧
      ∀ path ∈ found, Admitted TaskLedger.initial path := by
  refine ⟨fun worker _ => worker_paths_are_admitted worker, ?_⟩
  simp only [Program.accepted, Bool.and_eq_true] at accepted
  obtain ⟨l, run, holds⟩ := holds_at_entry scope
  have start : Match id SourceTaskFailures.initial (fun _ => .quiet) 1 := by
    constructor <;> simp [SourceTaskFailures.initial, Rel, generationOf]
  exact Good.prefixed run rfl (accepted_code_is_admitted accepted.1 program.body accepted.2
    start holds)

/-- Read a Buffer through a child, and release it after or before the join. -/
def lendingProgram (early : Bool) : Program :=
  let join (rest : Code) : Code := .join 2 1 rest
  let rest : Code := if early then .drop 0 (join (.ret (.var 2)))
    else join (.drop 0 (.ret (.var 2)))
  ⟨[.reader 0 .value], .alloc 0 42 9 (.ret (.raise 9))
    (.share 1 0 0 512 8 (.drop 0 (.ret (.raise 8))) rest)⟩

/-- Acceptance is needed: the checker can follow the program that releases the
Buffer under the loan, `accepts` refuses it, and so does the ledger, at that
step and for the outstanding share. -/
theorem release_under_a_loan_is_refused :
    (lendingProgram false).accepted = true ∧ (lendingProgram true).accepted = false ∧
      (entryPaths (lendingProgram true) 0).map (·.map fun path =>
        match replay TaskLedger.initial path.steps with
        | .ok _ => none
        | .error refusal => some refusal) =
      some [some (.loanOutstanding 1 512 [2]), none, none] := by
  decide

end QCore.TaskLedgerPaths
