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

import QCore.NullJoinDischarge

/-!
# Correlated guard narrowing for null-joined target-free bindings (card NULL-JOIN-CORRELATED-GUARD)

Card `UNTRACKED-BASE-NULL-JOIN-DISCHARGE` (rule 83, `QCore.NullJoinDischarge`)
withholds rule 14n's premise for any name some reaching path bound to the null
constant (`p = 0`). After `const struct s *p = 0; if (f) p = f;`, a subsequent
guard on the copied-from name (`if (!f) return 0; return p->n + 1;` or
`if (f) return p->n + 1;`) proves `p` non-null on the `f != 0` edge, because:

* on the `f != 0` branch of `if (f) p = f;`, `p` was copied from `f`
  (`f != 0 → p != 0`);
* on the `f == 0` branch of `if (f) p = f;`, `p` is definitely null and `f` is
  guarded null (`f == 0`, so `f != 0 → p != 0` holds vacuously).

This module models a two-variable abstract state `(p, f)` over target-free
identity bindings, its concretization `γ` to concrete nullness pairs
`(pNonNull, fNonNull)`, the join and transfer of the correlation flag
`correlated` (`f != 0 → p != 0`), and narrowing on a guard of `f`
(`narrowOnGuard`).

* **Soundness.** `holds_on_side_sound`, `join_sound_left`, `join_sound_right`,
  and `narrow_on_guard_sound` prove that whenever `narrowOnGuard a false`
  narrows `p` to a `resolves`-discharged binding, `p` is concretely non-null
  on every concrete state satisfying `γ a` and `f != 0`.
* **Fail-closed negatives.** Wrong polarity (`wrong_polarity_never_narrows`),
  an unguarded null branch (`unguarded_null_branch_drops_correlation`),
  reassignment of `f` (`rebind_f_drops_correlation`), reassignment of `p` to
  null (`rebind_p_to_null_drops_correlation`), and widened states
  (`widened_never_narrows`) all refuse to narrow `p` and keep the null-joined
  binding undischarged.
* **Precision.** `correlated_guard_discharges` proves that joining a
  `p = 0` branch where `f` is guarded null with a `p = f` branch and then
  testing `f != 0` discharges `p` without a premise.
* **Vectors.** `correlatedVectors` binds the Rust join/narrowing in
  `crates/qcore-c-gateway/tests/unit/legacy_null_join.rs` to this model.
-/

namespace QCore.NullJoinCorrelatedGuard

open QCore.NullJoinDischarge

/-- Concrete nullness of `(p, f)`: `true` means non-null, `false` means null. -/
structure Concrete where
  pNonNull : Bool
  fNonNull : Bool
  deriving DecidableEq, Repr

/-- Abstract state for one target-free variable `p` and one candidate guard `f`. -/
structure State where
  pBinding : Option Shape
  pNullOnPath : Bool
  fGuardedNull : Bool
  correlated : Bool
  widened : Bool
  deriving DecidableEq, Repr

/-- Target-free identity binding already proved non-null. -/
def provedNonNull : Option Shape → Bool
  | some s => s.unknown && !s.mayBeNull
  | none => false

/-- Concretization `γ`: what concrete states `σ` an abstract state `a` allows.
The uninhabited target-free shape `some ⟨false, false⟩` (neither unknown nor
possibly null, with no targets) has no concrete state. -/
def gamma (a : State) (σ : Concrete) : Prop :=
  (a.pBinding ≠ some ⟨false, false⟩) ∧
  (definitelyNull a.pBinding = true → σ.pNonNull = false) ∧
  (provedNonNull a.pBinding = true → σ.pNonNull = true) ∧
  (a.fGuardedNull = true → σ.fNonNull = false) ∧
  (a.correlated = true → σ.fNonNull = true → σ.pNonNull = true)

/-- `legacy_null_join::correlation_holds_on_side`: whether `f != 0 → p != 0`
holds on one side of a join. -/
def holdsOnSide (a : State) : Bool :=
  a.correlated ||
  provedNonNull a.pBinding ||
  (definitelyNull a.pBinding && a.fGuardedNull)

