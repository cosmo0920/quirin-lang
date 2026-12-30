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
# The source review's loop walk order (card SOURCE-REVIEW-FOR-INCREMENT-ORDER, gateway rule 11rc)

The source review's must-initialize walk
(`crates/qcore-c-gateway/src/index_extent/source_observations.rs`) reads a
loop body once and admits a use of an automatic variable `x` when its state
says `x` is definitely written. That is sound for the first pass only if the
walk reads the loop's parts in the order the first pass runs them, and joins
every way a pass can end into the state it reads the next part from.

`nextPart` and `rejoinsPass` are `crates/qcore-c-gateway/src/loop_walk_order.rs`
(`next_part`, `rejoins_pass`), bound by
`tests/vectors/loop_walk_order.vectors.json`.

The statement model is straight-line: `write v`, `use v`, and `skipRest`, a
`continue` the pass may take there (`if (c) continue;`). The walk's state is
the set of definitely-written variables (`Nat → Bool`); a join is their
intersection, as `State::join` unions the missing sets.

* `body_use_dominated`: walking a `for` as initializer, condition, body,
  increment, a use in the body is admitted only if a write in the
  initializer, the condition or the body before it, all of which the first
  pass ran before the use, writes the variable.
* `condition_order_admits_undominated`: the previous order (initializer,
  condition, increment, body) admits `for (i = 0; i < n; x = 1) use(x);`,
  whose first pass writes nothing before the use.
* `walkEnd_sound`: joining the fall-through with every `continue` gives a
  state whose written variables are written on every way the pass can end.
* `increment_use_dominated`: a use in the increment is admitted only if every
  first pass that reaches the increment wrote the variable before it.
* `do_exit_sound` and `do_without_continue_join_misreads`: a `do` loop's exit
  reads the joined state; dropping the `continue` states admits
  `do { if (c) continue; x = 1; } while (…); use(x);`.
* `continue_reaches_increment`, `break_skips_increment`,
  `continue_reaches_do_condition`, `break_never_rejoins`,
  `leave_never_rejoins`: the pass ends the Rust decision routes.

* `for_true_edge_holds_in_every_body`, `for_true_edge_holds_in_increment` and
  `rewritten_witness_is_no_fact`: what a true `for` condition establishes
  reaches the body and the increment, and a witness the body rewrites does not.

Faithful Clang extraction of a `for` statement's five parts and of every
`continue`'s target loop is a premise (trust boundary 28).
-/

namespace QCore.SourceReviewForIncrementOrder

/-- `loop_walk_order::LoopKind`. -/
inductive LoopKind where
  | forLoop
  | whileLoop
  | doLoop
  deriving DecidableEq, Repr

/-- `loop_walk_order::PassEnd`. -/
inductive PassEnd where
  | fallThrough
  | continued
  | broke
  | left
  deriving DecidableEq, Repr

/-- `loop_walk_order::Next`. -/
inductive Next where
  | increment
  | condition
  | exit
  | outside
  deriving DecidableEq, Repr

/-- `loop_walk_order::next_part`. -/
def nextPart : LoopKind → PassEnd → Next
  | .forLoop, .fallThrough => .increment
  | .forLoop, .continued => .increment
  | .whileLoop, .fallThrough => .condition
  | .whileLoop, .continued => .condition
  | .doLoop, .fallThrough => .condition
  | .doLoop, .continued => .condition
  | _, .broke => .exit
  | _, .left => .outside

/-- `loop_walk_order::rejoins_pass`. -/
def rejoinsPass (k : LoopKind) (e : PassEnd) : Bool :=
  match nextPart k e with
  | .increment => true
  | .condition => true
  | .exit => false
  | .outside => false

theorem continue_reaches_increment : nextPart .forLoop .continued = .increment := rfl

theorem break_skips_increment : nextPart .forLoop .broke = .exit := rfl

theorem continue_reaches_do_condition : nextPart .doLoop .continued = .condition := rfl

theorem break_never_rejoins (k : LoopKind) : rejoinsPass k .broke = false := by
  cases k <;> rfl

