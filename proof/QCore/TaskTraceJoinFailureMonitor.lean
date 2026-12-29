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

import QCore.TaskTraceJoinFailure
import QCore.TaskTraceFailureMonitor

/-! Card TASK-TRACE-ABORTED-JOIN: the prefix reading of
`QCore.TaskTraceFailureMonitor` over the CTP-7 alphabet
`QCore.TaskTraceJoinFailure.JEvent`, admitting the terminal `joinFailed` event.

A monitored trace is either:
* `Closed`: a returning run with no `joinFailed`, every Buffer released, every
  child joined, every loan returned, and the root's completion last; or
* `Aborted`: a run terminated by a single `joinFailed c` event, where every
  already-joined borrower had its loan returned, while unsettled Buffers,
  unjoined children and open loans remain uncollected by design (CTP-7).

`monitored_finished_trace_is_ordered` proves that every monitored, finished
trace satisfies `TaskTraceJoinFailure.checkOrder t = 0`. -/

namespace QCore.TaskTraceJoinFailureMonitor

open QCore.TaskTraceJoinFailure
open QCore.TaskTraceFailures (FEvent FOutcome)
open QCore.TaskTraceRelation (insertNat sortNats firstFailure)

/-! ## What an event may assume about the events before it -/

/-- No earlier event mentions the generation. -/
def Fresh (t : List JEvent) (b : Nat) : Prop := ∀ e ∈ t, bufferOf e ≠ some b

/-- The value of `b` after one more event. -/
def settles (b : Nat) (held : Option Nat) : JEvent → Option Nat
  | .allocated _ c v => if c == b then some v else held
  | .written _ c v => if c == b then some v else held
  | _ => held

/-- The value the last allocation or write of the generation put there. -/
def current (t : List JEvent) (b : Nat) : Option Nat := t.foldl (settles b) none

/-- The generation was allocated, holds this value and is not yet released. -/
def Live (t : List JEvent) (b v : Nat) : Prop :=
  (∃ k w, JEvent.allocated k b w ∈ t) ∧ current t b = some v ∧ ∀ k, JEvent.dropped k b ∉ t

/-- Every loan of the generation has been returned. -/
def Unlent (t : List JEvent) (b : Nat) : Prop :=
  ∀ c, JEvent.loaned c b ∈ t → JEvent.returned c b ∈ t

/-- No earlier event is about the child. -/
def Unborn (t : List JEvent) (c : Nat) : Prop := ∀ e ∈ t, subjectOf e ≠ some c

/-- The child was created and is not yet joined. -/
def Running (t : List JEvent) (c : Nat) : Prop :=
  (∃ w, JEvent.spawned c w ∈ t) ∧ JEvent.joined c ∉ t

/-- A task other than the root acts only between its creation and its join. -/
def Acting (t : List JEvent) (k : Nat) : Prop := k ≠ 0 → Running t k

/-- What one event may be, after the events `t`. -/
def Guard (t : List JEvent) : JEvent → Prop
  | .allocated k b _ => Fresh t b ∧ Acting t k
  | .read k b v => Live t b v ∧ Acting t k
  | .written k b _ => (∃ v, Live t b v) ∧ Unlent t b ∧ Acting t k
  | .dropped k b => (∃ v, Live t b v) ∧ Unlent t b ∧ Acting t k
  | .spawned c _ => c ≠ 0 ∧ Unborn t c
  | .completed k o =>
      (∀ o', JEvent.completed k o' ∉ t) ∧ Acting t k ∧
        ∀ b, o.carries = some b → (∃ v, Live t b v) ∧ Unlent t b
  | .joined c => c ≠ 0 ∧ Running t c ∧ ∃ o, JEvent.completed c o ∈ t
  | .joinFailed c =>
      c ≠ 0 ∧ Running t c ∧ (∀ o, JEvent.completed c o ∉ t) ∧
        (∀ o, JEvent.completed 0 o ∉ t) ∧ (∀ c', JEvent.joinFailed c' ∉ t)
  | .allocationFailed k => Acting t k
  | .creationFailed _ => True
  | .loaned c b =>
      (c ≠ 0 ∧ Running t c ∧ ∀ o, JEvent.completed c o ∉ t) ∧ (∃ v, Live t b v) ∧
        (∀ v, JEvent.read c b v ∉ t) ∧ JEvent.loaned c b ∉ t ∧ JEvent.returned c b ∉ t
  | .returned c b =>
      JEvent.loaned c b ∈ t ∧ JEvent.joined c ∈ t ∧ JEvent.returned c b ∉ t ∧ ∃ v, Live t b v

