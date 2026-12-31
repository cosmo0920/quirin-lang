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
# Formal Array Element Release (card AG1-FORMAL-ARRAY-ELEMENTS-RELEASED)

The abstract rule implemented by
`crates/qcore-c-gateway/src/formal_array_element_release.rs` and
`crates/qcore-c-gateway/src/legacy_formal_array_element_release.rs`, wired into
`legacy_transfer.rs` (`ElementRelease` and `BranchOnElementNull` fallback arms)
and `legacy_summary.rs` (`observations_match_contract`).

## Shape and admission

For a `for (i = 0; i < cnt; i++) X_destroy(arr[i]);` (optionally guarded by
`if (arr[i])` / `if (!arr[i]) continue;`) over a caller's formal pointer array:

1. `formalPointerArray`: `arr` is a formal parameter declared `T **arr`
   (non-volatile, non-`_Atomic`, frame-protected, non-descriptor);
2. `indexIsCounterName`: the subscript index is a plain counter name `i`
   (never a literal or post-increment);
3. `formalUnreboundAndUnreleased`: `arr` is never written, rebound, aliased,
   escaped, or released anywhere in the body;
4. `uniqueReleaseForBase`: there is exactly one `ElementRelease` and zero
   `ElementStore` nodes for `arr` in the CFG;
5. `enclosedInSingleCountedLoop`: the release executes inside a single
   top-level canonical counted loop over the same index `i` (no bypass of the
   header's body edge, no outer loop re-entering the header, at most once per
   iteration);
6. `nullGuardValid`: any `BranchOnElementNull` for `arr` is either absent or a
   single guard on `(arr, i)` inside the same loop body, before the release,
   with the release unreachable from the guard's null edge.

At transfer time (`runtimeAdmitted`), `arr` must additionally be unbound in
`state.pointers`. Plain summary publication is withheld (`summaryWithheld`)
whenever any formal-array element release is admitted, so no caller in the
same translation unit can read the formal as merely `Borrowed`.

## Sweep soundness model

Over a canonical counted loop `0, 1, …, cnt - 1` where each iteration `k`
releases at most element `k` once (and never another index), we prove that:
* no element index is ever released twice (`sweep_never_double_releases`);
* every released element lies in `[0, cnt)` (`sweep_only_releases_in_range`);
* the body's own tracked local custody state is preserved unchanged by an
  admitted formal-array element release step (`local_custody_preserved`).

## What this is not

Faithful Clang AST extraction, token slicing, CFG construction, and the
Rust-to-Lean correspondence are premises (trust boundary 28), not proved here.
-/

namespace QCore.FormalArrayElementRelease

/-! ## Static and runtime admission decisions -/

structure Premises where
  formalPointerArray : Bool
  indexIsCounterName : Bool
  formalUnreboundAndUnreleased : Bool
  uniqueReleaseForBase : Bool
  enclosedInSingleCountedLoop : Bool
  nullGuardValid : Bool
  deriving DecidableEq, Repr

/-- `formal_array_element_release::admitted`. -/
def admitted (p : Premises) : Bool :=
  p.formalPointerArray &&
  p.indexIsCounterName &&
  p.formalUnreboundAndUnreleased &&
  p.uniqueReleaseForBase &&
  p.enclosedInSingleCountedLoop &&
  p.nullGuardValid

/-- `formal_array_element_release::runtime_admitted`. -/
def runtimeAdmitted (staticAdmitted baseIsUnboundInState : Bool) : Bool :=
  staticAdmitted && baseIsUnboundInState

/-- `formal_array_element_release::summary_withheld`. -/
def summaryWithheld (anyAdmitted : Bool) : Bool :=
  anyAdmitted

/-- Decision vectors, row for row with
    `formal_array_element_release::tests::DECISION_VECTORS`. -/
