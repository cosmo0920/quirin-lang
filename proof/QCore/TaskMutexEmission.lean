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

import QCore.TaskMutexShareSource

/-! # Rendering the task route's mutex-shared Buffer in C (card MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE)

`qcore_core::task_mutex_c_emit` renders the traces `source.task-mutex.v1`
checked: the normal exit and one failure path per fallible site, all with each
child's body placed directly after its spawn. This module models the shape
gate (`child_segments`, `failure_edge`) and the emitted control flow.

* `everyExecutionIsACheckedTrace`: whichever fallible operations fail, one run
  of the emitted program performs exactly the events of the normal trace or of
  one failure trace. Failures compose to nothing new, because the first one
  leaves the program.
* `everyExecutionIsKernelAdmitted`: so, when the custody kernel admits every
  published trace, it admits every execution.
* `aRunningChildIsAlone`: between a child's spawn and its completion every
  event is that child's.

## Not proved here

This is a model of the emitter's control flow, not a refinement theorem about
C. Three premises are kept by review, by the emitted text's assertions and by
the native runs (constraint 28): that each C statement performs the event it is
rendered from; that the turn protocol runs a child's body between its spawn and
its completion; and that the Rust gate is this one. Nothing is claimed about
contention, another schedule or the C memory model: the program realises one
order by construction. -/

namespace QCore.TaskMutexEmission

open QCore.Concurrency.MutexInvariant
open QCore.TaskMutexShare
open QCore.TaskMutexShareSource

/-! ### 1. The rendered shape -/

/-- The task that performs an event: `ComposedEvent::actor`. -/
def actor : CEvent → TaskId
  | .acquire _ => 0
  | .enterScope t _ | .exitScope t _ | .protect t _ _ _ | .lock t _ _
  | .openInvariant t _ | .closeInvariant t _ _ | .closeUnwritten t _ | .unlock t _
  | .access t _ _ _ | .unprotect t _ | .drop t _ => t
  | .spawn p _ _ _ => p
  | .join p _ => p
  | .complete c => c

/-- `child_event`: what a child's body may contain. -/
def childEvent : CEvent → Bool
  | .lock _ _ _ | .openInvariant _ _ | .closeInvariant _ _ _ | .closeUnwritten _ _
  | .unlock _ _ | .access _ _ _ _ => true
  | _ => false

/-- `release_event`: what a failure edge may contain. -/
def releaseEvent : CEvent → Bool
  | .join _ _ | .unprotect _ _ | .drop _ _ | .exitScope _ _ => true
  | _ => false

/-- The allocation and the spawn, the two operations that can fail. -/
def fallible : CEvent → Bool
  | .acquire _ | .spawn _ _ _ _ => true
  | _ => false

/-- `child_segments`' scan; the state is the child whose body is open. -/
def scan : Option TaskId → List CEvent → Bool
  | none, [] => true
  | some _, [] => false
  | none, .spawn p _ c _ :: rest => p == 0 && c != 0 && scan (some c) rest
  | none, .complete _ :: _ => false
  | none, e :: rest => actor e == 0 && scan none rest
  | some c, .complete done :: rest => done == c && scan none rest
  | some c, e :: rest => childEvent e && actor e == c && scan (some c) rest

/-- `child_segments` admits the trace. -/
def contiguous (tr : List CEvent) : Bool := scan none tr

/-- `failure_edge`: the normal trace up to the site, then the creator's
release. -/
def edgeOk (normal : List CEvent) (site : Nat) (failure : List CEvent) : Bool :=
  decide (failure.take site = normal.take site) &&
    (failure.drop site).all (fun e => releaseEvent e && actor e == 0)

private theorem scan_reaches_child {p sc c : Nat} {sh : List Share} {rest : List CEvent} :
    ∀ (pre : List CEvent) (st : Option TaskId),
      scan st (pre ++ .spawn p sc c sh :: rest) = true → scan (some c) rest = true
  | [], none, h => by
      simp only [List.nil_append, scan, Bool.and_eq_true] at h
      exact h.2
  | [], some _, h => by simp [scan, childEvent] at h
  | e :: pre, none, h => by
      cases e <;> simp only [List.cons_append, scan, Bool.and_eq_true] at h <;>
        first
          | exact scan_reaches_child pre _ h.2
          | cases h
  | e :: pre, some d, h => by
      cases e <;> simp only [List.cons_append, scan, Bool.and_eq_true] at h <;>
        exact scan_reaches_child pre _ h.2

