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

import QCore.ObsReordering

/-! Cards CONF-NESTED-WORKERS-STD-IO and OBS-REORDERING-SPAWN-RECORD: the order
creations and joins give the lines inside one window.

`QCore.ObsReordering` orders a stream by windows, and a window boundary is a
point at which the *root* has no live child. A nested worker's creation and
join are not such points, and neither is a creation or join of the root while
another of its children lives: they order lines inside one window. This module
adds that order.

1. **A line's address.** Every task counts its own steps: each line it writes,
   each creation and each join. A line of task `t` at step `k` carries the point
   `[k, k]` on `t`'s count and, for every creator above it up to the root, the
   interval from the creation to the join of the child it descends from
   (`address`). Line `x` precedes line `y` when some shared creator closed `x`'s
   interval before it opened `y`'s (`precedes`, bound to
   `qcore_core::obs_reordering::precedes` by `nested_obs_reordering.vectors.json`).
2. **The address tells the truth.** Over every schedule that respects program
   order, creation and join (`Schedule`), `precedes` implies that the line was
   written earlier (`precedes_is_performed_order`), and a line at any depth
   lies between the creation and the join of every task above it
   (`line_lies_inside_every_ancestor`), so it never leaves its root window.
   The root logs a creation as a step after the creation itself, so that record
   is unordered against the new worker's lines
   (`creation_record_is_no_barrier`) and still precedes every line of a worker
   created later (`creation_record_precedes_later_workers`).
3. **The relation.** `Admits` is the v1 window comparison and, in addition, no
   inversion of `precedes`. It refines v1, equals v1 where nothing precedes
   anything, and never refuses a performed stream.

These are model statements. That the reference run records each step faithfully,
that the emitted C performs the writes, and that a C11 creation and join
synchronise are boundaries tested in Rust, not theorems here. Whether every
admitted order is reachable is not claimed either; Rust compares the two sets
on two programs. -/

namespace QCore.NestedObsReordering

open QCore.ObsReordering (Emitter windowEquiv proj)

/-! ## Addresses -/

/-- An interval on one creator's own step count. The root is creator 0. -/
structure Step where
  creator : Nat
  opens : Nat
  closes : Nat
  deriving DecidableEq, Repr

/-- `x` closed on some creator's count before `y` opened on the same count. -/
def precedes (x y : List Step) : Bool :=
  x.any fun a => y.any fun b => a.creator == b.creator && decide (a.closes < b.opens)

theorem precedes_iff (x y : List Step) :
    precedes x y = true ↔
      ∃ a ∈ x, ∃ b ∈ y, a.creator = b.creator ∧ a.closes < b.opens := by
  simp [precedes, List.any_eq_true]

/-- A record declared without an address neither precedes nor follows anything
by this rule: it is compared by window and emitter alone. -/
theorem empty_address_is_unordered (x : List Step) :
    precedes [] x = false ∧ precedes x [] = false := by
  simp [precedes]

/-- The decision-vector form: two addresses of at most two steps, a step that
opens at 0 being absent (steps are counted from 1). -/
def address2 (c₁ o₁ l₁ c₂ o₂ l₂ : Nat) : List Step :=
  [Step.mk c₁ o₁ l₁, Step.mk c₂ o₂ l₂].filter fun s => s.opens != 0

def precedes2 (xc₁ xo₁ xl₁ xc₂ xo₂ xl₂ yc₁ yo₁ yl₁ yc₂ yo₂ yl₂ : Nat) : Bool :=
  precedes (address2 xc₁ xo₁ xl₁ xc₂ xo₂ xl₂) (address2 yc₁ yo₁ yl₁ yc₂ yo₂ yl₂)

/-! ## Schedules, and the soundness of an address -/

/-- What a run records about its tasks: each task's creator, the creator's step
at which it was created and the one at which it was joined, and how many steps
each task performs. The root is task 0. -/
structure Forks where
  creator : Nat → Nat
  opens : Nat → Nat
  closes : Nat → Nat
  steps : Nat → Nat

