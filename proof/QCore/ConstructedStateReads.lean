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
# Per-row reads of a constructor's stated state (OP-STATE-FOLD-PER-ROW-READS)

The model of gateway rule 14e's run fold as that card amends it. A constructor
states members of its result; a body's analysis may read such a state at a
later call. The run's stores keep some members and not others, and the fold
demotes a row that read one they do not keep. Abstract rule theorems, not
extraction of the Rust analyzer
(`crates/qcore-c-gateway/src/legacy_held_states.rs`,
`contract_dependencies.rs`, `crates/qcore-audit/src/callback_member_fold.rs`).

* **What a record buys (`Work`).** A row's work is a decision that may ask for
  a state and go on with the answer; an answer that is a state is recorded.
  When the run keeps everything recorded, the work gives the same verdict with
  every state the run does not keep taken away
  (`a_kept_row_never_needed_an_open_state`), and a row that recorded nothing
  gives it whatever is kept (`a_row_reading_no_state_is_unaffected`). With the
  record of one read missing the first statement is false
  (`a_missing_record_is_a_false_safe`).
* **What a discriminant's read also needs (`covered`).** The values the row
  decided over hold every value the run's stores make of them
  (`a_covered_decision_stands`).
* **What the fold does (`demotes`).** It demotes exactly the rows that read a
  member the run does not keep, reads a missing list as every member of every
  constructor the row names. On the members kept or not, it demotes no row
  the fold before it kept (`the_per_row_fold_demotes_no_new_row`); a row it
  demotes beside those decided a discriminant over fewer values than the run
  makes.

That the Rust records every read is not proved here: it rests on the states
being private to one module whose reading methods record, and on the controls
and mutations of the card's report. The vectors
`crates/qcore-audit/tests/vectors/constructed_state_reads.vectors.json` bind
`demotes` and `valuesStand` to the Rust fold.
-/

namespace QCore.ConstructedStateReads

/-! ## The work of a row -/

/-- A row's work: a verdict, or a question for the state of a member and what
follows each answer (`none`: no state is held there). -/
inductive Work (K V R : Type) where
  | done (verdict : R)
  | ask (member : K) (next : Option V → Work K V R)

variable {K V R : Type}

/-- The verdict of the work and the members it read, over the held states. An
answer that is no state is not a read: the work goes on as it would with no
constructor. -/
def Work.run (held : K → Option V) : Work K V R → R × List K
  | .done r => (r, [])
  | .ask k next =>
    let rest := (next (held k)).run held
    (rest.1, if (held k).isSome then k :: rest.2 else rest.2)

/-- The held states with those the run does not keep taken away. -/
def only (kept : K → Bool) (held : K → Option V) : K → Option V :=
  fun k => if kept k then held k else none

/-- **The record is enough.** When the run keeps every member the work read,
the verdict is the one the work gives with no unkept state at all. -/
theorem a_kept_row_never_needed_an_open_state (kept : K → Bool) (held : K → Option V)
    (w : Work K V R) (h : ∀ k ∈ (w.run held).2, kept k = true) :
    (w.run (only kept held)).1 = (w.run held).1 := by
  induction w with
  | done r => rfl
  | ask k next ih =>
    have same : only kept held k = held k := by
      cases hk : held k with
      | none => simp [only, hk]
      | some v =>
        have : kept k = true := h k (by simp [Work.run, hk])
        simp [only, this, hk]
    have rest : ∀ j ∈ ((next (held k)).run held).2, kept j = true := by
      intro j hj
      apply h j
      simp only [Work.run]
      split
      · exact List.mem_cons_of_mem _ hj
      · exact hj
    simp only [Work.run, same]
    exact ih (held k) rest

/-- **A row that reads no state is unaffected by any member's stability.** -/
theorem a_row_reading_no_state_is_unaffected (kept : K → Bool) (held : K → Option V)
    (w : Work K V R) (h : (w.run held).2 = []) :
    (w.run (only kept held)).1 = (w.run held).1 :=
  a_kept_row_never_needed_an_open_state kept held w (by simp [h])

/-- A helper's work followed by its caller's. -/
def Work.andThen {S : Type} : Work K V R → (R → Work K V S) → Work K V S
  | .done r, f => f r
  | .ask k next, f => .ask k fun answer => (next answer).andThen f

/-- A caller's record holds every read of the helper whose result it uses. -/
theorem a_helpers_read_is_its_callers {S : Type} (held : K → Option V) (w : Work K V R)
    (f : R → Work K V S) (k : K) (h : k ∈ (w.run held).2) :
    k ∈ ((w.andThen f).run held).2 := by
  induction w with
  | done r => simp [Work.run] at h
  | ask j next ih =>
    simp only [Work.andThen, Work.run] at h ⊢
    split at h
    · rename_i some_held
      rw [ite_eq_left some_held]
      cases h with
      | head => exact List.mem_cons_self
      | tail _ tail => exact List.mem_cons_of_mem _ (ih _ tail)
    · rename_i no_held
      rw [ite_eq_right no_held]
      exact ih _ h

