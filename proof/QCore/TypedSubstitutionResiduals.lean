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

import QCore.CallInstantiation

/-!
# Typed substitution residuals (card CG03-TYPED-SUBSTITUTION-RESIDUALS)

Formalizes the fail-closed conformance boundary for call-statement typed formal
substitution under gateway rule 10u across:
- `crates/qcore-c-gateway/src/call_instantiation.rs`
  (`read_actual`, `place_actual`, `data_actual`, `substitute`, `custody_taking`);
- `crates/qcore-c-gateway/src/legacy_call_instantiation.rs`
  (`substituted_call`, `substitute_call`, `instantiate_call`).

Under rule 10u (`CG03-CALL-SUMMARY-INSTANTIATION`), a call statement whose
lexical substitution was refused or left incomplete is re-read from Clang's
typed AST (`call_instantiation::substitute`) and admitted only when:

1. every formal has a valid typed reading (`total or reject`);
2. every custody-taking formal (`mode.custody = true`) receives a plain named
   pointer identity (`p`) or a value-preserving object-pointer cast of one
   (`(void *)s`, `(void *)(char *)p`), or for `Out` formals the address of a
   named slot (`&p`);
3. the rewritten call reclassifies cleanly and every custody formal binds the
   exact identity named by the AST.

Every residual outside these premises stays refused fail-closed (`≠ .safe`):
- complex places (`s->p`, `s->slots[i]`, `*pp`) at any custody-taking formal;
- non-value-preserving integer-to-pointer casts (`(void *)(__SIZE_TYPE__)x`);
- pointer-arithmetic offsets (`(char *)p + 1`);
- mismatched or untyped custody actuals (scalar/data values, non-`Out`
  addresses `&x`, arity mismatches, or post-reclassification binding
  mismatches);
- flow violations on an admitted value-preserving cast (e.g., releasing the
  same object twice through a cast -> `unsafe_`).

