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

import QCore.NullDeref
import QCore.NullLookupEvent

/-!
# Null-lookup state invariants boundary (card NULL-LOOKUP-STATE-INVARIANTS)

Formalizes the fail-closed boundary when a dereference of a nullable lookup
(`resource_return_borrowed_from(P, nullable)`) is guarded only by an unstated
data-structure state invariant (such as `s->count > 0`, `s->state == 1`, a
copied local count `cnt = s->count; if (cnt > 0)`, or local arena sizing
whose exclusion depends on `NDEBUG` being undefined), compared against an
explicit null check on the lookup result (`if (!item) return 0; return item->val;`).

* **Explicit null check certifies `Safe`** (`explicit_null_check_certifies_safe`):
  an explicit null test on the lookup result discharges the dereference in
  the forward walk (`Outcome.proved`), producing `Verdict.safe`.
* **Unstated state invariants stay non-`Safe`**
  (`unstated_state_invariant_never_proved`,
  `unstated_state_invariant_never_safe`): an unstated state guard leaves the
  dereference as `Outcome.candidate` (never `Outcome.proved`, never
  `Verdict.safe`).
* **Correlated refusal in the path search**
  (`unstated_state_guard_correlates_lookup`,
  `unstated_state_invariant_never_infeasible_or_finding`,
  `unstated_state_invariant_verdict_is_unknown`): under gateway rule 39
  (`QCore.NullLookupEvent`), a state guard that reads through the lookup's
  argument (or a local arena established on the path) correlates the lookup's
  state and refuses the miss event. A refused miss neither removes the
  candidate (`conclude ≠ "infeasible"`) nor reports a false witness
  (`conclude ≠ "finding"`), so the combined verdict stays `Verdict.unknown`.
* **Build-configuration dependence** (`ndebug_disables_assert_invariant`,
  `only_explicit_check_or_discharged_contract_certifies_safe`): even a
  contracted invariant that relies on an assertion (such as `assert_on_fail`)
  cannot certify `Verdict.safe` when its build-configuration premise
  (`!ndebug`) is undischarged.

## What this is not

A model of C or of Clang's AST: that the gateway classifies nullable lookups,
keeps unstated state guards as `candidate` checks in `null_deref/walk.rs`,
and refuses correlated lookups in `null_deref/witness.rs` is a review premise
(trust boundary 28), pinned by the controls in
`crates/qcore-c-gateway/tests/null_lookup_state_invariants.rs`.
-/

namespace QCore.NullLookupStateInvariants

open QCore.NullDeref (Outcome Verdict)
open QCore.NullLookupEvent (MissEvent Root State Tie argumentState missEvent)
open QCore.NullTriagePaths (conclude)

/-- How a dereference of a nullable lookup's result is guarded on the path. -/
inductive GuardKind where
  /-- Explicit null check on the lookup result itself (`if (!item) return 0;`). -/
  | explicitNullCheck
  /-- Unstated data-structure state invariant (e.g. `s->count > 0`,
      `s->state == 1`, copied local count, or local arena sizing). -/
  | unstatedStateInvariant
  /-- A contracted data-structure invariant, recording whether its
      build-configuration premise (e.g. `!NDEBUG` for `assert_on_fail`) is
      discharged. -/
  | contractedInvariant (buildConfigDischarged : Bool)
  /-- No guard on the lookup result or its state. -/
  | none
  deriving DecidableEq, Repr

/-- Forward-walk check outcome for a nullable lookup dereference. -/
def walkOutcome : GuardKind → Outcome
  | .explicitNullCheck => .proved
  | .contractedInvariant true => .proved
  | .contractedInvariant false => .candidate
  | .unstatedStateInvariant => .candidate
  | .none => .candidate

/-- Combined null-safety verdict for a nullable lookup dereference, given its
guard and (when still a `candidate`) the rule 39 miss-event classification. -/
def lookupVerdict (g : GuardKind) (m : MissEvent) : Verdict :=
  match walkOutcome g with
  | .proved => .safe
  | .violation _ => .unsafe
  | .candidate =>
      match m with
      | .named => .unsafe
      | .refused => .unknown
  | .moved | .held | .excluded => .unknown

/-! ## Explicit null check vs. unstated state invariants -/

/-- **An explicit null check certifies `Safe`.** -/
theorem explicit_null_check_certifies_safe (m : MissEvent) :
    lookupVerdict .explicitNullCheck m = .safe := by
  cases m <;> rfl

/-- **An unstated state invariant never proves the dereference in the walk.** -/
theorem unstated_state_invariant_never_proved :
    walkOutcome .unstatedStateInvariant = .candidate := rfl

/-- **An unstated state invariant never certifies `Safe`.** -/
theorem unstated_state_invariant_never_safe (m : MissEvent) :
    lookupVerdict .unstatedStateInvariant m ≠ .safe := by
  cases m <;> decide

/-- **An unstated state guard touching a formal/global or reading a local arena
correlates the lookup and refuses an untied miss event.** -/
theorem unstated_state_guard_correlates_lookup
    (r : Root) (callBefore : Bool)
    (hr : r = .formal ∨ r = .global ∨ r = .local ∨ r = .unrooted) :
    argumentState r true callBefore = .correlated ∧
      missEvent .none (argumentState r true callBefore) = .refused := by
  rcases hr with rfl | rfl | rfl | rfl <;> cases callBefore <;> simp [argumentState, missEvent]