/-- Every event keeps its guard against the events before it. -/
def Monitored (t : List JEvent) : Prop :=
  ∀ i e, t[i]? = some e → Guard (t.take i) e

/-- A returning trace: no join failure, every generation released, every child
joined, every loan returned, and the root's completion last. -/
structure Closed (t : List JEvent) : Prop where
  noJoinFailure : ∀ c, JEvent.joinFailed c ∉ t
  released : ∀ k b v, JEvent.allocated k b v ∈ t → ∃ k', JEvent.dropped k' b ∈ t
  collected : ∀ c w, JEvent.spawned c w ∈ t → JEvent.joined c ∈ t
  repaid : ∀ b, Unlent t b
  rooted : ∃ body o, t = body ++ [.completed 0 o]

/-- An aborted trace: every already-joined borrower had its loan returned, and
the trace ends with a terminal `joinFailed` event. -/
structure Aborted (t : List JEvent) : Prop where
  repaidJoined : ∀ c b, JEvent.loaned c b ∈ t → JEvent.joined c ∈ t → JEvent.returned c b ∈ t
  aborted : ∃ body c, t = body ++ [.joinFailed c]

/-- Either a returning closed trace or a backend-join-aborted trace. -/
def Finished (t : List JEvent) : Prop := Closed t ∨ Aborted t

theorem monitored_nil : Monitored [] := by
  intro i e h
  simp at h

/-- A monitored trace grows by one event exactly when the event keeps its
guard. -/
theorem monitored_snoc {t : List JEvent} {e : JEvent}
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

/-! ## Embedding from `TaskTraceFailureMonitor` -/

private theorem embed_injective {a b : FEvent} (h : embed a = embed b) : a = b := by
  cases a <;> cases b <;> simp [embed] at h <;> simp [h]

private theorem mem_map_embed_iff {t : List FEvent} {e : FEvent} :
    embed e ∈ t.map embed ↔ e ∈ t := by
  constructor
  · intro h
    obtain ⟨e', he', eq⟩ := List.mem_map.mp h
    exact embed_injective eq ▸ he'
  · intro h
    exact List.mem_map.mpr ⟨e, h, rfl⟩

private theorem joinFailed_not_mem_embed (t : List FEvent) (c : Nat) :
    JEvent.joinFailed c ∉ t.map embed := by
  intro h
  obtain ⟨e, _, eq⟩ := List.mem_map.mp h
  cases e <;> simp [embed] at eq

private theorem bufferOf_embed_eq (e : FEvent) :
    bufferOf (embed e) = TaskTraceFailures.bufferOf e := by
  cases e with
  | completed _ o => cases o <;> rfl
  | _ => rfl

private theorem subjectOf_embed_eq (e : FEvent) :
    subjectOf (embed e) = TaskTraceFailures.subjectOf e := by
  cases e <;> rfl

private theorem current_map_embed (t : List FEvent) (b : Nat) :
    current (t.map embed) b = TaskTraceFailureMonitor.current t b := by
  have general : ∀ (l : List FEvent) (acc : Option Nat),
      (l.map embed).foldl (settles b) acc =
        l.foldl (TaskTraceFailureMonitor.settles b) acc := by
    intro l
    induction l with
    | nil => intro acc; rfl
    | cons e rest ih =>
      intro acc
      simp only [List.map_cons, List.foldl_cons]
      have step : settles b acc (embed e) = TaskTraceFailureMonitor.settles b acc e := by
        cases e <;> rfl
      rw [step, ih]
  exact general t none

