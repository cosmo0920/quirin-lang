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

import QCore.TaskTraceFailures

/-! Card TASK-TRACE-FAILURE-SCRIPTS: the prefix reading of `QCore.TaskTraceMonitor`
over the CTP-1 alphabet `TaskTraceFailures.FEvent`, so that it covers runs with
refused allocations, refused creations and typed worker errors.

The shape is that module's: `Guard` is what one event may assume about the
events before it, `Monitored` is a trace whose every event keeps its guard, and
`Closed` is what must hold once the trace ends. Three things differ.

* `allocationFailed` and `creationFailed` are admitted. Neither names a Buffer
  or creates a child.
* A completion that carries a Buffer in a typed error owes a live generation,
  exactly as a returned Buffer does.
* The order check is the unedited `TaskTraceFailures.checkOrder`.

Card TASK-TRACE-LOANS-WRITES admits the Buffer write and the shared read loan.

* A read reports the value its generation holds, `current`: the one the last
  allocation or write put there.
* A loan opens while its borrower runs and before the borrower reads through it,
  and it is returned once, after the borrower's join.
* A generation with a loan out is not written, released or handed over
  (`Unlent`). The order check does not ask for this; `Guard` does.

The backend join failure of CTP-7 is not in this alphabet: that run aborts, and
its order rules are `QCore.TaskTraceJoinFailure`'s. A range write lease is not
in it either, by constraint 15n. -/

namespace QCore.TaskTraceFailureMonitor

open QCore.TaskTraceFailures
open QCore.TaskTraceRelation (insertNat sortNats firstFailure)

/-! ## What an event may assume about the events before it -/

/-- No earlier event mentions the generation. -/
def Fresh (t : List FEvent) (b : Nat) : Prop := ∀ e ∈ t, bufferOf e ≠ some b

/-- The value of `b` after one more event. -/
def settles (b : Nat) (held : Option Nat) : FEvent → Option Nat
  | .allocated _ c v => if c == b then some v else held
  | .written _ c v => if c == b then some v else held
  | _ => held

/-- The value the last allocation or write of the generation put there. -/
def current (t : List FEvent) (b : Nat) : Option Nat := t.foldl (settles b) none

/-- The generation was allocated, holds this value and is not yet released. -/
def Live (t : List FEvent) (b v : Nat) : Prop :=
  (∃ k w, FEvent.allocated k b w ∈ t) ∧ current t b = some v ∧ ∀ k, FEvent.dropped k b ∉ t

/-- Every loan of the generation has been returned. -/
def Unlent (t : List FEvent) (b : Nat) : Prop :=
  ∀ c, FEvent.loaned c b ∈ t → FEvent.returned c b ∈ t

/-- No earlier event is about the child. -/
def Unborn (t : List FEvent) (c : Nat) : Prop := ∀ e ∈ t, subjectOf e ≠ some c

/-- The child was created and is not yet joined. -/
def Running (t : List FEvent) (c : Nat) : Prop :=
  (∃ w, FEvent.spawned c w ∈ t) ∧ FEvent.joined c ∉ t

/-- A task other than the root acts only between its creation and its join. -/
def Acting (t : List FEvent) (k : Nat) : Prop := k ≠ 0 → Running t k

/-- The generation a completion hands to the joiner, returned or in an error. -/
def _root_.QCore.TaskTraceFailures.FOutcome.carries : FOutcome → Option Nat
  | .buffer b => some b
  | .errorWithBuffer _ b => some b
  | _ => none

/-- What one event may be, after the events `t`. -/
def Guard (t : List FEvent) : FEvent → Prop
  | .allocated k b _ => Fresh t b ∧ Acting t k
  | .read k b v => Live t b v ∧ Acting t k
  | .written k b _ => (∃ v, Live t b v) ∧ Unlent t b ∧ Acting t k
  | .dropped k b => (∃ v, Live t b v) ∧ Unlent t b ∧ Acting t k
  | .spawned c _ => c ≠ 0 ∧ Unborn t c
  | .completed k o =>
      (∀ o', FEvent.completed k o' ∉ t) ∧ Acting t k ∧
        ∀ b, o.carries = some b → (∃ v, Live t b v) ∧ Unlent t b
  | .joined c => c ≠ 0 ∧ Running t c ∧ ∃ o, FEvent.completed c o ∈ t
  | .allocationFailed k => Acting t k
  | .creationFailed _ => True
  | .loaned c b =>
      (c ≠ 0 ∧ Running t c ∧ ∀ o, FEvent.completed c o ∉ t) ∧ (∃ v, Live t b v) ∧
        (∀ v, FEvent.read c b v ∉ t) ∧ FEvent.loaned c b ∉ t ∧ FEvent.returned c b ∉ t
  | .returned c b =>
      FEvent.loaned c b ∈ t ∧ FEvent.joined c ∈ t ∧ FEvent.returned c b ∉ t ∧ ∃ v, Live t b v

/-- Every event keeps its guard against the events before it. -/
def Monitored (t : List FEvent) : Prop :=
  ∀ i e, t[i]? = some e → Guard (t.take i) e

/-- What a finished trace owes: every generation released, every child joined,
every loan returned, and the root's completion last. -/
structure Closed (t : List FEvent) : Prop where
  released : ∀ k b v, FEvent.allocated k b v ∈ t → ∃ k', FEvent.dropped k' b ∈ t
  collected : ∀ c w, FEvent.spawned c w ∈ t → FEvent.joined c ∈ t
  repaid : ∀ b, Unlent t b
  rooted : ∃ body o, t = body ++ [.completed 0 o]