def decisionVectors : List (Premises × Bool) :=
  [ ({ formalPointerArray := true,  indexIsCounterName := true,  formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := true,  nullGuardValid := true  }, true)
  , ({ formalPointerArray := false, indexIsCounterName := true,  formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := true,  nullGuardValid := true  }, false)
  , ({ formalPointerArray := true,  indexIsCounterName := false, formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := true,  nullGuardValid := true  }, false)
  , ({ formalPointerArray := true,  indexIsCounterName := true,  formalUnreboundAndUnreleased := false, uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := true,  nullGuardValid := true  }, false)
  , ({ formalPointerArray := true,  indexIsCounterName := true,  formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := false, enclosedInSingleCountedLoop := true,  nullGuardValid := true  }, false)
  , ({ formalPointerArray := true,  indexIsCounterName := true,  formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := false, nullGuardValid := true  }, false)
  , ({ formalPointerArray := true,  indexIsCounterName := true,  formalUnreboundAndUnreleased := true,  uniqueReleaseForBase := true,  enclosedInSingleCountedLoop := true,  nullGuardValid := false }, false)
  ]

theorem decision_vectors_hold :
    decisionVectors.all (fun (p, expected) => admitted p == expected) = true := by
  decide

theorem admitted_iff_all_premises (p : Premises) :
    admitted p = true ↔
      p.formalPointerArray = true ∧
      p.indexIsCounterName = true ∧
      p.formalUnreboundAndUnreleased = true ∧
      p.uniqueReleaseForBase = true ∧
      p.enclosedInSingleCountedLoop = true ∧
      p.nullGuardValid = true := by
  cases p with
  | mk a b c d e f =>
    cases a <;> cases b <;> cases c <;> cases d <;> cases e <;> cases f <;> simp [admitted]

theorem non_formal_array_is_refused (b c d e f : Bool) :
    admitted { formalPointerArray := false, indexIsCounterName := b,
               formalUnreboundAndUnreleased := c, uniqueReleaseForBase := d,
               enclosedInSingleCountedLoop := e, nullGuardValid := f } = false := by
  simp [admitted]

theorem non_counter_index_is_refused (a c d e f : Bool) :
    admitted { formalPointerArray := a, indexIsCounterName := false,
               formalUnreboundAndUnreleased := c, uniqueReleaseForBase := d,
               enclosedInSingleCountedLoop := e, nullGuardValid := f } = false := by
  simp [admitted]

theorem rebound_or_released_formal_is_refused (a b d e f : Bool) :
    admitted { formalPointerArray := a, indexIsCounterName := b,
               formalUnreboundAndUnreleased := false, uniqueReleaseForBase := d,
               enclosedInSingleCountedLoop := e, nullGuardValid := f } = false := by
  simp [admitted]

theorem non_unique_release_is_refused (a b c e f : Bool) :
    admitted { formalPointerArray := a, indexIsCounterName := b,
               formalUnreboundAndUnreleased := c, uniqueReleaseForBase := false,
               enclosedInSingleCountedLoop := e, nullGuardValid := f } = false := by
  simp [admitted]

theorem unenclosed_loop_is_refused (a b c d f : Bool) :
    admitted { formalPointerArray := a, indexIsCounterName := b,
               formalUnreboundAndUnreleased := c, uniqueReleaseForBase := d,
               enclosedInSingleCountedLoop := false, nullGuardValid := f } = false := by
  simp [admitted]

theorem invalid_null_guard_is_refused (a b c d e : Bool) :
    admitted { formalPointerArray := a, indexIsCounterName := b,
               formalUnreboundAndUnreleased := c, uniqueReleaseForBase := d,
               enclosedInSingleCountedLoop := e, nullGuardValid := false } = false := by
  simp [admitted]

theorem bound_formal_is_refused_at_runtime (staticAdmitted : Bool) :
    runtimeAdmitted staticAdmitted false = false := by
  simp [runtimeAdmitted]

theorem admitted_body_withholds_summary :
    summaryWithheld true = true := by
  rfl

/-! ## Counted-loop element release sweep soundness -/

/-- State of each formal array element during a counted release sweep. -/
inductive ElemState where
  | callerOwned
  | released
  deriving DecidableEq, Repr

/-- Abstract state of a sweep: the array element map, whether any double
    release occurred, and an opaque local custody state `σ`. -/
structure SweepState (σ : Type) where
  elems : Nat → ElemState
  doubleRelease : Bool
  localCustody : σ

