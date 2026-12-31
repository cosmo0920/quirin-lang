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
# A list-length bound under a declared list-finiteness premise
(card W45-FB-LIST-FINITENESS-PREMISE)

The abstract rule implemented by `crates/qcore-c-gateway/src/list_length_bound.rs`,
gateway rule 48. Beside the resource verdict, the rule records, for an
intrusive-list traversal `for (C = H->next; C != H; C = C->next)` (or its
`_safe` form) over a head a list-finiteness premise declares, the bound "at
most `|H|` iterations", where the loop's frame (its body and every function it
can call) is read in the unit and writes no list link. It moves no verdict and
states no progress property.

## The model

The links are a successor function `next : α → α`; `links j` are the links
the `j`-th test sees (`links 0` at loop entry). The cursor starts at
`links 0 h` and, after the `j`-th body, steps to `links (j+1)` of itself; the
safe form saves the successor before the body and steps to it. A run of `m`
iterations is one whose first `m` tests hold (`cursor ≠ h`).

**The declared premise** is `WellFormed (links 0) h n`: following the links
from the head meets it again first after `n + 1` steps — a list of `n` nodes,
finite and well formed. **The frame check** establishes that no body writes a
link: `links (j+1) = links j` (stated, not proved, from the syntactic check
and the premises rule 48 names).

## What is proved

* **A frame that writes no link fixes the links** (`a_link_preserving_frame_fixes_the_links`),
  and the cursor is then the `j+1`-th step of the walk from the head
  (`cursor_is_the_walk`); the safe form's cursor is the plain one
  (`safe_cursor_is_the_plain_cursor`).
* **The bound.** Every run has at most `n` iterations (`run_length_bounded`,
  for the safe form too: `safe_run_length_bounded`); the loop meets the head
  after exactly `n` iterations (`the_loop_exits_after_the_length`,
  `the_full_run_has_the_length`); a prefix of a run is a run
  (`a_prefix_of_a_run_is_a_run`), so an early exit only shortens it.
* **The measure** `n - j` is positive while the test holds
  (`measure_positive_while_running`) and decreases by one per iteration
  (`measure_decreases_by_one`).
* **Each premise is necessary.** A body that appends a node per iteration keeps
  every links state finite and well formed and still never meets the head
  (`an_inserting_body_never_exits`, `every_inserted_state_is_well_formed`); a
  list that is not well formed, a cycle that misses the head, never exits
  (`an_ill_formed_list_never_exits`).
* **The decision** mirrors the Rust rule's precedence; an admitted shape meets
  every gate (`an_admitted_shape_meets_the_premises`), each refusal shape is
  refused, and `decideVectors` equals the Rust `LIST_DECIDE_VECTORS`
  (`decide_vectors_hold`).
* **No verdict moves** (`recording_a_fact_keeps_the_verdict`,
  `recording_facts_keeps_the_verdict`).
-/

namespace QCore.ListLengthBound

/-! ## Walks and well-formed lists -/

/-- Following `next` `k` times from `x`. -/
def walk {α : Type} (next : α → α) (x : α) : Nat → α
  | 0 => x
  | k + 1 => next (walk next x k)

/-- The declared premise: following the links from the head `h` meets it
again first after `n + 1` steps, so the list holds `n` nodes. -/
def WellFormed {α : Type} (next : α → α) (h : α) (n : Nat) : Prop :=
  walk next h (n + 1) = h ∧ ∀ k, 1 ≤ k → k ≤ n → walk next h k ≠ h

/-! ## The loop -/

/-- The plain traversal's cursor at the `j`-th test. -/
def cursor {α : Type} (links : Nat → α → α) (h : α) : Nat → α
  | 0 => links 0 h
  | j + 1 => links (j + 1) (cursor links h j)

/-- The safe traversal's cursor and saved successor at the `j`-th test: the
successor is read before the body, and the cursor steps to it. -/
def safePair {α : Type} (links : Nat → α → α) (h : α) : Nat → α × α
  | 0 => (links 0 h, links 0 (links 0 h))
  | j + 1 =>
    let saved := (safePair links h j).2
    (saved, links (j + 1) saved)

/-- `m` iterations ran: the first `m` tests held. -/
def Run {α : Type} (c : Nat → α) (h : α) (m : Nat) : Prop :=
  ∀ j, j < m → c j ≠ h

/-- The frame writes no link: every body leaves the links as it found them. -/
def FrameKeepsLinks {α : Type} (links : Nat → α → α) : Prop :=
  ∀ j, links (j + 1) = links j

theorem a_link_preserving_frame_fixes_the_links {α : Type} (links : Nat → α → α)
    (hf : FrameKeepsLinks links) : ∀ j, links j = links 0 := by
  intro j
  induction j with
  | zero => rfl
  | succ k ih => rw [hf k, ih]

theorem cursor_is_the_walk {α : Type} (links : Nat → α → α) (h : α)
    (hf : FrameKeepsLinks links) : ∀ j, cursor links h j = walk (links 0) h (j + 1) := by
  have fixed := a_link_preserving_frame_fixes_the_links links hf
  intro j
  induction j with
  | zero => simp [cursor, walk]
  | succ k ih =>
    simp only [cursor]
    rw [ih, fixed (k + 1)]
    rfl

theorem safe_cursor_is_the_plain_cursor {α : Type} (links : Nat → α → α) (h : α)
    (hf : FrameKeepsLinks links) :
    ∀ j, (safePair links h j).1 = cursor links h j ∧
      (safePair links h j).2 = links 0 (cursor links h j) := by
  have fixed := a_link_preserving_frame_fixes_the_links links hf
  intro j
  induction j with
  | zero => simp [safePair, cursor]
  | succ k ih =>
    obtain ⟨_, h2⟩ := ih
    simp only [safePair, cursor]
    rw [h2, fixed (k + 1)]
    exact ⟨rfl, rfl⟩

theorem a_prefix_of_a_run_is_a_run {α : Type} (c : Nat → α) (h : α) (m k : Nat)
    (hr : Run c h m) (hk : k ≤ m) : Run c h k :=
  fun j hj => hr j (Nat.lt_of_lt_of_le hj hk)

theorem the_loop_exits_after_the_length {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links) :
    cursor links h n = h := by
  rw [cursor_is_the_walk links h hf n]
  exact hw.1

theorem the_full_run_has_the_length {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links) :
    Run (cursor links h) h n := by
  intro j hj
  rw [cursor_is_the_walk links h hf j]
  exact hw.2 (j + 1) (Nat.succ_le_succ (Nat.zero_le j)) hj

theorem run_length_bounded {α : Type} (links : Nat → α → α) (h : α) (n m : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links)
    (hr : Run (cursor links h) h m) : m ≤ n := by
  apply Nat.le_of_not_lt
  intro hlt
  exact hr n hlt (the_loop_exits_after_the_length links h n hw hf)

theorem safe_run_length_bounded {α : Type} (links : Nat → α → α) (h : α) (n m : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links)
    (hr : Run (fun j => (safePair links h j).1) h m) : m ≤ n := by
  apply run_length_bounded links h n m hw hf
  intro j hj
  have : (safePair links h j).1 ≠ h := hr j hj
  rw [(safe_cursor_is_the_plain_cursor links h hf j).1] at this
  exact this

/-! ## The measure -/

