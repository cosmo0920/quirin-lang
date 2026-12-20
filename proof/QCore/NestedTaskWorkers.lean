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
Card CONF-15 (`CONF-NESTED-WORKERS`): a spawned worker may open its own thread
scope, spawn and join there. Two facts carry the admission.

1. **The nested join discipline.** A task completes only when it has no open
   scope, no pending reservation and no unjoined child (`canComplete`, the
   guard `ScopedTaskLedger::complete` enforces as `TaskBusy`, bound to Rust by
   `nested_task_workers.vectors.json`). Over every run of the step relation
   below, a completed or joined task has only joined children
   (`completed_task_children_joined`), so when a creator joins a child the
   whole subtree under that child has already been joined
   (`joined_subtree_is_fully_joined`): a nested worker can never leave a
   grandchild running past its own join.
2. **Hierarchical identities.** A task's `k`-th child is
   `parent * 256 + k` with `1 ≤ k ≤ 255` (`childIdentity`, bound to
   `qcore_core::task_execution::nested_child_identity`). A task is named by its
   path of ordinals from the root, and `encode` is injective on admitted
   paths (`encode_injective`), so no two tasks of a run share an identity and
   a worker can name its children without a shared counter.

These are model statements. Source lowering, the Rust checker's per-function
abstract run and the emitted C runtime are correspondence boundaries bound by
vectors and by the native comparison, not by these theorems.
-/
namespace QCore.NestedTaskWorkers

/-! ## The completion guard -/

/-- The ledger's completion guard: no open scope, no pending reservation and
no unjoined child. -/
def canComplete (openScopes pendingReservations unjoinedChildren : Nat) : Bool :=
  openScopes == 0 && pendingReservations == 0 && unjoinedChildren == 0

theorem canComplete_iff (openScopes pendingReservations unjoinedChildren : Nat) :
    canComplete openScopes pendingReservations unjoinedChildren = true ↔
      openScopes = 0 ∧ pendingReservations = 0 ∧ unjoinedChildren = 0 := by
  simp [canComplete, Bool.and_eq_true, beq_iff_eq, and_assoc]

theorem unjoined_child_blocks_completion (openScopes pendingReservations n : Nat) :
    canComplete openScopes pendingReservations (n + 1) = false := by
  simp [canComplete]

/-! ## The nested join discipline -/

inductive Phase where
  | absent
  | active
  | completed
  | joined
  deriving DecidableEq, Repr

structure TaskState where
  phase : Nat → Phase
  parent : Nat → Option Nat

/-- A child that is still running or completed and uncollected. -/
def live (s : TaskState) (task : Nat) : Prop :=
  s.phase task = .active ∨ s.phase task = .completed

def update (f : Nat → α) (key : Nat) (value : α) : Nat → α :=
  fun other => if other = key then value else f other

/-- The root (task 0) is active and nothing else exists. -/
def initial : TaskState where
  phase := fun task => if task = 0 then .active else .absent
  parent := fun _ => none

/-- One step of the ledger: a creation by an active parent of a fresh child, a
completion guarded by "no live child", or the creator's join of its completed
child. Scopes and reservations are abstracted into the completion guard,
which is what `canComplete` decides. -/
inductive Step : TaskState → TaskState → Prop where
  | spawn (s : TaskState) (creator child : Nat)
      (active : s.phase creator = .active) (fresh : s.phase child = .absent) :
      Step s { phase := update s.phase child .active
               parent := update s.parent child (some creator) }
  | complete (s : TaskState) (task : Nat)
      (active : s.phase task = .active) (notRoot : task ≠ 0)
      (quiet : ∀ child, s.parent child = some task → ¬ live s child) :
      Step s { s with phase := update s.phase task .completed }
  | join (s : TaskState) (creator child : Nat)
      (active : s.phase creator = .active) (owned : s.parent child = some creator)
      (done : s.phase child = .completed) :
      Step s { s with phase := update s.phase child .joined }

inductive Reachable : TaskState → Prop where
  | init : Reachable initial
  | step {s t : TaskState} : Reachable s → Step s t → Reachable t

/-- The invariant: a task that has finished (completed or joined) has only
joined children among the tasks that exist, and an absent task is nobody's
child and has no children. -/
structure Invariant (s : TaskState) : Prop where
  finished_children_joined :
    ∀ task child, (s.phase task = .completed ∨ s.phase task = .joined) →
      s.parent child = some task → s.phase child = .joined
  absent_has_no_parent : ∀ task, s.phase task = .absent → s.parent task = none
  absent_has_no_children :
    ∀ task child, s.phase task = .absent → s.parent child ≠ some task

theorem invariant_initial : Invariant initial where
  finished_children_joined := by
    intro task child _ owned
    simp [initial] at owned
  absent_has_no_parent := by
    intro task _
    rfl
  absent_has_no_children := by
    intro task child _ owned
    simp [initial] at owned