/-- A performed order: a time for every step, respecting each task's program
order, creation (a child acts after the creation step) and join (it acts before
the join step). The last two are C11's `thrd_create` and `thrd_join`
synchronisation, taken as premises. -/
structure Schedule (f : Forks) where
  time : Nat → Nat → Nat
  program : ∀ t a b, a < b → b < f.steps t → time t a < time t b
  created : ∀ t k, t ≠ 0 → k < f.steps t → time (f.creator t) (f.opens t) < time t k
  joined : ∀ t k, t ≠ 0 → k < f.steps t → time t k < time (f.creator t) (f.closes t)
  opened : ∀ t, t ≠ 0 → f.opens t < f.closes t
  collected : ∀ t, t ≠ 0 → f.closes t < f.steps (f.creator t)

/-- `Below f t c`: `t` is `c` or was created, transitively, by `c`. -/
inductive Below (f : Forks) : Nat → Nat → Prop where
  | self (t : Nat) : Below f t t
  | up {t c : Nat} : t ≠ 0 → Below f (f.creator t) c → Below f t c

/-- **A line at any depth lies strictly between the creation and the join of
every task above it**, on that task's creator. With the root as the creator
this is the v1 window: a nested line never leaves it. -/
theorem line_lies_inside_every_ancestor {f : Forks} (s : Schedule f) {t c : Nat}
    (below : Below f t c) (notRoot : c ≠ 0) :
    ∀ k, k < f.steps t →
      s.time (f.creator c) (f.opens c) < s.time t k ∧
        s.time t k < s.time (f.creator c) (f.closes c) := by
  induction below with
  | self t => exact fun k hk => ⟨s.created t k notRoot hk, s.joined t k notRoot hk⟩
  | @up t c ht _ ih =>
    intro k hk
    have closed := s.collected t ht
    have opened := Nat.lt_trans (s.opened t ht) closed
    exact ⟨Nat.lt_trans (ih notRoot _ opened).1 (s.created t k ht hk),
      Nat.lt_trans (s.joined t k ht hk) (ih notRoot _ closed).2⟩

/-- The intervals above task `t`, up to the root. `fuel` bounds the walk; the
profile's depth limit is 4. -/
def above (f : Forks) : Nat → Nat → List Step
  | 0, _ => []
  | fuel + 1, t =>
    if t = 0 then []
    else ⟨f.creator t, f.opens t, f.closes t⟩ :: above f fuel (f.creator t)

/-- The address of task `t`'s step `k`. -/
def address (f : Forks) (fuel t k : Nat) : List Step :=
  ⟨t, k, k⟩ :: above f fuel t

theorem above_step {f : Forks} {fuel t : Nat} {a : Step} (mem : a ∈ above f fuel t) :
    ∃ c, c ≠ 0 ∧ Below f t c ∧ a = ⟨f.creator c, f.opens c, f.closes c⟩ := by
  induction fuel generalizing t with
  | zero => simp [above] at mem
  | succ n ih =>
    unfold above at mem
    split at mem
    · simp at mem
    · rename_i ht
      cases List.mem_cons.1 mem with
      | inl e => exact ⟨t, ht, .self t, e⟩
      | inr m =>
        obtain ⟨c, hc, below, e⟩ := ih m
        exact ⟨c, hc, .up ht below, e⟩

/-- Every step of an address bounds the line's time on that creator's count,
and names steps the creator performs. -/
theorem address_step_bounds {f : Forks} (s : Schedule f) {fuel t k : Nat} {a : Step}
    (hk : k < f.steps t) (mem : a ∈ address f fuel t k) :
    s.time a.creator a.opens ≤ s.time t k ∧ s.time t k ≤ s.time a.creator a.closes ∧
      a.opens < f.steps a.creator := by
  cases List.mem_cons.1 mem with
  | inl e => subst e; exact ⟨Nat.le_refl _, Nat.le_refl _, hk⟩
  | inr m =>
    obtain ⟨c, hc, below, e⟩ := above_step m
    subst e
    have inside := line_lies_inside_every_ancestor s below hc k hk
    exact ⟨Nat.le_of_lt inside.1, Nat.le_of_lt inside.2,
      Nat.lt_trans (s.opened c hc) (s.collected c hc)⟩

