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

import QCore.ElementLinkPremises
import QCore.CarriedLinkObligation
import QCore.ExitClassLinkPrecondition

/-!
# Card `LERI-HELD-FORMAL-LINK-OBLIGATION`: a formal handed to an element destroyer refuses: its links are its caller's

Conformance Lean 4 model bridging gateway rule 46
(`crates/qcore-c-gateway/src/legacy_link_member.rs`,
`QCore.ElementLinkPremises`) and gateway rule 91 / 91 (5)
(`crates/qcore-c-gateway/src/legacy_carried_link.rs`,
`QCore.CarriedLinkObligation`, `QCore.ExitClassLinkPrecondition`).

Under rule 46 (3) alone, `P-LERI-HELD-LINKS` is decided solely from the body's
own self-initialisation of the destroyer's link member (`next` and `prev`), so
handing a formal parameter directly to an element destroyer refuses (`Unknown`).
Rule 91 carries the formal's link obligation to the caller:

1. **Unconditional destroyer clause (`resource_unpublished(p, M)`)**:
   - The body seeds a `ready M` carried record for formal `p`, which admits an
     element destroyer declaring `some M` (transitioning to `spent M`) and is
     forgotten on any statement that may write `p`'s links (`retain`) or on a
     disagreeing control-flow join.
   - A memberless destroyer (`none`), a mismatched member (`M' ≠ M`), a spent
     record, or a standalone formal with no carried record fails closed
     (`Unknown`, never `Safe`).
   - At exit, a carried formal counts as `Released` only when its record is
     `spent`; any other release reads `Mixed` (non-`Safe`).
   - At the caller, the published destroyer summary discharges only when the
     caller supplies matching published-member evidence, its own initialisation
     of `M`, a foreign element bound exclusively through `M`, or its own
     unspent carried formal for `M`. Every other actual fails closed (`Unknown`).
2. **Exit-class precondition (`resource_links_valid(p, M)`, rule 91 (5))**:
   - A body that destroys a formal on one exit class (e.g., error return `-1`)
     and keeps or stores it on another (`return 0`) attaches `owed M`
     (`resource_links_valid(p, M)`) on the non-destroying class.
   - All exit classes must agree on their entry obligations (`classesAgree`);
     disagreeing classes publish no summary.
   - At the caller, `preDischarges` admits only matching published-member
     evidence, own initialisation of `M`, or own unspent carried formal for `M`;
     a foreign element, mismatched member, uninitialised held object, or spent
     record fails closed (`Unknown`, never `Safe`).

No `sorry`, no project axioms, and no reliance on `String.lt == List.lt`.
-/

namespace QCore.LeriHeldFormalLinkObligation

open QCore.ElementLinkPremises
open QCore.CarriedLinkObligation
open QCore.ExitClassLinkPrecondition

-- ============================================================================
-- 1. Four-value verdict lattice (§L21.2)
-- ============================================================================

/-- Four-value verdict lattice: `Safe < Pending < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice join matching `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_safe_left (a b : Verdict) (h : joinVerdict a b = .safe) : a = .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at h ⊢

theorem joinVerdict_safe_right (a b : Verdict) (h : joinVerdict a b = .safe) : b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at h ⊢

theorem joinVerdict_unknown_never_safe (a : Verdict) : joinVerdict .unknown a ≠ .safe := by
  cases a <;> simp [joinVerdict]

theorem joinVerdict_unsafe_never_safe (a : Verdict) : joinVerdict .unsafe_ a ≠ .safe := by
  cases a <;> simp [joinVerdict]

-- ============================================================================
-- 2. Body-side held-arm decision (rule 46 (3) + rule 91)
-- ============================================================================