/-- `AbstractState::join` + `legacy_null_join::join` for `(p, f)`. -/
def join (x y : State) : State :=
  let b := joinShape x.pBinding y.pBinding
  let nullOnPath :=
    (x.pNullOnPath || y.pNullOnPath || definitelyNull x.pBinding || definitelyNull y.pBinding)
      && b.isSome
  let fNull := x.fGuardedNull && y.fGuardedNull
  let corr := (x.correlated || y.correlated) && holdsOnSide x && holdsOnSide y
  ⟨b, nullOnPath, fNull, corr, x.widened || y.widened⟩

/-- `legacy_null_join::narrow_correlated` on a branch of `if (f)` (`assumeNull = false`)
or `if (!f)` (`assumeNull = true`). -/
def narrowOnGuard (a : State) (assumeNull : Bool) : State :=
  if assumeNull || a.widened || !a.correlated then
    a
  else
    match a.pBinding with
    | some s =>
      if s.unknown && s.mayBeNull then
        { a with pBinding := some ⟨true, false⟩ }
      else
        a
    | none => a

/-- Transfer of rebinding `f` (`f = ...`): clears `fGuardedNull` and `correlated`. -/
def rebindF (a : State) : State :=
  { a with fGuardedNull := false, correlated := false }

/-- Transfer of rebinding `p`: clears `pNullOnPath` and sets `correlated := copiedFromF`. -/
def rebindP (a : State) (newBinding : Option Shape) (copiedFromF : Bool) : State :=
  { a with pBinding := newBinding, pNullOnPath := false, correlated := copiedFromF }

/-- Base obligation discharge under rule 83 (`QCore.NullJoinDischarge.dischargedNew`). -/
def discharged (a : State) : Bool :=
  dischargedNew ⟨a.pBinding, a.pNullOnPath⟩

/-! ## Soundness -/

theorem holds_on_side_sound (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hh : holdsOnSide a = true) (hf : σ.fNonNull = true) :
    σ.pNonNull = true := by
  obtain ⟨_, _, hpnn, hfn, hcorr⟩ := hγ
  simp only [holdsOnSide, Bool.or_eq_true, Bool.and_eq_true] at hh
  rcases hh with (hc | hp) | ⟨_, hfg⟩
  · exact hcorr hc hf
  · exact hpnn hp
  · have := hfn hfg
    rw [hf] at this
    cases this

theorem join_sound_left (x y : State) (σ : Concrete) (hγ : gamma x σ) :
    gamma (join x y) σ := by
  obtain ⟨hne, hdn, hpnn, hfn, hcorr⟩ := hγ
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, hx, hy] at h
            exact hne hx
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, definitelyNull, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, definitelyNull, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, definitelyNull, hx, hy] at h
            · exact False.elim (hne hx)
            · exact hdn (by simp [definitelyNull, hx])
            · exact hdn (by simp [definitelyNull, hx])
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, provedNonNull, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, provedNonNull, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, provedNonNull, hx, hy] at h
            · exact False.elim (hne hx)
            · exact hpnn (by simp [provedNonNull, hx])
            · exact hpnn (by simp [provedNonNull, hx])
  · intro h
    simp only [join, Bool.and_eq_true] at h
    exact hfn h.1
  · intro h hf
    simp only [join, Bool.and_eq_true] at h
    exact holds_on_side_sound x σ ⟨hne, hdn, hpnn, hfn, hcorr⟩ h.1.2 hf

theorem join_comm_correlated (x y : State) :
    (join x y).correlated = (join y x).correlated := by
  simp only [join]
  cases x.correlated <;> cases y.correlated <;>
    cases holdsOnSide x <;> cases holdsOnSide y <;> rfl