private theorem scan_open_child {c : TaskId} {post : List CEvent} :
    ∀ mid : List CEvent, (∀ e ∈ mid, ∀ d, e ≠ .complete d) →
      scan (some c) (mid ++ .complete c :: post) = true →
        ∀ e ∈ mid, childEvent e = true ∧ actor e = c
  | [], _, _, e, mem => by cases mem
  | f :: mid, open_, h, e, mem => by
      have step : childEvent f = true ∧ actor f = c ∧
          scan (some c) (mid ++ .complete c :: post) = true := by
        cases f <;> simp only [List.cons_append, scan, Bool.and_eq_true, beq_iff_eq] at h <;>
          first
            | exact ⟨h.1.1, h.1.2, h.2⟩
            | exact absurd rfl (open_ _ List.mem_cons_self _)
      rcases List.mem_cons.mp mem with rfl | mem
      · exact ⟨step.1, step.2.1⟩
      · exact scan_open_child mid (fun e m => open_ e (List.mem_cons_of_mem _ m)) step.2.2 e mem

/-- **A running child is alone.** In a rendered trace every event between a
child's spawn and its completion is a section or a reach of that child. The
creator performs none, so the emitted program is no evidence about contention. -/
theorem aRunningChildIsAlone {pre mid post : List CEvent} {p sc c : Nat} {sh : List Share}
    (rendered : contiguous (pre ++ .spawn p sc c sh :: (mid ++ .complete c :: post)) = true)
    (running : ∀ e ∈ mid, ∀ d, e ≠ .complete d) :
    ∀ e ∈ mid, childEvent e = true ∧ actor e = c :=
  scan_open_child mid running (scan_reaches_child pre none rendered)

/-! ### 2. The emitted control flow -/

/-- The entry's statements: an operation that cannot fail, or a fallible one
with the branch that runs, and leaves, when it does. The index is its position
in the normal trace. -/
inductive Stmt where
  | perform (e : CEvent)
  | attempt (index : Nat) (e : CEvent) (failed : List CEvent)

/-- `emit_task_mutex_c11`'s loop over the normal trace. -/
def emitFrom (failures : Nat → List CEvent) : Nat → List CEvent → List Stmt
  | _, [] => []
  | i, e :: rest =>
    (if fallible e then .attempt i e ((failures i).drop i) else .perform e) ::
      emitFrom failures (i + 1) rest

def emit (failures : Nat → List CEvent) (normal : List CEvent) : List Stmt :=
  emitFrom failures 0 normal

/-- One run. `fails` says which fallible operations would fail if reached. -/
def exec (fails : Nat → Bool) : List Stmt → List CEvent
  | [] => []
  | .perform e :: rest => e :: exec fails rest
  | .attempt i e failed :: rest => if fails i then failed else e :: exec fails rest

private theorem exec_from (failures : Nat → List CEvent) (fails : Nat → Bool)
    (normal : List CEvent)
    (edges : ∀ i e, normal[i]? = some e → fallible e = true →
      edgeOk normal i (failures i) = true) :
    ∀ (rest pre : List CEvent), normal = pre ++ rest →
      pre ++ exec fails (emitFrom failures pre.length rest) = normal ∨
        ∃ i e, normal[i]? = some e ∧ fallible e = true ∧ fails i = true ∧
          pre ++ exec fails (emitFrom failures pre.length rest) = failures i := by
  intro rest
  induction rest with
  | nil => intro pre split; left; simpa [emitFrom, exec] using split.symm
  | cons e rest ih =>
    intro pre split
    have next := ih (pre ++ [e]) (by simp [split])
    simp only [List.length_append, List.length_cons, List.length_nil, Nat.zero_add,
      List.append_assoc, List.singleton_append] at next
    cases hf : fallible e with
    | false => simpa [emitFrom, exec, hf] using next
    | true =>
      cases hx : fails pre.length with
      | false => simpa [emitFrom, exec, hf, hx] using next
      | true =>
        right
        have here : normal[pre.length]? = some e := by simp [split]
        have edge := edges _ _ here hf
        simp only [edgeOk, Bool.and_eq_true, decide_eq_true_eq] at edge
        refine ⟨pre.length, e, here, hf, hx, ?_⟩
        have front : (failures pre.length).take pre.length = pre := by
          rw [edge.1, split]; simp
        calc pre ++ exec fails (emitFrom failures pre.length (e :: rest))
            = pre ++ (failures pre.length).drop pre.length := by
              simp [emitFrom, exec, hf, hx]
          _ = (failures pre.length).take pre.length ++
                (failures pre.length).drop pre.length := by rw [front]
          _ = failures pre.length := List.take_append_drop _ _

