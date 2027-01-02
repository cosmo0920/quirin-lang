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
# For-loop init and increment comma sequences (card CG02-FOR-CLAUSE-SEQUENCES)

Formalizes the fail-closed lowering of top-level comma sequences in C11 `for`
header `init` and `increment` clauses (`for (i = 0, j = n; i < j; i++, j--)`,
`for (int i = 0, j = 0; i < n; i++, j += 2)`,
`for (i = 0; i < n; i++, p++)`):

1. **Boundary checks first**: any `cleanup` attribute or opaque statement
   boundary on the `for` clause refuses fail-closed before splitting.
2. **Declaration-head preservation**: a declaration-headed comma init list
   (`int i = 0, j = 0`, `char *p = a, *q = b`) carries its leading
   declaration-specifier prefix onto every subsequent declarator rather than
   stripping the type specifier off `j = 0` or misreading `*q = b` as a
   dereference assignment. Rejecting qualifiers (`volatile`, `_Atomic`) or
   unseparable inline aggregate heads refuse fail-closed.
3. **Fail-closed sequenced composition**: each sub-clause is classified in
   left-to-right evaluation order (C11 6.5.17p2, 6.7p3). The whole clause is
   admitted iff every sub-clause is admitted; any unmodeled sub-clause
   (uncontracted call, volatile counter, descriptor increment, opaque callee)
   refuses the entire clause fail-closed.
4. **Custody preservation**: stepping a live pointer copy (`p++` alongside
   an unstepped owner `buf`) preserves ownership and allows subsequent
   release to certify `safe`; stepping the sole tracked allocation in a comma
   increment marks the owner stepped so release never certifies `safe`.
-/

namespace QCore.ForClauseSequences

/-! ## Clause boundaries, kinds, and sub-clause outcomes -/

/-- Named statement boundaries checked before any comma split. -/
inductive ClauseBoundary where
  | none
  | cleanupAttribute
  | opaqueBoundary
  deriving DecidableEq, Repr

/-- Leading declaration-specifier prefix of a declaration-headed `for` init. -/
inductive SpecifierPrefix where
  | scalarType
  | pointerBaseType
  deriving DecidableEq, Repr

/-- Classification of the first piece of a comma-separated `for` clause. -/
inductive CommaClauseKind where
  /-- Expression comma sequence (`i = 0, j = n`, `i++, j--`, `i++, p++`). -/
  | expression
  /-- Declaration-headed init list with clean shared specifier prefix. -/
  | declaration (prefixSpec : SpecifierPrefix)
  /-- Declaration-headed init list carrying a rejecting qualifier (`volatile`,
  `_Atomic`) or an unseparable inline aggregate head. -/
  | refusedDeclaration
  deriving DecidableEq, Repr

/-- Reason a single sub-clause or whole clause is refused fail-closed. -/
inductive RefusalReason where
  | cleanupBoundary
  | opaqueBoundary
  | refusedDeclHead
  | uncontractedCall
  | volatileCounter
  | descriptorIncrement
  | opaqueCallee
  deriving DecidableEq, Repr

/-- Modeled effect of one admitted sub-clause. -/
inductive SubEffect where
  /-- Scalar initialization or assignment (`i = 0`, `j = n`, `int j = 0`). -/
  | scalarInit
  /-- Scalar increment, decrement, or compound step (`i++`, `j--`, `j += 2`). -/
  | scalarStep
  /-- Pointer step on a live pointer copy (`p++` while `buf` holds the owner). -/
  | pointerCopyStep
  /-- Pointer step on the sole tracked allocation (`p++` with no other owner). -/
  | soleAllocationStep
  deriving DecidableEq, Repr