theorem invariant_step {s t : TaskState} (inv : Invariant s) (step : Step s t) :
    Invariant t := by
  cases step with
  | spawn creator child active fresh =>
    have creatorNe : creator ≠ child := by
      intro same
      rw [same] at active
      rw [active] at fresh
      cases fresh
    refine ⟨?_, ?_, ?_⟩
    · intro task grand finished owned
      simp only [update] at finished owned ⊢
      by_cases grandIs : grand = child
      · subst grandIs
        simp at owned
        subst owned
        simp [creatorNe] at finished
        rw [active] at finished
        cases finished with
        | inl h => cases h
        | inr h => cases h
      · simp [grandIs] at owned ⊢
        by_cases taskIs : task = child
        · subst taskIs
          exact absurd owned (inv.absent_has_no_children task grand fresh)
        · simp [taskIs] at finished
          exact inv.finished_children_joined task grand finished owned
    · intro task absent
      simp only [update] at absent ⊢
      by_cases taskIs : task = child
      · subst taskIs
        simp at absent
      · simp [taskIs] at absent ⊢
        exact inv.absent_has_no_parent task absent
    · intro task grand absent
      simp only [update] at absent ⊢
      by_cases taskIs : task = child
      · subst taskIs
        simp at absent
      · simp [taskIs] at absent
        by_cases grandIs : grand = child
        · subst grandIs
          simp
          intro same
          subst same
          rw [active] at absent
          cases absent
        · simp [grandIs]
          exact inv.absent_has_no_children task grand absent
  | complete task active notRoot quiet =>
    refine ⟨?_, ?_, ?_⟩
    · intro finishedTask child finished owned
      simp only [update] at finished ⊢
      by_cases childIs : child = task
      · -- `task` was active, so it is not a child of a finished task.
        subst childIs
        by_cases finishedIs : finishedTask = child
        · subst finishedIs
          -- a task is never its own parent: it would be its own live child
          exact absurd (Or.inl active) (quiet finishedTask owned)
        · simp [finishedIs] at finished
          have joined := inv.finished_children_joined finishedTask child finished owned
          rw [joined] at active
          cases active
      · simp [childIs]
        by_cases finishedIs : finishedTask = task
        · subst finishedIs
          -- the completed task's children are not live, and they exist
          have notLive := quiet child owned
          cases phase : s.phase child with
          | absent =>
            exact absurd owned (by rw [inv.absent_has_no_parent child phase]; simp)
          | active => exact absurd (Or.inl phase) notLive
          | completed => exact absurd (Or.inr phase) notLive
          | joined => rfl
        · simp [finishedIs] at finished
          exact inv.finished_children_joined finishedTask child finished owned
    · intro other absent
      simp only [update] at absent
      by_cases otherIs : other = task
      · subst otherIs
        simp at absent
      · simp [otherIs] at absent
        exact inv.absent_has_no_parent other absent
    · intro other child absent
      simp only [update] at absent
      by_cases otherIs : other = task
      · subst otherIs
        simp at absent
      · simp [otherIs] at absent
        exact inv.absent_has_no_children other child absent
  | join creator child active owned done =>
    refine ⟨?_, ?_, ?_⟩
    · intro finishedTask grand finished parentIs
      simp only [update] at finished ⊢
      by_cases grandIs : grand = child
      · simp [grandIs]
      · simp [grandIs]
        by_cases finishedIs : finishedTask = child
        · subst finishedIs
          exact inv.finished_children_joined finishedTask grand (Or.inl done) parentIs
        · simp [finishedIs] at finished
          exact inv.finished_children_joined finishedTask grand finished parentIs
    · intro other absent
      simp only [update] at absent
      by_cases otherIs : other = child
      · subst otherIs
        simp at absent
      · simp [otherIs] at absent
        exact inv.absent_has_no_parent other absent
    · intro other grand absent
      simp only [update] at absent
      by_cases otherIs : other = child
      · subst otherIs
        simp at absent
      · simp [otherIs] at absent
        exact inv.absent_has_no_children other grand absent

theorem reachable_invariant {s : TaskState} (reach : Reachable s) : Invariant s := by
  induction reach with
  | init => exact invariant_initial
  | step _ step inv => exact invariant_step inv step

/-- Every child of a completed or joined task has been joined. -/
theorem completed_task_children_joined {s : TaskState} (reach : Reachable s)
    {task child : Nat} (finished : s.phase task = .completed ∨ s.phase task = .joined)
    (owned : s.parent child = some task) : s.phase child = .joined :=
  (reachable_invariant reach).finished_children_joined task child finished owned

/-- `descendant d a`: `d` was created, transitively, by `a`. -/
inductive Descendant (s : TaskState) : Nat → Nat → Prop where
  | child {d a : Nat} : s.parent d = some a → Descendant s d a
  | trans {d m a : Nat} : s.parent d = some m → Descendant s m a → Descendant s d a