theorem monitored_nil : Monitored [] := by
  intro i e h
  simp at h

/-- A monitored trace grows by one event exactly when the event keeps its
guard. -/
theorem monitored_snoc {t : List FEvent} {e : FEvent}
    (before : Monitored t) (guard : Guard t e) : Monitored (t ++ [e]) := by
  intro i e' h
  rcases Nat.lt_trichotomy i t.length with lt | eq | gt
  · rw [List.getElem?_append_left lt] at h
    rw [List.take_append_of_le_length (Nat.le_of_lt lt)]
    exact before i e' h
  · subst eq
    simp at h
    subst h
    simpa using guard
  · have : (t ++ [e])[i]? = none := by
      apply List.getElem?_eq_none
      simp
      omega
    rw [this] at h
    cases h

/-! ## Positions -/

private theorem mem_positionsFrom {p : FEvent → Bool} :
    ∀ {t : List FEvent} {n i : Nat}, i ∈ positionsFrom n p t ↔
      ∃ j e, i = n + j ∧ t[j]? = some e ∧ p e = true := by
  intro t
  induction t with
  | nil => intro n i; simp [positionsFrom]
  | cons a rest ih =>
    intro n i
    have step : (∃ j e, i = n + 1 + j ∧ rest[j]? = some e ∧ p e = true) ↔
        ∃ j e, i = n + (j + 1) ∧ (a :: rest)[j + 1]? = some e ∧ p e = true := by
      constructor
      · rintro ⟨j, e, rfl, h, hp⟩
        exact ⟨j, e, by omega, by simpa using h, hp⟩
      · rintro ⟨j, e, rfl, h, hp⟩
        exact ⟨j, e, by omega, by simpa using h, hp⟩
    unfold positionsFrom
    split
    · rename_i pa
      rw [List.mem_cons, ih, step]
      constructor
      · rintro (rfl | ⟨j, e, h⟩)
        · exact ⟨0, a, by simp, by simp, pa⟩
        · exact ⟨j + 1, e, h⟩
      · rintro ⟨j, e, h⟩
        cases j with
        | zero => exact Or.inl (by simpa using h.1)
        | succ j => exact Or.inr ⟨j, e, h⟩
    · rename_i pa
      rw [ih, step]
      constructor
      · rintro ⟨j, e, h⟩
        exact ⟨j + 1, e, h⟩
      · rintro ⟨j, e, h⟩
        cases j with
        | zero =>
          have := h.2.1
          simp at this
          subst this
          exact absurd h.2.2 pa
        | succ j => exact ⟨j, e, h⟩

private theorem mem_positions {p : FEvent → Bool} {t : List FEvent} {i : Nat} :
    i ∈ positions t p ↔ ∃ e, t[i]? = some e ∧ p e = true := by
  unfold positions
  rw [mem_positionsFrom]
  constructor
  · rintro ⟨j, e, h, r⟩
    have : i = j := by omega
    subst this
    exact ⟨e, r⟩
  · rintro ⟨e, r⟩
    exact ⟨i, e, by omega, r⟩

private theorem positionsFrom_sorted {p : FEvent → Bool} :
    ∀ {t : List FEvent} {n : Nat}, (positionsFrom n p t).Pairwise (· < ·) := by
  intro t
  induction t with
  | nil => intro n; simp [positionsFrom]
  | cons a rest ih =>
    intro n
    unfold positionsFrom
    split
    · refine List.Pairwise.cons ?_ ih
      intro i hi
      obtain ⟨j, _, h, _⟩ := mem_positionsFrom.mp hi
      omega
    · exact ih

private theorem length_le_one {l : List Nat} (sorted : l.Pairwise (· < ·))
    (same : ∀ i ∈ l, ∀ j ∈ l, i = j) : l.length ≤ 1 := by
  match l with
  | [] => simp
  | [_] => simp
  | a :: b :: rest =>
    have lt : a < b := (List.pairwise_cons.mp sorted).1 b (by simp)
    have : a = b := same a (by simp) b (by simp)
    omega