/-- Outcome of classifying one sub-clause. -/
inductive SubOutcome where
  | ok (eff : SubEffect)
  | error (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- Outcome of lowering a whole `for` comma clause. -/
inductive ClauseOutcome where
  | ok (effs : List SubEffect)
  | error (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- One sub-clause before declaration-specifier attachment. -/
structure RawSubClause where
  /-- Whether this sub-clause carries a declaration-specifier prefix once
  attached (always `true` for piece 0 of a declaration). -/
  hasSpecifiers : Bool
  /-- Classification outcome when classified with its specifiers intact. -/
  outcome : SubOutcome
  deriving DecidableEq, Repr

/-- Attach the shared declaration-specifier prefix to every tail declarator
(`index > 0`) of a declaration-headed init list. -/
def attachSpecifiers : CommaClauseKind → List RawSubClause → List RawSubClause
  | .declaration _, [] => []
  | .declaration _, head :: tail =>
      head :: tail.map (fun s => { s with hasSpecifiers := true })
  | _, pieces => pieces

theorem decl_specifiers_preserved_on_tail
    (sp : SpecifierPrefix) (head : RawSubClause) (tail : List RawSubClause) :
    ∀ s ∈ (attachSpecifiers (.declaration sp) (head :: tail)).tail,
      s.hasSpecifiers = true := by
  intro s hs
  simp only [attachSpecifiers, List.tail_cons, List.mem_map] at hs
  rcases hs with ⟨raw, _, rfl⟩
  rfl

theorem attachSpecifiers_length (kind : CommaClauseKind) (pieces : List RawSubClause) :
    (attachSpecifiers kind pieces).length = pieces.length := by
  cases kind <;> cases pieces <;> simp [attachSpecifiers]

/-! ## Fail-closed lowering of a `for` comma clause -/

/-- Classify a list of sub-clauses in left-to-right order, failing closed on
the first refused sub-clause. -/
def lowerSubClauses : List RawSubClause → ClauseOutcome
  | [] => .ok []
  | s :: rest =>
      match s.outcome with
      | .error r => .error r
      | .ok eff =>
          match lowerSubClauses rest with
          | .error r => .error r
          | .ok effs => .ok (eff :: effs)

/-- Full fail-closed lowering of a `for` init or increment comma clause. -/
def lowerForClause
    (boundary : ClauseBoundary)
    (kind : CommaClauseKind)
    (pieces : List RawSubClause) : ClauseOutcome :=
  match boundary with
  | .cleanupAttribute => .error .cleanupBoundary
  | .opaqueBoundary => .error .opaqueBoundary
  | .none =>
      match kind with
      | .refusedDeclaration => .error .refusedDeclHead
      | _ => lowerSubClauses (attachSpecifiers kind pieces)

theorem boundary_cleanup_always_refuses
    (kind : CommaClauseKind) (pieces : List RawSubClause) :
    lowerForClause .cleanupAttribute kind pieces = .error .cleanupBoundary := rfl

theorem boundary_opaque_always_refuses
    (kind : CommaClauseKind) (pieces : List RawSubClause) :
    lowerForClause .opaqueBoundary kind pieces = .error .opaqueBoundary := rfl

theorem refused_decl_head_always_refuses (pieces : List RawSubClause) :
    lowerForClause .none .refusedDeclaration pieces = .error .refusedDeclHead := rfl

theorem lowerSubClauses_refuses_if_any_refused :
    ∀ (pieces : List RawSubClause) (s : RawSubClause) (r : RefusalReason),
      s ∈ pieces → s.outcome = .error r →
      ∃ r', lowerSubClauses pieces = .error r' := by
  intro pieces
  induction pieces with
  | nil =>
      intro s r hmem
      cases hmem
  | cons p ps ih =>
      intro s r hmem herr
      simp only [lowerSubClauses]
      cases hp : p.outcome with
      | error r0 =>
          exact ⟨r0, rfl⟩
      | ok eff0 =>
          rcases List.mem_cons.mp hmem with rfl | htail
          · rw [hp] at herr
            cases herr
          · obtain ⟨r', hr'⟩ := ih s r htail herr
            rw [hr']
            exact ⟨r', rfl⟩

theorem lowerSubClauses_admitted_all_ok :
    ∀ (pieces : List RawSubClause) (effs : List SubEffect),
      lowerSubClauses pieces = .ok effs →
      ∀ s ∈ pieces, ∃ eff, s.outcome = .ok eff := by
  intro pieces
  induction pieces with
  | nil =>
      intro effs _ s hmem
      cases hmem
  | cons p ps ih =>
      intro effs hok s hmem
      simp only [lowerSubClauses] at hok
      cases hp : p.outcome with
      | error r0 =>
          rw [hp] at hok
          cases hok
      | ok eff0 =>
          rw [hp] at hok
          cases hrest : lowerSubClauses ps with
          | error r1 =>
              rw [hrest] at hok
              cases hok
          | ok effs1 =>
              rcases List.mem_cons.mp hmem with rfl | htail
              · exact ⟨eff0, hp⟩
              · exact ih effs1 hrest s htail

theorem lowerSubClauses_preserves_length :
    ∀ (pieces : List RawSubClause) (effs : List SubEffect),
      lowerSubClauses pieces = .ok effs →
      effs.length = pieces.length := by
  intro pieces
  induction pieces with
  | nil =>
      intro effs hok
      simp only [lowerSubClauses, ClauseOutcome.ok.injEq] at hok
      subst hok
      rfl
  | cons p ps ih =>
      intro effs hok
      simp only [lowerSubClauses] at hok
      cases hp : p.outcome with
      | error r =>
          rw [hp] at hok
          cases hok
      | ok eff0 =>
          rw [hp] at hok
          cases hrest : lowerSubClauses ps with
          | error r =>
              rw [hrest] at hok
              cases hok
          | ok effs1 =>
              rw [hrest] at hok
              injection hok with hEq
              subst hEq
              simp [ih effs1 hrest]

theorem any_refused_subclause_refuses_clause
    (kind : CommaClauseKind) (pieces : List RawSubClause)
    (s : RawSubClause) (r : RefusalReason)
    (hmem : s ∈ pieces) (herr : s.outcome = .error r) :
    ∃ r', lowerForClause .none kind pieces = .error r' := by
  cases kind with
  | refusedDeclaration =>
      exact ⟨.refusedDeclHead, rfl⟩
  | expression =>
      exact lowerSubClauses_refuses_if_any_refused pieces s r hmem herr
  | declaration sp =>
      cases pieces with
      | nil => cases hmem
      | cons p ps =>
          rcases List.mem_cons.mp hmem with rfl | htail
          · exact lowerSubClauses_refuses_if_any_refused
              (attachSpecifiers (.declaration sp) (s :: ps)) s r
              (by simp [attachSpecifiers]) herr
          · have hmem' : { s with hasSpecifiers := true } ∈
                attachSpecifiers (.declaration sp) (p :: ps) := by
              simp only [attachSpecifiers, List.mem_cons, List.mem_map]
              right
              exact ⟨s, htail, rfl⟩
            exact lowerSubClauses_refuses_if_any_refused
              (attachSpecifiers (.declaration sp) (p :: ps))
              { s with hasSpecifiers := true } r hmem' herr

/-! ## Abstract custody state and transfer -/

/-- Verdict of a single analyzed function. -/
inductive Verdict where
  | safe
  | unknown
  | unsafeViolation
  deriving DecidableEq, Repr

/-- Abstract custody state across a loop with a live allocation. -/
structure CustodyState where
  /-- Whether an owned allocation is currently live. -/
  ownerAlive : Bool
  /-- Whether the sole tracked owner pointer was stepped to an interior
  derivation (`PointerStep` on the sole owner). -/
  ownerStepped : Bool
  /-- Whether any fail-closed refusal has occurred. -/
  refused : Bool
  deriving DecidableEq, Repr

/-- Transfer one modeled `SubEffect`. -/
def stepEffect (st : CustodyState) : SubEffect → CustodyState
  | .scalarInit => st
  | .scalarStep => st
  | .pointerCopyStep => st
  | .soleAllocationStep => { st with ownerStepped := true }

/-- Transfer a list of modeled `SubEffect`s in left-to-right order. -/
def runEffects (st : CustodyState) : List SubEffect → CustodyState
  | [] => st
  | e :: es => runEffects (stepEffect st e) es

/-- Transfer a lowered `for` clause (admitted sequence or fail-closed refusal). -/
def applyClause (st : CustodyState) (lowered : ClauseOutcome) : CustodyState :=
  match lowered with
  | .error _ => { st with refused := true }
  | .ok effs => runEffects st effs

/-- Release the tracked owner at function exit (`q_free`). Releasing a stepped
sole allocation is refused/unsafe; releasing an unstepped live owner clears
`ownerAlive`. -/
def releaseOwner (st : CustodyState) : CustodyState :=
  if st.refused then st
  else if st.ownerAlive && !st.ownerStepped then { st with ownerAlive := false }
  else { st with refused := true }

/-- Final verdict at function exit: `safe` iff unrefused and no live leak. -/
def finalVerdict (st : CustodyState) : Verdict :=
  if st.refused then .unknown
  else if st.ownerAlive then .unsafeViolation
  else .safe

theorem stepEffect_refused_sticky (st : CustodyState) (e : SubEffect)
    (h : st.refused = true) :
    (stepEffect st e).refused = true := by
  cases e <;> simp [stepEffect, h]

theorem runEffects_refused_sticky (st : CustodyState) (es : List SubEffect)
    (h : st.refused = true) :
    (runEffects st es).refused = true := by
  induction es generalizing st with
  | nil => exact h
  | cons e rest ih =>
      exact ih (stepEffect st e) (stepEffect_refused_sticky st e h)

theorem runEffects_append (st : CustodyState) (a b : List SubEffect) :
    runEffects st (a ++ b) = runEffects (runEffects st a) b := by
  induction a generalizing st with
  | nil => rfl
  | cons e rest ih => exact ih (stepEffect st e)

theorem applyClause_error_never_safe
    (st : CustodyState) (r : RefusalReason) :
    finalVerdict (releaseOwner (applyClause st (.error r))) ≠ .safe := by
  simp [applyClause, releaseOwner, finalVerdict]

theorem soleAllocationStep_never_safe (st : CustodyState) :
    finalVerdict (releaseOwner (stepEffect st .soleAllocationStep)) ≠ .safe := by
  cases h : st.refused <;> simp [stepEffect, releaseOwner, finalVerdict, h]

/-! ## Concrete conformance theorems matching `for_clause_sequences.rs` -/

private def initLive : CustodyState :=
  { ownerAlive := true, ownerStepped := false, refused := false }

private def initNoAlloc : CustodyState :=
  { ownerAlive := false, ownerStepped := false, refused := false }

/-- Positive: `for (i = 0, j = n; i < j; i++, j--)` certifies `safe`. -/
theorem expr_comma_init_and_inc_safe :
    let init := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarInit }
      , { hasSpecifiers := false, outcome := .ok .scalarInit } ]
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .ok .scalarStep } ]
    finalVerdict (applyClause (applyClause initNoAlloc init) inc) = .safe := rfl