/-- **The nested join discipline.** Once a task is joined, every task it
created, at any depth, has been joined too: a nested worker never leaves a
grandchild running past its own join. -/
theorem joined_subtree_is_fully_joined {s : TaskState} (reach : Reachable s)
    {task d : Nat} (joined : s.phase task = .joined) (below : Descendant s d task) :
    s.phase d = .joined := by
  induction below with
  | child owned => exact completed_task_children_joined reach (Or.inr joined) owned
  | trans owned _ ih => exact completed_task_children_joined reach (Or.inr (ih joined)) owned

/-- A completed but not yet joined task has likewise joined its whole
subtree, so the creator's join collects a quiescent subtree. -/
theorem completed_subtree_is_fully_joined {s : TaskState} (reach : Reachable s)
    {task d : Nat} (completed : s.phase task = .completed) (below : Descendant s d task) :
    s.phase d = .joined := by
  induction below with
  | child owned => exact completed_task_children_joined reach (Or.inl completed) owned
  | trans owned _ ih =>
    exact completed_task_children_joined reach (Or.inr (ih completed)) owned

/-! ## Hierarchical identities -/

/-- The identity of `parent`'s `ordinal`-th child. -/
def childIdentity (parent ordinal : Nat) : Nat := parent * 256 + ordinal

/-- The ordinals the scheme admits: `1 ≤ k ≤ 255`. -/
def ordinalAdmitted (ordinal : Nat) : Bool := decide (1 ≤ ordinal ∧ ordinal ≤ 255)

/-- A task's identity from its ordinal path, innermost ordinal first; the
root is the empty path. -/
def encode : List Nat → Nat
  | [] => 0
  | ordinal :: rest => childIdentity (encode rest) ordinal

def admittedPath (path : List Nat) : Prop := ∀ ordinal ∈ path, 1 ≤ ordinal ∧ ordinal ≤ 255

theorem childIdentity_ne_root {parent ordinal : Nat} (admitted : 1 ≤ ordinal) :
    childIdentity parent ordinal ≠ 0 := by
  unfold childIdentity
  omega

theorem childIdentity_injective {p q k l : Nat} (hk : k ≤ 255) (hl : l ≤ 255)
    (same : childIdentity p k = childIdentity q l) : p = q ∧ k = l := by
  unfold childIdentity at same
  omega

/-- **No two tasks share an identity.** Distinct admitted ordinal paths
encode to distinct identities. -/
theorem encode_injective :
    ∀ (first second : List Nat), admittedPath first → admittedPath second →
      encode first = encode second → first = second
  | [], [], _, _, _ => rfl
  | [], ordinal :: rest, _, admitted, same => by
      have bound := admitted ordinal (List.mem_cons_self ..)
      exact absurd same.symm (childIdentity_ne_root bound.1)
  | ordinal :: rest, [], admitted, _, same => by
      have bound := admitted ordinal (List.mem_cons_self ..)
      exact absurd same (childIdentity_ne_root bound.1)
  | k :: first, l :: second, admittedFirst, admittedSecond, same => by
      have boundK := admittedFirst k (List.mem_cons_self ..)
      have boundL := admittedSecond l (List.mem_cons_self ..)
      have split := childIdentity_injective boundK.2 boundL.2 same
      have restFirst : admittedPath first := fun o mem =>
        admittedFirst o (List.mem_cons_of_mem _ mem)
      have restSecond : admittedPath second := fun o mem =>
        admittedSecond o (List.mem_cons_of_mem _ mem)
      rw [split.2, encode_injective first second restFirst restSecond split.1]

/-- The root's children keep the identities `1, 2, …` they had before
nesting. -/
theorem root_children_unchanged (ordinal : Nat) : childIdentity 0 ordinal = ordinal := by
  simp [childIdentity]

/-- An identity at depth at most four stays below `2^32`, the range a Buffer
generation `identity * 2^32 + n` needs. -/
theorem encode_bound :
    ∀ (path : List Nat), admittedPath path → encode path < 256 ^ path.length
  | [], _ => by simp [encode]
  | ordinal :: rest, admitted => by
      have bound := admitted ordinal (List.mem_cons_self ..)
      have restBound := encode_bound rest (fun o mem => admitted o (List.mem_cons_of_mem _ mem))
      simp only [encode, childIdentity, List.length_cons, Nat.pow_succ]
      have : encode rest + 1 ≤ 256 ^ rest.length := restBound
      have step : (encode rest + 1) * 256 ≤ 256 ^ rest.length * 256 :=
        Nat.mul_le_mul_right 256 this
      omega

theorem depth_four_fits_u32 (path : List Nat) (admitted : admittedPath path)
    (shallow : path.length ≤ 4) : encode path < 4294967296 := by
  have bound := encode_bound path admitted
  have : 256 ^ path.length ≤ 256 ^ 4 := Nat.pow_le_pow_right (by decide) shallow
  have : (256 : Nat) ^ 4 = 4294967296 := by decide
  omega

end QCore.NestedTaskWorkers