/-- The work that is `Safe` only on a held state. -/
def restsOn : Work Unit Unit Bool := .ask () fun answer => .done answer.isSome

/-- **A missing record is a false `Safe`.** The work reads the state and is
`Safe`; without the state it is not. A record that left the read out would
satisfy the premise of `a_kept_row_never_needed_an_open_state` with nothing
kept, and its conclusion fails. -/
theorem a_missing_record_is_a_false_safe :
    (restsOn.run fun _ => some ()).1 = true ∧
      (restsOn.run (only (fun _ => false) fun _ => some ())).1 = false ∧
      (restsOn.run fun _ => some ()).2 = [()] := by
  refine ⟨rfl, rfl, rfl⟩

/-! ## The fold -/

/-- One recorded read: a member a declaration states, or every one. -/
inductive Read (D M : Type) where
  | member (declaration : D) (member : M)
  | every (declaration : D)

/-- A row as the fold reads it: the constructors it names, and its reads
(`none`: no list, an older report or work that left no record). -/
structure Row (D M : Type) where
  names : List D
  reads : Option (List (Read D M))

variable {D M : Type}

/-- The members the run must keep for the row. -/
def needed (stated : D → List M) (row : Row D M) : List M :=
  match row.reads with
  | none => row.names.flatMap stated
  | some reads => reads.flatMap fun
    | .member _ m => [m]
    | .every d => stated d

/-- Whether the fold demotes the row. -/
def demotes (stated : D → List M) (kept : M → Bool) (row : Row D M) : Bool :=
  (needed stated row).any fun m => !kept m

/-- The fold before the card: every member of every constructor named. -/
def demotedBefore (stated : D → List M) (kept : M → Bool) (names : List D) : Bool :=
  (names.flatMap stated).any fun m => !kept m

/-- A row that recorded no read is never demoted, whatever the run keeps. -/
theorem a_row_with_no_read_is_never_demoted (stated : D → List M) (kept : M → Bool)
    (names : List D) : demotes stated kept ⟨names, some []⟩ = false := rfl