/-- **A refused lookup under an unstated state invariant never concludes
`infeasible` (never removes the candidate) and never reports a `finding`.** -/
theorem unstated_state_invariant_never_infeasible_or_finding (e i c : Bool) :
    conclude e i false ≠ "infeasible" ∧ conclude false i c ≠ "finding" :=
  ⟨QCore.NullLookupEvent.a_refused_miss_never_concludes_infeasible e i,
   QCore.NullLookupEvent.a_refused_miss_is_never_a_finding i c⟩

/-- **Under rule 39 refusal, an unstated state invariant stays `Unknown`.** -/
theorem unstated_state_invariant_verdict_is_unknown :
    lookupVerdict .unstatedStateInvariant .refused = .unknown := rfl

/-- **A tied accessor (e.g. `return s->head;`) whose place was not fixed NULL
is refused even when guarded by an unstated count/state check, staying `Unknown`.** -/
theorem tied_accessor_under_state_invariant_stays_unknown (s : State) :
    missEvent .other s = .refused ∧
      lookupVerdict .unstatedStateInvariant (missEvent .other s) = .unknown := by
  cases s <;> simp [missEvent, lookupVerdict, walkOutcome]

/-- **Build-configuration dependence (e.g. `NDEBUG` disabling `assert_on_fail`)
keeps a contracted invariant fail-closed (`Unknown`, never `Safe`).** -/
theorem ndebug_disables_assert_invariant (m : MissEvent) :
    lookupVerdict (.contractedInvariant false) m ≠ .safe ∧
      lookupVerdict (.contractedInvariant false) .refused = .unknown := by
  cases m <;> decide

/-- **Characterization of `Safe` certification for a nullable lookup.** -/
theorem only_explicit_check_or_discharged_contract_certifies_safe
    (g : GuardKind) (m : MissEvent) :
    lookupVerdict g m = .safe ↔
      g = .explicitNullCheck ∨ g = .contractedInvariant true := by
  cases g with
  | explicitNullCheck => simp [lookupVerdict, walkOutcome]
  | contractedInvariant b =>
      cases b <;> cases m <;> simp [lookupVerdict, walkOutcome]
  | unstatedStateInvariant =>
      cases m <;> simp [lookupVerdict, walkOutcome]
  | none =>
      cases m <;> simp [lookupVerdict, walkOutcome]

/-! ## Decision vectors matching the integration controls -/

structure Case where
  name : String
  guard : GuardKind
  tie : Tie
  root : Root
  touched : Bool
  callBefore : Bool
  expected : Verdict
  deriving DecidableEq, Repr

def evalCase (c : Case) : Verdict :=
  let st := argumentState c.root c.touched c.callBefore
  let ev := missEvent c.tie st
  lookupVerdict c.guard ev

def vectors : List Case := [
  -- Explicit null check on the lookup result certifies Safe.
  ⟨"explicit_null_check", .explicitNullCheck, .none, .formal, false, false, .safe⟩,
  -- Explicit null check under an unstated state guard still certifies Safe.
  ⟨"explicit_null_check_under_count_guard", .explicitNullCheck, .none, .formal, true, false, .safe⟩,
  -- `if (s->count > 0) return find_item(s)->val;`: correlated, refused, Unknown.
  ⟨"count_guard_untied", .unstatedStateInvariant, .none, .formal, true, false, .unknown⟩,
  -- `if (s->state == 1) return find_item(s)->val;`: correlated, refused, Unknown.
  ⟨"state_flag_guard_untied", .unstatedStateInvariant, .none, .formal, true, false, .unknown⟩,
  -- `unsigned int cnt = s->count; if (cnt > 0) return find_item(s)->val;`: Unknown.
  ⟨"copied_local_count_guard", .unstatedStateInvariant, .none, .formal, true, false, .unknown⟩,
  -- Tied accessor (`return s->head;`) under `s->count > 0`: refused, Unknown.
  ⟨"count_guard_tied_accessor", .unstatedStateInvariant, .other, .formal, true, false, .unknown⟩,
  -- Local arena with unstated sizing (`rd_tmpabuf_alloc0` shape): refused, Unknown.
  ⟨"local_arena_unstated_sizing", .unstatedStateInvariant, .none, .local, true, true, .unknown⟩,
  -- Contracted arena invariant with undischarged build config (`NDEBUG`): Unknown.
  ⟨"arena_ndebug_undischarged", .contractedInvariant false, .none, .local, true, true, .unknown⟩,
  -- Contracted invariant with discharged build config: Safe.
  ⟨"arena_contract_discharged", .contractedInvariant true, .none, .local, true, true, .safe⟩,
  -- Unguarded free-state lookup: named miss, Unsafe.
  ⟨"unguarded_free_lookup", .none, .none, .formal, false, false, .unsafe⟩
]

theorem vectors_hold : vectors.all (fun c => evalCase c == c.expected) = true := by
  decide

end QCore.NullLookupStateInvariants
