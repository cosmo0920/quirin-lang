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
# Allocation-failure cleanup of the ctraces OTLP encoder loops (FQ-14)

The observation-level model of the failure exit of two loops of the pinned
`lib/ctraces/src/ctr_encode_opentelemetry.c` (Fluent Bit `66910c10`), checked
against native executions by card FQ-14
(`docs/reports/fq-14-otel-proto-phase-b1-caller-prediction/`).

Both loops allocate a pointer array before the loop and then, per element,
allocate the element (`initialize_span` / `initialize_scope_span`) and store
it. When the element allocation at index `k` (0-based) fails, `k` elements are
stored and the loop runs its guarded cleanup before returning `NULL`:

* `set_spans`: `if (span_index > 0) destroy_spans(spans, span_index)`, which
  releases elements `0 .. k-1` and the array;
* `set_scope_spans`: `if (scope_span_index > 0)
  destroy_scope_spans(scope_spans, scope_span_index - 1)`, which releases
  elements `0 .. k-2` and the array.

## What is proved

* **The B1 rows' claim.** A failure of the first element (`k = 0`) leaves the
  array held on both loops (`first_failure_leaks_array`) and leaks no element
  (`first_failure_leaks_no_element`).
* **The guard's other side.** A later failure releases the array
  (`later_failure_releases_array`); `set_spans` then leaks nothing
  (`spans_later_failure_leaks_nothing`), while `set_scope_spans` leaks exactly
  one stored element, the last one, because its count is one short
  (`scope_later_failure_leaks_one_element`).
* **Leak characterisation.** A failure leaks some allocation exactly when it is
  the first, or the loop is `set_scope_spans` (`leaks_iff`).

`Rust binding`: `crates/qcore-contract/tests/otel_encode_failure_witness.rs`
checks the recorded native runs against the decision vectors
`crates/qcore-contract/tests/vectors/otel_encode_failure_witness.vectors.json`,
whose generated module `QCore.Vectors.OtelEncodeFailureWitnessVectors` proves
each row against this model.
-/

namespace QCore.OtelEncodeFailureWitness

/-- The two encoder loops. -/
inductive Loop where
  | spans
  | scopeSpans
  deriving DecidableEq, Repr

/-- Whether the failure exit releases the pointer array: the `index > 0`
guard, the same on both loops. -/
def arrayReleased (_l : Loop) (k : Nat) : Bool := decide (0 < k)

/-- How many of the `k` stored elements the failure exit releases. -/
def releasedElements : Loop → Nat → Nat
  | .spans, k => if 0 < k then k else 0
  | .scopeSpans, k => if 0 < k then k - 1 else 0

/-- The array is still held when the function returns `NULL`. -/
def arrayLeaked (l : Loop) (k : Nat) : Bool := !arrayReleased l k

/-- Stored elements still held when the function returns `NULL`. -/
def elementsLeaked (l : Loop) (k : Nat) : Nat := k - releasedElements l k

/-- The failure exit leaves some allocation held. -/
def leaksAny (l : Loop) (k : Nat) : Bool :=
  arrayLeaked l k || decide (0 < elementsLeaked l k)

theorem first_failure_leaks_array (l : Loop) : arrayLeaked l 0 = true := by
  cases l <;> rfl

theorem first_failure_leaks_no_element (l : Loop) : elementsLeaked l 0 = 0 := by
  cases l <;> rfl

theorem later_failure_releases_array (l : Loop) (k : Nat) (h : 0 < k) :
    arrayLeaked l k = false := by
  simp [arrayLeaked, arrayReleased, h]

theorem spans_later_failure_leaks_nothing (k : Nat) (h : 0 < k) :
    leaksAny .spans k = false := by
  simp [leaksAny, arrayLeaked, arrayReleased, elementsLeaked, releasedElements, h]

theorem scope_later_failure_leaks_one_element (k : Nat) (h : 0 < k) :
    elementsLeaked .scopeSpans k = 1 := by
  simp only [elementsLeaked, releasedElements, h, ↓reduceIte]
  omega

theorem leaks_iff (l : Loop) (k : Nat) :
    leaksAny l k = true ↔ (k = 0 ∨ l = .scopeSpans) := by
  cases l with
  | spans =>
    cases k with
    | zero => simp [leaksAny, arrayLeaked, arrayReleased]
    | succ n =>
      simp [spans_later_failure_leaks_nothing (n + 1) (Nat.succ_pos n)]
  | scopeSpans =>
    cases k with
    | zero => simp [leaksAny, arrayLeaked, arrayReleased]
    | succ n =>
      have h := scope_later_failure_leaks_one_element (n + 1) (Nat.succ_pos n)
      simp [leaksAny, h]

end QCore.OtelEncodeFailureWitness