theorem join_sound_right (x y : State) (σ : Concrete) (hγ : gamma y σ) :
    gamma (join x y) σ := by
  obtain ⟨hne, hdn, hpnn, hfn, hcorr⟩ := hγ
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, hx, hy] at h
            exact hne hy
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, definitelyNull, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, definitelyNull, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, definitelyNull, hx, hy] at h
            · exact hdn (by simp [definitelyNull, hy])
            · exact False.elim (hne hy)
            · exact hdn (by simp [definitelyNull, hy])
  · intro h
    cases hx : x.pBinding with
    | none =>
      cases hy : y.pBinding <;> simp [join, joinShape, provedNonNull, hx, hy] at h
    | some sx =>
      cases hy : y.pBinding with
      | none => simp [join, joinShape, provedNonNull, hx, hy] at h
      | some sy =>
        cases sx with
        | mk ux mx =>
          cases sy with
          | mk uy my =>
            cases ux <;> cases mx <;> cases uy <;> cases my <;>
              simp [join, joinShape, provedNonNull, hx, hy] at h
            · exact hpnn (by simp [provedNonNull, hy])
            · exact False.elim (hne hy)
            · exact hpnn (by simp [provedNonNull, hy])
  · intro h
    simp only [join, Bool.and_eq_true] at h
    exact hfn h.2
  · intro h hf
    simp only [join, Bool.and_eq_true] at h
    exact holds_on_side_sound y σ ⟨hne, hdn, hpnn, hfn, hcorr⟩ h.2 hf

/-- **Soundness of narrowing**: on the `f != 0` edge (`assumeNull = false`),
every concrete state satisfying `γ a` and `σ.fNonNull = true` satisfies
`γ (narrowOnGuard a false)`, and if the narrowed state resolves `p` as non-null,
then `σ.pNonNull = true`. -/
theorem narrow_on_guard_sound (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hf : σ.fNonNull = true) :
    gamma (narrowOnGuard a false) σ := by
  unfold narrowOnGuard
  split
  · exact hγ
  · rename_i hcond
    have hcorr : a.correlated = true := by
      cases hc : a.correlated
      · simp [hc] at hcond
      · rfl
    have hp : σ.pNonNull = true := hγ.2.2.2.2 hcorr hf
    cases hb : a.pBinding with
    | none => exact hγ
    | some s =>
      simp only
      by_cases hsm : (s.unknown && s.mayBeNull) = true
      · simp only [hsm, ↓reduceIte]
        refine ⟨by simp, ?_, ?_, hγ.2.2.2.1, hγ.2.2.2.2⟩
        · intro h
          simp [definitelyNull] at h
        · intro _
          exact hp
      · simp only [hsm]
        exact hγ

theorem narrow_proved_nonnull_implies_concrete_nonnull (a : State) (σ : Concrete)
    (hγ : gamma a σ) (hf : σ.fNonNull = true)
    (hp : provedNonNull (narrowOnGuard a false).pBinding = true) :
    σ.pNonNull = true :=
  (narrow_on_guard_sound a σ hγ hf).2.2.1 hp

/-! ## Fail-closed negatives -/

/-- Wrong polarity (`assumeNull = true`, e.g. `if (f) return 0; return p->n;`)
never narrows `p`. -/
theorem wrong_polarity_never_narrows (a : State) :
    narrowOnGuard a true = a := by
  simp [narrowOnGuard]

/-- Widened states (e.g. loop-widened bindings) never narrow `p`. -/
theorem widened_never_narrows (a : State) (h : a.widened = true) :
    narrowOnGuard a false = a := by
  simp [narrowOnGuard, h]

/-- Canonical `p = 0` branch with `f` guarded null (`else` of `if (f) p = f;`). -/
def nullBranchGuardedF : State :=
  ⟨some ⟨false, true⟩, false, true, false, false⟩

/-- Canonical `p = 0` branch WITHOUT `f` guarded null (`else` of `if (c) p = f;`). -/
def nullBranchUnguardedF : State :=
  ⟨some ⟨false, true⟩, false, false, false, false⟩

/-- Canonical `p = f` branch (custody-free copy of unbound formal `f`). -/
def copyFromFBranch : State :=
  ⟨none, false, false, true, false⟩