/-- One iteration `k` of the loop, with `guardPasses k` deciding whether the
    optional null guard takes the release branch on element `k`. -/
def stepIteration {σ : Type} (guardPasses : Nat → Bool) (k : Nat)
    (st : SweepState σ) : SweepState σ :=
  if guardPasses k then
    match st.elems k with
    | .callerOwned =>
      { st with elems := fun j => if j = k then .released else st.elems j }
    | .released =>
      { st with doubleRelease := true }
  else
    st

/-- Execute iterations `0, 1, …, n - 1` in order. -/
def runSweep {σ : Type} (guardPasses : Nat → Bool) :
    Nat → SweepState σ → SweepState σ
  | 0, st => st
  | n + 1, st => stepIteration guardPasses n (runSweep guardPasses n st)

/-- Initial sweep state: every caller element is `callerOwned`, no double
    release, and local custody is `loc`. -/
def initSweep {σ : Type} (loc : σ) : SweepState σ :=
  { elems := fun _ => .callerOwned, doubleRelease := false, localCustody := loc }

/-- Invariant: after `n` iterations, every index `j ≥ n` is still
    `callerOwned`, `doubleRelease` is `false`, and `localCustody` is unchanged. -/
theorem sweep_invariant {σ : Type} (guardPasses : Nat → Bool) (loc : σ) (n : Nat) :
    (∀ j, n ≤ j → (runSweep guardPasses n (initSweep loc)).elems j = .callerOwned) ∧
    (runSweep guardPasses n (initSweep loc)).doubleRelease = false ∧
    (runSweep guardPasses n (initSweep loc)).localCustody = loc := by
  induction n with
  | zero =>
    refine ⟨?_, rfl, rfl⟩
    intro j _
    rfl
  | succ k ih =>
    rcases ih with ⟨hTail, hNoDbl, hLoc⟩
    have hk : (runSweep guardPasses k (initSweep loc)).elems k = .callerOwned :=
      hTail k (Nat.le_refl k)
    simp only [runSweep, stepIteration]
    cases hGuard : guardPasses k
    · refine ⟨?_, hNoDbl, hLoc⟩
      intro j hj
      exact hTail j (Nat.le_of_succ_le hj)
    · simp only [hk]
      refine ⟨?_, hNoDbl, hLoc⟩
      intro j hj
      have hne : j ≠ k := Nat.ne_of_gt (Nat.lt_of_lt_of_le (Nat.lt_succ_self k) hj)
      simp only [hne, ↓reduceIte]
      exact hTail j (Nat.le_of_succ_le hj)

/-- A canonical counted sweep over `0..cnt` never double-releases any element. -/
theorem sweep_never_double_releases {σ : Type} (guardPasses : Nat → Bool) (loc : σ) (cnt : Nat) :
    (runSweep guardPasses cnt (initSweep loc)).doubleRelease = false :=
  (sweep_invariant guardPasses loc cnt).2.1

/-- Every element at index `j ≥ cnt` remains untouched (`callerOwned`). -/
theorem sweep_only_releases_in_range {σ : Type} (guardPasses : Nat → Bool) (loc : σ) (cnt j : Nat)
    (hj : cnt ≤ j) :
    (runSweep guardPasses cnt (initSweep loc)).elems j = .callerOwned :=
  (sweep_invariant guardPasses loc cnt).1 j hj

/-- An admitted formal-array element release sweep preserves the function's
    tracked local custody state unchanged (so local leaks, double-releases,
    and UAFs remain detected identically). -/
theorem local_custody_preserved {σ : Type} (guardPasses : Nat → Bool) (loc : σ) (cnt : Nat) :
    (runSweep guardPasses cnt (initSweep loc)).localCustody = loc :=
  (sweep_invariant guardPasses loc cnt).2.2

/-- Repeating the sweep a second time on a non-empty array with an unguarded
    release triggers a double release (justifying `uniqueReleaseForBase` and
    the no-outer-loop premise). -/
theorem repeated_sweep_double_releases {σ : Type} (loc : σ) :
    (stepIteration (fun _ => true) 0 (runSweep (fun _ => true) 1 (initSweep loc))).doubleRelease =
      true := by
  rfl

end QCore.FormalArrayElementRelease