private theorem positions_le_one {p : FEvent → Bool} {t : List FEvent}
    (same : ∀ (i : Nat) (e : FEvent) (j : Nat) (e' : FEvent), t[i]? = some e → p e = true → t[j]? = some e' → p e' = true →
      i < j → False) :
    (positions t p).length ≤ 1 := by
  refine length_le_one positionsFrom_sorted ?_
  intro i hi j hj
  obtain ⟨e, he, pe⟩ := mem_positions.mp hi
  obtain ⟨e', he', pe'⟩ := mem_positions.mp hj
  rcases Nat.lt_trichotomy i j with lt | eq | gt
  · exact absurd (same i e j e' he pe he' pe' lt) id
  · exact eq
  · exact absurd (same j e' i e he' pe' he pe gt) id

private theorem eq_singleton {l : List Nat} {a : Nat} (here : a ∈ l) (one : l.length ≤ 1) :
    l = [a] := by
  match l, here, one with
  | [x], here, _ => simp_all
  | _ :: _ :: _, _, one => simp at one

private theorem mem_insertNat {x value : Nat} :
    ∀ {l : List Nat}, x ∈ insertNat value l → x = value ∨ x ∈ l := by
  intro l
  induction l with
  | nil => simp [insertNat]
  | cons head rest ih =>
    unfold insertNat
    split
    · exact Or.inr
    · split
      · simp
      · intro h
        rcases List.mem_cons.mp h with h | h
        · exact Or.inr (by simp [h])
        · rcases ih h with h | h
          · exact Or.inl h
          · exact Or.inr (List.mem_cons_of_mem _ h)

private theorem mem_sortNats {x : Nat} {l : List Nat} (h : x ∈ sortNats l) : x ∈ l := by
  have general : ∀ (l acc : List Nat),
      x ∈ l.foldl (fun sorted value => insertNat value sorted) acc → x ∈ acc ∨ x ∈ l := by
    intro l
    induction l with
    | nil => intro acc h; exact Or.inl h
    | cons a rest ih =>
      intro acc h
      rcases ih _ h with h | h
      · rcases mem_insertNat h with h | h
        · exact Or.inr (by simp [h])
        · exact Or.inl h
      · exact Or.inr (List.mem_cons_of_mem _ h)
  rcases general l [] h with h | h
  · cases h
  · exact h

private theorem mem_take {t : List FEvent} {i : Nat} {e : FEvent} (h : e ∈ t.take i) :
    ∃ j, j < i ∧ t[j]? = some e := by
  obtain ⟨j, hj⟩ := List.mem_iff_getElem?.mp h
  rw [List.getElem?_take] at hj
  split at hj
  · exact ⟨j, by assumption, hj⟩
  · cases hj

private theorem take_mem {t : List FEvent} {i j : Nat} {e : FEvent}
    (h : t[j]? = some e) (lt : j < i) : e ∈ t.take i := by
  apply List.mem_iff_getElem?.mpr
  exact ⟨j, by rw [List.getElem?_take]; simp [lt, h]⟩

private theorem mem_at {t : List FEvent} {e : FEvent} (h : e ∈ t) : ∃ i : Nat, t[i]? = some e :=
  List.mem_iff_getElem?.mp h

/-! ## What the guards give at two positions -/

section Facts
variable {t : List FEvent} (mon : Monitored t)
include mon

private theorem allocation_once {i j k k' b v v' : Nat}
    (hi : t[i]? = some (.allocated k b v)) (hj : t[j]? = some (.allocated k' b v'))
    (lt : i < j) : False :=
  (mon j _ hj).1 _ (take_mem hi lt) rfl

private theorem allocation_eq {i j k k' b v v' : Nat}
    (hi : t[i]? = some (.allocated k b v)) (hj : t[j]? = some (.allocated k' b v')) :
    i = j := by
  rcases Nat.lt_trichotomy i j with lt | eq | gt
  · exact (allocation_once mon hi hj lt).elim
  · exact eq
  · exact (allocation_once mon hj hi gt).elim

/-- Every mention of a generation that is not its allocation finds it live. -/
private theorem mention_live {i b : Nat} {e : FEvent} (h : t[i]? = some e)
    (mention : bufferOf e = some b) :
    (∃ k v, e = .allocated k b v) ∨ ∃ v, Live (t.take i) b v := by
  have g := mon i e h
  cases e with
  | allocated k b' v =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inl ⟨k, v, rfl⟩
  | read k b' v =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inr ⟨v, g.1⟩
  | written k b' v =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inr g.1
  | dropped k b' =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inr g.1
  | loaned c b' =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inr g.2.1
  | returned c b' =>
    simp [bufferOf] at mention
    subst mention
    exact Or.inr g.2.2.2
  | completed k o =>
    cases o with
    | buffer b' =>
      simp [bufferOf] at mention
      subst mention
      exact Or.inr (g.2.2 b' rfl).1
    | errorWithBuffer tag b' =>
      simp [bufferOf] at mention
      subst mention
      exact Or.inr (g.2.2 b' rfl).1
    | error tag => simp [bufferOf] at mention
    | unit => simp [bufferOf] at mention
    | i32 v => simp [bufferOf] at mention
  | allocationFailed _ => simp [bufferOf] at mention
  | creationFailed _ => simp [bufferOf] at mention
  | spawned _ _ => simp [bufferOf] at mention
  | joined _ => simp [bufferOf] at mention

private theorem mention_after_allocation {i b : Nat} {e : FEvent} (h : t[i]? = some e)
    (mention : bufferOf e = some b) :
    ∃ j k v, j ≤ i ∧ t[j]? = some (.allocated k b v) := by
  rcases mention_live mon h mention with ⟨k, v, rfl⟩ | ⟨_, ⟨k, v, hk⟩, _⟩
  · exact ⟨i, k, v, Nat.le_refl i, h⟩
  · obtain ⟨j, lt, hj⟩ := mem_take hk
    exact ⟨j, k, v, Nat.le_of_lt lt, hj⟩

private theorem no_mention_after_release {i j k b : Nat} {e : FEvent}
    (hj : t[j]? = some (.dropped k b)) (h : t[i]? = some e)
    (mention : bufferOf e = some b) (lt : j < i) : False := by
  rcases mention_live mon h mention with ⟨k', v, rfl⟩ | ⟨v, _, _, held⟩
  · exact (mon i _ h).1 _ (take_mem hj lt) rfl
  · exact held k (take_mem hj lt)

/-- Every event about a child other than its creation finds the child running,
but for a loan's return, which finds it joined. -/
private theorem about_running {i c : Nat} {e : FEvent} (h : t[i]? = some e)
    (about : subjectOf e = some c) :
    (∃ w, e = .spawned c w) ∨ Running (t.take i) c ∨
      (isReturn e = true ∧ FEvent.joined c ∈ t.take i) := by
  have g := mon i e h
  cases e with
  | spawned c' w =>
    simp [subjectOf] at about
    subst about
    exact Or.inl ⟨w, rfl⟩
  | joined c' =>
    simp [subjectOf] at about
    subst about
    exact Or.inr (Or.inl g.2.1)
  | allocated k b v =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g.2 nz))
  | read k b v =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g.2 nz))
  | written k b v =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g.2.2 nz))
  | dropped k b =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g.2.2 nz))
  | completed k o =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g.2.1 nz))
  | loaned c' b =>
    simp [subjectOf] at about
    subst about
    exact Or.inr (Or.inl g.1.2.1)
  | returned c' b =>
    simp [subjectOf] at about
    subst about
    exact Or.inr (Or.inr ⟨rfl, g.2.1⟩)
  | allocationFailed k =>
    simp [subjectOf] at about
    obtain ⟨nz, rfl⟩ := about
    exact Or.inr (Or.inl (g nz))
  | creationFailed _ => simp [subjectOf] at about