/-- Canonical `p = f->next` branch (path read, not copied from `f`). -/
def pathReadBranch : State :=
  ⟨some ⟨true, true⟩, false, false, false, false⟩

/-- Joining `p = 0` (with `f` NOT guarded null) and `p = f` drops correlation,
so testing `f != 0` afterwards does NOT discharge `p`. -/
theorem unguarded_null_branch_drops_correlation :
    let joined := join nullBranchUnguardedF copyFromFBranch
    joined.correlated = false ∧
    discharged (narrowOnGuard joined false) = false := by
  decide

/-- Reassigning `f` after the join drops correlation, so testing `f != 0`
afterwards does NOT discharge `p`. -/
theorem rebind_f_drops_correlation :
    let joined := join nullBranchGuardedF copyFromFBranch
    let after := rebindF joined
    after.correlated = false ∧
    discharged (narrowOnGuard after false) = false := by
  decide

/-- Reassigning `p = 0` after the join drops correlation, so testing `f != 0`
afterwards does NOT discharge `p`. -/
theorem rebind_p_to_null_drops_correlation :
    let joined := join nullBranchGuardedF copyFromFBranch
    let after := rebindP joined (some ⟨false, true⟩) false
    after.correlated = false ∧
    discharged (narrowOnGuard after false) = false := by
  decide

/-- A `p = f->next` branch inside `if (f)` does not establish correlation, so
testing `f != 0` afterwards does NOT discharge `p`. -/
theorem path_read_branch_does_not_correlate :
    let joined := join nullBranchGuardedF pathReadBranch
    joined.correlated = false ∧
    discharged (narrowOnGuard joined false) = false := by
  decide

/-- Wrong polarity after a correlated join stays undischarged. -/
theorem wrong_polarity_after_correlated_join_stays_refused :
    let joined := join nullBranchGuardedF copyFromFBranch
    discharged (narrowOnGuard joined true) = false := by
  decide

/-! ## Precision -/

/-- Joining `p = 0` (with `f` guarded null) and `p = f` preserves correlation,
and testing `f != 0` discharges `p` without needing a premise (`resolves = true`). -/
theorem correlated_guard_discharges :
    let joined := join nullBranchGuardedF copyFromFBranch
    let narrowed := narrowOnGuard joined false
    joined.correlated = true ∧
    discharged joined = false ∧
    resolves narrowed.pBinding = true ∧
    discharged narrowed = true := by
  decide

/-! ## Executable vectors bound to the Rust unit test -/

/-- Vector rows: `(label, lhs, rhs, assumeNull, expectedCorrelatedAfterJoin, expectedDischargedAfterNarrow)`. -/
def correlatedVectors : List (String × State × State × Bool × Bool × Bool) := [
  ("correlated guard non-null (if (f) p = f; if (!f) return 0;)",
    nullBranchGuardedF, copyFromFBranch, false, true, true),
  ("correlated guard non-null reversed join order",
    copyFromFBranch, nullBranchGuardedF, false, true, true),
  ("correlated guard wrong polarity (if (f) p = f; if (f) return 0;)",
    nullBranchGuardedF, copyFromFBranch, true, true, false),
  ("unguarded null branch (if (c) p = f; if (!f) return 0;)",
    nullBranchUnguardedF, copyFromFBranch, false, false, false),
  ("path read branch (if (f) p = f->next; if (!f) return 0;)",
    nullBranchGuardedF, pathReadBranch, false, false, false),
  ("widened correlated join never narrows",
    { nullBranchGuardedF with widened := true }, copyFromFBranch, false, true, false)
]

def correlatedVectorsAgree : Bool :=
  correlatedVectors.all (fun (_, x, y, assumeNull, expCorr, expDisch) =>
    let j := join x y
    let n := narrowOnGuard j assumeNull
    j.correlated == expCorr && discharged n == expDisch)

theorem correlated_vectors_hold : correlatedVectorsAgree = true := by decide

end QCore.NullJoinCorrelatedGuard