/-- The stability of a member the row did not read changes nothing. -/
theorem an_unread_member_changes_nothing (stated : D → List M) (kept kept' : M → Bool)
    (row : Row D M) (h : ∀ m ∈ needed stated row, kept m = kept' m) :
    demotes stated kept row = demotes stated kept' row := by
  unfold demotes
  rw [Bool.eq_iff_iff, List.any_eq_true, List.any_eq_true]
  constructor
  · rintro ⟨m, hm, open_⟩
    exact ⟨m, hm, by rw [← h m hm]; exact open_⟩
  · rintro ⟨m, hm, open_⟩
    exact ⟨m, hm, by rw [h m hm]; exact open_⟩

/-- A row that read a member the run does not keep is demoted. -/
theorem a_read_of_an_open_member_demotes (stated : D → List M) (kept : M → Bool)
    (names : List D) (reads : List (Read D M)) (d : D) (m : M)
    (read : Read.member d m ∈ reads) (open_ : kept m = false) :
    demotes stated kept ⟨names, some reads⟩ = true := by
  refine List.any_eq_true.mpr ⟨m, List.mem_flatMap.mpr ⟨_, read, ?_⟩, by simp [open_]⟩
  exact List.mem_singleton.mpr rfl

/-- A read of every member is demoted by any open one. -/
theorem a_read_of_every_member_demotes (stated : D → List M) (kept : M → Bool)
    (names : List D) (reads : List (Read D M)) (d : D) (m : M)
    (read : Read.every d ∈ reads) (states : m ∈ stated d) (open_ : kept m = false) :
    demotes stated kept ⟨names, some reads⟩ = true :=
  List.any_eq_true.mpr ⟨m, List.mem_flatMap.mpr ⟨_, read, states⟩, by simp [open_]⟩

/-- **A missing list reads everything**: the fold is then the one before. -/
theorem an_unrecorded_row_reads_every_state (stated : D → List M) (kept : M → Bool)
    (names : List D) :
    demotes stated kept ⟨names, none⟩ = demotedBefore stated kept names := rfl

/-- What a read asks is stated by a constructor the row names. -/
def Read.within (stated : D → List M) (names : List D) : Read D M → Prop
  | .member d m => d ∈ names ∧ m ∈ stated d
  | .every d => d ∈ names

/-- Recording reads demotes no row the fold before it kept. -/
theorem the_per_row_fold_demotes_no_new_row (stated : D → List M) (kept : M → Bool)
    (names : List D) (reads : List (Read D M))
    (h : ∀ read ∈ reads, read.within stated names)
    (before : demotedBefore stated kept names = false) :
    demotes stated kept ⟨names, some reads⟩ = false := by
  rw [demotedBefore, List.any_eq_false] at before
  rw [demotes, List.any_eq_false]
  intro m hm
  obtain ⟨read, hr, hm⟩ := List.mem_flatMap.mp hm
  have w := h read hr
  cases read with
  | member d m' =>
    have : m = m' := List.mem_singleton.mp hm
    subst this
    exact before m (List.mem_flatMap.mpr ⟨d, w.1, w.2⟩)
  | every d => exact before m (List.mem_flatMap.mpr ⟨d, w, hm⟩)

/-! ## A discriminant's values

A unit closes a decided discriminant under the flag-ors and rewrites it sees
itself, and decides over those values. Another unit's store can take the value
elsewhere, so the member being kept is not enough. -/

/-- A store the run makes: the value it leaves where a value was. -/
abbrev Step := Nat → Option Nat

/-- The values the run's stores make of one. -/
inductive Reach (steps : List Step) : Nat → Nat → Prop where
  | here (v : Nat) : Reach steps v v
  | step {v w x : Nat} (s : Step) (mem : s ∈ steps) (before : Reach steps v w)
      (makes : s w = some x) : Reach steps v x

/-- Every run value reads (under the reader's mask) as a decided one. -/
def covered (read : Nat → Nat) (decided run : List Nat) : Bool :=
  run.all fun w => (decided.map read).contains (read w)

/-- **A decision over the run's values stands.** What holds of every decided
value, as the reader reads it, holds of every value the run's stores can make
of one, when the run's values are covered. -/
theorem a_covered_decision_stands (read : Nat → Nat) (steps : List Step)
    (decided run : List Nat) (P : Nat → Prop)
    (all : ∀ v ∈ decided, ∀ w, Reach steps v w → w ∈ run)
    (cover : covered read decided run = true)
    (holds : ∀ v ∈ decided, P (read v)) (v w : Nat) (hv : v ∈ decided)
    (reach : Reach steps v w) : P (read w) := by
  have h := List.all_eq_true.mp cover w (all v hv w reach)
  obtain ⟨u, hu, same⟩ := List.mem_map.mp (List.contains_iff_mem.mp h)
  rw [← same]
  exact holds u hu

/-- Another unit's rewrite makes a decision over the unit's own values false:
`1` is decided, the run makes `4` of it. -/
theorem an_uncovered_rewrite_breaks_the_decision :
    ∃ steps : List Step, Reach steps 1 4 ∧ covered id [1] [1, 4] = false :=
  ⟨[fun _ => some 4],
    .step _ List.mem_cons_self (.here 1) rfl, by decide⟩

/-! ## The shared vectors -/

/-- The two members of the vectors' constructor, and one it does not state. -/
inductive Member where
  | callback
  | discriminant
  | unstated
  deriving DecidableEq

/-- What a row's list says. -/
inductive Record where
  | missing
  | unreadable
  | nothing
  | callback
  | discriminant
  | both
  | every
  | unstated
  deriving DecidableEq

/-- The list as the fold reads it: an entry that does not read makes the whole
list missing. -/
def Record.reads : Record → Option (List (Read Unit Member))
  | .missing | .unreadable => none
  | .nothing => some []
  | .callback => some [.member () .callback]
  | .discriminant => some [.member () .discriminant]
  | .both => some [.member () .callback, .member () .discriminant]
  | .every => some [.every ()]
  | .unstated => some [.member () .unstated]

/-- The fold's decision over the vectors' constructor. A member no
constructor states is never kept. -/
def vectorDemotes (record : Record) (named callbackKept discriminantKept : Bool) : Bool :=
  demotes (fun _ => [Member.callback, Member.discriminant])
    (fun
      | .callback => callbackKept
      | .discriminant => discriminantKept
      | .unstated => false)
    ⟨if named then [()] else [], record.reads⟩

/-- What a row recorded of the discriminant it read. -/
inductive Values where
  | asConstructed
  | unrecorded
  | one
  | two
  | flagged
  deriving DecidableEq

/-- The run's flag-ors and rewrites. -/
inductive Stores where
  | nothing
  | maskedFlag
  | plainFlag
  | inside
  | outside
  | elsewhere
  | twice
  | underMask
  deriving DecidableEq

/-- The bit the vectors' reader clears. -/
def clear (v : Nat) : Nat := v - (v &&& 256)

def rewrites (of to : Nat) : Step := fun v => if v = of then some to else none

def Stores.steps : Stores → List Step
  | .nothing => []
  | .maskedFlag => [fun v => some (v ||| 256)]
  | .plainFlag => [fun v => some (v ||| 4)]
  | .inside => [rewrites 1 2]
  | .outside => [rewrites 1 4]
  | .elsewhere => [rewrites 9 4]
  | .twice => [rewrites 1 9, rewrites 9 4]
  | .underMask => [fun v => if clear v = 1 then some 4 else none]

/-- The values after at most `n` rounds of the run's stores. -/
def close (steps : List Step) : Nat → List Nat → List Nat
  | 0, vs => vs
  | n + 1, vs => close steps n (vs ++ vs.flatMap fun v => steps.filterMap fun s => s v)

/-- Whether the row's reading of a kept discriminant stands. -/
def valuesStand (values : Values) (stores : Stores) : Bool :=
  let over (vs : List Nat) := covered clear vs (close stores.steps 3 vs)
  match values with
  | .asConstructed => true
  | .unrecorded => stores.steps.isEmpty
  | .one => over [1]
  | .two => over [1, 2]
  | .flagged => over [257]

end QCore.ConstructedStateReads