private theorem about_after_creation {i c : Nat} {e : FEvent} (h : t[i]? = some e)
    (about : subjectOf e = some c) :
    ∃ j w, j ≤ i ∧ t[j]? = some (.spawned c w) := by
  rcases about_running mon h about with ⟨w, rfl⟩ | ⟨⟨w, hw⟩, _⟩ | ⟨_, hr⟩
  · exact ⟨i, w, Nat.le_refl i, h⟩
  · obtain ⟨j, lt, hj⟩ := mem_take hw
    exact ⟨j, w, Nat.le_of_lt lt, hj⟩
  · obtain ⟨r, before, hr⟩ := mem_take hr
    obtain ⟨_, ⟨⟨w, hw⟩, _⟩, _⟩ := mon r _ hr
    obtain ⟨j, lt, hj⟩ := mem_take hw
    exact ⟨j, w, by omega, hj⟩

private theorem creation_once {i j c w w' : Nat}
    (hi : t[i]? = some (.spawned c w)) (hj : t[j]? = some (.spawned c w'))
    (lt : i < j) : False :=
  (mon j _ hj).2 _ (take_mem hi lt) rfl

private theorem creation_eq {i j c w w' : Nat}
    (hi : t[i]? = some (.spawned c w)) (hj : t[j]? = some (.spawned c w')) : i = j := by
  rcases Nat.lt_trichotomy i j with lt | eq | gt
  · exact (creation_once mon hi hj lt).elim
  · exact eq
  · exact (creation_once mon hj hi gt).elim

private theorem no_activity_after_join {i j c : Nat} {e : FEvent}
    (hj : t[j]? = some (.joined c)) (h : t[i]? = some e)
    (about : subjectOf e = some c) (lt : j < i) (own : isReturn e = false) : False := by
  rcases about_running mon h about with ⟨w, rfl⟩ | ⟨_, open_⟩ | ⟨back, _⟩
  · exact (mon i _ h).2 _ (take_mem hj lt) rfl
  · exact open_ (take_mem hj lt)
  · rw [own] at back
    cases back

private theorem completion_once {i j k : Nat} {o o' : FOutcome}
    (hi : t[i]? = some (.completed k o)) (hj : t[j]? = some (.completed k o'))
    (lt : i < j) : False :=
  (mon j _ hj).1 _ (take_mem hi lt)

private theorem loan_once {i j c b : Nat} (hi : t[i]? = some (.loaned c b))
    (hj : t[j]? = some (.loaned c b)) (lt : i < j) : False :=
  (mon j _ hj).2.2.2.1 (take_mem hi lt)

private theorem return_once {i j c b : Nat} (hi : t[i]? = some (.returned c b))
    (hj : t[j]? = some (.returned c b)) (lt : i < j) : False :=
  (mon j _ hj).2.2.1 (take_mem hi lt)

end Facts

/-! ## The predicates, read back -/

private theorem allocation_of {b : Nat} {e : FEvent} (h : isAllocationOf b e = true) :
    ∃ k v, e = .allocated k b v := by
  cases e <;> simp [isAllocationOf] at h
  subst h
  exact ⟨_, _, rfl⟩

private theorem release_of {b : Nat} {e : FEvent} (h : isReleaseOf b e = true) :
    ∃ k, e = .dropped k b := by
  cases e <;> simp [isReleaseOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem creation_of {c : Nat} {e : FEvent} (h : isCreationOf c e = true) :
    ∃ w, e = .spawned c w := by
  cases e <;> simp [isCreationOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem join_of {c : Nat} {e : FEvent} (h : isJoinOf c e = true) : e = .joined c := by
  cases e <;> simp [isJoinOf] at h
  subst h
  rfl

private theorem completion_of {c : Nat} {e : FEvent} (h : isCompletionOf c e = true) :
    ∃ o, e = .completed c o := by
  cases e <;> simp [isCompletionOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem mentions_of {b : Nat} {e : FEvent} (h : mentions b e = true) :
    bufferOf e = some b := by
  simpa [mentions] using h

private theorem about_of {c : Nat} {e : FEvent} (h : isAbout c e = true) :
    subjectOf e = some c := by
  simpa [isAbout] using h

private theorem firstFailure_zero {checks : List (Nat × Bool)}
    (h : ∀ check ∈ checks, check.2 = false) : firstFailure checks = 0 := by
  unfold firstFailure
  rw [List.find?_eq_none.mpr (by intro check mem; simp [h check mem])]

private theorem head_mem {l : List Nat} {a : Nat} (h : l.head? = some a) : a ∈ l :=
  List.mem_of_head? h

private theorem payload_of_live {t : List FEvent} (mon : Monitored t) {b v k i : Nat}
    (h : t[i]? = some (.allocated k b v)) : payloadOf t b = some v := by
  have mem : FEvent.allocated k b v ∈ t.filter (isAllocationOf b) :=
    List.mem_filter.mpr ⟨List.mem_iff_getElem?.mpr ⟨i, h⟩, by simp [isAllocationOf]⟩
  unfold payloadOf
  cases hf : t.filter (isAllocationOf b) with
  | nil => rw [hf] at mem; cases mem
  | cons a rest =>
    have ha : a ∈ t.filter (isAllocationOf b) := by rw [hf]; simp
    obtain ⟨inT, isA⟩ := List.mem_filter.mp ha
    obtain ⟨k', v', rfl⟩ := allocation_of isA
    obtain ⟨j, hj⟩ := mem_at inT
    have := allocation_eq mon h hj
    subst this
    rw [h] at hj
    cases hj
    rfl

private theorem current_from {b v : Nat} {t : List FEvent} (h : current t b = some v) :
    (∃ k, FEvent.allocated k b v ∈ t) ∨ ∃ k, FEvent.written k b v ∈ t := by
  have general : ∀ (t : List FEvent) (held : Option Nat), t.foldl (settles b) held = some v →
      held = some v ∨ (∃ k, FEvent.allocated k b v ∈ t) ∨ ∃ k, FEvent.written k b v ∈ t := by
    intro t
    induction t with
    | nil => intro held h; exact Or.inl h
    | cons e rest ih =>
      intro held h
      rcases ih _ h with h | ⟨k, h⟩ | ⟨k, h⟩
      · cases e <;> simp only [settles] at h
        case allocated =>
          split at h
          · rename_i eq
            cases h
            rw [beq_iff_eq] at eq
            subst eq
            exact Or.inr (Or.inl ⟨_, List.mem_cons_self⟩)
          · exact Or.inl h
        case written =>
          split at h
          · rename_i eq
            cases h
            rw [beq_iff_eq] at eq
            subst eq
            exact Or.inr (Or.inr ⟨_, List.mem_cons_self⟩)
          · exact Or.inl h
        all_goals exact Or.inl h
      · exact Or.inr (Or.inl ⟨k, List.mem_cons_of_mem _ h⟩)
      · exact Or.inr (Or.inr ⟨k, List.mem_cons_of_mem _ h⟩)
  rcases general t none h with h | h
  · cases h
  · exact h

/-- The walk of the order check follows `current`. -/
private theorem established_of_current {b : Nat} :
    ∀ (rest before : List FEvent),
      (∀ (i : Nat) k v, rest[i]? = some (.read k b v) →
        current (before ++ rest.take i) b = some v) →
      establishedReads b (current before b) rest = true := by
  intro rest
  induction rest with
  | nil => intro before _; rfl
  | cons e rest ih =>
    intro before reads
    have later := ih (before ++ [e]) (by
      intro i k v h
      have := reads (i + 1) k v (by simpa using h)
      simpa [List.take_succ_cons] using this)
    have step : current (before ++ [e]) b = settles b (current before b) e := by
      simp [current]
    rw [step] at later
    cases e <;> simp only [establishedReads, settles] at later ⊢
    case read k c v =>
      split
      · rename_i eq
        rw [beq_iff_eq] at eq
        subst eq
        have := reads 0 k v (by simp)
        simp only [List.take_zero, List.append_nil] at this
        simp [this] at later ⊢
        exact later
      · exact later
    case allocated => split <;> simp_all
    case written => split <;> simp_all
    all_goals exact later

private theorem root_completion_last {t : List FEvent} (mon : Monitored t) (closed : Closed t)
    {p : FEvent → Bool} (reads : ∀ e, p e = true ↔ ∃ o, e = .completed 0 o) :
    ((positions t p).length != 1 || (positions t p).headD 0 + 1 != t.length) = false := by
  obtain ⟨body, o, rfl⟩ := closed.rooted
  have last : (body ++ [FEvent.completed 0 o])[body.length]? = some (.completed 0 o) := by
    simp
  have here : body.length ∈ positions (body ++ [FEvent.completed 0 o]) p :=
    mem_positions.mpr ⟨_, last, (reads _).mpr ⟨o, rfl⟩⟩
  have one := positions_le_one (t := body ++ [FEvent.completed 0 o]) (p := p) (by
    intro i e j e' hi pe hj pe' lt
    obtain ⟨_, rfl⟩ := (reads _).mp pe
    obtain ⟨_, rfl⟩ := (reads _).mp pe'
    exact completion_once mon hi hj lt)
  simp [eq_singleton here one]

/-! ## The soundness of the prefix reading -/

/-- **Every constraint of the F02 order check holds of a monitored, closed
trace.** The statement is about the unedited `checkOrder` and arbitrary
traces. -/
theorem monitored_closed_trace_is_ordered {t : List FEvent}
    (mon : Monitored t) (closed : Closed t) : checkOrder t = 0 := by
  have bufferSeen : ∀ b ∈ sortNats (t.filterMap bufferOf),
      ∃ (i : Nat) (e : FEvent), t[i]? = some e ∧ bufferOf e = some b := by
    intro b hb
    obtain ⟨e, he, hm⟩ := List.mem_filterMap.mp (mem_sortNats hb)
    obtain ⟨i, hi⟩ := mem_at he
    exact ⟨i, e, hi, hm⟩
  have childSeen : ∀ c ∈ sortNats (t.filterMap subjectOf),
      ∃ (i : Nat) (e : FEvent), t[i]? = some e ∧ subjectOf e = some c := by
    intro c hc
    obtain ⟨e, he, hm⟩ := List.mem_filterMap.mp (mem_sortNats hc)
    obtain ⟨i, hi⟩ := mem_at he
    exact ⟨i, e, hi, hm⟩
  unfold checkOrder orderChecks
  apply firstFailure_zero
  intro check mem
  simp only [List.mem_cons, List.not_mem_nil, or_false] at mem
  rcases mem with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
    rfl | rfl | rfl | rfl
  all_goals dsimp only
  -- 5: one allocation per generation
  · unfold duplicateAllocationFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    have := positions_le_one (t := t) (p := isAllocationOf b) (by
      intro i e j e' hi pe hj pe' lt
      obtain ⟨_, _, rfl⟩ := allocation_of pe
      obtain ⟨_, _, rfl⟩ := allocation_of pe'
      exact allocation_once mon hi hj lt)
    simp only [decide_eq_true_eq]
    omega
  -- 6: every mentioned generation was allocated
  · unfold unallocatedUseFlag
    refine List.any_eq_false.mpr fun b hb => ?_
    obtain ⟨i, e, hi, hm⟩ := bufferSeen b hb
    obtain ⟨j, k, v, _, hj⟩ := mention_after_allocation mon hi hm
    have : j ∈ positions t (isAllocationOf b) :=
      mem_positions.mpr ⟨_, hj, by simp [isAllocationOf]⟩
    intro empty
    rw [List.isEmpty_iff.mp empty] at this
    cases this
  -- 7: no use before the allocation
  · unfold allocationOrderFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    split
    · rename_i a ha
      rw [List.any_eq_true]
      rintro ⟨i, hi, lt⟩
      obtain ⟨e, he, pe⟩ := mem_positions.mp hi
      obtain ⟨j, k, v, le, hj⟩ := mention_after_allocation mon he (mentions_of pe)
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain ⟨_, _, rfl⟩ := allocation_of pe'
      have := allocation_eq mon hj he'
      simp only [decide_eq_true_eq] at lt
      omega
    · simp
  -- 8: a read reports the allocated payload
  · unfold payloadFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    split
    · -- written: the walk
      have walk : establishedReads b none t = true :=
        established_of_current t [] fun i k v h => by simpa using (mon i _ h).1.2.1
      simp [walk]
    · rename_i unwritten
      split
      · rename_i payload hp
        rw [List.any_eq_true]
        rintro ⟨e, he, bad⟩
        obtain ⟨i, hi⟩ := mem_at he
        cases e <;> simp at bad
        rename_i k b' v
        obtain ⟨rfl, ne⟩ := bad
        obtain ⟨⟨_, holds, _⟩, _⟩ := mon i _ hi
        rcases current_from holds with ⟨k', hk⟩ | ⟨k', hk⟩
        · obtain ⟨j, _, hj⟩ := mem_take hk
          rw [payload_of_live mon hj] at hp
          exact ne (by simpa using hp)
        · refine unwritten (List.any_eq_true.mpr ⟨_, List.mem_of_mem_take hk, ?_⟩)
          simp [isWriteOf]
      · simp
  -- 9: one release per generation
  · unfold duplicateReleaseFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    have := positions_le_one (t := t) (p := isReleaseOf b) (by
      intro i e j e' hi pe hj pe' lt
      obtain ⟨_, rfl⟩ := release_of pe
      obtain ⟨_, rfl⟩ := release_of pe'
      exact no_mention_after_release mon hi hj rfl lt)
    simp only [decide_eq_true_eq]
    omega
  -- 10: no use after the release
  · unfold releaseOrderFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    split
    · rename_i a ha
      rw [List.any_eq_true]
      rintro ⟨i, hi, lt⟩
      obtain ⟨e, he, pe⟩ := mem_positions.mp hi
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain ⟨_, rfl⟩ := release_of pe'
      exact no_mention_after_release mon he' he (mentions_of pe) (by simpa using lt)
    · simp
  -- 11: every generation is released
  · unfold unreleasedBufferFlag
    refine List.any_eq_false.mpr fun b hb => ?_
    obtain ⟨i, e, hi, hm⟩ := bufferSeen b hb
    obtain ⟨j, k, v, _, hj⟩ := mention_after_allocation mon hi hm
    obtain ⟨k', hk'⟩ := closed.released k b v (List.mem_iff_getElem?.mpr ⟨j, hj⟩)
    obtain ⟨r, hr⟩ := mem_at hk'
    have : r ∈ positions t (isReleaseOf b) :=
      mem_positions.mpr ⟨_, hr, by simp [isReleaseOf]⟩
    intro both
    simp only [Bool.and_eq_true] at both
    rw [List.isEmpty_iff.mp both.2] at this
    cases this
  -- 12: one creation per child
  · unfold duplicateCreationFlag
    refine List.any_eq_false.mpr fun c _ => ?_
    have := positions_le_one (t := t) (p := isCreationOf c) (by
      intro i e j e' hi pe hj pe' lt
      obtain ⟨_, rfl⟩ := creation_of pe
      obtain ⟨_, rfl⟩ := creation_of pe'
      exact creation_once mon hi hj lt)
    simp only [decide_eq_true_eq]
    omega
  -- 13: every child was created
  · unfold unknownChildFlag
    refine List.any_eq_false.mpr fun c hc => ?_
    obtain ⟨i, e, hi, hm⟩ := childSeen c hc
    obtain ⟨j, w, _, hj⟩ := about_after_creation mon hi hm
    have : j ∈ positions t (isCreationOf c) :=
      mem_positions.mpr ⟨_, hj, by simp [isCreationOf]⟩
    intro empty
    rw [List.isEmpty_iff.mp empty] at this
    cases this
  -- 14: nothing about a child before its creation
  · unfold creationOrderFlag
    refine List.any_eq_false.mpr fun c _ => ?_
    split
    · rename_i a ha
      rw [List.any_eq_true]
      rintro ⟨i, hi, lt⟩
      obtain ⟨e, he, pe⟩ := mem_positions.mp hi
      obtain ⟨j, w, le, hj⟩ := about_after_creation mon he (about_of pe)
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain ⟨_, rfl⟩ := creation_of pe'
      have := creation_eq mon hj he'
      simp only [decide_eq_true_eq] at lt
      omega
    · simp
  -- 15: one join per child
  · unfold duplicateJoinFlag
    refine List.any_eq_false.mpr fun c _ => ?_
    have := positions_le_one (t := t) (p := isJoinOf c) (by
      intro i e j e' hi pe hj pe' lt
      obtain rfl := join_of pe
      obtain rfl := join_of pe'
      exact no_activity_after_join mon hi hj rfl lt rfl)
    simp only [decide_eq_true_eq]
    omega
  -- 16: every child is joined
  · unfold unjoinedChildFlag
    refine List.any_eq_false.mpr fun c hc => ?_
    obtain ⟨i, e, hi, hm⟩ := childSeen c hc
    obtain ⟨j, w, _, hj⟩ := about_after_creation mon hi hm
    obtain ⟨r, hr⟩ := mem_at (closed.collected c w (List.mem_iff_getElem?.mpr ⟨j, hj⟩))
    have : r ∈ positions t (isJoinOf c) := mem_positions.mpr ⟨_, hr, by simp [isJoinOf]⟩
    intro both
    simp only [Bool.and_eq_true] at both
    rw [List.isEmpty_iff.mp both.2] at this
    cases this
  -- 17: one completion, before the join
  · unfold completionOrderFlag
    refine List.any_eq_false.mpr fun c _ => ?_
    split
    · rename_i a ha
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain rfl := join_of pe'
      obtain ⟨_, _, o, ho⟩ := mon a _ he'
      obtain ⟨i, lt, hi⟩ := mem_take ho
      have here : i ∈ positions t (isCompletionOf c) :=
        mem_positions.mpr ⟨_, hi, by simp [isCompletionOf]⟩
      have one := positions_le_one (t := t) (p := isCompletionOf c) (by
        intro i e j e' hi pe hj pe' lt
        obtain ⟨_, rfl⟩ := completion_of pe
        obtain ⟨_, rfl⟩ := completion_of pe'
        exact completion_once mon hi hj lt)
      simp [eq_singleton here one]
      omega
    · simp
  -- 18: nothing about a child after its join
  · unfold activityAfterJoinFlag
    refine List.any_eq_false.mpr fun c _ => ?_
    split
    · rename_i a ha
      rw [List.any_eq_true]
      rintro ⟨i, hi, lt⟩
      obtain ⟨e, he, pe⟩ := mem_positions.mp hi
      simp only [Bool.and_eq_true] at pe
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain rfl := join_of pe'
      exact no_activity_after_join mon he' he (about_of pe.1) (by simpa using lt)
        (by simpa using pe.2)
    · simp
  -- 19: a loan is opened before its reads and returned once, after the join
  · unfold loanFlag
    refine List.any_eq_false.mpr fun e he => ?_
    obtain ⟨i, hi⟩ := mem_at he
    cases e <;> simp only [Bool.false_eq_true, not_false_eq_true]
    rename_i c b
    have opened : positions t (isLoanEventOf c b) = [i] := by
      refine eq_singleton (mem_positions.mpr ⟨_, hi, by simp [isLoanEventOf]⟩)
        (positions_le_one ?_)
      intro i e j e' hi pe hj pe' lt
      obtain rfl : e = .loaned c b := by simpa [isLoanEventOf] using pe
      obtain rfl : e' = .loaned c b := by simpa [isLoanEventOf] using pe'
      exact loan_once mon hi hj lt
    have early : (positions t (isReadBy c b)).any (fun index => index < i) = false := by
      refine List.any_eq_false.mpr fun j hj => ?_
      obtain ⟨e', read, pe⟩ := mem_positions.mp hj
      cases e' <;> simp [isReadBy] at pe
      obtain ⟨rfl, rfl⟩ := pe
      intro lt
      exact (mon i _ hi).2.2.1 _ (take_mem read (by simpa using lt))
    simp only [opened, List.headD_cons, early, Bool.false_or]
    split
    · rename_i a ha
      obtain ⟨e', he', pe'⟩ := mem_positions.mp (head_mem ha)
      obtain rfl := join_of pe'
      obtain ⟨r, hr⟩ := mem_at (closed.repaid b c he)
      have back : positions t (isReturnEventOf c b) = [r] := by
        refine eq_singleton (mem_positions.mpr ⟨_, hr, by simp [isReturnEventOf]⟩)
          (positions_le_one ?_)
        intro i e j e' hi pe hj pe' lt
        obtain rfl : e = .returned c b := by simpa [isReturnEventOf] using pe
        obtain rfl : e' = .returned c b := by simpa [isReturnEventOf] using pe'
        exact return_once mon hi hj lt
      obtain ⟨j, lt, hj⟩ := mem_take (mon r _ hr).2.1
      have same : j = a := by
        rcases Nat.lt_trichotomy j a with lt | eq | gt
        · exact (no_activity_after_join mon hj he' rfl lt rfl).elim
        · exact eq
        · exact (no_activity_after_join mon he' hj rfl gt rfl).elim
      simp [back]
      omega
    · simp
  -- 20: the root's completion is unique and last
  · unfold rootResultFlag
    exact root_completion_last mon closed fun e => by
      cases e <;> simp

/-- Every event of this alphabet names the task that caused it. -/
theorem every_trace_is_attributable (t : List FEvent) :
    unattributable t = false := by
  refine List.any_eq_false.mpr fun e he => ?_
  cases e <;> simp [actorOf]

/-- The events a run may repeat: a read, a write of the same value, and a refused
attempt. A trace holds no
attempt number, so two refusals by one task look the same. -/
def mayRepeat : FEvent → Bool
  | .read _ _ _ => true
  | .written _ _ _ => true
  | .allocationFailed _ => true
  | .creationFailed _ => true
  | _ => false

/-- No read, write or refused attempt occurs twice. -/
def repeatsNothing (t : List FEvent) : Bool :=
  t.all fun event => !mayRepeat event || t.countP (· == event) == 1

private theorem duplicate_positions :
    ∀ {t : List FEvent}, hasDuplicate t = true →
      ∃ (i j : Nat) (e : FEvent), i < j ∧ t[i]? = some e ∧ t[j]? = some e := by
  intro t
  induction t with
  | nil => intro h; simp [hasDuplicate] at h
  | cons a rest ih =>
    intro h
    simp only [hasDuplicate, Bool.or_eq_true] at h
    rcases h with h | h
    · obtain ⟨j, hj⟩ := mem_at (List.contains_iff_mem.mp h)
      exact ⟨0, j + 1, a, by omega, by simp, by simpa using hj⟩
    · obtain ⟨i, j, e, lt, hi, hj⟩ := ih h
      exact ⟨i + 1, j + 1, e, by omega, by simpa using hi, by simpa using hj⟩

private theorem two_counted {p : FEvent → Bool} :
    ∀ {t : List FEvent} {i j : Nat} {e e' : FEvent}, i < j → t[i]? = some e → p e = true →
      t[j]? = some e' → p e' = true → 2 ≤ t.countP p := by
  intro t
  induction t with
  | nil => intro i j e e' _ h; simp at h
  | cons a rest ih =>
    intro i j e e' lt hi pe hj pe'
    cases j with
    | zero => omega
    | succ j =>
      have hj : rest[j]? = some e' := by simpa using hj
      cases i with
      | zero =>
        have : a = e := by simpa using hi
        subst this
        have : 0 < rest.countP p :=
          List.countP_pos_iff.mpr ⟨e', List.mem_iff_getElem?.mpr ⟨j, hj⟩, pe'⟩
        rw [List.countP_cons_of_pos pe]
        omega
      | succ i =>
        have := ih (i := i) (j := j) (by omega) (by simpa using hi) pe hj pe'
        rw [List.countP_cons]
        omega

/-- In a monitored trace only a read, a write or a refused attempt can occur
twice. -/
theorem monitored_single_occurrences_are_distinct {t : List FEvent} (mon : Monitored t)
    (single : repeatsNothing t = true) : hasDuplicate t = false := by
  cases dup : hasDuplicate t with
  | false => rfl
  | true =>
    obtain ⟨i, j, e, lt, hi, hj⟩ := duplicate_positions dup
    have two := two_counted (p := (· == e)) lt hi (by simp) hj (by simp)
    have one := List.all_eq_true.mp single _ (List.mem_iff_getElem?.mpr ⟨i, hi⟩)
    have once : mayRepeat e = true → False := by
      intro repeats
      simp only [repeats, Bool.not_true, Bool.false_or, beq_iff_eq] at one
      omega
    exfalso
    cases e with
    | allocated k b v => exact allocation_once mon hi hj lt
    | dropped k b => exact no_mention_after_release mon hi hj rfl lt
    | spawned c w => exact creation_once mon hi hj lt
    | joined c => exact no_activity_after_join mon hi hj rfl lt rfl
    | completed k o => exact completion_once mon hi hj lt
    | read k b v => exact once rfl
    | allocationFailed k => exact once rfl
    | creationFailed w => exact once rfl
    | written k b v => exact once rfl
    | loaned c b => exact loan_once mon hi hj lt
    | returned c b => exact return_once mon hi hj lt

/-- The F02 reference check, decided for monitored, closed traces: class 2
(two indistinguishable occurrences) or admitted, and nothing else. -/
theorem monitored_closed_trace_class {t : List FEvent}
    (mon : Monitored t) (closed : Closed t) :
    declare t = if hasDuplicate t then 2 else 0 := by
  simp [declare, every_trace_is_attributable t,
    monitored_closed_trace_is_ordered mon closed]

theorem monitored_closed_trace_is_declared {t : List FEvent}
    (mon : Monitored t) (closed : Closed t) (single : repeatsNothing t = true) :
    declare t = 0 := by
  rw [monitored_closed_trace_class mon closed,
    monitored_single_occurrences_are_distinct mon single]
  rfl

end QCore.TaskTraceFailureMonitor