/-- **Every execution is a checked trace.** Whichever fallible operations
fail, one run performs exactly the normal trace, or exactly the failure trace
of a fallible site that failed. -/
theorem everyExecutionIsACheckedTrace (failures : Nat → List CEvent)
    (fails : Nat → Bool) (normal : List CEvent)
    (edges : ∀ i e, normal[i]? = some e → fallible e = true →
      edgeOk normal i (failures i) = true) :
    exec fails (emit failures normal) = normal ∨
      ∃ i e, normal[i]? = some e ∧ fallible e = true ∧ fails i = true ∧
        exec fails (emit failures normal) = failures i := by
  simpa [emit] using exec_from failures fails normal edges normal [] rfl

/-- With no failure the run is the normal trace. -/
theorem theUnfailedExecutionIsTheNormalTrace (failures : Nat → List CEvent)
    (normal : List CEvent) : exec (fun _ => false) (emit failures normal) = normal := by
  have go : ∀ (rest : List CEvent) (i : Nat),
      exec (fun _ => false) (emitFrom failures i rest) = rest := by
    intro rest
    induction rest with
    | nil => intro i; rfl
    | cons e rest ih =>
      intro i
      cases hf : fallible e <;> simp [emitFrom, exec, hf, ih]
  exact go normal 0

/-- **Every execution is kernel-admitted**, when every published trace is, so
the lender keeps the Buffer's custody while it is shared along each of them
(`TaskMutexShare.theLenderKeepsCustodyWhileShared`). -/
theorem everyExecutionIsKernelAdmitted (failures : Nat → List CEvent)
    (fails : Nat → Bool) (normal : List CEvent) (s : KState)
    (edges : ∀ i e, normal[i]? = some e → fallible e = true →
      edgeOk normal i (failures i) = true)
    (normalAdmitted : (krun s normal).isSome = true)
    (failuresAdmitted : ∀ i e, normal[i]? = some e → fallible e = true →
      (krun s (failures i)).isSome = true) :
    (krun s (exec fails (emit failures normal))).isSome = true := by
  rcases everyExecutionIsACheckedTrace failures fails normal edges with h | ⟨i, e, at_, hf, _, h⟩
  · rw [h]; exact normalAdmitted
  · rw [h]; exact failuresAdmitted i e at_ hf

/-! ### 3. CT46's composed shape

The two failure paths of `compiler/tests/fixtures/task_mutex_share/ct46_task_buffer.qr`,
children after their spawns. `compiler/tests/ct46_task_buffer_composed_leg.rs`
renders the lowered traces and requires them to equal these literals; the
normal path is `TaskMutexShareSource.ct46TaskBufferTrace`. The allocation's
failure path is empty: nothing was acquired. -/

def ct46SpawnFailsTrace : List CEvent :=
  -- BEGIN ct46SpawnFailsTrace
  [
  .acquire 1,
  .protect 0 1 1 1,
  .enterScope 0 1,
  .unprotect 0 1,
  .drop 0 1,
  .exitScope 0 1
  ]
  -- END ct46SpawnFailsTrace

/-- The failure trace of each fallible position of CT46's normal trace. -/
def ct46Failures : Nat → List CEvent
  | 3 => ct46SpawnFailsTrace
  | _ => []

/-- CT46's traces have the rendered shape, and the kernel admits them all. -/
theorem ct46HasTheRenderedShape :
    contiguous ct46TaskBufferTrace = true ∧
      (∀ i ∈ List.range ct46TaskBufferTrace.length,
        (ct46TaskBufferTrace[i]?.map fallible) = some true →
          edgeOk ct46TaskBufferTrace i (ct46Failures i) = true ∧
          (krun ⟨[], [], []⟩ (ct46Failures i)).isSome = true) := by
  decide

/-- **CT46's emitted program performs only admitted traces**, whichever of its
allocation and its spawn fails. -/
theorem ct46EveryExecutionIsKernelAdmitted (fails : Nat → Bool) :
    (krun ⟨[], [], []⟩ (exec fails (emit ct46Failures ct46TaskBufferTrace))).isSome = true := by
  have facts := ct46HasTheRenderedShape.2
  have at_ : ∀ i e, ct46TaskBufferTrace[i]? = some e → fallible e = true →
      edgeOk ct46TaskBufferTrace i (ct46Failures i) = true ∧
        (krun ⟨[], [], []⟩ (ct46Failures i)).isSome = true := by
    intro i e here hf
    have bound : i < ct46TaskBufferTrace.length := (List.getElem?_eq_some_iff.mp here).1
    exact facts i (List.mem_range.mpr bound) (by simp [here, hf])
  exact everyExecutionIsKernelAdmitted ct46Failures fails ct46TaskBufferTrace _
    (fun i e h f => (at_ i e h f).1) ct46TaskBufferKernelAdmits
    (fun i e h f => (at_ i e h f).2)