Every theorem is audited in `proof/AuditTypedSubstitutionResiduals.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.TypedSubstitutionResiduals

open QCore.CallInstantiation (Mode Actual Subst substOne substitute)

/-! ## Verdict model -/

/-- Gateway verdict for a typed-substitution conformance obligation. -/
inductive SubVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky fail-closed verdict join (`safe < unknown < unsafe_`). -/
def joinVerdict : SubVerdict → SubVerdict → SubVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Function-level verdict over a list of call-statement substitution outcomes. -/
def functionVerdict (outcomes : List SubVerdict) : SubVerdict :=
  outcomes.foldl joinVerdict .safe

/-! ## Residual actual forms and call-site model -/

/-- Syntactic actual forms distinguished at the typed-substitution boundary
(`call_instantiation::read_actual`). -/
inductive ActualForm where
  /-- Clean plain-name pointer object (`p`, `s`). -/
  | plainPointer (x : Nat)
  /-- Value-preserving object-pointer cast of a named object (`(void *)s`). -/
  | valuePreservingPtrCast (x : Nat)
  /-- Member access place (`s->p`, `s->in.p`). -/
  | memberPlace
  /-- Array subscript place (`s->slots[i]`, `arr[i]`). -/
  | subscriptPlace
  /-- Indirection / double-dereference place (`*pp`). -/
  | derefPlace
  /-- Non-value-preserving integer-to-pointer cast (`(void *)(__SIZE_TYPE__)x`). -/
  | intToPtrCast
  /-- Pointer-arithmetic offset (`(char *)p + 1`). -/
  | ptrArithmetic
  /-- Address of a named object (`&x`). -/
  | addressOf (x : Nat)
  /-- Scalar or untyped data expression (`n`, `0`). -/
  | scalarData
  /-- Any other unlisted form (conditional, effectful actual, nested call, VLA). -/
  | otherUnmodeled
  deriving DecidableEq, Repr

/-- Projection of an `ActualForm` to `QCore.CallInstantiation.Actual`, matching
`call_instantiation::read_actual`. -/
def toActual : ActualForm → Actual
  | .plainPointer x => .identity x false
  | .valuePreservingPtrCast x => .identity x true
  | .memberPlace => .place
  | .subscriptPlace => .place
  | .derefPlace => .place
  | .intToPtrCast => .other
  | .ptrArithmetic => .other
  | .addressOf x => .address x
  | .scalarData => .data
  | .otherUnmodeled => .other

/-- One call-statement substitution site consulted by `substituted_call` /
`substitute_call`. -/
structure SubstitutionSite where
  modes : List Mode
  actuals : List ActualForm
  /-- Post-reclassification check in `substitute_call`: every custody-taking
  formal in the reclassified `ContractCall` bound the exact AST identity. -/
  bindingMatchesAst : Bool
  /-- Whether applying the admitted call triggers a custody flow violation
  (e.g., double release through a value-preserving cast). -/
  flowViolation : Bool
  deriving DecidableEq, Repr

/-- Decision of CG03's typed-substitution route (`substitute_call`). -/
def decideSubstitution (site : SubstitutionSite) : SubVerdict :=
  match substitute site.modes (site.actuals.map toActual) with
  | none => .unknown
  | some _ =>
      if !site.bindingMatchesAst then
        .unknown
      else if site.flowViolation then
        .unsafe_
      else
        .safe

/-! ## Bridge to `QCore.CallInstantiation.substitute` -/

theorem admitted_implies_substitute_some (site : SubstitutionSite)
    (h : decideSubstitution site = .safe) :
    (substitute site.modes (site.actuals.map toActual)).isSome = true ∧
      site.bindingMatchesAst = true := by
  unfold decideSubstitution at h
  cases hs : substitute site.modes (site.actuals.map toActual) with
  | none => simp [hs] at h
  | some σ =>
      simp only [hs] at h
      cases hb : site.bindingMatchesAst with
      | false => simp [hb] at h
      | true => exact ⟨rfl, rfl⟩

theorem admitted_implies_arity_match (site : SubstitutionSite)
    (h : decideSubstitution site = .safe) :
    site.modes.length = site.actuals.length := by
  obtain ⟨hs, _⟩ := admitted_implies_substitute_some site h
  unfold substitute at hs
  by_cases hl : site.modes.length = site.actuals.length
  · exact hl
  · simp [hl] at hs

theorem admitted_custody_formal_is_identity_or_out_address (m : Mode) (f : ActualForm)
    (hm : m.custody = true) (hs : (substOne m (toActual f)).refused = false) :
    (∃ x, f = .plainPointer x ∨ f = .valuePreservingPtrCast x) ∨
      (m = .out ∧ ∃ x, f = .addressOf x) := by
  cases m <;> cases f <;> simp_all [Mode.custody, toActual, substOne, Subst.refused]

/-! ## Residual Class 1: Complex places at custody-taking formals -/

theorem member_place_at_custody_refused (m : Mode) (hm : m.custody = true) :
    substOne m (toActual .memberPlace) = .reject := by
  cases m <;> simp_all [Mode.custody, toActual, substOne]

theorem subscript_place_at_custody_refused (m : Mode) (hm : m.custody = true) :
    substOne m (toActual .subscriptPlace) = .reject := by
  cases m <;> simp_all [Mode.custody, toActual, substOne]

theorem deref_place_at_custody_refused (m : Mode) (hm : m.custody = true) :
    substOne m (toActual .derefPlace) = .reject := by
  cases m <;> simp_all [Mode.custody, toActual, substOne]

theorem member_place_at_releasing_call_refused (bm fv : Bool) :
    decideSubstitution ⟨[.released], [.memberPlace], bm, fv⟩ = .unknown := by
  cases bm <;> cases fv <;> decide

theorem subscript_place_at_releasing_call_refused (bm fv : Bool) :
    decideSubstitution ⟨[.released], [.subscriptPlace], bm, fv⟩ = .unknown := by
  cases bm <;> cases fv <;> decide

theorem deref_place_at_releasing_call_refused (bm fv : Bool) :
    decideSubstitution ⟨[.released], [.derefPlace], bm, fv⟩ = .unknown := by
  cases bm <;> cases fv <;> decide

/-! ## Residual Class 2: Non-value-preserving integer-to-pointer cast -/

theorem int_to_ptr_cast_refused_at_every_mode (m : Mode) :
    substOne m (toActual .intToPtrCast) = .reject := by
  cases m <;> rfl

theorem int_to_ptr_cast_call_refused (m : Mode) (bm fv : Bool) :
    decideSubstitution ⟨[m], [.intToPtrCast], bm, fv⟩ = .unknown := by
  cases m <;> cases bm <;> cases fv <;> decide

/-! ## Residual Class 3: Pointer-arithmetic offset -/

theorem ptr_arithmetic_refused_at_every_mode (m : Mode) :
    substOne m (toActual .ptrArithmetic) = .reject := by
  cases m <;> rfl

theorem ptr_arithmetic_call_refused (m : Mode) (bm fv : Bool) :
    decideSubstitution ⟨[m], [.ptrArithmetic], bm, fv⟩ = .unknown := by
  cases m <;> cases bm <;> cases fv <;> decide

/-! ## Residual Class 4: Mismatched or untyped custody actuals -/

theorem scalar_data_at_custody_refused (m : Mode) (hm : m.custody = true) :
    substOne m (toActual .scalarData) = .reject := by
  cases m <;> simp_all [Mode.custody, toActual, substOne]

theorem scalar_data_at_releasing_call_refused (bm fv : Bool) :
    decideSubstitution ⟨[.released], [.scalarData], bm, fv⟩ = .unknown := by
  cases bm <;> cases fv <;> decide

theorem address_at_releasing_refused (x : Nat) :
    substOne .released (toActual (.addressOf x)) = .reject := by
  rfl

theorem address_at_releasing_call_refused (x : Nat) (bm fv : Bool) :
    decideSubstitution ⟨[.released], [.addressOf x], bm, fv⟩ = .unknown := by
  cases bm <;> cases fv <;>
    simp [decideSubstitution, substitute, toActual, substOne, Subst.refused]

theorem other_unmodeled_refused_at_every_mode (m : Mode) :
    substOne m (toActual .otherUnmodeled) = .reject := by
  cases m <;> rfl

theorem arity_mismatch_refused (site : SubstitutionSite)
    (h : site.modes.length ≠ site.actuals.length) :
    decideSubstitution site = .unknown := by
  unfold decideSubstitution substitute
  simp [h]

theorem binding_mismatch_refused (modes : List Mode) (actuals : List ActualForm) (fv : Bool) :
    decideSubstitution ⟨modes, actuals, false, fv⟩ = .unknown := by
  unfold decideSubstitution
  cases substitute modes (actuals.map toActual) <;> simp

theorem any_refused_formal_rejects_whole_call (site : SubstitutionSite)
    (h : (List.zipWith substOne site.modes (site.actuals.map toActual)).any Subst.refused = true) :
    decideSubstitution site = .unknown := by
  unfold decideSubstitution
  have hsub := QCore.CallInstantiation.one_refused_formal_rejects_the_call
    site.modes (site.actuals.map toActual) h
  simp [hsub]

/-! ## Positive controls and flow violation -/

theorem value_preserving_ptr_cast_release_admitted (x : Nat) :
    decideSubstitution ⟨[.released], [.valuePreservingPtrCast x], true, false⟩ = .safe := by
  simp [decideSubstitution, substitute, toActual, substOne, Subst.refused]

theorem plain_pointer_release_admitted (x : Nat) :
    decideSubstitution ⟨[.released], [.plainPointer x], true, false⟩ = .safe := by
  simp [decideSubstitution, substitute, toActual, substOne, Subst.refused]

theorem value_preserving_ptr_cast_double_release_is_unsafe (x : Nat) :
    decideSubstitution ⟨[.released], [.valuePreservingPtrCast x], true, true⟩ = .unsafe_ := by
  simp [decideSubstitution, substitute, toActual, substOne, Subst.refused]

theorem out_address_admitted (x : Nat) :
    decideSubstitution ⟨[.out], [.addressOf x], true, false⟩ = .safe := by
  simp [decideSubstitution, substitute, toActual, substOne, Subst.refused]

/-! ## Sticky fail-closed function-level composition -/

theorem joinVerdict_non_safe_left (a b : SubVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : SubVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : SubVerdict) (xs : List SubVerdict)
    (h : acc ≠ .safe) : xs.foldl joinVerdict acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      exact ih (joinVerdict acc x) (joinVerdict_non_safe_left acc x h)

theorem functionVerdict_refuses_on_any_refusal (xs : List SubVerdict) (v : SubVerdict)
    (hmem : v ∈ xs) (hv : v ≠ .safe) : functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
      simp only [List.foldl_cons]
      cases hmem with
      | head =>
          exact foldl_joinVerdict_non_safe (joinVerdict .safe v) rest
            (joinVerdict_non_safe_right .safe v hv)
      | tail _ hrest =>
          cases hx : joinVerdict .safe x with
          | safe => exact ih hrest
          | unknown =>
              exact foldl_joinVerdict_non_safe .unknown rest (by decide)
          | unsafe_ =>
              exact foldl_joinVerdict_non_safe .unsafe_ rest (by decide)

end QCore.TypedSubstitutionResiduals