/-- The measure after `j` iterations. -/
def measure (n j : Nat) : Nat := n - j

theorem measure_positive_while_running {α : Type} (links : Nat → α → α) (h : α) (n j : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links)
    (hr : Run (cursor links h) h (j + 1)) : 0 < measure n j := by
  have := run_length_bounded links h n (j + 1) hw hf hr
  simp [measure]
  omega

theorem measure_decreases_by_one {α : Type} (links : Nat → α → α) (h : α) (n j : Nat)
    (hw : WellFormed (links 0) h n) (hf : FrameKeepsLinks links)
    (hr : Run (cursor links h) h (j + 1)) : measure n (j + 1) + 1 = measure n j := by
  have := run_length_bounded links h n (j + 1) hw hf hr
  simp [measure]
  omega

/-! ## Each premise is necessary -/

/-- A body that appends one node per iteration: before the `j`-th test the
list is `0 → 1 → … → j+1 → 0`, head `0`. -/
def appending (j : Nat) (k : Nat) : Nat := if k < j + 1 then k + 1 else 0

theorem appending_cursor : ∀ j, cursor appending 0 j = j + 1 := by
  intro j
  induction j with
  | zero => simp [cursor, appending]
  | succ k ih =>
    simp only [cursor]
    rw [ih]
    simp [appending]

theorem walk_appending (j : Nat) : ∀ k, k ≤ j + 1 → walk (appending j) 0 k = k := by
  intro k
  induction k with
  | zero => intro _; rfl
  | succ i ih =>
    intro hk
    simp only [walk]
    rw [ih (by omega)]
    simp [appending]
    omega

theorem every_inserted_state_is_well_formed (j : Nat) :
    WellFormed (appending j) 0 (j + 1) := by
  constructor
  · show appending j (walk (appending j) 0 (j + 1)) = 0
    rw [walk_appending j (j + 1) (Nat.le_refl _)]
    simp [appending]
  · intro k hk hkn
    rw [walk_appending j k hkn]
    omega

theorem an_inserting_body_never_exits : ∀ m, Run (cursor appending 0) 0 m := by
  intro m j _
  rw [appending_cursor j]
  omega

/-- A cycle that misses the head: `0 → 1 → 1 → …`. -/
def missesTheHead (_ _ : Nat) : Nat := 1

theorem an_ill_formed_list_never_exits : ∀ m, Run (cursor missesTheHead 0) 0 m := by
  intro m j _
  have : ∀ i, cursor missesTheHead 0 i = 1 := by
    intro i
    induction i with
    | zero => simp [cursor, missesTheHead]
    | succ k ih => simp only [cursor]; rw [ih]; simp [missesTheHead]
  rw [this j]
  omega

theorem the_ill_formed_list_has_no_length (n : Nat) : ¬ WellFormed (missesTheHead 0) 0 n := by
  intro hw
  have : ∀ i, 1 ≤ i → walk (missesTheHead 0) 0 i = 1 := by
    intro i hi
    induction i with
    | zero => omega
    | succ k ih =>
      simp only [walk]
      simp [missesTheHead]
  have := hw.1
  rw [‹∀ i, 1 ≤ i → walk (missesTheHead 0) 0 i = 1› (n + 1) (by omega)] at this
  omega

/-! ## The decision -/

inductive ListRefusal where
  | notAListTraversal
  | cursorWritten
  | headNotMember
  | headRootNotStable
  | premiseNotDeclared
  | opaqueControl
  | labelInLoop
  | frameWritesLinks
  | frameWritesHead
  | frameIndirectCall
  | frameCalleeUndefined
  deriving DecidableEq, Repr

def ListRefusal.code : ListRefusal → String
  | .notAListTraversal => "not-a-list-traversal"
  | .cursorWritten => "cursor-written"
  | .headNotMember => "head-not-member"
  | .headRootNotStable => "head-root-not-stable"
  | .premiseNotDeclared => "premise-not-declared"
  | .opaqueControl => "opaque-control"
  | .labelInLoop => "label-in-loop"
  | .frameWritesLinks => "frame-writes-links"
  | .frameWritesHead => "frame-writes-head"
  | .frameIndirectCall => "frame-indirect-call"
  | .frameCalleeUndefined => "frame-callee-undefined"

/-- The loop, abstracted to what the decision reads; the Rust `ListShape`,
field for field. -/
structure ListShape where
  listTraversal : Bool
  cursorStable : Bool
  headMember : Bool
  headRootStable : Bool
  premiseDeclared : Bool
  opaqueControl : Bool
  labelInLoop : Bool
  frameWritesLinks : Bool
  frameWritesHead : Bool
  frameIndirectCall : Bool
  frameCalleeUndefined : Bool
  deriving DecidableEq, Repr

/-- The first failing gate, in the Rust precedence. -/
def decide (s : ListShape) : Option ListRefusal :=
  if !s.listTraversal then some .notAListTraversal
  else if !s.cursorStable then some .cursorWritten
  else if !s.headMember then some .headNotMember
  else if !s.headRootStable then some .headRootNotStable
  else if !s.premiseDeclared then some .premiseNotDeclared
  else if s.opaqueControl then some .opaqueControl
  else if s.labelInLoop then some .labelInLoop
  else if s.frameWritesLinks then some .frameWritesLinks
  else if s.frameWritesHead then some .frameWritesHead
  else if s.frameIndirectCall then some .frameIndirectCall
  else if s.frameCalleeUndefined then some .frameCalleeUndefined
  else none

theorem an_admitted_shape_meets_the_premises (s : ListShape) (h : decide s = none) :
    s.listTraversal = true ∧ s.cursorStable = true ∧ s.headMember = true ∧
      s.headRootStable = true ∧ s.premiseDeclared = true ∧ s.opaqueControl = false ∧
      s.labelInLoop = false ∧ s.frameWritesLinks = false ∧ s.frameWritesHead = false ∧
      s.frameIndirectCall = false ∧ s.frameCalleeUndefined = false := by
  unfold decide at h
  repeat (split at h <;> first | contradiction | skip)
  simp_all

theorem an_undeclared_head_is_refused (s : ListShape) (ht : s.listTraversal = true)
    (hc : s.cursorStable = true) (hm : s.headMember = true) (hr : s.headRootStable = true)
    (hp : s.premiseDeclared = false) : decide s = some .premiseNotDeclared := by
  simp [decide, ht, hc, hm, hr, hp]

theorem a_frame_writing_links_is_refused (s : ListShape) (h : s.frameWritesLinks = true) :
    decide s ≠ none := by
  intro hn
  have := (an_admitted_shape_meets_the_premises s hn).2.2.2.2.2.2.2.1
  rw [h] at this
  contradiction

theorem a_frame_writing_head_is_refused (s : ListShape) (h : s.frameWritesHead = true) :
    decide s ≠ none := by
  intro hn
  have := (an_admitted_shape_meets_the_premises s hn).2.2.2.2.2.2.2.2.1
  rw [h] at this
  contradiction

theorem an_undefined_callee_is_refused (s : ListShape) (h : s.frameCalleeUndefined = true) :
    decide s ≠ none := by
  intro hn
  have := (an_admitted_shape_meets_the_premises s hn).2.2.2.2.2.2.2.2.2.2
  rw [h] at this
  contradiction