/-- Positive: `for (int i = 0, j = 0; i < n; i++, j += 2)` preserves the
declaration specifier on `j = 0` and certifies `safe`. -/
theorem decl_comma_init_and_compound_inc_safe :
    let init := lowerForClause .none (.declaration .scalarType)
      [ { hasSpecifiers := true, outcome := .ok .scalarInit }
      , { hasSpecifiers := false, outcome := .ok .scalarInit } ]
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .ok .scalarStep } ]
    finalVerdict (applyClause (applyClause initNoAlloc init) inc) = .safe := rfl

/-- Positive: `for (i = 0; i < n; i++, p++)` over a live pointer copy `p`
while `buf` keeps ownership certifies `safe` after `q_free(buf)`. -/
theorem pointer_copy_comma_inc_safe :
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .ok .pointerCopyStep } ]
    finalVerdict (releaseOwner (applyClause initLive inc)) = .safe := rfl

/-- Negative: `for (i = 0; i < n; i++, uncontracted())` refuses fail-closed. -/
theorem uncontracted_call_subclause_refuses :
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .error .uncontractedCall } ]
    finalVerdict (applyClause initNoAlloc inc) = .unknown := rfl

/-- Negative: `for (i = 0; i < n; i++, fd++)` (descriptor) refuses fail-closed. -/
theorem descriptor_increment_subclause_refuses :
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .error .descriptorIncrement } ]
    finalVerdict (applyClause initNoAlloc inc) = .unknown := rfl

/-- Negative: `for (i = 0; i < n; i++, v++)` (`volatile int v`) refuses fail-closed. -/
theorem volatile_counter_subclause_refuses :
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .error .volatileCounter } ]
    finalVerdict (applyClause initNoAlloc inc) = .unknown := rfl

/-- Negative: stepping the sole tracked allocation in a comma increment
(`for (i = 0; i < n; i++, p++)` then `q_free(p)`) never certifies `safe`. -/
theorem sole_allocation_step_comma_inc_never_safe :
    let inc := lowerForClause .none .expression
      [ { hasSpecifiers := false, outcome := .ok .scalarStep }
      , { hasSpecifiers := false, outcome := .ok .soleAllocationStep } ]
    finalVerdict (releaseOwner (applyClause initLive inc)) ≠ .safe := by
  decide

end QCore.ForClauseSequences