private theorem fresh_embed {t : List FEvent} {b : Nat}
    (h : TaskTraceFailureMonitor.Fresh t b) : Fresh (t.map embed) b := by
  intro e he
  obtain ⟨e', he', rfl⟩ := List.mem_map.mp he
  rw [bufferOf_embed_eq]
  exact h e' he'

private theorem live_embed {t : List FEvent} {b v : Nat}
    (h : TaskTraceFailureMonitor.Live t b v) : Live (t.map embed) b v := by
  obtain ⟨⟨k, w, hk⟩, holds, held⟩ := h
  refine ⟨⟨k, w, mem_map_embed_iff.mpr hk⟩, ?_, fun k' hk' => held k' (mem_map_embed_iff.mp hk')⟩
  rw [current_map_embed]
  exact holds

private theorem unlent_embed {t : List FEvent} {b : Nat}
    (h : TaskTraceFailureMonitor.Unlent t b) : Unlent (t.map embed) b := by
  intro c hc
  exact mem_map_embed_iff.mpr (h c (mem_map_embed_iff.mp hc))

private theorem unborn_embed {t : List FEvent} {c : Nat}
    (h : TaskTraceFailureMonitor.Unborn t c) : Unborn (t.map embed) c := by
  intro e he
  obtain ⟨e', he', rfl⟩ := List.mem_map.mp he
  rw [subjectOf_embed_eq]
  exact h e' he'

private theorem running_embed {t : List FEvent} {c : Nat}
    (h : TaskTraceFailureMonitor.Running t c) : Running (t.map embed) c :=
  ⟨let ⟨w, hw⟩ := h.1; ⟨w, mem_map_embed_iff.mpr hw⟩,
    fun hj => h.2 (mem_map_embed_iff.mp hj)⟩

private theorem acting_embed {t : List FEvent} {k : Nat}
    (h : TaskTraceFailureMonitor.Acting t k) : Acting (t.map embed) k :=
  fun nz => running_embed (h nz)

private theorem guard_embed {t : List FEvent} {e : FEvent}
    (h : TaskTraceFailureMonitor.Guard t e) : Guard (t.map embed) (embed e) := by
  cases e with
  | allocated k b v => exact ⟨fresh_embed h.1, acting_embed h.2⟩
  | read k b v => exact ⟨live_embed h.1, acting_embed h.2⟩
  | written k b v =>
    exact ⟨let ⟨w, hw⟩ := h.1; ⟨w, live_embed hw⟩, unlent_embed h.2.1, acting_embed h.2.2⟩
  | dropped k b =>
    exact ⟨let ⟨w, hw⟩ := h.1; ⟨w, live_embed hw⟩, unlent_embed h.2.1, acting_embed h.2.2⟩
  | spawned c w => exact ⟨h.1, unborn_embed h.2⟩
  | completed k o =>
    refine ⟨fun o' ho' => h.1 o' (mem_map_embed_iff.mp ho'), acting_embed h.2.1, ?_⟩
    intro b hb
    obtain ⟨⟨v, hv⟩, hu⟩ := h.2.2 b hb
    exact ⟨⟨v, live_embed hv⟩, unlent_embed hu⟩
  | joined c =>
    exact ⟨h.1, running_embed h.2.1,
      let ⟨o, ho⟩ := h.2.2; ⟨o, mem_map_embed_iff.mpr ho⟩⟩
  | allocationFailed k => exact acting_embed h
  | creationFailed _ => trivial
  | loaned c b =>
    refine ⟨⟨h.1.1, running_embed h.1.2.1,
        fun o ho => h.1.2.2 o (mem_map_embed_iff.mp ho)⟩,
      let ⟨v, hv⟩ := h.2.1; ⟨v, live_embed hv⟩,
      fun v hv => h.2.2.1 v (mem_map_embed_iff.mp hv),
      fun hl => h.2.2.2.1 (mem_map_embed_iff.mp hl),
      fun hr => h.2.2.2.2 (mem_map_embed_iff.mp hr)⟩
  | returned c b =>
    exact ⟨mem_map_embed_iff.mpr h.1, mem_map_embed_iff.mpr h.2.1,
      fun hr => h.2.2.1 (mem_map_embed_iff.mp hr),
      let ⟨v, hv⟩ := h.2.2.2; ⟨v, live_embed hv⟩⟩

