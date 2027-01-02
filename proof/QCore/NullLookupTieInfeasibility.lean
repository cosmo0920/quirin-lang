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

import QCore.NullLookupEvent

/-!
# Fail-closed boundary for lookup-tie infeasibility (card NULL-LOOKUP-TIE-INFEASIBILITY)

Formalizes the fail-closed verdict boundary on top of `QCore.NullLookupEvent`
(gateway rule 39) and `QCore.NullTriagePaths` (rule 15t) when a nullable lookup
result (`resource_return_borrowed_from(P, nullable)`) is dereferenced.

Under the current fail-closed policy (held from rule 39 pending an explicit
soundness decision for tie-based infeasibility proofs):

* **Direct non-null guard certifies `Safe`**
  (`direct_non_null_guard_certifies_safe`): when the dereference is dominated
  by a direct non-null guard on the returned pointer itself (e.g.,
  `if (!p) return 0; return p->val;`), the forward walk discharges the check
  and certifies `Safe`.
* **Unproved tie or flag guard never certifies `Safe`**
  (`safe_requires_direct_non_null_guard`, `unproved_tie_never_safe`,
  `unproved_flag_never_safe`, `unguarded_lookup_never_safe`): dereferencing a
  nullable lookup result under an unproved tie condition (such as
  `if (q->first != 0)` with an inline body `return q->first;`, or an unrelated
  flag `if (has_entry)`) without a direct `if (!p)` guard leaves the check as a
  candidate.
* **Refused tie stays `Unknown`, never `infeasible`**
  (`tied_non_null_path_is_refused_and_unknown`,
  `refused_tie_never_concludes_infeasible`): rule 39 refuses the miss
  (`Tie.other` -> `MissEvent.refused`), ending the path unresolved
  (`complete = false`), so rule 15t never concludes `"infeasible"`, the
  candidate is never removed, and the verdict stays fail-closed `Unknown`.
* **Free untied or decided-null lookup stays `Unsafe`**
  (`tied_null_path_is_unsafe`, `unproved_flag_free_lookup_is_unsafe`): when the
  miss is named (`MissEvent.named`), the witness reaches the dereference and
  produces `Unsafe`, which is also non-`Safe`.

## What this is not

A model of C or Clang's AST: that the gateway forward walk (`null_deref/walk.rs`)
only promotes a nullable lookup result to `NonNull` on a direct guard and that
the path search (`null_deref/witness.rs`) returns `End::Unresolved` on every
`Origin::Refused` is pinned by the integration controls in
`crates/qcore-c-gateway/tests/null_lookup_tie_infeasibility.rs`.
-/

namespace QCore.NullLookupTieInfeasibility

open QCore.NullDeref (Verdict)
open QCore.NullLookupEvent (Tie State MissEvent missEvent)
open QCore.NullTriagePaths (conclude)

/-- Guard discipline dominating the dereference of a nullable lookup result. -/
inductive GuardKind where
  /-- Direct non-null guard on the returned pointer itself (`if (!p) return ...;`). -/
  | directNonNull
  /-- Path condition tied to the lookup's body place without a direct `if (!p)` guard. -/
  | unprovedTie
  /-- Unrelated flag or correlated argument check (`if (has_entry)`, `if (q->cnt > 0)`). -/
  | unprovedFlag
  /-- No guard before dereference. -/
  | unguarded
  deriving DecidableEq, Repr

/-- Triage status of a candidate lookup dereference given the rule 39 miss event. -/
def candidateVerdict (t : Tie) (s : State) : Verdict :=
  match missEvent t s with
  | .named => .«unsafe»
  | .refused => .unknown

/-- Overall fail-closed verdict for dereferencing a nullable lookup result. -/
def lookupDerefVerdict (g : GuardKind) (t : Tie) (s : State) : Verdict :=
  match g with
  | .directNonNull => .safe
  | .unprovedTie | .unprovedFlag | .unguarded => candidateVerdict t s

/-- Whether a candidate lookup dereference path search is complete under rule 39:
a refused miss ends its path unresolved (`false`), never `Ended`. -/
def pathSearchComplete (t : Tie) (s : State) : Bool :=
  match missEvent t s with
  | .named => true
  | .refused => false

/-! ## Soundness and fail-closed boundary theorems -/

/-- **A direct non-null guard on the lookup result certifies `Safe`.** -/
theorem direct_non_null_guard_certifies_safe (t : Tie) (s : State) :
    lookupDerefVerdict .directNonNull t s = .safe := rfl

/-- **A candidate dereference never certifies `Safe`.** -/
theorem candidate_verdict_never_safe (t : Tie) (s : State) :
    candidateVerdict t s ≠ .safe := by
  unfold candidateVerdict
  cases h : missEvent t s <;> decide

/-- **An unproved tie condition without a direct null guard never certifies `Safe`.** -/
theorem unproved_tie_never_safe (t : Tie) (s : State) :
    lookupDerefVerdict .unprovedTie t s ≠ .safe :=
  candidate_verdict_never_safe t s