theorem leave_never_rejoins (k : LoopKind) : rejoinsPass k .left = false := by
  cases k <;> rfl

theorem continue_always_rejoins (k : LoopKind) : rejoinsPass k .continued = true := by
  cases k <;> rfl

/-- `loop_walk_order::ForIncrementPhase` (card SOURCE-REVIEW-FOR-INCREMENT-PRECISION). -/
inductive ForIncrementPhase where
  | preBodyInvalidation
  | postBodyJoined
  deriving DecidableEq, Repr

/-- `loop_walk_order::records_increment_observations`. -/
def recordsIncrementObservations : ForIncrementPhase → Bool
  | .preBodyInvalidation => false
  | .postBodyJoined => true

theorem pre_body_invalidation_records_no_observations :
    recordsIncrementObservations .preBodyInvalidation = false := rfl

theorem post_body_joined_records_observations :
    recordsIncrementObservations .postBodyJoined = true := rfl

/-- `loop_walk_order::ForExitSource` (card SOURCE-REVIEW-FOR-INCREMENT-PRECISION). -/
inductive ForExitSource where
  | beforeInit
  | conditionTest
  | breakExit
  deriving DecidableEq, Repr

/-- `loop_walk_order::joins_for_exit`. -/
def joinsForExit : ForExitSource → Bool
  | .beforeInit => false
  | .conditionTest => true
  | .breakExit => true

theorem before_init_never_joins_for_exit :
    joinsForExit .beforeInit = false := rfl

theorem condition_test_joins_for_exit :
    joinsForExit .conditionTest = true := rfl

theorem break_exit_joins_for_exit :
    joinsForExit .breakExit = true := rfl

/-- A straight-line statement. -/
inductive Stmt where
  | write (v : Nat)
  | use (v : Nat)
  /-- A `continue` the pass may take here (`if (c) continue;`). -/
  | skipRest
  deriving DecidableEq, Repr

/-- The variables a list of executed statements writes. -/
def writes : List Stmt → List Nat
  | [] => []
  | .write v :: s => v :: writes s
  | .use _ :: s => writes s
  | .skipRest :: s => writes s

theorem writes_append (a b : List Stmt) : writes (a ++ b) = writes a ++ writes b := by
  induction a with
  | nil => rfl
  | cons st a ih => cases st <;> simp [writes, ih]

/-- The walk's state after reading `s`: the variables it holds written. -/
def written (s : List Stmt) (y : Nat) : Bool := decide (y ∈ writes s)

/-- A write extends the walk's state. -/
def extend (w : Nat → Bool) (v : Nat) (y : Nat) : Bool := y == v || w y

/-- The uses the walk admits while reading `s` from state `w`, each with the
statements a pass runs before it (`pre` and the statements of `s` ahead of
it; a pass that took an earlier `skipRest` never reaches it). -/
def admittedUses (w : Nat → Bool) (pre : List Stmt) : List Stmt → List (Nat × List Stmt)
  | [] => []
  | .use v :: s =>
      (if w v then [(v, pre)] else []) ++ admittedUses w (pre ++ [.use v]) s
  | .write v :: s => admittedUses (extend w v) (pre ++ [.write v]) s
  | .skipRest :: s => admittedUses w (pre ++ [.skipRest]) s

