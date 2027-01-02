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

import QCore.PointerStore

/-!
# Soundness boundary for pointer-store W4 summary withholding
(card `CG11-POINTER-STORE-SUMMARY-MODE`, gateway rule 10v)

Complements `QCore.PointerStore` by formalizing the W4 summary publication gate
implemented in `crates/qcore-c-gateway/src/pointer_store.rs`
(`has_pointer_store`) and `crates/qcore-c-gateway/src/legacy_summary.rs`
(`observations_match_class_with_declared_const_dropped`):

* **Withholding gate (`hasPointerStore`, `w4SummaryGate`).** Any callee body
  containing an admitted pointer store (other than a frame-local zero
  initializer that cannot touch a caller's object) satisfies
  `hasPointerStore body = true` and publishes **no** plain W4 `Borrowed`
  summary (`PublishedSummary.none`), even when the callee itself certifies
  `Safe` on its own.
* **Fail-closed caller verdict (`analyzeCallerCall`).** Every caller invoking a
  callee whose W4 summary was withheld receives an uncontracted-call refusal
  (`Verdict.unknown`), never `Verdict.safe`.
* **Positive control.** A callee containing only scalar stores (`p->count = 0;`)
  satisfies `hasPointerStore body = false`, publishes its validated `Borrowed`
  summary, and allows a well-behaved caller to certify `Verdict.safe`.
* **Unsoundness counterexample (`plain_borrowed_hides_caller_leak`).** A
  concrete heap-ownership model shows why publishing a plain `Borrowed` summary
  for `void reset_buf(struct Buf *p) { p->buf = NULL; }` would be unsound: a
  caller that allocates a heap buffer into `p->buf`, calls `reset_buf(p)`, and
  then frees `p->buf` if non-null leaks the allocation under the real semantics,
  yet an unsound `Borrowed` summary (treating `p->buf` as unchanged) would
  falsely certify `Safe`. Withholding the summary keeps the caller `Unknown`.
-/

namespace QCore.PointerStoreSummaryBoundary

open QCore.PointerStore (Value OwnerClass Decision decideStore)

/-! ## 1. Verdicts and callee instructions -/

/-- Four-valued analysis verdict (§L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Abstract CFG instruction relevant to `pointer_store::has_pointer_store`. -/
inductive CalleeInstr where
  /-- A scalar member store (e.g. `p->count = 0;`), not a pointer store. -/
  | scalarStore (field : Nat)
  /-- An admitted pointer store (`LegacyInstruction::PointerStore`).
  `isLocalZeroInit` is `true` iff `store.owner.is_none() && store.value == "null"
  && store.place.ends_with(" (initializer)")` — a frame-local aggregate zero
  initializer that cannot touch any caller-visible object. -/
  | pointerStore (field : Nat) (val : Value) (isLocalZeroInit : Bool)
  /-- Any other pure intraprocedural step. -/
  | otherPure
  deriving DecidableEq, Repr

/-- Whether a single CFG instruction triggers `pointer_store::has_pointer_store`. -/
def instrTriggersGate : CalleeInstr → Bool
  | .pointerStore _ _ false => true
  | _ => false

/-- Abstract `pointer_store::has_pointer_store`: `true` iff the CFG contains an
admitted pointer store that is not a frame-local zero initializer. -/
def hasPointerStore (body : List CalleeInstr) : Bool :=
  body.any instrTriggersGate

/-! ## 2. W4 summary publication gate and caller call-site analysis -/

/-- What the ordinary W4 summary map (`environment.functions`) publishes for an
internal callee. -/
inductive PublishedSummary where
  /-- No ordinary W4 summary published; callers see an uncontracted call. -/
  | none
  /-- Plain W4 `Borrowed` summary (claims no caller pointer slot is overwritten
  and no custody is released or retained). -/
  | borrowed
  deriving DecidableEq, Repr

/-- The W4 summary gate in `observations_match_class_with_declared_const_dropped`:
publishes `.borrowed` only when the callee body is `Safe` and
`hasPointerStore body = false`; otherwise withholds the summary (`.none`). -/
def w4SummaryGate (bodySafe : Bool) (body : List CalleeInstr) : PublishedSummary :=
  if bodySafe && !hasPointerStore body then .borrowed else .none

/-- Caller-side verdict at a call site invoking a callee with published ordinary
summary `s`. An absent summary always produces the fail-closed uncontracted-call
refusal (`.unknown`). -/
def analyzeCallerCall (s : PublishedSummary) (callerBodySafeAfter : Bool) : Verdict :=
  match s with
  | .none => .unknown
  | .borrowed => if callerBodySafeAfter then .safe else .unsafe_

/-! ## 3. Soundness theorems for the W4 withholding gate -/

/-- Any body containing a non-local-initializer pointer store satisfies
`hasPointerStore`. -/
theorem mem_pointerStore_implies_hasPointerStore
    (body : List CalleeInstr) (field : Nat) (val : Value)
    (hmem : CalleeInstr.pointerStore field val false ∈ body) :
    hasPointerStore body = true := by
  unfold hasPointerStore
  exact List.any_eq_true.mpr ⟨.pointerStore field val false, hmem, rfl⟩

/-- Whenever `hasPointerStore body = true`, the W4 gate withholds the summary,
even if the callee body itself certified `Safe`. -/
theorem hasPointerStore_withholds_summary
    (bodySafe : Bool) (body : List CalleeInstr)
    (h : hasPointerStore body = true) :
    w4SummaryGate bodySafe body = .none := by
  simp [w4SummaryGate, h]

/-- A caller invoking any callee with `hasPointerStore body = true` keeps the
uncontracted-call refusal (`Verdict.unknown`). -/
theorem caller_of_pointer_storing_callee_is_unknown
    (bodySafe : Bool) (body : List CalleeInstr) (callerSafeAfter : Bool)
    (h : hasPointerStore body = true) :
    analyzeCallerCall (w4SummaryGate bodySafe body) callerSafeAfter = .unknown := by
  rw [hasPointerStore_withholds_summary bodySafe body h]
  rfl

/-- Fail-closed boundary: a caller of a pointer-storing callee never certifies
`Verdict.safe` via an ordinary W4 summary. -/
theorem caller_of_pointer_storing_callee_never_safe
    (bodySafe : Bool) (body : List CalleeInstr) (callerSafeAfter : Bool)
    (h : hasPointerStore body = true) :
    analyzeCallerCall (w4SummaryGate bodySafe body) callerSafeAfter ≠ .safe := by
  rw [caller_of_pointer_storing_callee_is_unknown bodySafe body callerSafeAfter h]
  intro hc
  cases hc

/-- The `p->buf = NULL` helper (`[.pointerStore 0 .null false]`) is admitted by
rule 10v and certifies `Safe` on its own, yet its caller stays `Unknown` (never
`Safe`). -/
theorem callee_safe_caller_unknown_split (callerSafeAfter : Bool) :
    decideStore .null false .untracked = .admit ∧
    hasPointerStore [.pointerStore 0 .null false] = true ∧
    w4SummaryGate true [.pointerStore 0 .null false] = .none ∧
    analyzeCallerCall (w4SummaryGate true [.pointerStore 0 .null false]) callerSafeAfter = .unknown ∧
    analyzeCallerCall (w4SummaryGate true [.pointerStore 0 .null false]) callerSafeAfter ≠ .safe := by
  refine ⟨rfl, rfl, rfl, rfl, ?_⟩
  intro hc
  cases hc

/-- Control: a body whose instructions are all scalar stores has
`hasPointerStore = false`. -/
theorem scalar_only_has_no_pointer_store (fields : List Nat) :
    hasPointerStore (fields.map CalleeInstr.scalarStore) = false := by
  simp [hasPointerStore, instrTriggersGate]

/-- Control: a safe scalar-only callee (`p->count = 0;`) publishes its W4
`Borrowed` summary, and a well-behaved caller certifies `Safe`. -/
theorem caller_of_scalar_only_callee_certifies_safe (fields : List Nat) :
    w4SummaryGate true (fields.map CalleeInstr.scalarStore) = .borrowed ∧
    analyzeCallerCall (w4SummaryGate true (fields.map CalleeInstr.scalarStore)) true = .safe := by
  have h := scalar_only_has_no_pointer_store fields
  simp [w4SummaryGate, analyzeCallerCall, h]

/-! ## 4. Concrete counterexample: why publishing plain `Borrowed` hides a leak -/

/-- Concrete heap/struct state for a caller holding a struct `p` with pointer
slot `p->buf`. -/
structure HeapState where
  /-- Live (allocated, not yet freed) heap object IDs. -/
  allocated : List Nat
  /-- Current value of `p->buf`. -/
  structBuf : Option Nat
  deriving DecidableEq, Repr

/-- Real semantics of `void reset_buf(struct Buf *p) { p->buf = NULL; }`:
overwrites `p->buf` with `NULL` without freeing its previous target. -/
def overwriteBufNull (st : HeapState) : HeapState :=
  { st with structBuf := none }

/-- Semantics assumed by a hypothetical unsound plain `Borrowed` summary: the
callee leaves `p->buf` and all allocations untouched. -/
def borrowedNoOp (st : HeapState) : HeapState := st

/-- Caller cleanup `if (p->buf) free(p->buf); p->buf = NULL;`. -/
def freeBufIfNonNull (st : HeapState) : HeapState :=
  match st.structBuf with
  | some h => { allocated := st.allocated.erase h, structBuf := none }
  | none => st

/-- Concrete caller:
```c
p->buf = alloc();   // object 1
callee(p);
if (p->buf) free(p->buf);
``` -/
def callerRun (callee : HeapState → HeapState) : HeapState :=
  let st0 : HeapState := { allocated := [1], structBuf := some 1 }
  freeBufIfNonNull (callee st0)

/-- Whether any heap object remains unfreed at caller exit. -/
def hasLeak (st : HeapState) : Bool :=
  !st.allocated.isEmpty

/-- **Counterexample theorem**: under the real semantics of `p->buf = NULL`,
the caller leaks heap object `1`; under a hypothetical plain `Borrowed` summary
(`borrowedNoOp`), the caller appears leak-free and would falsely certify `Safe`.
Withholding the W4 summary via `w4SummaryGate` keeps the caller `Unknown`. -/
theorem plain_borrowed_hides_caller_leak :
    hasLeak (callerRun overwriteBufNull) = true ∧
    hasLeak (callerRun borrowedNoOp) = false ∧
    analyzeCallerCall .borrowed (!hasLeak (callerRun borrowedNoOp)) = .safe ∧
    analyzeCallerCall (w4SummaryGate true [.pointerStore 0 .null false])
      (!hasLeak (callerRun borrowedNoOp)) = .unknown := by
  decide

/-- Combined soundness statement: for any callee body containing an admitted
pointer store, the W4 gate withholds its summary so no caller — including one
that would leak under a slot overwrite — is ever falsely certified `Safe`. -/
theorem pointer_store_summary_boundary_soundness
    (bodySafe : Bool) (body : List CalleeInstr) (callerSafeAfter : Bool)
    (h : hasPointerStore body = true) :
    w4SummaryGate bodySafe body = .none ∧
    analyzeCallerCall (w4SummaryGate bodySafe body) callerSafeAfter = .unknown ∧
    analyzeCallerCall (w4SummaryGate bodySafe body) callerSafeAfter ≠ .safe := by
  refine ⟨hasPointerStore_withholds_summary bodySafe body h,
    caller_of_pointer_storing_callee_is_unknown bodySafe body callerSafeAfter h,
    caller_of_pointer_storing_callee_never_safe bodySafe body callerSafeAfter h⟩

end QCore.PointerStoreSummaryBoundary