theorem a_non_traversal_is_refused (s : ListShape) (h : s.listTraversal = false) :
    decide s = some .notAListTraversal := by
  simp [decide, h]

/-! ## No verdict moves -/

/-- The four published verdicts; `accused` is `Unsafe` (a Lean keyword). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | accused
  deriving DecidableEq, Repr

/-- A function's published row: its custody verdict and the list facts
recorded beside it. -/
structure Row where
  verdict : Verdict
  facts : List (Option ListRefusal)

def record (r : Row) (fact : Option ListRefusal) : Row :=
  { r with facts := r.facts ++ [fact] }

theorem recording_a_fact_keeps_the_verdict (r : Row) (fact : Option ListRefusal) :
    (record r fact).verdict = r.verdict := by
  simp [record]

theorem recording_facts_keeps_the_verdict (r : Row) (facts : List (Option ListRefusal)) :
    (facts.foldl record r).verdict = r.verdict := by
  induction facts generalizing r with
  | nil => simp
  | cons f rest ih =>
    simp only [List.foldl]
    rw [ih]
    exact recording_a_fact_keeps_the_verdict r f

/-! ## Shared vectors -/

def shapeOf : List Bool → ListShape
  | [a, b, c, d, e, f, g, i, w, j, k] => ⟨a, b, c, d, e, f, g, i, w, j, k⟩
  | _ => ⟨false, false, false, false, false, false, false, false, false, false, false⟩

def outcomeCode : Option ListRefusal → String
  | none => "admitted"
  | some r => r.code

/-- Identical to the Rust `LIST_DECIDE_VECTORS`. -/
def decideVectors : List (List Bool × String) := [
  ([true, true, true, true, true, false, false, false, false, false, false], "admitted"),
  ([false, false, false, false, false, false, false, false, false, false, false], "not-a-list-traversal"),
  ([true, false, true, true, true, false, false, false, false, false, false], "cursor-written"),
  ([true, true, false, false, false, false, false, false, false, false, false], "head-not-member"),
  ([true, true, true, false, true, false, false, false, false, false, false], "head-root-not-stable"),
  ([true, true, true, true, false, false, false, false, false, false, false], "premise-not-declared"),
  ([true, true, true, true, true, true, false, false, false, false, false], "opaque-control"),
  ([true, true, true, true, true, false, true, false, false, false, false], "label-in-loop"),
  ([true, true, true, true, true, false, false, true, false, false, true], "frame-writes-links"),
  ([true, true, true, true, true, false, false, false, true, false, true], "frame-writes-head"),
  ([true, true, true, true, true, false, false, false, false, true, true], "frame-indirect-call"),
  ([true, true, true, true, true, false, false, false, false, false, true], "frame-callee-undefined")
]

theorem decide_vectors_hold :
    decideVectors.all (fun (g, code) => outcomeCode (decide (shapeOf g)) == code) = true := by
  decide

/-! ## Card W45-FB-LIST-UNLINK-CURRENT-FRAME: unlinking the current node in a safe traversal -/

theorem walk_add {α : Type} (next : α → α) (x : α) (a b : Nat) :
    walk next x (a + b) = walk next (walk next x a) b := by
  induction b with
  | zero => rfl
  | succ k ih =>
    show next (walk next x (a + k)) = next (walk next (walk next x a) k)
    rw [ih]