/-- Every monitored `FEvent` trace embeds as a monitored `JEvent` trace. -/
theorem monitored_embed {t : List FEvent}
    (mon : TaskTraceFailureMonitor.Monitored t) : Monitored (t.map embed) := by
  intro i e h
  rw [List.getElem?_map] at h
  cases hi : t[i]? with
  | none => simp [hi] at h
  | some e' =>
    simp only [hi, Option.map_some, Option.some.injEq] at h
    subst h
    rw [← List.map_take]
    exact guard_embed (mon i e' hi)

/-- Every closed `FEvent` trace embeds as a closed `JEvent` trace. -/
theorem closed_embed {t : List FEvent}
    (closed : TaskTraceFailureMonitor.Closed t) : Closed (t.map embed) where
  noJoinFailure := joinFailed_not_mem_embed t
  released := by
    intro k b v h
    obtain ⟨k', hk'⟩ := closed.released k b v (mem_map_embed_iff.mp h)
    exact ⟨k', mem_map_embed_iff.mpr hk'⟩
  collected := by
    intro c w h
    exact mem_map_embed_iff.mpr (closed.collected c w (mem_map_embed_iff.mp h))
  repaid := fun b => unlent_embed (closed.repaid b)
  rooted := by
    obtain ⟨body, o, rfl⟩ := closed.rooted
    exact ⟨body.map embed, o, by simp [embed]⟩

/-! ## Positions -/

private theorem mem_positionsFrom {p : JEvent → Bool} :
    ∀ {t : List JEvent} {n i : Nat}, i ∈ positionsFrom n p t ↔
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

private theorem mem_positions {p : JEvent → Bool} {t : List JEvent} {i : Nat} :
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

private theorem positionsFrom_sorted {p : JEvent → Bool} :
    ∀ {t : List JEvent} {n : Nat}, (positionsFrom n p t).Pairwise (· < ·) := by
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

private theorem positions_le_one {p : JEvent → Bool} {t : List JEvent}
    (same : ∀ (i : Nat) (e : JEvent) (j : Nat) (e' : JEvent),
      t[i]? = some e → p e = true → t[j]? = some e' → p e' = true → i < j → False) :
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

private theorem positions_empty {p : JEvent → Bool} {t : List JEvent}
    (none_ : ∀ e ∈ t, p e = false) : positions t p = [] := by
  cases h : positions t p with
  | nil => rfl
  | cons i rest =>
    have hi : i ∈ positions t p := by rw [h]; simp
    obtain ⟨e, he, pe⟩ := mem_positions.mp hi
    have := none_ e (List.mem_iff_getElem?.mpr ⟨i, he⟩)
    rw [this] at pe
    cases pe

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

private theorem mem_take {t : List JEvent} {i : Nat} {e : JEvent} (h : e ∈ t.take i) :
    ∃ j, j < i ∧ t[j]? = some e := by
  obtain ⟨j, hj⟩ := List.mem_iff_getElem?.mp h
  rw [List.getElem?_take] at hj
  split at hj
  · exact ⟨j, by assumption, hj⟩
  · cases hj

private theorem take_mem {t : List JEvent} {i j : Nat} {e : JEvent}
    (h : t[j]? = some e) (lt : j < i) : e ∈ t.take i := by
  apply List.mem_iff_getElem?.mpr
  exact ⟨j, by rw [List.getElem?_take]; simp [lt, h]⟩

private theorem mem_at {t : List JEvent} {e : JEvent} (h : e ∈ t) : ∃ i : Nat, t[i]? = some e :=
  List.mem_iff_getElem?.mp h

/-! ## What the guards give at two positions -/

section Facts
variable {t : List JEvent} (mon : Monitored t)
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

private theorem mention_live {i b : Nat} {e : JEvent} (h : t[i]? = some e)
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
  | joinFailed _ => simp [bufferOf] at mention

private theorem mention_after_allocation {i b : Nat} {e : JEvent} (h : t[i]? = some e)
    (mention : bufferOf e = some b) :
    ∃ j k v, j ≤ i ∧ t[j]? = some (.allocated k b v) := by
  rcases mention_live mon h mention with ⟨k, v, rfl⟩ | ⟨_, ⟨k, v, hk⟩, _⟩
  · exact ⟨i, k, v, Nat.le_refl i, h⟩
  · obtain ⟨j, lt, hj⟩ := mem_take hk
    exact ⟨j, k, v, Nat.le_of_lt lt, hj⟩

private theorem no_mention_after_release {i j k b : Nat} {e : JEvent}
    (hj : t[j]? = some (.dropped k b)) (h : t[i]? = some e)
    (mention : bufferOf e = some b) (lt : j < i) : False := by
  rcases mention_live mon h mention with ⟨k', v, rfl⟩ | ⟨v, _, _, held⟩
  · exact (mon i _ h).1 _ (take_mem hj lt) rfl
  · exact held k (take_mem hj lt)

private theorem about_running {i c : Nat} {e : JEvent} (h : t[i]? = some e)
    (about : subjectOf e = some c) :
    (∃ w, e = .spawned c w) ∨ Running (t.take i) c ∨
      (isReturn e = true ∧ JEvent.joined c ∈ t.take i) := by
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
  | joinFailed c' =>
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

private theorem about_after_creation {i c : Nat} {e : JEvent} (h : t[i]? = some e)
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

private theorem no_activity_after_join {i j c : Nat} {e : JEvent}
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

private theorem joinFailed_once {i j c c' : Nat} (hi : t[i]? = some (.joinFailed c))
    (hj : t[j]? = some (.joinFailed c')) (lt : i < j) : False :=
  (mon j _ hj).2.2.2.2 c (take_mem hi lt)

end Facts

/-! ## The predicates, read back -/

private theorem allocation_of {b : Nat} {e : JEvent} (h : isAllocationOf b e = true) :
    ∃ k v, e = .allocated k b v := by
  cases e <;> simp [isAllocationOf] at h
  subst h
  exact ⟨_, _, rfl⟩

private theorem release_of {b : Nat} {e : JEvent} (h : isReleaseOf b e = true) :
    ∃ k, e = .dropped k b := by
  cases e <;> simp [isReleaseOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem creation_of {c : Nat} {e : JEvent} (h : isCreationOf c e = true) :
    ∃ w, e = .spawned c w := by
  cases e <;> simp [isCreationOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem join_of {c : Nat} {e : JEvent} (h : isJoinOf c e = true) : e = .joined c := by
  cases e <;> simp [isJoinOf] at h
  subst h
  rfl

private theorem completion_of {c : Nat} {e : JEvent} (h : isCompletionOf c e = true) :
    ∃ o, e = .completed c o := by
  cases e <;> simp [isCompletionOf] at h
  subst h
  exact ⟨_, rfl⟩

private theorem joinFailed_of {e : JEvent} (h : isJoinFailed e = true) :
    ∃ c, e = .joinFailed c := by
  cases e <;> simp [isJoinFailed] at h
  exact ⟨_, rfl⟩

private theorem mentions_of {b : Nat} {e : JEvent} (h : mentions b e = true) :
    bufferOf e = some b := by
  simpa [mentions] using h

private theorem about_of {c : Nat} {e : JEvent} (h : isAbout c e = true) :
    subjectOf e = some c := by
  simpa [isAbout] using h

private theorem firstFailure_zero {checks : List (Nat × Bool)}
    (h : ∀ check ∈ checks, check.2 = false) : firstFailure checks = 0 := by
  unfold firstFailure
  rw [List.find?_eq_none.mpr (by intro check mem; simp [h check mem])]

private theorem head_mem {l : List Nat} {a : Nat} (h : l.head? = some a) : a ∈ l :=
  List.mem_of_head? h

private theorem payload_of_live {t : List JEvent} (mon : Monitored t) {b v k i : Nat}
    (h : t[i]? = some (.allocated k b v)) : payloadOf t b = some v := by
  have mem : JEvent.allocated k b v ∈ t.filter (isAllocationOf b) :=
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

private theorem current_from {b v : Nat} {t : List JEvent} (h : current t b = some v) :
    (∃ k, JEvent.allocated k b v ∈ t) ∨ ∃ k, JEvent.written k b v ∈ t := by
  have general : ∀ (t : List JEvent) (held : Option Nat), t.foldl (settles b) held = some v →
      held = some v ∨ (∃ k, JEvent.allocated k b v ∈ t) ∨ ∃ k, JEvent.written k b v ∈ t := by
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

private theorem established_of_current {b : Nat} :
    ∀ (rest before : List JEvent),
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

private theorem hasJoinFailure_of_closed {t : List JEvent} (closed : Closed t) :
    hasJoinFailure t = false := by
  unfold hasJoinFailure
  refine List.any_eq_false.mpr fun e he => ?_
  cases e with
  | joinFailed c => exact absurd he (closed.noJoinFailure c)
  | _ => simp [isJoinFailed]

private theorem hasJoinFailure_of_aborted {t : List JEvent} (aborted : Aborted t) :
    hasJoinFailure t = true := by
  obtain ⟨body, c, rfl⟩ := aborted.aborted
  unfold hasJoinFailure
  exact List.any_eq_true.mpr ⟨.joinFailed c, by simp, rfl⟩

private theorem root_completion_last {t : List JEvent} (mon : Monitored t) (closed : Closed t) :
    ((positions t isRootCompletion).length != 1 ||
      (positions t isRootCompletion).headD 0 + 1 != t.length) = false := by
  obtain ⟨body, o, rfl⟩ := closed.rooted
  have last : (body ++ [JEvent.completed 0 o])[body.length]? = some (.completed 0 o) := by
    simp
  have here : body.length ∈ positions (body ++ [JEvent.completed 0 o]) isRootCompletion :=
    mem_positions.mpr ⟨_, last, by simp [isRootCompletion]⟩
  have one := positions_le_one (t := body ++ [JEvent.completed 0 o]) (p := isRootCompletion) (by
    intro i e j e' hi pe hj pe' lt
    cases e <;> simp [isRootCompletion] at pe
    cases e' <;> simp [isRootCompletion] at pe'
    subst pe; subst pe'
    exact completion_once mon hi hj lt)
  simp [eq_singleton here one]

private theorem join_failure_terminal {t : List JEvent} (mon : Monitored t) (aborted : Aborted t) :
    joinFailureNotTerminalFlag t = false := by
  obtain ⟨body, c, rfl⟩ := aborted.aborted
  have hasJF : hasJoinFailure (body ++ [.joinFailed c]) = true :=
    List.any_eq_true.mpr ⟨.joinFailed c, by simp, rfl⟩
  have last : (body ++ [JEvent.joinFailed c])[body.length]? = some (.joinFailed c) := by simp
  have guard : Guard body (.joinFailed c) := by
    have g := mon body.length (.joinFailed c) last
    simpa [List.take_left] using g
  have here : body.length ∈ positions (body ++ [.joinFailed c]) isJoinFailed :=
    mem_positions.mpr ⟨_, last, rfl⟩
  have one := positions_le_one (t := body ++ [.joinFailed c]) (p := isJoinFailed) (by
    intro i e j e' hi pe hj pe' lt
    obtain ⟨_, rfl⟩ := joinFailed_of pe
    obtain ⟨_, rfl⟩ := joinFailed_of pe'
    exact joinFailed_once mon hi hj lt)
  have sitesEq : positions (body ++ [.joinFailed c]) isJoinFailed = [body.length] :=
    eq_singleton here one
  have noRoot : positions (body ++ [.joinFailed c]) isRootCompletion = [] := by
    refine positions_empty fun e he => ?_
    rcases List.mem_append.mp he with he | he
    · cases e with
      | completed k o =>
        by_cases hk : k = 0
        · subst hk; exact absurd he (guard.2.2.2.1 o)
        · simp [isRootCompletion, hk]
      | _ => rfl
    · simp at he
      subst he
      rfl
  have findJF : (body ++ [JEvent.joinFailed c]).find? isJoinFailed = some (.joinFailed c) := by
    rw [List.find?_append]
    have noneBody : body.find? isJoinFailed = none := by
      refine List.find?_eq_none.mpr fun e he => ?_
      cases e with
      | joinFailed c' => exact absurd he (guard.2.2.2.2 c')
      | _ => simp [isJoinFailed]
    simp [noneBody, isJoinFailed]
  have noJoin : positions (body ++ [JEvent.joinFailed c]) (isJoinOf c) = [] := by
    refine positions_empty fun e he => ?_
    rcases List.mem_append.mp he with he1 | he2
    · cases e with
      | joined c' =>
        by_cases hc : c' = c
        · subst hc; exact absurd he1 guard.2.1.2
        · simp [isJoinOf, hc]
      | _ => rfl
    · simp at he2
      subst he2
      rfl
  have noComp : positions (body ++ [JEvent.joinFailed c]) (isCompletionOf c) = [] := by
    refine positions_empty fun e he => ?_
    rcases List.mem_append.mp he with he1 | he2
    · cases e with
      | completed k o =>
        by_cases hc : k = c
        · subst hc; exact absurd he1 (guard.2.2.1 o)
        · simp [isCompletionOf, hc]
      | _ => rfl
    · simp at he2
      subst he2
      rfl
  unfold joinFailureNotTerminalFlag
  rw [hasJF, findJF]
  simp [sitesEq, noRoot, noJoin, noComp]

/-! ## The soundness of the prefix reading -/

/-- **Every constraint of the CTP-7 order check holds of a monitored, finished
trace** (whether returning `Closed` or join-aborted `Aborted`). -/
theorem monitored_finished_trace_is_ordered {t : List JEvent}
    (mon : Monitored t) (fin : Finished t) : checkOrder t = 0 := by
  have bufferSeen : ∀ b ∈ sortNats (t.filterMap bufferOf),
      ∃ (i : Nat) (e : JEvent), t[i]? = some e ∧ bufferOf e = some b := by
    intro b hb
    obtain ⟨e, he, hm⟩ := List.mem_filterMap.mp (mem_sortNats hb)
    obtain ⟨i, hi⟩ := mem_at he
    exact ⟨i, e, hi, hm⟩
  have childSeen : ∀ c ∈ sortNats (t.filterMap subjectOf),
      ∃ (i : Nat) (e : JEvent), t[i]? = some e ∧ subjectOf e = some c := by
    intro c hc
    obtain ⟨e, he, hm⟩ := List.mem_filterMap.mp (mem_sortNats hc)
    obtain ⟨i, hi⟩ := mem_at he
    exact ⟨i, e, hi, hm⟩
  unfold checkOrder orderChecks
  apply firstFailure_zero
  intro check mem
  simp only [List.mem_cons, List.not_mem_nil, or_false] at mem
  rcases mem with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
    rfl | rfl | rfl | rfl | rfl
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
  -- 8: a read reports the current payload
  · unfold payloadFlag
    refine List.any_eq_false.mpr fun b _ => ?_
    split
    · have walk : establishedReads b none t = true :=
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
  -- 11: every generation is released (when no join failure)
  · unfold unreleasedBufferFlag
    rcases fin with closed | aborted
    · rw [hasJoinFailure_of_closed closed]
      simp only [Bool.false_eq_true, ↓reduceIte]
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
    · rw [hasJoinFailure_of_aborted aborted]
      rfl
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
  -- 16: every child is joined (when no join failure)
  · unfold unjoinedChildFlag
    rcases fin with closed | aborted
    · rw [hasJoinFailure_of_closed closed]
      simp only [Bool.false_eq_true, ↓reduceIte]
      refine List.any_eq_false.mpr fun c hc => ?_
      obtain ⟨i, e, hi, hm⟩ := childSeen c hc
      obtain ⟨j, w, _, hj⟩ := about_after_creation mon hi hm
      obtain ⟨r, hr⟩ := mem_at (closed.collected c w (List.mem_iff_getElem?.mpr ⟨j, hj⟩))
      have : r ∈ positions t (isJoinOf c) := mem_positions.mpr ⟨_, hr, by simp [isJoinOf]⟩
      intro both
      simp only [Bool.and_eq_true] at both
      rw [List.isEmpty_iff.mp both.2] at this
      cases this
    · rw [hasJoinFailure_of_aborted aborted]
      rfl
  -- 17: one completion, before the join (for every joined child)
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
  -- 19: a loan is opened before its reads and returned once after join (if joined)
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
      have repaid : JEvent.returned c b ∈ t := by
        rcases fin with closed | aborted
        · exact closed.repaid b c he
        · exact aborted.repaidJoined c b he (List.mem_iff_getElem?.mpr ⟨a, he'⟩)
      obtain ⟨r, hr⟩ := mem_at repaid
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
  -- 20: the root's completion is unique and last (when no join failure)
  · unfold rootResultFlag
    rcases fin with closed | aborted
    · rw [hasJoinFailure_of_closed closed]
      simp only [Bool.false_eq_true, ↓reduceIte]
      exact root_completion_last mon closed
    · rw [hasJoinFailure_of_aborted aborted]
      rfl
  -- 21: join failure is unique, terminal, with no root result and no child join/completion
  · rcases fin with closed | aborted
    · unfold joinFailureNotTerminalFlag
      rw [hasJoinFailure_of_closed closed]
      rfl
    · exact join_failure_terminal mon aborted

/-- Every event of this alphabet names the task that caused it. -/
theorem every_trace_is_attributable (t : List JEvent) :
    unattributable t = false := by
  refine List.any_eq_false.mpr fun e _ => ?_
  cases e <;> simp [actorOf]

/-- The events a run may repeat: a read, a write of the same value, and a refused
attempt. -/
def mayRepeat : JEvent → Bool
  | .read _ _ _ => true
  | .written _ _ _ => true
  | .allocationFailed _ => true
  | .creationFailed _ => true
  | _ => false

/-- No read, write or refused attempt occurs twice. -/
def repeatsNothing (t : List JEvent) : Bool :=
  t.all fun event => !mayRepeat event || t.countP (· == event) == 1

private theorem duplicate_positions :
    ∀ {t : List JEvent}, hasDuplicate t = true →
      ∃ (i j : Nat) (e : JEvent), i < j ∧ t[i]? = some e ∧ t[j]? = some e := by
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

private theorem two_counted {p : JEvent → Bool} :
    ∀ {t : List JEvent} {i j : Nat} {e e' : JEvent}, i < j → t[i]? = some e → p e = true →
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
theorem monitored_single_occurrences_are_distinct {t : List JEvent} (mon : Monitored t)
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
    | joinFailed c => exact joinFailed_once mon hi hj lt
    | completed k o => exact completion_once mon hi hj lt
    | read k b v => exact once rfl
    | allocationFailed k => exact once rfl
    | creationFailed w => exact once rfl
    | written k b v => exact once rfl
    | loaned c b => exact loan_once mon hi hj lt
    | returned c b => exact return_once mon hi hj lt

/-- The CTP-7 reference check, decided for monitored, finished traces: class 2
(two indistinguishable occurrences) or admitted, and nothing else. -/
theorem monitored_finished_trace_class {t : List JEvent}
    (mon : Monitored t) (fin : Finished t) :
    declare t = if hasDuplicate t then 2 else 0 := by
  simp [declare, every_trace_is_attributable t,
    monitored_finished_trace_is_ordered mon fin]

theorem monitored_finished_trace_is_declared {t : List JEvent}
    (mon : Monitored t) (fin : Finished t) (single : repeatsNothing t = true) :
    declare t = 0 := by
  rw [monitored_finished_trace_class mon fin,
    monitored_single_occurrences_are_distinct mon single]
  rfl

end QCore.TaskTraceJoinFailureMonitor
