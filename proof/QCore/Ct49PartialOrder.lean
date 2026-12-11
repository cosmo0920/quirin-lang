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

/-!
# CT49 — declared partial-order relation bound to the case's own stream

CT49's scenario is `Independent event order differs between C and interpreter`
(spec §55, semantic profile `ComposedStdIoTasksV1`, expected `Validate partial
order, not exact total trace`). Unlike total-trace legs, the property here is
the declared `qcore.obs-reordering.v1` equivalence relation (`QCore.ObsReordering`)
on CT49's stderr observation stream:

* Three windows `[1, 8, 1]`: a leading parent barrier (`[INFO] 0`), a
  concurrent window of three emitters (worker 1's 3 lines, worker 2's 3 lines,
  parent's 2 lines), and a trailing parent barrier (`[INFO] 11`).
* **Genuine partial order (`¬ Strict`)**: an interleaved rendering where
  distinct emitters commute differs from the reference order yet satisfies
  `Equiv`.
* **Non-vacuous**: reversing two lines of one emitter (`ct49ReversedWorker`) or
  moving a record across a barrier (`ct49BarrierCrossed`) violates `Equiv`.
* **Soundness on CT49's stream**: every admitted rendering preserves every
  emitter's program order (`equiv_preserves_emitter_projection`) and carries
  both end barriers across unchanged (`equiv_preserves_barriers`).
* **Strict control (`parent_only.qr`)**: moving every line into the parent
  yields a strict stream where `Equiv` reduces to byte equality.

What this does **not** establish: native scheduler behavior or data-race
freedom (covered only by `run_reordering_partial_order`'s 16 sanitized runs),
or verified Rust-to-Lean extraction.
-/

namespace QCore.Ct49PartialOrder

open QCore.ObsReordering

def digestModulus : Nat := 18446744073709551616
def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003

def encodeEmitter : Emitter → Nat
  | .parent => 0
  | .worker k => 1 + k

def encodeRecord (r : Record) : Nat :=
  1 + 16 * (encodeEmitter r.1 + 16 * r.2)

def mixWindow (acc : Nat) (w : Window) : Nat :=
  let started := (acc * digestMul + w.length + 1) % digestModulus
  w.foldl (fun a r => (a * digestMul + encodeRecord r + 1) % digestModulus) started

def mixStream (s : Stream) : Nat :=
  s.foldl mixWindow digestSeed

/-- CT49's declared stderr stream, encoded as `(level * 100 + value)` where
`INFO = 1, WARN = 2, FATAL = 3`. -/
def ct49StderrStream : Stream :=
  [ [(.parent, 100)],
    [(.worker 1, 111), (.worker 1, 211), (.worker 1, 311),
     (.worker 2, 122), (.worker 2, 222), (.worker 2, 322),
     (.parent, 109), (.parent, 209)],
    [(.parent, 111)] ]

/-- An interleaved rendering of CT49's concurrent window: each emitter's own
order is preserved, while distinct emitters interleave. -/
def ct49Interleaved : Stream :=
  [ [(.parent, 100)],
    [(.parent, 109), (.worker 2, 122), (.worker 1, 111),
     (.worker 2, 222), (.parent, 209), (.worker 1, 211),
     (.worker 2, 322), (.worker 1, 311)],
    [(.parent, 111)] ]

/-- Non-vacuity witness 1: reverses two lines of `worker 1` inside window 1. -/
def ct49ReversedWorker : Stream :=
  [ [(.parent, 100)],
    [(.worker 1, 211), (.worker 1, 111), (.worker 1, 311),
     (.worker 2, 122), (.worker 2, 222), (.worker 2, 322),
     (.parent, 109), (.parent, 209)],
    [(.parent, 111)] ]

/-- Non-vacuity witness 2: moves a concurrent record across the trailing barrier. -/
def ct49BarrierCrossed : Stream :=
  [ [(.parent, 100)],
    [(.worker 1, 111), (.worker 1, 211), (.worker 1, 311),
     (.worker 2, 122), (.worker 2, 222), (.worker 2, 322),
     (.parent, 109), (.parent, 111)],
    [(.parent, 209)] ]

/-- Control (`parent_only.qr`): every line written by the parent, so every
window is a single-emitter barrier. -/
def ct49ParentOnlyStream : Stream :=
  [ [(.parent, 100)],
    [(.parent, 109)],
    [(.parent, 209)],
    [(.parent, 111)] ]

theorem ct49_stream_digest : mixStream ct49StderrStream = 10286653782994154234 := by decide

theorem ct49_window_sizes : ct49StderrStream.map List.length = [1, 8, 1] := by decide

theorem ct49_interleaved_is_admitted : Equiv ct49StderrStream ct49Interleaved :=
  (decideEquiv_correct ct49StderrStream ct49Interleaved).1 (by decide)

theorem ct49_interleaved_differs_from_reference : ct49Interleaved ≠ ct49StderrStream := by decide

/-- CT49's declared relation is genuinely a partial order, not byte equality. -/
theorem ct49_is_not_strict : ¬ Strict ct49StderrStream := by
  intro hStrict
  have hEq := (strict_iff_byte_equality hStrict (t := ct49Interleaved)).1 ct49_interleaved_is_admitted
  exact ct49_interleaved_differs_from_reference hEq.symm

/-- Non-vacuous: reversing two lines of one emitter is refused. -/
theorem ct49_reversed_worker_is_refused : ¬ Equiv ct49StderrStream ct49ReversedWorker := by
  intro hEq
  have hDec := (decideEquiv_correct ct49StderrStream ct49ReversedWorker).2 hEq
  exact absurd hDec (by decide)

/-- Non-vacuous: crossing a barrier is refused. -/
theorem ct49_barrier_crossing_is_refused : ¬ Equiv ct49StderrStream ct49BarrierCrossed := by
  intro hEq
  have hDec := (decideEquiv_correct ct49StderrStream ct49BarrierCrossed).2 hEq
  exact absurd hDec (by decide)

/-- Every stream admitted by CT49's relation preserves every emitter's order. -/
theorem ct49_preserves_every_emitter_order {observed : Stream}
    (admitted : Equiv ct49StderrStream observed) (e : Emitter) :
    streamProj observed e = streamProj ct49StderrStream e :=
  (equiv_preserves_emitter_projection admitted e).symm

/-- Every stream admitted by CT49's relation preserves both end barriers. -/
theorem ct49_preserves_both_barriers {observed : Stream}
    (admitted : Equiv ct49StderrStream observed) :
    ∀ (h0 : 0 < observed.length) (h2 : 2 < observed.length),
      observed[0] = [(.parent, 100)] ∧ observed[2] = [(.parent, 111)] := by
  intro h0 h2
  have hb := equiv_preserves_barriers admitted
  exact ⟨(hb 0 (by decide) h0 rfl).symm, (hb 2 (by decide) h2 rfl).symm⟩

/-- Control (`parent_only.qr`): every window is a barrier, so the relation is
strict and reduces to exact byte equality. -/
theorem ct49_parent_only_control_is_strict : Strict ct49ParentOnlyStream := by
  apply barriers_are_strict
  intro a ha
  simp only [ct49ParentOnlyStream, List.mem_cons, List.not_mem_nil, or_false] at ha
  rcases ha with rfl | rfl | rfl | rfl <;> rfl

theorem ct49_parent_only_control_is_byte_equality (observed : Stream) :
    Equiv ct49ParentOnlyStream observed ↔ ct49ParentOnlyStream = observed :=
  strict_iff_byte_equality ct49_parent_only_control_is_strict (t := observed)

end QCore.Ct49PartialOrder