/-- **An unproved flag condition without a direct null guard never certifies `Safe`.** -/
theorem unproved_flag_never_safe (t : Tie) (s : State) :
    lookupDerefVerdict .unprovedFlag t s ≠ .safe :=
  candidate_verdict_never_safe t s

/-- **An unguarded lookup dereference never certifies `Safe`.** -/
theorem unguarded_lookup_never_safe (t : Tie) (s : State) :
    lookupDerefVerdict .unguarded t s ≠ .safe :=
  candidate_verdict_never_safe t s

/-- **Exact characterization of `Safe`: only a direct non-null guard certifies `Safe`.** -/
theorem safe_requires_direct_non_null_guard (g : GuardKind) (t : Tie) (s : State) :
    lookupDerefVerdict g t s = .safe ↔ g = .directNonNull := by
  cases g with
  | directNonNull => simp [lookupDerefVerdict]
  | unprovedTie =>
      simp [lookupDerefVerdict, candidate_verdict_never_safe]
  | unprovedFlag =>
      simp [lookupDerefVerdict, candidate_verdict_never_safe]
  | unguarded =>
      simp [lookupDerefVerdict, candidate_verdict_never_safe]

/-- **Fail-closed dichotomy**: any dereference without a direct non-null guard
stays strictly non-`Safe` (`unknown` or `«unsafe»`). -/
theorem no_safe_without_direct_guard (g : GuardKind) (t : Tie) (s : State)
    (hg : g ≠ .directNonNull) :
    lookupDerefVerdict g t s = .unknown ∨ lookupDerefVerdict g t s = .«unsafe» := by
  cases g with
  | directNonNull => exact absurd rfl hg
  | unprovedTie | unprovedFlag | unguarded =>
      unfold lookupDerefVerdict candidateVerdict
      cases missEvent t s
      · exact Or.inr rfl
      · exact Or.inl rfl

/-- **A tied lookup whose place was fixed non-null (`Tie.other`) is refused and
stays `Unknown` (never promoted to `Safe`).** -/
theorem tied_non_null_path_is_refused_and_unknown (g : GuardKind) (s : State)
    (hg : g ≠ .directNonNull) :
    missEvent .other s = .refused ∧ lookupDerefVerdict g .other s = .unknown := by
  cases g with
  | directNonNull => exact absurd rfl hg
  | unprovedTie | unprovedFlag | unguarded =>
      cases s <;> exact ⟨rfl, rfl⟩

/-- **A refused lookup tie never concludes rule 15t `"infeasible"`.** -/
theorem refused_tie_never_concludes_infeasible (s : State) (exact inexact : Bool) :
    conclude exact inexact (pathSearchComplete .other s) ≠ "infeasible" := by
  have hcomplete : pathSearchComplete .other s = false := by
    cases s <;> rfl
  rw [hcomplete]
  exact QCore.NullLookupEvent.a_refused_miss_never_concludes_infeasible exact inexact

/-- **A correlated untied lookup under a flag/argument check stays `Unknown` and
never concludes `"infeasible"`.** -/
theorem correlated_flag_stays_unknown_and_not_infeasible (exact inexact : Bool) :
    lookupDerefVerdict .unprovedFlag .none .correlated = .unknown ∧
    conclude exact inexact (pathSearchComplete .none .correlated) ≠ "infeasible" := by
  refine ⟨rfl, ?_⟩
  exact QCore.NullLookupEvent.a_refused_miss_never_concludes_infeasible exact inexact

/-- **A tied lookup on a path that fixed the place NULL stays `Unsafe`.** -/
theorem tied_null_path_is_unsafe (g : GuardKind) (s : State)
    (hg : g ≠ .directNonNull) :
    lookupDerefVerdict g .decidedNull s = .«unsafe» := by
  cases g with
  | directNonNull => exact absurd rfl hg
  | unprovedTie | unprovedFlag | unguarded =>
      cases s <;> rfl

/-- **An untied lookup under an unrelated flag over free state stays `Unsafe`.** -/
theorem unproved_flag_free_lookup_is_unsafe :
    lookupDerefVerdict .unprovedFlag .none .free = .«unsafe» := rfl

/-! ## Decision-table vectors -/

def verdictName : Verdict → String
  | .safe => "Safe"
  | .pending => "Pending"
  | .unknown => "Unknown"
  | .«unsafe» => "Unsafe"

def tieInfeasibilityVectors : List (GuardKind × Tie × State × String) := [
  (.directNonNull, .none, .free, "Safe"),
  (.directNonNull, .other, .correlated, "Safe"),
  (.unprovedTie, .other, .free, "Unknown"),
  (.unprovedTie, .other, .correlated, "Unknown"),
  (.unprovedTie, .decidedNull, .correlated, "Unsafe"),
  (.unprovedFlag, .none, .free, "Unsafe"),
  (.unprovedFlag, .none, .correlated, "Unknown"),
  (.unguarded, .none, .free, "Unsafe"),
  (.unguarded, .other, .free, "Unknown")
]

theorem tie_infeasibility_vectors_hold :
    tieInfeasibilityVectors.all
      (fun (g, t, s, expected) => verdictName (lookupDerefVerdict g t s) == expected) = true := by
  decide

end QCore.NullLookupTieInfeasibility