/-- Every admitted use was written before it, given that the starting state
holds only what `pre` wrote or what `P` vouches for. -/
theorem admittedUses_sound (P : Nat → Prop) (s : List Stmt) :
    ∀ (w : Nat → Bool) (pre : List Stmt),
      (∀ y, w y = true → P y ∨ y ∈ writes pre) →
      ∀ v p, (v, p) ∈ admittedUses w pre s → P v ∨ v ∈ writes p := by
  induction s with
  | nil => intro w pre _ v p h; simp [admittedUses] at h
  | cons st s ih =>
    intro w pre hw v p h
    cases st with
    | use u =>
      simp only [admittedUses, List.mem_append] at h
      rcases h with h | h
      · by_cases hu : w u = true
        · simp only [hu, ite_true, List.mem_singleton, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          exact hw v hu
        · simp [hu] at h
      · refine ih w (pre ++ [.use u]) ?_ v p h
        intro y hy
        rcases hw y hy with h' | h'
        · exact Or.inl h'
        · exact Or.inr (by simp [writes_append, writes, h'])
    | write u =>
      simp only [admittedUses] at h
      refine ih (extend w u) (pre ++ [.write u]) ?_ v p h
      intro y hy
      simp only [extend, Bool.or_eq_true, beq_iff_eq] at hy
      rcases hy with rfl | hy
      · exact Or.inr (by simp [writes_append, writes])
      · rcases hw y hy with h' | h'
        · exact Or.inl h'
        · exact Or.inr (by simp [writes_append, writes, h'])
    | skipRest =>
      simp only [admittedUses] at h
      refine ih w (pre ++ [.skipRest]) ?_ v p h
      intro y hy
      rcases hw y hy with h' | h'
      · exact Or.inl h'
      · exact Or.inr (by simp [writes_append, writes, h'])

/-- A `for (init; cond; inc) body`, each part straight-line. -/
structure ForLoop where
  init : List Stmt
  cond : List Stmt
  inc : List Stmt
  body : List Stmt

/-- The order the walk reads a `for` in. -/
inductive Order where
  /-- Initializer, condition, body, increment (the card). -/
  | firstPass
  /-- Initializer, condition, increment, body (the previous AST order). -/
  | conditionOrder
  deriving DecidableEq, Repr

/-- The walk's state where it starts the body. -/
def bodyEntry : Order → ForLoop → (Nat → Bool)
  | .firstPass, l => written (l.init ++ l.cond)
  | .conditionOrder, l => written (l.init ++ l.cond ++ l.inc)

/-- The Rust walk reads the body from the entry state joined with the state
after reading the increment from it (so a status or guard the increment
invalidates stays invalidated for the later passes). For the written set
that join is the entry state: the increment's writes reach no first pass. -/
theorem body_entry_join_after_increment (l : ForLoop) :
    (fun y => written (l.init ++ l.cond) y &&
        (written (l.init ++ l.cond) y || written l.inc y)) = bodyEntry .firstPass l := by
  funext y
  simp only [bodyEntry]
  cases written (l.init ++ l.cond) y <;> rfl

/-- The body uses the walk admits, each paired with what the first pass ran
before it: the initializer, the condition and the body ahead of it. The
first pass runs the increment only after the body. -/
def bodyUses (o : Order) (l : ForLoop) : List (Nat × List Stmt) :=
  admittedUses (bodyEntry o l) (l.init ++ l.cond) l.body

/-- **A body use is admitted only if a first-pass write dominates it.** -/
theorem body_use_dominated (l : ForLoop) (v : Nat) (p : List Stmt)
    (h : (v, p) ∈ bodyUses .firstPass l) : v ∈ writes p := by
  have := admittedUses_sound (fun _ => False) l.body (bodyEntry .firstPass l)
    (l.init ++ l.cond) (by
      intro y hy
      simp only [bodyEntry, written, decide_eq_true_eq] at hy
      exact Or.inr hy) v p h
  simpa using this

/-- The probe `for (i = 0; i < n; x = 1) use(x);`. -/
def probe : ForLoop := { init := [], cond := [], inc := [.write 0], body := [.use 0] }

/-- **The previous order admits an undominated use** (necessity). -/
theorem condition_order_admits_undominated :
    (0, []) ∈ bodyUses .conditionOrder probe ∧ 0 ∉ writes [] := by
  decide

/-- The card's order refuses the probe. -/
theorem first_pass_refuses_probe : bodyUses .firstPass probe = [] := by decide

/-- Every way a pass through `s` can end: at a taken `skipRest` or at the
end, as the list of statements it ran. -/
def passes : List Stmt → List (List Stmt)
  | [] => [[]]
  | .skipRest :: s => [] :: (passes s).map (List.cons .skipRest)
  | .write v :: s => (passes s).map (List.cons (.write v))
  | .use v :: s => (passes s).map (List.cons (.use v))

/-- The walk's state where the pass ends: the fall-through joined with every
`continue` (`leave_loop` joining `continue_exit`). -/
def walkEnd (w : Nat → Bool) : List Stmt → (Nat → Bool)
  | [] => w
  | .write v :: s => walkEnd (extend w v) s
  | .use _ :: s => walkEnd w s
  | .skipRest :: s => fun y => w y && walkEnd w s y

/-- The previous walk: a `continue`'s state never reaches the next part. -/
def walkEndNoContinue (w : Nat → Bool) : List Stmt → (Nat → Bool)
  | [] => w
  | .write v :: s => walkEndNoContinue (extend w v) s
  | .use _ :: s => walkEndNoContinue w s
  | .skipRest :: s => walkEndNoContinue w s

/-- **The joined pass end is written on every way the pass ends.** -/
theorem walkEnd_sound (s : List Stmt) :
    ∀ (w : Nat → Bool) (y : Nat), walkEnd w s y = true →
      ∀ q ∈ passes s, w y = true ∨ y ∈ writes q := by
  induction s with
  | nil => intro w y h q _; exact Or.inl h
  | cons st s ih =>
    intro w y h q hq
    cases st with
    | write v =>
      simp only [walkEnd] at h
      simp only [passes, List.mem_map] at hq
      obtain ⟨q', hq', rfl⟩ := hq
      rcases ih (extend w v) y h q' hq' with h' | h'
      · simp only [extend, Bool.or_eq_true, beq_iff_eq] at h'
        rcases h' with rfl | h'
        · exact Or.inr (by simp [writes])
        · exact Or.inl h'
      · exact Or.inr (by simp [writes, h'])
    | use v =>
      simp only [walkEnd] at h
      simp only [passes, List.mem_map] at hq
      obtain ⟨q', hq', rfl⟩ := hq
      rcases ih w y h q' hq' with h' | h'
      · exact Or.inl h'
      · exact Or.inr (by simp [writes, h'])
    | skipRest =>
      simp only [walkEnd, Bool.and_eq_true] at h
      simp only [passes, List.mem_cons, List.mem_map] at hq
      rcases hq with rfl | ⟨q', hq', rfl⟩
      · exact Or.inl h.1
      · exact Or.inl h.1

/-- Card SOURCE-REVIEW-FOR-INCREMENT-PRECISION: the walk reads the increment
only from the body's end joined with every `continue` (not intersected with
the pre-body condition-test state). The pre-body invalidation pass computes
only guard/status invalidations for later passes and records no observations. -/
def incrementEntry (l : ForLoop) (y : Nat) : Bool :=
  walkEnd (written (l.init ++ l.cond)) l.body y

/-- The previous conservative increment entry (SOURCE-REVIEW-FOR-INCREMENT-ORDER),
which also recorded observations from the pre-body condition-test state. -/
def incrementEntryConservative (l : ForLoop) (y : Nat) : Bool :=
  written (l.init ++ l.cond) y && walkEnd (written (l.init ++ l.cond)) l.body y

/-- **An increment use is admitted only if every first pass reaching the
increment wrote the variable before it.** -/
theorem increment_use_dominated (l : ForLoop) (v : Nat) (p : List Stmt)
    (h : (v, p) ∈ admittedUses (incrementEntry l) [] l.inc) :
    ∀ q ∈ passes l.body, v ∈ writes (l.init ++ l.cond ++ q ++ p) := by
  intro q hq
  have := admittedUses_sound
    (fun y => y ∈ writes (l.init ++ l.cond) ∨ y ∈ writes q)
    l.inc (incrementEntry l) []
    (by
      intro y hy
      have hs := walkEnd_sound l.body (written (l.init ++ l.cond)) y hy q hq
      simp only [written, decide_eq_true_eq] at hs
      exact Or.inl hs)
    v p h
  simp only [writes_append, List.mem_append] at this ⊢
  rcases this with (h' | h') | h'
  · rcases h' with h' | h'
    · exact Or.inl (Or.inl (Or.inl h'))
    · exact Or.inl (Or.inl (Or.inr h'))
  · exact Or.inl (Or.inr h')
  · exact Or.inr h'

/-- `for (;; use(x)) { x = 1; }`: every path to the increment writes `x`. -/
def bodyWriteIncUseProbe : ForLoop :=
  { init := [], cond := [], inc := [.use 0], body := [.write 0] }

/-- **Precision gain**: the previous conservative reading refused
`for (;; use(x)) { x = 1; }`; reading the increment only from the joined
body end admits it. -/
theorem conservative_refused_body_write_inc_use :
    admittedUses (incrementEntryConservative bodyWriteIncUseProbe) [] bodyWriteIncUseProbe.inc = [] ∧
      admittedUses (incrementEntry bodyWriteIncUseProbe) [] bodyWriteIncUseProbe.inc = [(0, [])] := by
  decide

/-- `for (;; use(x)) { if (c) continue; x = 1; }`: `continue` skips the write. -/
def continueBeforeWriteIncUseProbe : ForLoop :=
  { init := [], cond := [], inc := [.use 0], body := [.skipRest, .write 0] }

/-- **Fail-closed control**: a `continue` before the write still refuses the
increment use. -/
theorem continue_before_write_inc_use_refused :
    admittedUses (incrementEntry continueBeforeWriteIncUseProbe) []
      continueBeforeWriteIncUseProbe.inc = [] := by
  decide

/-- `for (;; use(x)) { x = 1; if (c) continue; }`: every `continue` follows the write. -/
def continueAfterWriteIncUseProbe : ForLoop :=
  { init := [], cond := [], inc := [.use 0], body := [.write 0, .skipRest] }

/-- Positive control: when every `continue` follows the write, the increment use
is admitted. -/
theorem continue_after_write_inc_use_admitted :
    admittedUses (incrementEntry continueAfterWriteIncUseProbe) []
      continueAfterWriteIncUseProbe.inc = [(0, [])] := by
  decide

/-- **A `do` loop's exit reads a state written on every pass end.** The exit
after one pass sees the joined body end; the condition is read from it. -/
theorem do_exit_sound (w : Nat → Bool) (body : List Stmt) (y : Nat)
    (h : walkEnd w body y = true) : ∀ q ∈ passes body, w y = true ∨ y ∈ writes q :=
  walkEnd_sound body w y h

/-- `do { if (c) continue; x = 1; } while (…);` -/
def doProbe : List Stmt := [.skipRest, .write 0]

/-- **Without the `continue` join the exit admits an unwritten variable.** -/
theorem do_without_continue_join_misreads :
    walkEndNoContinue (fun _ => false) doProbe 0 = true ∧
      [] ∈ passes doProbe ∧ 0 ∉ writes [] := by
  decide

/-- The card's walk refuses it. -/
theorem do_with_continue_join_refuses : walkEnd (fun _ => false) doProbe 0 = false := by
  decide

/-- Non-vacuity: a write the first pass runs before the use is admitted. -/
theorem honest_body_write_is_admitted :
    bodyUses .firstPass { init := [], cond := [], inc := [], body := [.write 0, .use 0] } =
      [(0, [.write 0])] := by
  decide

/-! ### The `for` exit keeps the initializer's writes (commit c6975ec6b)

The Rust walk leaves a `for` at a condition test or a `break`, and joins the
exit state with the state after the initializer (`after_init`), where it
formerly joined the state before the statement (`before`). Every way out of
a `for` runs the initializer first (C11 6.8.5.3), so the exit may keep what
the initializer wrote, and nothing the body alone wrote. -/

/-- A way out of the loop: the initializer, then the condition, then any
number of passes and conditions, or a broken pass (`rest`). -/
def exitPath (l : ForLoop) (rest : List Stmt) : List Stmt := l.init ++ rest

/-- The written set the walk leaves a `for` with, restricted to the two
components that differ between the walks: the first condition test's state
and the join partner (`after_init` now, `before` formerly). -/
def exitAfterInit (l : ForLoop) (y : Nat) : Bool :=
  written (l.init ++ l.cond) y && written l.init y

def exitBefore (pre : Nat → Bool) (l : ForLoop) (y : Nat) : Bool :=
  written (l.init ++ l.cond) y && pre y

/-- **Every variable the exit holds written is written on every way out.** -/
theorem for_exit_sound (l : ForLoop) (y : Nat) (h : exitAfterInit l y = true)
    (rest : List Stmt) : y ∈ writes (exitPath l rest) := by
  simp only [exitAfterInit, written, Bool.and_eq_true, decide_eq_true_eq] at h
  simp [exitPath, writes_append, h.2]

/-- **The initializer's writes reach the exit.** -/
theorem init_write_reaches_exit (l : ForLoop) (v : Nat) (h : v ∈ writes l.init) :
    exitAfterInit l v = true := by
  simp [exitAfterInit, written, writes_append, h]

/-- **A write in the body or increment alone never reaches the exit.** -/
theorem body_only_write_never_reaches_exit (l : ForLoop) (v : Nat)
    (h : v ∉ writes l.init) : exitAfterInit l v = false := by
  simp [exitAfterInit, written, h]

/-- `unsigned j; for (j = 0; j < n; j++) sink(j); sink(j);` -/
def initProbe : ForLoop := { init := [.write 0], cond := [.use 0], inc := [.write 0], body := [.use 0] }

/-- Necessity: the former join with the state before the statement refused
the honest probe; the `after_init` join admits it. -/
theorem before_join_refused_the_init_probe :
    exitBefore (fun _ => false) initProbe 0 = false ∧ exitAfterInit initProbe 0 = true := by
  decide

/-- `for (j = 0; j < n; j++) k = j; sink(k);` stays refused. -/
theorem body_only_probe_stays_refused :
    exitAfterInit { initProbe with body := [.use 0, .write 1] } 1 = false := by
  decide

/-! ### Condition-test exit state (card SOURCE-REVIEW-FOR-INCREMENT-PRECISION)

Every way out of `for (init; cond; inc) body` runs `init` and the first
`cond` before exiting (C11 §6.8.5.3). Joining the post-loop exit state from
the condition-test states only (without the pre-initializer state) preserves
guaranteed writes from both `init` and `cond` while keeping body-only writes
unproved when the loop may execute zero times. -/

/-- `walkEnd` is monotone: anything written before a pass stays written after. -/
theorem walkEnd_mono (s : List Stmt) :
    ∀ (w : Nat → Bool) (y : Nat), w y = true → walkEnd w s y = true := by
  induction s with
  | nil => intro w y h; exact h
  | cons st s ih =>
    intro w y h
    cases st with
    | write v =>
      simp only [walkEnd]
      exact ih (extend w v) y (by simp [extend, h])
    | use _ => exact ih w y h
    | skipRest =>
      simp only [walkEnd, Bool.and_eq_true]
      exact ⟨h, ih w y h⟩

/-- Every way out of a `for` runs `init` and the first `cond` before `rest`. -/
def condExitPath (l : ForLoop) (rest : List Stmt) : List Stmt :=
  l.init ++ l.cond ++ rest

/-- The post-loop exit state from condition-test states only (the first
condition test joined with the post-body state, without `before`). -/
def exitFromConditionTest (l : ForLoop) (y : Nat) : Bool :=
  written (l.init ++ l.cond) y && walkEnd (written (l.init ++ l.cond)) l.body y

/-- **Soundness of condition-test exit**: every variable held written on exit
was written on every way out of the `for` loop. -/
theorem for_cond_exit_sound (l : ForLoop) (y : Nat) (h : exitFromConditionTest l y = true)
    (rest : List Stmt) : y ∈ writes (condExitPath l rest) := by
  simp only [exitFromConditionTest, written, Bool.and_eq_true, decide_eq_true_eq] at h
  have h1 := h.1
  simp only [writes_append, List.mem_append] at h1
  simp only [condExitPath, writes_append, List.mem_append]
  rcases h1 with h1 | h1
  · exact Or.inl (Or.inl h1)
  · exact Or.inl (Or.inr h1)

/-- **Precision**: writes in `init` or `cond` reach the post-loop exit. -/
theorem init_or_cond_write_reaches_cond_exit (l : ForLoop) (v : Nat)
    (h : v ∈ writes (l.init ++ l.cond)) : exitFromConditionTest l v = true := by
  have hw : written (l.init ++ l.cond) v = true := by simp [written, h]
  simp only [exitFromConditionTest, Bool.and_eq_true]
  exact ⟨hw, walkEnd_mono l.body (written (l.init ++ l.cond)) v hw⟩

/-- **Fail-closed control**: a write in the body alone never reaches the
condition-test exit (when the loop may execute zero times). -/
theorem body_only_write_never_reaches_cond_exit (l : ForLoop) (v : Nat)
    (h : v ∉ writes (l.init ++ l.cond)) : exitFromConditionTest l v = false := by
  simp [exitFromConditionTest, written, h]

/-- Precision gain vs. fail-closed control on `initProbe`. -/
theorem for_cond_exit_admits_init_and_refuses_body_only :
    exitBefore (fun _ => false) initProbe 0 = false ∧
      exitFromConditionTest initProbe 0 = true ∧
      exitFromConditionTest { initProbe with body := [.use 0, .write 1] } 1 = false := by
  decide

/-! ### The true edge of a `for` condition

A pass of `for (init; cond; inc) body` starts only after `cond` was true
(C11 §6.8.5p4). What the true test establishes (an output written when the call
in the condition returned non-zero) therefore holds at the start of every
body, and in the increment after it, as long as the body keeps it. A witness
the body rewrites is not such a fact: its value at the next test is not the
call's. -/

/-- The states a `for` loop's bodies start from. `test s` is the state after
the condition when it is true, and `none` when it is false. -/
def bodyStart {S : Type} (test : S → Option S) (body inc : S → S) (s : S) : Nat → Option S
  | 0 => test s
  | n + 1 => (bodyStart test body inc s n).bind fun t => test (inc (body t))

/-- What a true condition establishes holds where every body starts, whatever
the body and the increment do. -/
theorem for_true_edge_holds_in_every_body {S : Type} (test : S → Option S) (body inc : S → S)
    (Fact : S → Prop) (htest : ∀ s t, test s = some t → Fact t) (s : S) (n : Nat) (t : S)
    (h : bodyStart test body inc s n = some t) : Fact t := by
  cases n with
  | zero => exact htest s t h
  | succ n =>
      simp only [bodyStart, Option.bind_eq_some_iff] at h
      obtain ⟨u, _, hu⟩ := h
      exact htest _ t hu

/-- The increment runs after a body, so it reads the fact when the body keeps
it (a written object stays written). -/
theorem for_true_edge_holds_in_increment {S : Type} (test : S → Option S) (body inc : S → S)
    (Fact : S → Prop) (htest : ∀ s t, test s = some t → Fact t)
    (hbody : ∀ s, Fact s → Fact (body s)) (s : S) (n : Nat) (t : S)
    (h : bodyStart test body inc s n = some t) : Fact (body t) :=
  hbody t (for_true_edge_holds_in_every_body test body inc Fact htest s n t h)

/-- **Why the witness is protected.** State: (output written, witness value).
The call before the loop failed, so nothing is written and the witness is 0;
the condition tests only a counter; the body sets the witness. On the second
pass the witness says "written" of an output that is not. -/
theorem rewritten_witness_is_no_fact :
    ∃ t : Bool × Nat, bodyStart (fun s : Bool × Nat => some s) (fun s => (s.1, 1)) id (false, 0) 1
      = some t ∧ t.2 ≠ 0 ∧ t.1 = false :=
  ⟨(false, 1), rfl, by decide, rfl⟩

end QCore.SourceReviewForIncrementOrder
