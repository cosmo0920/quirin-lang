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
# An untracked pointer stored into a tracked aggregate's member withholds the summary (card CB-3, gateway rule 74aa)

O04-B08 lowers `BASE->FIELD = NAME`, for a pointer `NAME` the body never
binds, to an identity-free store, so the W4 derivation read a formal the body
only stores as `Borrowed`. When `BASE` is the body's own result (Fluent Bit's
`object_from_variant`: `obj->variant = v; return obj;`), the result holds the
caller's object after the call, and the result's destructor
(`cfl_object_destroy`) releases it.

The module has three parts:

1. **The summary gate** (`StoreClass`, `SummaryDecision`, `decide`, bound to
   `untracked_member_store.rs`'s `DECISION_VECTORS`): only an untracked
   pointer into a pointer member withholds the summary.
2. **The hazard** (`Event`, `realReleases`, `borrowedReleases`): a concrete
   model of the caller's object `a` after a successful call that stored it
   into the result's member. The `Borrowed` reading counts only the caller's
   own releases of `a`; the real program also releases it when the result's
   destructor runs. The reading accepts a double release as one release
   (`borrowed_reading_accepts_a_double_release`) and reports a leak where the
   result's destructor released `a` once
   (`borrowed_reading_reports_a_false_leak`).
3. **The refusal** (`CallerVerdict`, `callerVerdict`): with the summary
   withheld, the call is an uncontracted call and the caller's verdict is
   `unknown` whatever follows (`withheld_summary_never_decides`), so neither
   a `Safe` nor a leak rests on the missing transfer.

## What this is not

A model of the token reading or of the CFG: that the recorded statement is
the store the importer lowered, and that the value is the pointer the body
never binds, are trust boundary 28. The positive adoption reading (the
call's result holding the actual) is follow-up
CUSTODY-BREAKAGE-HELPER-ADOPTION.
-/

namespace QCore.UntrackedMemberStore

/-! ## 1. The summary gate -/

/-- The class of an admitted aggregate store's value. -/
inductive StoreClass where
  | scalar
  | nullConstant
  | boundPointer
  | untrackedPointer
  deriving DecidableEq, Repr

/-- The summary gate's decision for one store. -/
inductive SummaryDecision where
  | unchanged
  | withhold
  deriving DecidableEq, Repr

/-- `untracked_member_store::decide`. -/
def decide : StoreClass → SummaryDecision
  | .untrackedPointer => .withhold
  | .scalar => .unchanged
  | .nullConstant => .unchanged
  | .boundPointer => .unchanged

/-- The vectors bound to `untracked_member_store.rs`'s `DECISION_VECTORS`. -/
def decisionVectors : List (StoreClass × SummaryDecision) := [
  (.scalar, .unchanged),
  (.nullConstant, .unchanged),
  (.boundPointer, .unchanged),
  (.untrackedPointer, .withhold)
]

theorem decision_vectors_hold :
    ∀ row ∈ decisionVectors, decide row.1 = row.2 := by
  decide

theorem withholds_iff_untracked_pointer (c : StoreClass) :
    decide c = .withhold ↔ c = .untrackedPointer := by
  cases c <;> simp [decide]

theorem a_linked_store_is_unchanged : decide .boundPointer = .unchanged := rfl

/-! ## 2. The hazard the `Borrowed` reading hides -/

/-- What the caller does after a successful call stored `a` in the result. -/
inductive Event where
  /-- The caller releases `a` itself. -/
  | releaseActual
  /-- The caller releases the result through its destructor, which releases
      the member holding `a` (`cfl_object_destroy` frees `o->variant`). -/
  | destroyResult
  /-- Anything else. -/
  | other
  deriving DecidableEq, Repr

/-- The releases of `a` the program performs. -/
def realReleases : List Event → Nat
  | [] => 0
  | .releaseActual :: rest => realReleases rest + 1
  | .destroyResult :: rest => realReleases rest + 1
  | .other :: rest => realReleases rest

/-- The releases of `a` the `Borrowed` reading sees: only the caller's own. -/
def borrowedReleases : List Event → Nat
  | [] => 0
  | .releaseActual :: rest => borrowedReleases rest + 1
  | _ :: rest => borrowedReleases rest

/-- A run is correct for `a` when `a` is released exactly once. -/
def releasedOnce (n : Nat) : Bool := n == 1

theorem borrowed_reading_accepts_a_double_release :
    releasedOnce (borrowedReleases [.releaseActual, .destroyResult]) = true ∧
      realReleases [.releaseActual, .destroyResult] = 2 := by
  decide

theorem borrowed_reading_reports_a_false_leak :
    borrowedReleases [.destroyResult] = 0 ∧
      releasedOnce (realReleases [.destroyResult]) = true := by
  decide

/-- The destructor runs of a run. -/
def destructorRuns : List Event → Nat
  | [] => 0
  | .destroyResult :: rest => destructorRuns rest + 1
  | _ :: rest => destructorRuns rest

theorem the_readings_differ_exactly_by_the_destructor (es : List Event) :
    realReleases es = borrowedReleases es + destructorRuns es := by
  induction es with
  | nil => rfl
  | cons e rest ih =>
    cases e <;> simp only [realReleases, borrowedReleases, destructorRuns, ih] <;> omega

/-! ## 3. The refusal -/

/-- The caller's verdict as far as this call decides it. -/
inductive CallerVerdict where
  | safe
  | unsafeLeak
  | unknown
  deriving DecidableEq, Repr

/-- The caller's verdict under the `Borrowed` reading (published summary) or
    with the summary withheld (an uncontracted call). -/
def callerVerdict (published : Bool) (es : List Event) : CallerVerdict :=
  if published then
    if borrowedReleases es == 0 then .unsafeLeak
    else if releasedOnce (borrowedReleases es) then .safe
    else .unknown
  else .unknown

theorem withheld_summary_never_decides (es : List Event) :
    callerVerdict (decide .untrackedPointer == .unchanged) es = .unknown := by
  simp [callerVerdict, decide]

theorem published_summary_calls_a_double_release_safe :
    callerVerdict true [.releaseActual, .destroyResult] = .safe := by
  decide

theorem published_summary_accuses_a_correct_caller :
    callerVerdict true [.destroyResult] = .unsafeLeak ∧
      releasedOnce (realReleases [.destroyResult]) = true := by
  decide

end QCore.UntrackedMemberStore