/-- **The derived order is the performed order.** If one line's address
precedes another's, every schedule writes the first line first. -/
theorem precedes_is_performed_order {f : Forks} (s : Schedule f) {fuel t k u l : Nat}
    (hk : k < f.steps t) (hl : l < f.steps u)
    (before : precedes (address f fuel t k) (address f fuel u l) = true) :
    s.time t k < s.time u l := by
  obtain ⟨a, ha, b, hb, same, gap⟩ := (precedes_iff _ _).1 before
  have x := address_step_bounds s hk ha
  have y := address_step_bounds s hl hb
  have middle := s.program a.creator a.closes b.opens gap (same ▸ y.2.2)
  have middle' : s.time a.creator a.closes < s.time b.creator b.opens := same ▸ middle
  exact Nat.lt_of_le_of_lt x.2.1 (Nat.lt_of_lt_of_le middle' y.1)

/-- **A creation record keeps its place against later workers.** The creator
performs `record` (the step that logs an earlier creation, say) before it
creates `c`; then every schedule performs it before every line of `c` and of
the tasks below `c`. So taking the record out of its own window loses no order
that is real. -/
theorem creation_record_precedes_later_workers {f : Forks} (s : Schedule f) {t c record : Nat}
    (notRoot : c ≠ 0) (below : Below f t c) (earlier : record < f.opens c) :
    ∀ k, k < f.steps t → s.time (f.creator c) record < s.time t k := fun k hk =>
  Nat.lt_trans
    (s.program _ _ _ earlier (Nat.lt_trans (s.opened c notRoot) (s.collected c notRoot)))
    (line_lies_inside_every_ancestor s below notRoot k hk).1

/-! ### The premises are satisfiable, and leave a real choice

The root creates task 1 at step 0, logs that creation at step 1 and joins at
step 2. Task 1 writes at step 0, creates task 257 at step 1, writes at step 2,
joins at step 3 and writes at step 4; task 257 writes once. -/

def sample : Forks where
  creator := fun t => if t = 257 then 1 else 0
  opens := fun t => if t = 257 then 1 else 0
  closes := fun t => if t = 257 then 3 else 2
  steps := fun t => if t = 0 then 3 else if t = 1 then 5 else if t = 257 then 1 else 0

/-- The root logs its creation at `log`, the nested child writes at `at_`, and
task 1 performs step `k` at `10 * k + 10`. -/
def sampleTime (log at_ t k : Nat) : Nat :=
  if t = 0 then (if k = 0 then 0 else if k = 1 then log else 200)
  else if t = 257 then at_ else 10 * k + 10

def sampleSchedule (log at_ : Nat) (logged : 0 < log ∧ log < 200) (inside : 20 < at_ ∧ at_ < 40) :
    Schedule sample where
  time := sampleTime log at_
  program := by
    intro t a b ab hb
    simp only [sample, sampleTime] at *
    split at hb
    · subst_vars
      simp only [ite_true]
      repeat' split
      all_goals omega
    · split at hb
      · simp_all
      · split at hb
        · omega
        · omega
  created := by
    intro t k ht hk
    simp only [sample, sampleTime] at *
    by_cases h1 : t = 1
    · subst h1; simp
    · by_cases h2 : t = 257
      · subst h2; simp; omega
      · simp [ht, h1, h2] at hk
  joined := by
    intro t k ht hk
    simp only [sample, sampleTime] at *
    by_cases h1 : t = 1
    · subst h1; simp at hk ⊢; omega
    · by_cases h2 : t = 257
      · subst h2; simp; omega
      · simp [ht, h1, h2] at hk
  opened := by
    intro t _
    simp only [sample]
    split <;> omega
  collected := by
    intro t _
    simp only [sample]
    by_cases h2 : t = 257
    · subst h2; simp
    · simp [h2]

/-- Both orders of the child's line and its creator's concurrent line are
performed by some schedule, so leaving that pair unordered is not caution: an
order there would refuse a real run. The lines before the creation and after
the join are ordered. -/
theorem concurrent_pair_is_left_open :
    (∃ s : Schedule sample, s.time 257 0 < s.time 1 2) ∧
      (∃ s : Schedule sample, s.time 1 2 < s.time 257 0) ∧
      precedes (address sample 4 257 0) (address sample 4 1 2) = false ∧
      precedes (address sample 4 1 2) (address sample 4 257 0) = false ∧
      precedes (address sample 4 1 0) (address sample 4 257 0) = true ∧
      precedes (address sample 4 257 0) (address sample 4 1 4) = true :=
  ⟨⟨sampleSchedule 5 25 (by decide) (by decide), by decide⟩,
    ⟨sampleSchedule 5 35 (by decide) (by decide), by decide⟩,
    by decide, by decide, by decide, by decide⟩

/-- **The record of a creation is no barrier.** The root logs it after the
creation, so some schedule writes the new worker's line first, a nested
worker's line included, and some schedule writes it last. The address orders
none of these pairs. A relation that put the record in a window of its own
refused the first two runs. -/
theorem creation_record_is_no_barrier :
    (∃ s : Schedule sample, s.time 1 0 < s.time 0 1 ∧ s.time 257 0 < s.time 0 1) ∧
      (∃ s : Schedule sample, s.time 0 1 < s.time 1 0 ∧ s.time 0 1 < s.time 257 0) ∧
      precedes (address sample 4 0 1) (address sample 4 1 0) = false ∧
      precedes (address sample 4 1 0) (address sample 4 0 1) = false ∧
      precedes (address sample 4 0 1) (address sample 4 257 0) = false ∧
      precedes (address sample 4 257 0) (address sample 4 0 1) = false :=
  ⟨⟨sampleSchedule 100 25 (by decide) (by decide), by decide⟩,
    ⟨sampleSchedule 5 25 (by decide) (by decide), by decide⟩,
    by decide, by decide, by decide, by decide⟩

/-! ## The relation on one window -/

/-- One line: its writer, its bytes and its address. -/
structure Line where
  emitter : Emitter
  text : Nat
  address : List Step
  deriving DecidableEq

/-- The v1 record: the address forgotten. -/
def Line.erase (r : Line) : QCore.ObsReordering.Record := (r.emitter, r.text)

/-- One emitter's own lines, in order. -/
def own (a : List Line) (e : Emitter) : List Line := a.filter fun r => r.emitter == e

/-- No line is written before one that precedes it. -/
def Ordered (a : List Line) : Prop :=
  a.Pairwise fun x y => precedes y.address x.address = false

/-- **The nested relation on one window**: as many lines, each emitter's own
lines in its own order (both are v1's conjuncts), and no inversion. -/
def Admits (a b : List Line) : Prop :=
  a.length = b.length ∧ (∀ e, own a e = own b e) ∧ Ordered b

theorem mem_own {a : List Line} {r : Line} : r ∈ own a r.emitter ↔ r ∈ a := by
  simp [own]

theorem mem_of_own {a b : List Line} (same : ∀ e, own a e = own b e) {r : Line}
    (mem : r ∈ b) : r ∈ a :=
  mem_own.1 (same r.emitter ▸ mem_own.2 mem)

theorem proj_erase (a : List Line) (e : Emitter) :
    proj (a.map Line.erase) e = (own a e).map Line.text := by
  induction a with
  | nil => rfl
  | cons r t ih =>
    by_cases h : r.emitter = e
    · rw [List.map_cons, QCore.ObsReordering.proj_cons_same (by simpa [Line.erase] using h), ih]
      simp [own, h, Line.erase]
    · rw [List.map_cons, QCore.ObsReordering.proj_cons_other (by simpa [Line.erase] using h), ih]
      simp [own, h]

/-- **The nested relation refines v1.** Whatever it admits, v1 admits, so v1's
soundness statements carry over unchanged. -/
theorem admits_refines_v1 {a b : List Line} (h : Admits a b) :
    windowEquiv (a.map Line.erase) (b.map Line.erase) :=
  ⟨by simpa using h.1, fun e => by rw [proj_erase, proj_erase, h.2.1 e]⟩

/-- **Where no line precedes another the relation is v1's own two checks.** -/
theorem unordered_window_is_v1 {a b : List Line}
    (flat : ∀ x ∈ a, ∀ y ∈ a, precedes x.address y.address = false) :
    Admits a b ↔ a.length = b.length ∧ ∀ e, own a e = own b e := by
  refine ⟨fun h => ⟨h.1, h.2.1⟩, fun h => ⟨h.1, h.2, ?_⟩⟩
  refine List.Pairwise.imp_of_mem (R := fun _ _ => True) ?_ (List.pairwise_of_forall fun _ _ => trivial)
  intro x y hx hy _
  exact flat y (mem_of_own h.2 hy) x (mem_of_own h.2 hx)

/-- **A line outside its window is caught.** A stream that writes `y` before a
line `x` that precedes it is refused, whatever else it carries. -/
theorem inversion_is_refused {a pre mid post : List Line} {x y : Line}
    (before : precedes x.address y.address = true) :
    ¬ Admits a (pre ++ y :: (mid ++ x :: post)) := by
  intro h
  have tail := (List.pairwise_append.1 h.2.2).2.1
  have first := (List.pairwise_cons.1 tail).1 x (by simp)
  rw [before] at first
  cases first

theorem admits_refl {a : List Line} (ordered : Ordered a) : Admits a a :=
  ⟨rfl, fun _ => rfl, ordered⟩

theorem admits_symm {a b : List Line} (ordered : Ordered a) (h : Admits a b) : Admits b a :=
  ⟨h.1.symm, fun e => (h.2.1 e).symm, ordered⟩

theorem admits_trans {a b c : List Line} (h₁ : Admits a b) (h₂ : Admits b c) : Admits a c :=
  ⟨h₁.1.trans h₂.1, fun e => (h₁.2.1 e).trans (h₂.2.1 e), h₂.2.2⟩

/-- **Two neighbours of distinct emitters commute exactly when neither
precedes the other**: here the admitting half; `inversion_is_refused` with an
empty `mid` is the other. -/
theorem unordered_neighbours_commute {a pre post : List Line} {x y : Line}
    (distinct : x.emitter ≠ y.emitter) (open_ : precedes x.address y.address = false)
    (h : Admits a (pre ++ x :: y :: post)) : Admits a (pre ++ y :: x :: post) := by
  refine ⟨by simpa using h.1, fun e => ?_, ?_⟩
  · rw [h.2.1 e]
    simp only [own, List.filter_append, List.filter_cons]
    by_cases hx : x.emitter = e
    · have hy : y.emitter ≠ e := fun hy => distinct (hx.trans hy.symm)
      simp [hx, hy]
    · simp [hx]
  · have whole := List.pairwise_append.1 h.2.2
    have hx := List.pairwise_cons.1 whole.2.1
    have hy := List.pairwise_cons.1 hx.2
    refine List.pairwise_append.2 ⟨whole.1, ?_, ?_⟩
    · refine List.pairwise_cons.2 ⟨?_, List.pairwise_cons.2 ⟨?_, hy.2⟩⟩
      · intro z hz
        cases List.mem_cons.1 hz with
        | inl e => subst e; exact open_
        | inr m => exact hy.1 z m
      · exact fun z hz => hx.1 z (List.mem_cons_of_mem _ hz)
    · intro z hz w hw
      refine whole.2.2 z hz w ?_
      simp only [List.mem_cons] at hw ⊢
      rcases hw with h | h | h
      · exact Or.inr (Or.inl h)
      · exact Or.inl h
      · exact Or.inr (Or.inr h)

/-- **A window whose lines are all ordered admits only itself**: the condition
under which the comparison is byte equality. -/
theorem fully_ordered_admits_only_itself :
    ∀ {a b : List Line},
      a.Pairwise (fun x y => x.emitter = y.emitter ∨ precedes x.address y.address = true) →
      Admits a b → a = b
  | [], b, _, h => (List.eq_nil_of_length_eq_zero h.1.symm).symm
  | x :: a, [], _, h => by simp [Admits] at h
  | x :: a, y :: b, total, h => by
    have headTotal := List.pairwise_cons.1 total
    have headOrder := List.pairwise_cons.1 h.2.2
    have same : x.emitter = y.emitter := by
      apply Classical.byContradiction
      intro distinct
      have xb : x ∈ b := by
        have m : x ∈ y :: b := mem_of_own (fun e => (h.2.1 e).symm) (List.mem_cons_self ..)
        cases List.mem_cons.1 m with
        | inl e => exact absurd (congrArg Line.emitter e) distinct
        | inr m => exact m
      have ya : y ∈ a := by
        have m : y ∈ x :: a := mem_of_own h.2.1 (List.mem_cons_self ..)
        cases List.mem_cons.1 m with
        | inl e => exact absurd (congrArg Line.emitter e).symm distinct
        | inr m => exact m
      have none := headOrder.1 x xb
      cases headTotal.1 y ya with
      | inl e => exact distinct e
      | inr p => rw [p] at none; cases none
    have heads := h.2.1 x.emitter
    simp only [own, List.filter_cons, same, beq_self_eq_true, ite_true] at heads
    have xy : x = y := (List.cons.inj heads).1
    subst xy
    have rest : a = b := by
      refine fully_ordered_admits_only_itself headTotal.2 ⟨by simpa using h.1, fun e => ?_, headOrder.2⟩
      have whole := h.2.1 e
      simp only [own, List.filter_cons] at whole ⊢
      by_cases hx : x.emitter = e
      · simpa [hx] using whole
      · simpa [hx] using whole
    rw [rest]

/-- **No performed stream is refused for its order.** Lines listed by the time
some schedule writes them, each with its derived address, are `Ordered`. -/
theorem performed_stream_is_ordered {f : Forks} (s : Schedule f) (fuel : Nat)
    (performed : List (Line × Nat × Nat))
    (real : ∀ r ∈ performed, r.2.2 < f.steps r.2.1 ∧ r.1.address = address f fuel r.2.1 r.2.2)
    (sorted : performed.Pairwise fun x y => s.time x.2.1 x.2.2 < s.time y.2.1 y.2.2) :
    Ordered (performed.map Prod.fst) := by
  refine List.pairwise_map.2 (List.Pairwise.imp_of_mem ?_ sorted)
  intro x y hx hy earlier
  cases inverted : precedes y.1.address x.1.address with
  | false => rfl
  | true =>
    rw [(real x hx).2, (real y hy).2] at inverted
    have later := precedes_is_performed_order s (real y hy).1 (real x hx).1 inverted
    exact absurd later (Nat.lt_asymm earlier)

/-! ## The decision procedure -/

/-- The Rust comparator's per-window loop: the length, each emitter's own
lines, then every pair. -/
def decideAdmits (a b : List Line) : Bool :=
  a.length == b.length &&
    (a.map Line.emitter ++ b.map Line.emitter).all (fun e => own a e == own b e) &&
    decide (b.Pairwise fun x y => precedes y.address x.address = false)

theorem own_eq_nil {a : List Line} {e : Emitter} (h : e ∉ a.map Line.emitter) :
    own a e = [] := by
  refine List.filter_eq_nil_iff.2 fun r hr => ?_
  simp only [beq_iff_eq]
  exact fun same => h (List.mem_map.2 ⟨r, hr, same⟩)

theorem decideAdmits_correct (a b : List Line) : decideAdmits a b = true ↔ Admits a b := by
  simp only [decideAdmits, Bool.and_eq_true, beq_iff_eq, List.all_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨⟨len, each⟩, ordered⟩
    refine ⟨len, fun e => ?_, ordered⟩
    by_cases hm : e ∈ a.map Line.emitter ++ b.map Line.emitter
    · exact each e hm
    · simp only [List.mem_append, not_or] at hm
      rw [own_eq_nil hm.1, own_eq_nil hm.2]
  · exact fun h => ⟨⟨h.1, fun e _ => h.2.1 e⟩, h.2.2⟩

end QCore.NestedObsReordering
