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
# Extensible Verification Core Registry (`QCore.VerificationCore`)

Formal Lean 4 parity model for `qcore_core::verification_core`:
- Closed monotone verdict lattice (`safe < unknown < unsafe_`)
- Fail-closed empty registry (`evaluateRegistry [] = .unknown`)
- Duplicate domain ID refusal (`registerDomain`)
- Monotone composition: adding any user-defined verification domain can never
  weaken `.unsafe_` or `.unknown` to `.safe`
- C11 unit emission gated strictly on composed verdict `.safe`
-/

namespace QCore.VerificationCore

inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

inductive DomainKind where
  | builtIn (family : String)
  | userDefined (family : String)
  deriving DecidableEq, Repr

structure DomainEntry where
  domainId : String
  kind : DomainKind
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Register a domain entry fail-closed: rejects empty or duplicate IDs. -/
def registerDomain (reg : List DomainEntry) (entry : DomainEntry) : Option (List DomainEntry) :=
  if entry.domainId = "" then
    none
  else if reg.any (fun d => d.domainId == entry.domainId) then
    none
  else
    some (reg ++ [entry])

/-- Fold verdicts of a non-empty list using monotone `Verdict.join`. -/
def foldVerdicts : List DomainEntry → Verdict
  | [] => .safe
  | d :: ds => Verdict.join d.verdict (foldVerdicts ds)

/-- Evaluate a registry fail-closed: empty registry evaluates to `.unknown`. -/
def evaluateRegistry : List DomainEntry → Verdict
  | [] => .unknown
  | d :: ds => Verdict.join d.verdict (foldVerdicts ds)

/-- C11 prelude unit emission is permitted iff the composed verdict is `.safe`. -/
def emitCUnitAllowed (v : Verdict) : Bool :=
  v == .safe

/-! ## Lattice Properties -/

theorem join_comm (a b : Verdict) : Verdict.join a b = Verdict.join b a := by
  cases a <;> cases b <;> rfl

theorem join_assoc (a b c : Verdict) :
    Verdict.join (Verdict.join a b) c = Verdict.join a (Verdict.join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem join_idem (a : Verdict) : Verdict.join a a = a := by
  cases a <;> rfl

theorem join_safe_left (a : Verdict) : Verdict.join .safe a = a := by
  cases a <;> rfl

theorem join_safe_right (a : Verdict) : Verdict.join a .safe = a := by
  cases a <;> rfl

theorem join_unsafe_absorbs_left (a : Verdict) : Verdict.join .unsafe_ a = .unsafe_ := by
  cases a <;> rfl

theorem join_unsafe_absorbs_right (a : Verdict) : Verdict.join a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem join_unknown_never_safe_left (a : Verdict) : Verdict.join .unknown a ≠ .safe := by
  cases a <;> decide

theorem join_unknown_never_safe_right (a : Verdict) : Verdict.join a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## Registry Fail-Closed and Non-Weakening Theorems -/

/-- Empty registry fails closed to `.unknown`. -/
theorem empty_registry_fails_closed : evaluateRegistry [] = .unknown := rfl

/-- Empty registry never permits C11 unit emission. -/
theorem empty_registry_no_c_emit : emitCUnitAllowed (evaluateRegistry []) = false := rfl

/-- Duplicate domain ID registration fails closed (`none`). -/
theorem duplicate_domain_rejected (d : DomainEntry) (rest : List DomainEntry)
    (hnonempty : d.domainId ≠ "") :
    registerDomain (d :: rest) d = none := by
  unfold registerDomain
  simp [hnonempty]

/-- Helper: folding `xs ++ [e]` joins `foldVerdicts xs` with `e.verdict`. -/
theorem foldVerdicts_append (xs : List DomainEntry) (e : DomainEntry) :
    foldVerdicts (xs ++ [e]) = Verdict.join (foldVerdicts xs) e.verdict := by
  induction xs with
  | nil =>
    simp [foldVerdicts, join_safe_left, join_safe_right]
  | cons x xs ih =>
    simp [foldVerdicts, ih, join_assoc]

/-- Helper: appending a domain to a non-empty registry joins the existing verdict
with the new domain's verdict. -/
theorem evaluateRegistry_append_nonempty (d : DomainEntry) (ds : List DomainEntry)
    (u : DomainEntry) :
    evaluateRegistry ((d :: ds) ++ [u]) =
      Verdict.join (evaluateRegistry (d :: ds)) u.verdict := by
  simp [evaluateRegistry, foldVerdicts_append, join_assoc]

/-- Adding a user domain can never turn `.unsafe_` into `.safe` (in fact it stays `.unsafe_`). -/
theorem add_user_domain_preserves_unsafe (reg : List DomainEntry) (u : DomainEntry)
    (h : evaluateRegistry reg = .unsafe_) :
    evaluateRegistry (reg ++ [u]) = .unsafe_ := by
  cases reg with
  | nil =>
    cases h
  | cons d ds =>
    rw [evaluateRegistry_append_nonempty, h, join_unsafe_absorbs_left]

/-- Adding a user domain to a non-empty registry can never weaken `.unknown` to `.safe`. -/
theorem add_user_domain_never_weakens_unknown_nonempty (d : DomainEntry) (ds : List DomainEntry)
    (u : DomainEntry) (h : evaluateRegistry (d :: ds) = .unknown) :
    evaluateRegistry ((d :: ds) ++ [u]) ≠ .safe := by
  rw [evaluateRegistry_append_nonempty, h]
  exact join_unknown_never_safe_left u.verdict

/-- Prepending a user domain to a non-empty registry can never weaken `.unsafe_` or `.unknown` to `.safe`. -/
theorem prepend_user_domain_never_weakens_non_safe (d : DomainEntry) (ds : List DomainEntry)
    (u : DomainEntry) (h : evaluateRegistry (d :: ds) ≠ .safe) :
    evaluateRegistry (u :: d :: ds) ≠ .safe := by
  change Verdict.join u.verdict (evaluateRegistry (d :: ds)) ≠ .safe
  cases hv : evaluateRegistry (d :: ds) with
  | safe => exact absurd hv h
  | unknown => exact join_unknown_never_safe_right u.verdict
  | unsafe_ =>
    rw [join_unsafe_absorbs_right]
    decide

/-- C11 emission is forbidden whenever the composed verdict is `.unknown` or `.unsafe_`. -/
theorem non_safe_forbids_c_emit (v : Verdict) (h : v ≠ .safe) :
    emitCUnitAllowed v = false := by
  cases v with
  | safe => exact absurd rfl h
  | unknown => rfl
  | unsafe_ => rfl

end QCore.VerificationCore