/-- Verdict of handing a held object `x` to an element destroyer declaring
`link`, given the body's own initialised-link facts (`heldFacts`) and the
carried record (`carriedRec`). Admits (`safe`) iff either rule 46 (3) or rule
91 admits; otherwise fails closed (`unknown`). -/
def heldDestroyerVerdict (link : Option String) (x : Nat)
    (heldFacts : List (Nat × String)) (carriedRec : Option Carried) : Verdict :=
  let ownInit :=
    match link with
    | some m => heldFacts.contains (x, m)
    | none => false
  if ownInit || admits link carriedRec then .safe else .unknown

/-- Rule 46 baseline: a standalone formal with neither body-owned
initialisation nor carried-link evidence always refuses (`unknown`). -/
theorem standalone_formal_without_evidence_refuses (link : Option String) (x : Nat) :
    heldDestroyerVerdict link x [] none = .unknown := by
  cases link <;> simp [heldDestroyerVerdict, admits]

/-- A memberless destroyer (`none`) refuses even when a carried `ready` record
or initialisation fact exists. -/
theorem memberless_destroyer_refuses (x : Nat)
    (heldFacts : List (Nat × String)) (carriedRec : Option Carried) :
    heldDestroyerVerdict none x heldFacts carriedRec = .unknown := by
  cases carriedRec with
  | none => rfl
  | some r => cases r <;> rfl

/-- A formal carrying `ready m` is admitted by a destroyer declaring `some m`. -/
theorem carried_ready_same_member_admits (x : Nat) (m : String)
    (heldFacts : List (Nat × String)) :
    heldDestroyerVerdict (some m) x heldFacts (some (.ready m)) = .safe := by
  simp [heldDestroyerVerdict, admits]