/-- In a well-formed list of length `n`, the head (`k = 0`) and the `n` nodes
(`1 ≤ k ≤ n`) are pairwise distinct. -/
theorem walk_nodes_distinct {α : Type} (next : α → α) (h : α) (n i k : Nat)
    (hw : WellFormed next h n) (hi : i ≤ n) (hk : k ≤ n) (hne : i ≠ k) :
    walk next h i ≠ walk next h k := by
  intro heq
  rcases Nat.lt_or_gt_of_ne hne with hlt | hgt
  · cases i with
    | zero =>
      exact hw.2 k (by omega) hk heq.symm
    | succ i' =>
      have h1 : walk next h ((i' + 1) + (n + 1 - k)) = walk next h (k + (n + 1 - k)) := by
        rw [walk_add next h (i' + 1) (n + 1 - k), walk_add next h k (n + 1 - k), heq]
      have hk_eq : k + (n + 1 - k) = n + 1 := by omega
      rw [hk_eq, hw.1] at h1
      exact hw.2 ((i' + 1) + (n + 1 - k)) (by omega) (by omega) h1
  · cases k with
    | zero =>
      exact hw.2 i (by omega) hi heq
    | succ k' =>
      have h1 : walk next h ((k' + 1) + (n + 1 - i)) = walk next h (i + (n + 1 - i)) := by
        rw [walk_add next h (k' + 1) (n + 1 - i), walk_add next h i (n + 1 - i), heq.symm]
      have hi_eq : i + (n + 1 - i) = n + 1 := by omega
      rw [hi_eq, hw.1] at h1
      exact hw.2 ((k' + 1) + (n + 1 - i)) (by omega) (by omega) h1

/-- Suffix preservation: at iteration `j < n`, the body leaves the `next` link
of every node in the remaining suffix `walk (links 0) h k` (`j + 2 ≤ k ≤ n`)
unchanged. -/
def FrameUnlinksAtMostCurrent {α : Type} (links : Nat → α → α) (h : α) (n : Nat) : Prop :=
  ∀ j, j < n → ∀ k, j + 2 ≤ k → k ≤ n →
    links (j + 1) (walk (links 0) h k) = links j (walk (links 0) h k)

/-- Concrete single-node unlink of the current cursor `walk (links 0) h (j + 1)`:
only the current node and some already-visited predecessor `walk (links 0) h i`
(`i ≤ j`, including the head `i = 0`) have their `next` link written; every
other node keeps its `next` link. -/
def ConcreteUnlinkAtMostCurrent {α : Type} (links : Nat → α → α) (h : α) (n : Nat) : Prop :=
  ∀ j, j < n →
    ∃ i, i ≤ j ∧
      ∀ x, x ≠ walk (links 0) h (j + 1) → x ≠ walk (links 0) h i →
        links (j + 1) x = links j x

theorem concrete_unlink_preserves_suffix {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hw : WellFormed (links 0) h n) (hc : ConcreteUnlinkAtMostCurrent links h n) :
    FrameUnlinksAtMostCurrent links h n := by
  intro j hj k hjk hkn
  obtain ⟨i, hij, hstep⟩ := hc j hj
  have hne1 : walk (links 0) h k ≠ walk (links 0) h (j + 1) :=
    walk_nodes_distinct (links 0) h n k (j + 1) hw hkn (by omega) (by omega)
  have hne2 : walk (links 0) h k ≠ walk (links 0) h i :=
    walk_nodes_distinct (links 0) h n k i hw hkn (by omega) (by omega)
  exact hstep (walk (links 0) h k) hne1 hne2

theorem frame_keeps_links_implies_concrete_unlink {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hf : FrameKeepsLinks links) : ConcreteUnlinkAtMostCurrent links h n := by
  intro j _
  exact ⟨0, Nat.zero_le j, fun x _ _ => congrFun (hf j) x⟩

theorem suffix_links_preserved {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hu : FrameUnlinksAtMostCurrent links h n) :
    ∀ m k, m + 1 ≤ k → k ≤ n →
      links m (walk (links 0) h k) = links 0 (walk (links 0) h k) := by
  intro m
  induction m with
  | zero => intro _ _ _; rfl
  | succ j ih =>
    intro k hjk hkn
    rw [hu j (by omega) k (by omega) hkn]
    exact ih k (by omega) hkn

/-- Under `FrameUnlinksAtMostCurrent`, the `_safe` traversal's cursor visits the
exact entry walk `walk (links 0) h (j + 1)` for all `j ≤ n`, and its saved
successor `tmp` equals `walk (links 0) h (j + 2)` for all `j < n`. -/
theorem safe_pair_under_unlink_current {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hu : FrameUnlinksAtMostCurrent links h n) :
    ∀ j, j ≤ n →
      (safePair links h j).1 = walk (links 0) h (j + 1) ∧
      (j < n → (safePair links h j).2 = walk (links 0) h (j + 2)) := by
  intro j
  induction j with
  | zero =>
    intro _
    exact ⟨rfl, fun _ => rfl⟩
  | succ m ih =>
    intro hmn
    have hm : m < n := by omega
    have hsaved : (safePair links h m).2 = walk (links 0) h (m + 2) := (ih (by omega)).2 hm
    constructor
    · simp only [safePair]
      exact hsaved
    · intro hmn'
      simp only [safePair]
      rw [hsaved]
      rw [suffix_links_preserved links h n hu (m + 1) (m + 2) (by omega) (by omega)]
      rfl

theorem safe_unlink_current_preserves_saved {α : Type} (links : Nat → α → α) (h : α) (n j : Nat)
    (hu : FrameUnlinksAtMostCurrent links h n) (hj : j < n) :
    (safePair links h j).2 = walk (links 0) h (j + 2) ∧
      (safePair links h (j + 1)).1 = (safePair links h j).2 := by
  exact ⟨(safe_pair_under_unlink_current links h n hu j (by omega)).2 hj, rfl⟩

theorem safe_unlink_current_exits_after_length {α : Type} (links : Nat → α → α) (h : α) (n : Nat)
    (hw : WellFormed (links 0) h n) (hu : FrameUnlinksAtMostCurrent links h n) :
    (safePair links h n).1 = h := by
  rw [(safe_pair_under_unlink_current links h n hu n (Nat.le_refl n)).1]
  exact hw.1

theorem safe_unlink_current_run_bounded {α : Type} (links : Nat → α → α) (h : α) (n m : Nat)
    (hw : WellFormed (links 0) h n) (hu : FrameUnlinksAtMostCurrent links h n)
    (hr : Run (fun j => (safePair links h j).1) h m) : m ≤ n := by
  apply Nat.le_of_not_lt
  intro hlt
  exact hr n hlt (safe_unlink_current_exits_after_length links h n hw hu)

theorem safe_concrete_unlink_run_bounded {α : Type} (links : Nat → α → α) (h : α) (n m : Nat)
    (hw : WellFormed (links 0) h n) (hc : ConcreteUnlinkAtMostCurrent links h n)
    (hr : Run (fun j => (safePair links h j).1) h m) : m ≤ n :=
  safe_unlink_current_run_bounded links h n m hw
    (concrete_unlink_preserves_suffix links h n hw hc) hr

theorem safe_unlink_current_measure_positive {α : Type} (links : Nat → α → α) (h : α) (n j : Nat)
    (hw : WellFormed (links 0) h n) (hu : FrameUnlinksAtMostCurrent links h n)
    (hr : Run (fun i => (safePair links h i).1) h (j + 1)) : 0 < measure n j := by
  have := safe_unlink_current_run_bounded links h n (j + 1) hw hu hr
  simp [measure]
  omega

theorem safe_unlink_current_measure_decreases {α : Type} (links : Nat → α → α) (h : α) (n j : Nat)
    (hw : WellFormed (links 0) h n) (hu : FrameUnlinksAtMostCurrent links h n)
    (hr : Run (fun i => (safePair links h i).1) h (j + 1)) :
    measure n (j + 1) + 1 = measure n j := by
  have := safe_unlink_current_run_bounded links h n (j + 1) hw hu hr
  simp [measure]
  omega

/-! ## Counterexamples: why `_safe` and unlinking only the current node are necessary -/

/-- A 1-node list `0 → 1 → 0` (head `0`) whose iteration 0 unlinks `1`,
relinking `0 → 0` and clearing `1 → 2` (null sentinel `2 → 2`). -/
def unlinkCurrentLinks (j k : Nat) : Nat :=
  match j, k with
  | 0, 0 => 1
  | 0, 1 => 0
  | 0, _ => 2
  | _ + 1, 0 => 0
  | _ + 1, _ => 2

theorem unlinkCurrent_well_formed : WellFormed (unlinkCurrentLinks 0) 0 1 := by
  constructor
  · rfl
  · intro k hk1 hkn
    have : k = 1 := by omega
    subst this
    decide

theorem unlinkCurrent_is_concrete_unlink : ConcreteUnlinkAtMostCurrent unlinkCurrentLinks 0 1 := by
  intro j hj
  have : j = 0 := by omega
  subst this
  refine ⟨0, Nat.le_refl 0, fun x hx1 hx0 => ?_⟩
  have h1 : x ≠ 1 := hx1
  have h0 : x ≠ 0 := hx0
  cases x with
  | zero => contradiction
  | succ x' =>
    cases x' with
    | zero => contradiction
    | succ _ => rfl

theorem unlinkCurrent_safe_exits : (safePair unlinkCurrentLinks 0 1).1 = 0 :=
  safe_unlink_current_exits_after_length unlinkCurrentLinks 0 1
    unlinkCurrent_well_formed
    (concrete_unlink_preserves_suffix unlinkCurrentLinks 0 1
      unlinkCurrent_well_formed unlinkCurrent_is_concrete_unlink)

/-- On the same 1-node list and unlink-current body, a non-`_safe` (plain)
traversal reads the cleared link `1 → 2` and never reaches the head `0`. -/
theorem plain_unlink_current_never_exits : ∀ m, Run (cursor unlinkCurrentLinks 0) 0 m := by
  have hpos : ∀ j, cursor unlinkCurrentLinks 0 (j + 1) = 2 := by
    intro j
    induction j with
    | zero => rfl
    | succ k ih =>
      show unlinkCurrentLinks (k + 2) (cursor unlinkCurrentLinks 0 (k + 1)) = 2
      rw [ih]
      rfl
  intro m j _
  cases j with
  | zero => decide
  | succ k =>
    rw [hpos k]
    decide

/-- A 2-node list `0 → 1 → 2 → 0` (head `0`) whose iteration 0 unlinks the
saved successor `tmp = 2` instead of the current node `1`, relinking `1 → 0`
and clearing `2 → 3` (null sentinel `3 → 3`). -/
def unlinkSavedLinks (j k : Nat) : Nat :=
  match j, k with
  | 0, 0 => 1
  | 0, 1 => 2
  | 0, 2 => 0
  | 0, _ => 3
  | _ + 1, 0 => 1
  | _ + 1, 1 => 0
  | _ + 1, _ => 3

theorem unlinkSaved_well_formed : WellFormed (unlinkSavedLinks 0) 0 2 := by
  constructor
  · rfl
  · intro k hk1 hkn
    have : k = 1 ∨ k = 2 := by omega
    rcases this with rfl | rfl <;> decide

/-- Unlinking `tmp` (the saved successor) breaks even the `_safe` traversal:
at iteration 1 it steps to `2`, reads the cleared `2 → 3`, and never exits. -/
theorem safe_unlink_saved_never_exits :
    ∀ m, Run (fun j => (safePair unlinkSavedLinks 0 j).1) 0 m := by
  have htail : ∀ j, safePair unlinkSavedLinks 0 (j + 2) = (3, 3) := by
    intro j
    induction j with
    | zero => rfl
    | succ k ih =>
      show ((safePair unlinkSavedLinks 0 (k + 2)).2,
            unlinkSavedLinks (k + 3) (safePair unlinkSavedLinks 0 (k + 2)).2) = (3, 3)
      rw [ih]
      rfl
  intro m j _
  cases j with
  | zero => decide
  | succ j1 =>
    cases j1 with
    | zero => decide
    | succ k =>
      show (safePair unlinkSavedLinks 0 (k + 2)).1 ≠ 0
      rw [htail k]
      decide

/-! ## Checked unlink-current gate (mirrored in Rust `list_length_bound.rs`) -/

/-- The five gates admitting an unlink-current frame in rule 48. -/
structure UnlinkCurrentShape where
  safeTraversal : Bool
  calleeIsCheckedUnlink : Bool
  argIsCurrentNode : Bool
  noOtherLinkWrites : Bool
  atMostOncePerIteration : Bool
  deriving DecidableEq, Repr

def unlinkCurrentAdmitted (u : UnlinkCurrentShape) : Bool :=
  u.safeTraversal && u.calleeIsCheckedUnlink && u.argIsCurrentNode &&
    u.noOtherLinkWrites && u.atMostOncePerIteration

theorem unlink_current_admitted_iff (u : UnlinkCurrentShape) :
    unlinkCurrentAdmitted u = true ↔
      u.safeTraversal = true ∧ u.calleeIsCheckedUnlink = true ∧
      u.argIsCurrentNode = true ∧ u.noOtherLinkWrites = true ∧
      u.atMostOncePerIteration = true := by
  cases u with
  | mk a b c d e =>
    cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> simp [unlinkCurrentAdmitted]

theorem non_safe_unlink_refused (u : UnlinkCurrentShape) (h : u.safeTraversal = false) :
    unlinkCurrentAdmitted u = false := by
  simp [unlinkCurrentAdmitted, h]

theorem non_current_unlink_refused (u : UnlinkCurrentShape) (h : u.argIsCurrentNode = false) :
    unlinkCurrentAdmitted u = false := by
  simp [unlinkCurrentAdmitted, h]

theorem extra_link_write_refused (u : UnlinkCurrentShape) (h : u.noOtherLinkWrites = false) :
    unlinkCurrentAdmitted u = false := by
  simp [unlinkCurrentAdmitted, h]

def unlinkShapeOf : List Bool → UnlinkCurrentShape
  | [a, b, c, d, e] => ⟨a, b, c, d, e⟩
  | _ => ⟨false, false, false, false, false⟩

/-- Identical to the Rust `UNLINK_CURRENT_VECTORS`. -/
def unlinkCurrentVectors : List (List Bool × Bool) := [
  ([true, true, true, true, true], true),
  ([false, true, true, true, true], false),
  ([true, false, true, true, true], false),
  ([true, true, false, true, true], false),
  ([true, true, true, false, true], false),
  ([true, true, true, true, false], false)
]

theorem unlink_current_vectors_hold :
    unlinkCurrentVectors.all (fun (g, ok) => unlinkCurrentAdmitted (unlinkShapeOf g) == ok) = true := by
  decide

/-! ## Card W45-FB-LIST-HEAD-MEMBER-CHAIN: multi-hop member-chain heads -/

/-- Follow a sequence of intermediate pointer fields `hops` from pointer `p`
using the heap's field-read function `read`. -/
def followChain {α φ : Type} (read : α → φ → α) (p : α) : List φ → α
  | [] => p
  | f :: rest => followChain read (read p f) rest

/-- The list head address `&R->F1->...->M` evaluated at iteration `j`, where
`root j` is the root pointer `R`, `deref j` reads intermediate pointer fields,
`hops` lists the intermediate pointer fields `[F1, ..., F_{k-1}]`, and
`memberOffset` adds the constant offset of the terminal list-head field `M`. -/
def chainHead {α φ : Type} (root : Nat → α) (deref : Nat → α → φ → α)
    (hops : List φ) (memberOffset : α → α) (j : Nat) : α :=
  memberOffset (followChain (deref j) (root j) hops)

/-- The root variable `R` is not written across iterations. -/
def RootStable {α : Type} (root : Nat → α) : Prop :=
  ∀ j, root (j + 1) = root j

/-- No intermediate pointer field `f ∈ hops` is written across iterations. -/
def FrameKeepsChainFields {α φ : Type} (deref : Nat → α → φ → α) (hops : List φ) : Prop :=
  ∀ j f, f ∈ hops → ∀ p, deref (j + 1) p f = deref j p f

/-- `m` iterations ran when the loop compares the cursor against a
possibly varying head expression `head j` at each test. -/
def RunWithHead {α : Type} (c : Nat → α) (head : Nat → α) (m : Nat) : Prop :=
  ∀ j, j < m → c j ≠ head j

theorem root_stable_fixes_root {α : Type} (root : Nat → α)
    (hr : RootStable root) : ∀ j, root j = root 0 := by
  intro j
  induction j with
  | zero => rfl
  | succ k ih => rw [hr k, ih]

theorem frame_keeps_chain_fields_fixes_field {α φ : Type} (deref : Nat → α → φ → α)
    (hops : List φ) (hc : FrameKeepsChainFields deref hops) :
    ∀ j f, f ∈ hops → ∀ p, deref j p f = deref 0 p f := by
  intro j
  induction j with
  | zero => intro _ _ _; rfl
  | succ k ih =>
    intro f hf p
    rw [hc k f hf p, ih f hf p]

theorem follow_chain_invariant {α φ : Type} (read1 read2 : α → φ → α)
    (hops : List φ) (hagree : ∀ f, f ∈ hops → ∀ p, read1 p f = read2 p f) :
    ∀ p, followChain read1 p hops = followChain read2 p hops := by
  induction hops with
  | nil => intro _; rfl
  | cons f rest ih =>
    intro p
    simp only [followChain]
    rw [hagree f (List.mem_cons_self ..) p]
    exact ih (fun g hg q => hagree g (List.mem_cons_of_mem f hg) q) (read2 p f)

/-- When the frame writes neither the root `R` nor any intermediate pointer
field in `hops`, the head address `&R->F1->...->M` is invariant across all
iterations. -/
theorem chain_head_invariant {α φ : Type} (root : Nat → α) (deref : Nat → α → φ → α)
    (hops : List φ) (memberOffset : α → α)
    (hr : RootStable root) (hc : FrameKeepsChainFields deref hops) :
    ∀ j, chainHead root deref hops memberOffset j =
         chainHead root deref hops memberOffset 0 := by
  intro j
  simp only [chainHead]
  rw [root_stable_fixes_root root hr j]
  rw [follow_chain_invariant (deref j) (deref 0) hops
        (frame_keeps_chain_fields_fixes_field deref hops hc j)]

/-- Under a link-preserving frame that writes neither the root nor any
intermediate pointer field of `&R->F1->...->M`, a plain traversal remains
bounded by the entry list length `n`. -/
theorem chain_head_run_bounded {α φ : Type} (links : Nat → α → α)
    (root : Nat → α) (deref : Nat → α → φ → α) (hops : List φ) (memberOffset : α → α)
    (n m : Nat)
    (hw : WellFormed (links 0) (chainHead root deref hops memberOffset 0) n)
    (hf : FrameKeepsLinks links)
    (hroot : RootStable root)
    (hchain : FrameKeepsChainFields deref hops)
    (hrun : RunWithHead (cursor links (chainHead root deref hops memberOffset 0))
              (chainHead root deref hops memberOffset) m) : m ≤ n := by
  apply run_length_bounded links (chainHead root deref hops memberOffset 0) n m hw hf
  intro j hj
  have := hrun j hj
  rw [chain_head_invariant root deref hops memberOffset hroot hchain j] at this
  exact this

/-- Under a `_safe` traversal with at-most-current unlinking (which subsumes
link-preserving frames) that writes neither the root nor any intermediate
pointer field of `&R->F1->...->M`, the traversal remains bounded by the entry
list length `n`. -/
theorem safe_chain_head_run_bounded {α φ : Type} (links : Nat → α → α)
    (root : Nat → α) (deref : Nat → α → φ → α) (hops : List φ) (memberOffset : α → α)
    (n m : Nat)
    (hw : WellFormed (links 0) (chainHead root deref hops memberOffset 0) n)
    (hu : FrameUnlinksAtMostCurrent links (chainHead root deref hops memberOffset 0) n)
    (hroot : RootStable root)
    (hchain : FrameKeepsChainFields deref hops)
    (hrun : RunWithHead
              (fun j => (safePair links (chainHead root deref hops memberOffset 0) j).1)
              (chainHead root deref hops memberOffset) m) : m ≤ n := by
  apply safe_unlink_current_run_bounded links (chainHead root deref hops memberOffset 0) n m hw hu
  intro j hj
  have := hrun j hj
  rw [chain_head_invariant root deref hops memberOffset hroot hchain j] at this
  exact this

/-! ## Counterexample: writing an intermediate pointer field breaks head invariance and termination -/

/-- A well-formed 1-node list `100 → 101 → 100` (head `100`) whose links are
never modified across iterations. -/
def chainCounterLinks (_ : Nat) (k : Nat) : Nat :=
  if k = 100 then 101 else 100

/-- A 2-hop chain `[0, 1]` (`ic->in->config`): at entry `0 --0--> 10 --1--> 100`,
and after iteration 0 the body rewrites field `0` (`ic->in`) to `20`, where
`20 --1--> 200`. -/
def chainCounterDeref (j p f : Nat) : Nat :=
  match j, p, f with
  | 0, 0, 0 => 10
  | 0, 10, 1 => 100
  | _ + 1, 0, 0 => 20
  | _, 20, 1 => 200
  | _, _, _ => 0

def chainCounterHops : List Nat := [0, 1]

theorem chainCounter_well_formed :
    WellFormed (chainCounterLinks 0)
      (chainHead (fun _ => 0) chainCounterDeref chainCounterHops id 0) 1 := by
  constructor
  · decide
  · intro k hk1 hkn
    have : k = 1 := by omega
    subst this
    decide

theorem chainCounter_keeps_links : FrameKeepsLinks chainCounterLinks := by
  intro j
  rfl

/-- Writing an intermediate pointer field breaks head invariance:
the head address jumps from `100` at entry to `200` at iteration 1. -/
theorem rewritten_chain_head_not_invariant :
    chainHead (fun _ => 0) chainCounterDeref chainCounterHops id 1 ≠
    chainHead (fun _ => 0) chainCounterDeref chainCounterHops id 0 := by
  decide

/-- Even though the entry list is well formed and the frame preserves all list
links, rewriting an intermediate pointer field causes the cursor to cycle
`101, 100, 101, ...` while comparing against the new head `200`, never exiting. -/
theorem rewritten_chain_never_exits :
    ∀ m, RunWithHead
      (cursor chainCounterLinks (chainHead (fun _ => 0) chainCounterDeref chainCounterHops id 0))
      (chainHead (fun _ => 0) chainCounterDeref chainCounterHops id) m := by
  have hcur : ∀ j, cursor chainCounterLinks 100 j = 100 ∨ cursor chainCounterLinks 100 j = 101 := by
    intro j
    induction j with
    | zero => right; decide
    | succ k ih =>
      rcases ih with h0 | h1
      · right; simp [cursor, h0, chainCounterLinks]
      · left; simp [cursor, h1, chainCounterLinks]
  intro m j _
  cases j with
  | zero => decide
  | succ k =>
    have hhead : chainHead (fun _ => 0) chainCounterDeref chainCounterHops id (k + 1) = 200 := rfl
    have h0 : chainHead (fun _ => 0) chainCounterDeref chainCounterHops id 0 = 100 := rfl
    rw [hhead, h0]
    rcases hcur (k + 1) with hc | hc <;> rw [hc] <;> decide

/-! ## Card W45-FB-LIST-EXTERNAL-CALLEE-FRAMES: cross-unit callee frame composition -/

/-- Exported frame summary of a uniquely defined external callee. -/
structure ExtSummary (φ : Type) where
  writesLinks : Bool
  opaqueControl : Bool
  indirectCall : Bool
  writtenFields : List φ
  callees : List String
  deriving DecidableEq, Repr

/-- Cross-unit lookup status for an external callee name. -/
inductive ExtEntry (φ : Type) where
  | unique (s : ExtSummary φ)
  | interposable
  | ambiguous
  deriving DecidableEq, Repr

/-- A cross-unit external frame summary table keyed by callee name. -/
abbrev ExtTable (φ : Type) := String → Option (ExtEntry φ)

/-- Merge two entries for the same external symbol: any duplicate definition
across units becomes `ambiguous` fail-closed. -/
def mergeExtEntry {φ : Type} : Option (ExtEntry φ) → Option (ExtEntry φ) → Option (ExtEntry φ)
  | none, b => b
  | a, none => a
  | some _, some _ => some .ambiguous

/-- Merge two cross-unit summary tables. -/
def mergeExtTable {φ : Type} (t1 t2 : ExtTable φ) : ExtTable φ :=
  fun name => mergeExtEntry (t1 name) (t2 name)

theorem merge_duplicate_is_ambiguous {φ : Type} (t1 t2 : ExtTable φ)
    (name : String) (e1 e2 : ExtEntry φ)
    (h1 : t1 name = some e1) (h2 : t2 name = some e2) :
    mergeExtTable t1 t2 name = some .ambiguous := by
  simp [mergeExtTable, mergeExtEntry, h1, h2]

/-- A single summary is clean for `hops` when it writes no list links, has no
opaque control or indirect calls, and writes no intermediate pointer field in
`hops`. -/
def summaryClean {φ : Type} [DecidableEq φ] (hops : List φ) (s : ExtSummary φ) : Bool :=
  !s.writesLinks && !s.opaqueControl && !s.indirectCall &&
    !(hops.any fun f => s.writtenFields.contains f)

/-- Fuel-bounded bottom-up worklist composition over `table` with cycle
detection via `visited`. Fails closed (`false`) on any unread, ambiguous, or
interposable callee, on any dirty summary, or if fuel is exhausted. -/
def composeWorklist {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) :
    Nat → List String → List String → Bool
  | _, _, [] => true
  | 0, _, _ :: _ => false
  | fuel + 1, visited, callee :: rest =>
    if visited.contains callee then
      composeWorklist table hops fuel visited rest
    else
      match table callee with
      | some (.unique s) =>
        if summaryClean hops s then
          composeWorklist table hops fuel (callee :: visited) (s.callees ++ rest)
        else
          false
      | some .interposable => false
      | some .ambiguous => false
      | none => false

theorem compose_refuses_unread {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (hvis : visited.contains callee = false) (hunread : table callee = none) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, hunread]

theorem compose_refuses_interposable {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (hvis : visited.contains callee = false)
    (hint : table callee = some .interposable) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, hint]

theorem compose_refuses_ambiguous {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (hvis : visited.contains callee = false)
    (hamb : table callee = some .ambiguous) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, hamb]

theorem compose_refuses_duplicate_merge {φ : Type} [DecidableEq φ]
    (t1 t2 : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (e1 e2 : ExtEntry φ)
    (hvis : visited.contains callee = false)
    (h1 : t1 callee = some e1) (h2 : t2 callee = some e2) :
    composeWorklist (mergeExtTable t1 t2) hops (fuel + 1) visited (callee :: rest) = false := by
  exact compose_refuses_ambiguous (mergeExtTable t1 t2) hops fuel visited rest callee hvis
    (merge_duplicate_is_ambiguous t1 t2 callee e1 e2 h1 h2)

theorem compose_refuses_link_write {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (s : ExtSummary φ)
    (hvis : visited.contains callee = false)
    (huniq : table callee = some (.unique s)) (hw : s.writesLinks = true) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, huniq, summaryClean, hw,
    Bool.not_true, Bool.false_and]

theorem compose_refuses_opaque {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (s : ExtSummary φ)
    (hvis : visited.contains callee = false)
    (huniq : table callee = some (.unique s)) (hop : s.opaqueControl = true) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, huniq, summaryClean, hop,
    Bool.not_true, Bool.and_false, Bool.false_and]

theorem compose_refuses_head_write {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (visited rest : List String)
    (callee : String) (s : ExtSummary φ) (f : φ)
    (hvis : visited.contains callee = false)
    (huniq : table callee = some (.unique s))
    (hf : f ∈ hops) (hw : s.writtenFields.contains f = true) :
    composeWorklist table hops (fuel + 1) visited (callee :: rest) = false := by
  have hany : (hops.any fun g => s.writtenFields.contains g) = true := by
    rw [List.any_eq_true]
    exact ⟨f, hf, hw⟩
  simp only [composeWorklist, hvis, Bool.false_eq_true, ↓reduceIte, huniq, summaryClean, hany,
    Bool.not_true, Bool.and_false]

/-- Every callee in `names` is uniquely defined and clean in `table`. -/
def AllClean {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (names : List String) : Prop :=
  ∀ c, c ∈ names → ∃ s, table c = some (.unique s) ∧ summaryClean hops s = true

/-- Soundness of worklist composition: whenever `composeWorklist` returns `true`
and every already-visited callee is unique and clean, every callee in the
worklist is uniquely defined, non-interposable, and clean. -/
theorem compose_worklist_sound {φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) :
    ∀ fuel visited worklist,
      composeWorklist table hops fuel visited worklist = true →
      AllClean table hops visited →
      AllClean table hops worklist := by
  intro fuel
  induction fuel with
  | zero =>
    intro visited worklist hcomp _
    cases worklist with
    | nil => intro c hc; cases hc
    | cons callee rest => simp [composeWorklist] at hcomp
  | succ fuel ih =>
    intro visited worklist hcomp Hvis
    cases worklist with
    | nil => intro c hc; cases hc
    | cons callee rest =>
      simp only [composeWorklist] at hcomp
      cases hcon : visited.contains callee
      · rw [hcon] at hcomp
        simp only [Bool.false_eq_true, ↓reduceIte] at hcomp
        cases htab : table callee with
        | none => rw [htab] at hcomp; simp at hcomp
        | some entry =>
          rw [htab] at hcomp
          cases entry with
          | interposable => simp at hcomp
          | ambiguous => simp at hcomp
          | unique s =>
            simp only at hcomp
            cases hcl : summaryClean hops s
            · rw [hcl] at hcomp; simp at hcomp
            · rw [hcl] at hcomp
              simp only [↓reduceIte] at hcomp
              have Hvis' : AllClean table hops (callee :: visited) := by
                intro c hc
                rcases List.mem_cons.mp hc with rfl | hmem
                · exact ⟨s, htab, hcl⟩
                · exact Hvis c hmem
              have Hrest := ih (callee :: visited) (s.callees ++ rest) hcomp Hvis'
              intro c hc
              rcases List.mem_cons.mp hc with rfl | hmem
              · exact ⟨s, htab, hcl⟩
              · exact Hrest c (List.mem_append_right s.callees hmem)
      · rw [hcon] at hcomp
        simp only [↓reduceIte] at hcomp
        have Hrest := ih visited rest hcomp Hvis
        intro c hc
        rcases List.mem_cons.mp hc with rfl | hmem
        · exact Hvis c (List.contains_iff_mem.mp hcon)
        · exact Hrest c hmem

/-- Semantic soundness of an external summary table with respect to each
callee's effect on list links (`stepLinks`) and intermediate head pointer
fields (`stepDeref`). -/
def CalleeSound {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α)) : Prop :=
  ∀ c s, table c = some (.unique s) →
    (s.writesLinks = false → ∀ l, stepLinks c l = l) ∧
    (∀ f, f ∈ hops → s.writtenFields.contains f = false → ∀ d p, stepDeref c d p f = d p f)

/-- Apply a sequence of callee link transformers in one iteration. -/
def foldLinks {α : Type} (stepLinks : String → (α → α) → (α → α))
    (calls : List String) (l : α → α) : α → α :=
  calls.foldl (fun acc c => stepLinks c acc) l

/-- Apply a sequence of callee field-dereference transformers in one iteration. -/
def foldDeref {α φ : Type} (stepDeref : String → (α → φ → α) → (α → φ → α))
    (calls : List String) (d : α → φ → α) : α → φ → α :=
  calls.foldl (fun acc c => stepDeref c acc) d

theorem summary_clean_no_links {φ : Type} [DecidableEq φ]
    (hops : List φ) (s : ExtSummary φ) (h : summaryClean hops s = true) :
    s.writesLinks = false := by
  unfold summaryClean at h
  cases hw : s.writesLinks <;> simp_all

theorem summary_clean_no_hop_write {φ : Type} [DecidableEq φ]
    (hops : List φ) (s : ExtSummary φ) (h : summaryClean hops s = true)
    (f : φ) (hf : f ∈ hops) :
    s.writtenFields.contains f = false := by
  unfold summaryClean at h
  have hany : (hops.any fun g => s.writtenFields.contains g) = false := by
    cases ha : (hops.any fun g => s.writtenFields.contains g)
    · rfl
    · rw [ha] at h; simp at h
  cases hc : s.writtenFields.contains f with
  | false => rfl
  | true =>
    have : (hops.any fun g => s.writtenFields.contains g) = true := by
      rw [List.any_eq_true]
      exact ⟨f, hf, hc⟩
    rw [this] at hany
    contradiction

theorem fold_links_invariant {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α))
    (hsound : CalleeSound table hops stepLinks stepDeref) :
    ∀ calls l, AllClean table hops calls → foldLinks stepLinks calls l = l := by
  intro calls
  induction calls with
  | nil => intro l _; rfl
  | cons c rest ih =>
    intro l hall
    obtain ⟨s, htab, hcl⟩ := hall c (List.mem_cons_self ..)
    have hwl : s.writesLinks = false := summary_clean_no_links hops s hcl
    have hstep : stepLinks c l = l := (hsound c s htab).1 hwl l
    simp only [foldLinks, List.foldl]
    rw [hstep]
    exact ih l (fun x hx => hall x (List.mem_cons_of_mem c hx))

theorem fold_deref_invariant {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α))
    (hsound : CalleeSound table hops stepLinks stepDeref) :
    ∀ calls d, AllClean table hops calls →
      ∀ f, f ∈ hops → ∀ p, foldDeref stepDeref calls d p f = d p f := by
  intro calls
  induction calls with
  | nil => intro d _ _ _ _; rfl
  | cons c rest ih =>
    intro d hall f hf p
    obtain ⟨s, htab, hcl⟩ := hall c (List.mem_cons_self ..)
    have hwf : s.writtenFields.contains f = false :=
      summary_clean_no_hop_write hops s hcl f hf
    have hstep : stepDeref c d p f = d p f := (hsound c s htab).2 f hf hwf d p
    simp only [foldDeref, List.foldl]
    change foldDeref stepDeref rest (stepDeref c d) p f = d p f
    have hrest := ih (stepDeref c d) (fun x hx => hall x (List.mem_cons_of_mem c hx)) f hf p
    rw [hrest, hstep]

/-- Bottom-up composition over a unique, non-interposable cross-unit summary
table preserves `FrameKeepsLinks`. -/
theorem external_frame_keeps_links {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (bodyCalls : List String)
    (links : Nat → α → α)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α))
    (hcomp : composeWorklist table hops fuel [] bodyCalls = true)
    (hsound : CalleeSound table hops stepLinks stepDeref)
    (hiter : ∀ j, links (j + 1) = foldLinks stepLinks bodyCalls (links j)) :
    FrameKeepsLinks links := by
  have hall : AllClean table hops bodyCalls :=
    compose_worklist_sound table hops fuel [] bodyCalls hcomp (fun _ hc => by cases hc)
  intro j
  rw [hiter j]
  exact fold_links_invariant table hops stepLinks stepDeref hsound bodyCalls (links j) hall

/-- Bottom-up composition over a unique, non-interposable cross-unit summary
table preserves `FrameKeepsChainFields`. -/
theorem external_frame_keeps_chain_fields {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (bodyCalls : List String)
    (deref : Nat → α → φ → α)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α))
    (hcomp : composeWorklist table hops fuel [] bodyCalls = true)
    (hsound : CalleeSound table hops stepLinks stepDeref)
    (hiter : ∀ j, deref (j + 1) = foldDeref stepDeref bodyCalls (deref j)) :
    FrameKeepsChainFields deref hops := by
  have hall : AllClean table hops bodyCalls :=
    compose_worklist_sound table hops fuel [] bodyCalls hcomp (fun _ hc => by cases hc)
  intro j f hf p
  rw [hiter j]
  exact fold_deref_invariant table hops stepLinks stepDeref hsound bodyCalls (deref j) hall f hf p

/-- End-to-end boundedness: when cross-unit frame composition succeeds on a
unique, non-interposable summary table, the traversal remains bounded by the
entry list length `n`. -/
theorem external_frame_chain_head_run_bounded {α φ : Type} [DecidableEq φ]
    (table : ExtTable φ) (hops : List φ) (fuel : Nat) (bodyCalls : List String)
    (links : Nat → α → α) (root : Nat → α) (deref : Nat → α → φ → α)
    (memberOffset : α → α) (n m : Nat)
    (stepLinks : String → (α → α) → (α → α))
    (stepDeref : String → (α → φ → α) → (α → φ → α))
    (hw : WellFormed (links 0) (chainHead root deref hops memberOffset 0) n)
    (hroot : RootStable root)
    (hcomp : composeWorklist table hops fuel [] bodyCalls = true)
    (hsound : CalleeSound table hops stepLinks stepDeref)
    (hiterLinks : ∀ j, links (j + 1) = foldLinks stepLinks bodyCalls (links j))
    (hiterDeref : ∀ j, deref (j + 1) = foldDeref stepDeref bodyCalls (deref j))
    (hrun : RunWithHead (cursor links (chainHead root deref hops memberOffset 0))
              (chainHead root deref hops memberOffset) m) : m ≤ n :=
  chain_head_run_bounded links root deref hops memberOffset n m hw
    (external_frame_keeps_links table hops fuel bodyCalls links stepLinks stepDeref
      hcomp hsound hiterLinks)
    hroot
    (external_frame_keeps_chain_fields table hops fuel bodyCalls deref stepLinks stepDeref
      hcomp hsound hiterDeref)
    hrun

/-! ## Cross-unit callee cycle termination and fail-closedness -/

/-- A clean 2-unit mutual-recursion cycle: `unitB_f ↔ unitC_g`. -/
def cleanCycleTable : ExtTable Nat
  | "unitB_f" => some (.unique ⟨false, false, false, [], ["unitC_g"]⟩)
  | "unitC_g" => some (.unique ⟨false, false, false, [], ["unitB_f"]⟩)
  | _ => none

/-- A 2-unit cycle where `unitC_g` writes list links. -/
def dirtyLinkCycleTable : ExtTable Nat
  | "unitB_f" => some (.unique ⟨false, false, false, [], ["unitC_g"]⟩)
  | "unitC_g" => some (.unique ⟨true, false, false, [], ["unitB_f"]⟩)
  | _ => none

/-- A 2-unit cycle where `unitC_g` contains opaque control. -/
def dirtyOpaqueCycleTable : ExtTable Nat
  | "unitB_f" => some (.unique ⟨false, false, false, [], ["unitC_g"]⟩)
  | "unitC_g" => some (.unique ⟨false, true, false, [], ["unitB_f"]⟩)
  | _ => none

theorem clean_cross_unit_cycle_terminates_and_admits :
    composeWorklist cleanCycleTable [] 4 [] ["unitB_f"] = true := by
  decide

theorem dirty_link_cross_unit_cycle_refused :
    ∀ fuel, composeWorklist dirtyLinkCycleTable [] fuel [] ["unitB_f"] = false := by
  intro fuel
  cases fuel with
  | zero => rfl
  | succ f1 =>
    cases f1 with
    | zero => rfl
    | succ f2 => rfl

theorem dirty_opaque_cross_unit_cycle_refused :
    ∀ fuel, composeWorklist dirtyOpaqueCycleTable [] fuel [] ["unitB_f"] = false := by
  intro fuel
  cases fuel with
  | zero => rfl
  | succ f1 =>
    cases f1 with
    | zero => rfl
    | succ f2 => rfl

end QCore.ListLengthBound