/-! ### 4. Source-spelled write values (card TASK-MUTEX-CONCURRENT-EMISSION-REACH)

A source `write` may name an explicit `i32` literal (`write NAME [with GUARD] = INT;`),
carried by event index in `TaskMutexProgram::writes` to both the serial and concurrent
C11 programs and to `interpret_task_mutex`. Because a failure edge equals `normal.take site`
followed only by release events (none of which is a write), every write event on any
failure edge occurs at the exact same index as in `normal`, so indexing `writes` by the
normal trace's event index is exact for every path. -/

/-- Whether an event is a Buffer write (`ComposedEvent::Access { Write }`). -/
def isWrite : CEvent → Bool
  | .access _ _ .write _ => true
  | _ => false

/-- `plan`'s write-value gate: every entry `(i, _)` names a write event of `normal`. -/
def writesOk (normal : List CEvent) (writes : List (Nat × Int)) : Bool :=
  writes.all (fun p => match normal[p.1]? with | some e => isWrite e | none => false)

/-- `fill_value`: the positional fill when no explicit value was spelled. -/
def fillValue (index : Nat) : Int :=
  1000 + Int.ofNat (index % 251)

/-- `write_value`: the explicit value when present, or `fillValue`. -/
def writeValue (writes : List (Nat × Int)) (index : Nat) : Int :=
  match writes.find? (fun p => p.1 == index) with
  | some (_, v) => v
  | none => fillValue index

/-- No release event is a write. -/
theorem releaseEventNotWrite (e : CEvent) (h : releaseEvent e = true) :
    isWrite e = false := by
  cases e <;> simp [releaseEvent, isWrite] at h ⊢

/-- **Every write on a failure edge sits inside the normal prefix at the same index**,
so `writeValue writes j` resolves to the exact same value on the failure trace as on
`normal`. -/
theorem failureWriteMatchesNormal {normal failure : List CEvent} {site j : Nat} {e : CEvent}
    (edge : edgeOk normal site failure = true)
    (at_ : failure[j]? = some e)
    (hw : isWrite e = true) :
    j < site ∧ normal[j]? = some e := by
  simp only [edgeOk, Bool.and_eq_true, decide_eq_true_eq] at edge
  by_cases hlt : j < site
  · refine ⟨hlt, ?_⟩
    have htake : (failure.take site)[j]? = failure[j]? := by rw [List.getElem?_take]; simp [hlt]
    have hntake : (normal.take site)[j]? = normal[j]? := by rw [List.getElem?_take]; simp [hlt]
    rw [← hntake, ← edge.1, htake, at_]
  · have hsum : site + (j - site) = j := by omega
    have hdrop : (failure.drop site)[j - site]? = some e := by
      rw [List.getElem?_drop, hsum]
      exact at_
    have hmem : e ∈ failure.drop site := List.mem_of_getElem? hdrop
    have hall := List.all_eq_true.mp edge.2 e hmem
    simp only [Bool.and_eq_true] at hall
    have hnw := releaseEventNotWrite e hall.1
    rw [hnw] at hw
    cases hw

/-- When `(i, v)` is at the head of `writes`, `writeValue` returns `v`. -/
theorem writeValueUsesExplicit (i : Nat) (v : Int) (rest : List (Nat × Int)) :
    writeValue ((i, v) :: rest) i = v := by
  simp [writeValue]

/-- When `i` is absent from `writes`, `writeValue` falls back to `fillValue i`. -/
theorem writeValueFallsBackToFill (writes : List (Nat × Int)) (i : Nat)
    (h : ∀ p ∈ writes, p.1 ≠ i) :
    writeValue writes i = fillValue i := by
  induction writes with
  | nil => rfl
  | cons p rest ih =>
    have hne : (p.1 == i) = false := beq_eq_false_iff_ne.mpr (h p List.mem_cons_self)
    simpa [writeValue, hne] using ih (fun q hq => h q (List.mem_cons_of_mem _ hq))

/-- `writesOk` refuses an entry naming a non-write event or an out-of-bounds index. -/
theorem writesOkRefusesNonWrite (normal : List CEvent) (i : Nat) (v : Int)
    (h : match normal[i]? with | some e => isWrite e = false | none => True) :
    writesOk normal [(i, v)] = false := by
  cases hget : normal[i]? with
  | none => simp [writesOk, hget]
  | some e =>
    rw [hget] at h
    simp [writesOk, hget, h]

end QCore.TaskMutexEmission