/-- A formal carrying `ready m'` refuses a destroyer declaring `some m` when
`m ≠ m'` and the body did not initialise `m` itself. -/
theorem carried_mismatched_member_refuses (x : Nat) (m m' : String) (hne : m ≠ m') :
    heldDestroyerVerdict (some m) x [] (some (.ready m')) = .unknown := by
  simp [heldDestroyerVerdict, admits, hne]

/-- A spent carried record cannot admit a second destroyer call without body-owned
initialisation. -/
theorem carried_spent_record_refuses (x : Nat) (m m' : String) :
    heldDestroyerVerdict (some m) x [] (some (.spent m')) = .unknown := by
  simp [heldDestroyerVerdict, admits]

/-- Soundness of the combined held-arm admission: whenever
`heldDestroyerVerdict` returns `safe`, the destroyer names a link member `m`
whose links are unlink-defined in heap `h`. -/
theorem held_destroyer_safe_implies_unlink_defined (h : Heap) (x : Nat)
    (link : Option String) (heldFacts : List (Nat × String)) (rs : Records)
    (r : Option Carried)
    (hFacts : holds heldFacts h)
    (hReady : readyHolds rs h)
    (hRec : ∀ c, r = some c → (x, c) ∈ rs)
    (hSafe : heldDestroyerVerdict link x heldFacts r = .safe) :
    ∃ m, link = some m ∧ unlinkDefined (h x m) = true := by
  cases link with
  | none =>
    rw [memberless_destroyer_refuses] at hSafe
    cases hSafe
  | some m =>
    unfold heldDestroyerVerdict at hSafe
    dsimp only at hSafe
    split at hSafe
    · rename_i hcond
      simp only [Bool.or_eq_true] at hcond
      cases hcond with
      | inl hown =>
        rw [List.contains_iff_mem] at hown
        exact ⟨m, rfl, hFacts (x, m) hown⟩
      | inr hadm =>
        cases r with
        | none => simp [admits] at hadm
        | some c =>
          obtain ⟨m', hm', hdef⟩ :=
            the_carried_admission_is_sound rs h x (some m) c hReady (hRec c rfl) hadm
          cases hm'
          exact ⟨m, rfl, hdef⟩
    · cases hSafe

/-- After an opaque write (`Stmt.other`), every `ready` carried record is
forgotten by `retain`, so no carried record remains to admit a destroyer. -/
theorem opaque_write_kills_ready_record (rs : Records) (x : Nat) (m : String) :
    (x, Carried.ready m) ∉ CarriedLinkObligation.retain .other rs := by
  simp [CarriedLinkObligation.retain, isSpent]

-- ============================================================================
-- 3. Caller-side discharge for carried destroyer & exit-class precondition
-- ============================================================================

/-- Caller verdict for calling a published element destroyer declaring `link`
with discharge evidence `d`. -/
def callerDestroyerVerdict (link : Option String) (x : Nat) (d : Discharge) : Verdict :=
  if discharges link x d then .safe else .unknown

/-- Caller verdict for calling a callee with link precondition
`resource_links_valid(p, m)` with discharge evidence `d`. -/
def callerPreconditionVerdict (m : String) (x : Nat) (d : PreDischarge) : Verdict :=
  if preDischarges m x d then .safe else .unknown

/-- A caller that initialised `m` itself discharges the carried destroyer. -/
theorem caller_initialised_discharges_destroyer (x : Nat) (m : String) :
    callerDestroyerVerdict (some m) x (.initialised [(x, m)]) = .safe := by
  simp [callerDestroyerVerdict, discharges]

/-- A caller passing an uninitialised held object (`other`) refuses (`unknown`). -/
theorem caller_uninitialised_refuses_destroyer (link : Option String) (x : Nat) :
    callerDestroyerVerdict link x .other = .unknown := by
  simp [callerDestroyerVerdict, discharges]

/-- A caller passing an object published through another member `p ≠ m`
refuses (`unknown`). -/
theorem caller_published_mismatch_refuses_destroyer (x : Nat) (m p : String) (hne : p ≠ m) :
    callerDestroyerVerdict (some m) x (.published (some p)) = .unknown := by
  have h := published_discharge_refuses_other_member x m p hne
  simp [callerDestroyerVerdict, h]

/-- A caller passing a foreign element bound through another member `p ≠ m`
refuses (`unknown`). -/
theorem caller_foreign_mismatch_refuses_destroyer (x : Nat) (m p : String) (hne : p ≠ m) :
    callerDestroyerVerdict (some m) x (.element [p]) = .unknown := by
  have hne' : (p == m) = false := beq_false_of_ne hne
  simp [callerDestroyerVerdict, discharges, foreignAdmits, hne']

/-- A caller passing an uninitialised held object to a precondition-bearing
callee refuses (`unknown`). -/
theorem caller_uninitialised_refuses_precondition (m : String) (x : Nat) :
    callerPreconditionVerdict m x .other = .unknown := by
  simp [callerPreconditionVerdict, preDischarges]

/-- A caller passing a foreign element to a precondition-only callee refuses
(`unknown`). -/
theorem caller_foreign_refuses_precondition (m : String) (x : Nat) (bindings : List String) :
    callerPreconditionVerdict m x (.element bindings) = .unknown := by
  simp [callerPreconditionVerdict, preDischarges]

/-- A caller passing an object published through a mismatched member refuses
a precondition-only callee (`unknown`). -/
theorem caller_published_mismatch_refuses_precondition (m p : String) (x : Nat) (hne : p ≠ m) :
    callerPreconditionVerdict m x (.published (some p)) = .unknown := by
  have h := a_mismatched_published_member_does_not_discharge_a_precondition m p x hne
  simp [callerPreconditionVerdict, h]

/-- A caller passing its own initialised object discharges a precondition-only
callee (`safe`). -/
theorem caller_initialised_discharges_precondition (m : String) (x : Nat) :
    callerPreconditionVerdict m x (.initialised [(x, m)]) = .safe := by
  simp [callerPreconditionVerdict, preDischarges]

-- ============================================================================
-- 4. Exit-class summary agreement & exit-observation fail-closedness
-- ============================================================================

/-- Exit-class summary publication verdict: `safe` only when all exit classes
agree on their entry obligations and at least one class exists; otherwise
`unknown`. -/
def exitClassPublishVerdict (classes : List Obligations) : Verdict :=
  match published classes with
  | some _ => .safe
  | none => .unknown

theorem disagreeing_exit_classes_refuse (classes : List Obligations)
    (h : classesAgree classes = false) :
    exitClassPublishVerdict classes = .unknown := by
  rw [exitClassPublishVerdict, disagreeing_classes_publish_nothing classes h]

/-- A formal carrying a destroyer clause (`unlinks`) cannot validate a release
without spending its carried record. -/
theorem carried_destroyer_unspent_release_refuses (m : String) :
    observedReleasedFor (some .unlinks) (some (.ready m)) true = false := rfl

/-- A formal carrying a precondition alone (`owed`) cannot validate a release
that spent its carried record through the destroyer. -/
theorem precondition_only_spent_release_refuses (m : String) :
    observedReleasedFor (some .owed) (some (.spent m)) true = false := rfl

-- ============================================================================
-- 5. Concrete conformance witness
-- ============================================================================

/-- Concrete end-to-end conformance witness covering:
- standalone formal without carried-link evidence (`unknown`)
- memberless destroyer (`unknown`)
- carried formal with matching member (`safe`) vs mismatched member (`unknown`)
  vs spent record (`unknown`)
- caller discharging carried destroyer via initialisation / publication /
  foreign element / carried formal (`safe`), and refusing uninitialised /
  mismatched member (`unknown`)
- exit-class precondition agreement (`safe`) vs disagreement (`unknown`), and
  caller precondition discharge (`safe`) vs foreign / uninitialised /
  mismatched (`unknown`). -/
theorem concrete_leri_held_formal_link_obligation_witness :
    heldDestroyerVerdict (some "_head") 1 [] none = .unknown ∧
    heldDestroyerVerdict none 1 [] (some (.ready "_head")) = .unknown ∧
    heldDestroyerVerdict (some "_head") 1 [] (some (.ready "_head")) = .safe ∧
    heldDestroyerVerdict (some "_head") 1 [] (some (.ready "_rotate")) = .unknown ∧
    heldDestroyerVerdict (some "_head") 1 [] (some (.spent "_head")) = .unknown ∧
    callerDestroyerVerdict (some "_head") 1 (.initialised [(1, "_head")]) = .safe ∧
    callerDestroyerVerdict (some "_head") 1 (.published (some "_head")) = .safe ∧
    callerDestroyerVerdict (some "_head") 1 (.element ["_head"]) = .safe ∧
    callerDestroyerVerdict (some "_head") 1 (.carried (some (.ready "_head"))) = .safe ∧
    callerDestroyerVerdict (some "_head") 1 .other = .unknown ∧
    callerDestroyerVerdict (some "_head") 1 (.published (some "_rotate")) = .unknown ∧
    callerDestroyerVerdict (some "_head") 1 (.element ["_rotate"]) = .unknown ∧
    callerPreconditionVerdict "_head" 1 (.initialised [(1, "_head")]) = .safe ∧
    callerPreconditionVerdict "_head" 1 (.carried (some (.ready "_head"))) = .safe ∧
    callerPreconditionVerdict "_head" 1 .other = .unknown ∧
    callerPreconditionVerdict "_head" 1 (.element ["_head"]) = .unknown ∧
    callerPreconditionVerdict "_head" 1 (.published (some "_rotate")) = .unknown ∧
    exitClassPublishVerdict [[(1, "_head")], [(1, "_head")]] = .safe ∧
    exitClassPublishVerdict [[(1, "_head")], []] = .unknown ∧
    exitClassPublishVerdict [[(1, "_head")], [(1, "_rotate")]] = .unknown ∧
    observedReleasedFor (some .unlinks) (some (.spent "_head")) true = true ∧
    observedReleasedFor (some .unlinks) (some (.ready "_head")) true = false ∧
    observedReleasedFor (some .owed) (some (.spent "_head")) true = false := by
  decide

end QCore.LeriHeldFormalLinkObligation
