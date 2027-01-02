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

import QCore.CellResultSet

/-!
# Descriptor zero-policy conformance boundary (card CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY)

For integer descriptors under POSIX's `[0, MAX]` live set (where `fd >= 0` is a
live descriptor — including descriptor `0`, stdin — and `fd < 0` / `fd == -1` is
the absent/error sentinel):

* Testing `if (fd > 0)` proves validity on its true edge (`fd > 0`), but its
  false edge (`fd <= 0`) contains BOTH `fd == 0` (live) and `fd == -1` (absent).
  Leaving the false edge unrefined is mandatory: closing only when `fd > 0`
  leaks descriptor `0` and must NEVER certify `Safe`.
* Symmetrically, `if (fd <= 0) return; close_fd(fd);` returns without closing
  on `fd == 0` and must NEVER certify `Safe`.
* Testing `if (fd >= 0) { close_fd(fd); }` or `if (fd < 0) return; close_fd(fd);`
  (or `fd != -1`, `fd == -1`, `fd > -1`, `fd <= -1`) cleanly partitions
  `[0, MAX]` from `-1` on both edges and certifies `Safe`.
* Calling `close_fd(fd)` without testing validity stays non-`Safe` (`Unknown`),
  and double-closing a valid descriptor is `Unsafe`.

This module mirrors `crates/qcore-c-gateway/src/legacy_descriptor_custody.rs`
(`Comparison`, `ValidityFact`, `facts`) and bridges to `QCore.CellResultSet`
(per-end cell protocols under POSIX's `[0, MAX]` vs. an explicit declared
`[1, MAX]` policy).
-/

namespace QCore.CellDescriptorZeroPolicy

open QCore.CellResultSet (fromOne fromZero absZero deadDecides zeroReading run)

/-! ## Descriptor validity comparisons (mirroring `legacy_descriptor_custody.rs`) -/

inductive Comparison where
  | lt
  | le
  | gt
  | ge
  | eq
  | ne
  deriving DecidableEq, Repr

inductive ValidityFact where
  | invalid
  | valid
  | unrefined
  deriving DecidableEq, Repr

/-- Concrete evaluation of `v OP k` over integer descriptors. -/
def evalCmp : Comparison → Int → Int → Bool
  | .lt, v, k => decide (v < k)
  | .le, v, k => decide (v ≤ k)
  | .gt, v, k => decide (v > k)
  | .ge, v, k => decide (v ≥ k)
  | .eq, v, k => decide (v = k)
  | .ne, v, k => decide (v ≠ k)

/-- Exact mirror of `legacy_descriptor_custody.rs::facts`: what `fd OP k`
establishes on its `(true, false)` edges for a POSIX `[0, MAX]` descriptor
creator returning `{-1} ∪ [0, MAX]`. -/
def validityFacts : Comparison → Int → ValidityFact × ValidityFact
  | .lt, 0    => (.invalid, .valid)
  | .le, -1   => (.invalid, .valid)
  | .eq, -1   => (.invalid, .valid)
  | .ge, 0    => (.valid, .invalid)
  | .gt, -1   => (.valid, .invalid)
  | .ne, -1   => (.valid, .invalid)
  | .gt, 0    => (.valid, .unrefined)
  | .le, 0    => (.unrefined, .valid)
  | _, _      => (.unrefined, .unrefined)

/-- A concrete descriptor value produced by a POSIX `[0, MAX]` creator:
either `-1` (failure sentinel) or `v ≥ 0` (live descriptor, including `0`). -/
def inCreatorDomain (v : Int) : Prop := v = -1 ∨ 0 ≤ v

/-- Soundness of the true-edge validity fact for every descriptor in the
creator domain `{-1} ∪ [0, MAX]`. -/
theorem facts_true_sound (cmp : Comparison) (k v : Int)
    (hdom : inCreatorDomain v) (htrue : evalCmp cmp v k = true) :
    ((validityFacts cmp k).1 = .valid → 0 ≤ v) ∧
    ((validityFacts cmp k).1 = .invalid → v < 0) := by
  unfold inCreatorDomain at hdom
  cases cmp <;> unfold validityFacts <;> simp only [evalCmp, decide_eq_true_eq] at htrue ⊢
  · -- lt
    by_cases hk : k = 0
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]
  · -- le
    by_cases hk1 : k = -1
    · subst hk1; constructor <;> intro h <;> cases h; omega
    · by_cases hk0 : k = 0
      · subst hk0; simp
      · simp [hk1, hk0]
  · -- gt
    by_cases hk1 : k = -1
    · subst hk1; constructor <;> intro h <;> cases h; omega
    · by_cases hk0 : k = 0
      · subst hk0; constructor <;> intro h <;> cases h; omega
      · simp [hk1, hk0]
  · -- ge
    by_cases hk : k = 0
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]
  · -- eq
    by_cases hk : k = -1
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]
  · -- ne
    by_cases hk : k = -1
    · subst hk; constructor <;> intro h <;> cases h; rcases hdom with rfl | hv <;> omega
    · simp [hk]

/-- Soundness of the false-edge validity fact for every descriptor in the
creator domain `{-1} ∪ [0, MAX]`. -/
theorem facts_false_sound (cmp : Comparison) (k v : Int)
    (hdom : inCreatorDomain v) (hfalse : evalCmp cmp v k = false) :
    ((validityFacts cmp k).2 = .valid → 0 ≤ v) ∧
    ((validityFacts cmp k).2 = .invalid → v < 0) := by
  unfold inCreatorDomain at hdom
  cases cmp <;> unfold validityFacts <;> simp only [evalCmp, decide_eq_false_iff_not] at hfalse ⊢
  · -- lt
    by_cases hk : k = 0
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]
  · -- le
    by_cases hk1 : k = -1
    · subst hk1; constructor <;> intro h <;> cases h; omega
    · by_cases hk0 : k = 0
      · subst hk0; constructor <;> intro h <;> cases h; omega
      · simp [hk1, hk0]
  · -- gt
    by_cases hk1 : k = -1
    · subst hk1; constructor <;> intro h <;> cases h; rcases hdom with rfl | hv <;> omega
    · by_cases hk0 : k = 0
      · subst hk0; simp
      · simp [hk1, hk0]
  · -- ge
    by_cases hk : k = 0
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]
  · -- eq
    by_cases hk : k = -1
    · subst hk; constructor <;> intro h <;> cases h; rcases hdom with rfl | hv <;> omega
    · simp [hk]
  · -- ne
    by_cases hk : k = -1
    · subst hk; constructor <;> intro h <;> cases h; omega
    · simp [hk]

/-! ## Descriptor 0 boundary witnesses -/

/-- `fd > 0` leaves its false edge `unrefined` because descriptor `0` is live
and takes the false branch. -/
theorem gt_zero_false_edge_is_unrefined :
    validityFacts .gt 0 = (.valid, .unrefined) ∧
    inCreatorDomain 0 ∧
    evalCmp .gt 0 0 = false := by
  exact ⟨rfl, Or.inr (Int.le_refl 0), rfl⟩

/-- `fd <= 0` leaves its true edge `unrefined` because descriptor `0` is live
and takes the true branch. -/
theorem le_zero_true_edge_is_unrefined :
    validityFacts .le 0 = (.unrefined, .valid) ∧
    inCreatorDomain 0 ∧
    evalCmp .le 0 0 = true := by
  exact ⟨rfl, Or.inr (Int.le_refl 0), rfl⟩

/-- Null-shaped equality tests against `0` (`fd == 0`, `fd != 0`) refine
neither edge because `0` is a valid descriptor. -/
theorem eq_ne_zero_refine_nothing :
    validityFacts .eq 0 = (.unrefined, .unrefined) ∧
    validityFacts .ne 0 = (.unrefined, .unrefined) := by
  decide

/-- Exact sentinel-splitting tests decide both edges. -/
theorem exact_guards_decide_both_edges :
    validityFacts .ge 0 = (.valid, .invalid) ∧
    validityFacts .lt 0 = (.invalid, .valid) ∧
    validityFacts .ne (-1) = (.valid, .invalid) ∧
    validityFacts .eq (-1) = (.invalid, .valid) ∧
    validityFacts .gt (-1) = (.valid, .invalid) ∧
    validityFacts .le (-1) = (.invalid, .valid) := by
  decide

/-! ## Custody verdict model for `open_fd` / guard / `close_fd` -/

inductive Verdict where
  | Safe
  | Unknown
  | Unsafe
  deriving DecidableEq, Repr

/-- Lattice join of verdicts: `Safe < Unknown < Unsafe` (spec §L21.2). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .Unsafe, _ => .Unsafe
  | _, .Unsafe => .Unsafe
  | .Unknown, _ => .Unknown
  | _, .Unknown => .Unknown
  | .Safe, .Safe => .Safe

/-- Verdict of a branch that calls `close_fd(fd)` once and exits.
Requires `valid`; an unrefined or invalid descriptor fails the `valid`
precondition (non-`Safe`). -/
def closeOnceVerdict : ValidityFact → Verdict
  | .valid => .Safe
  | .unrefined => .Unknown
  | .invalid => .Unknown

/-- Verdict of a branch that exits WITHOUT calling `close_fd(fd)`.
Requires `invalid`; if `valid` or `unrefined` (may still hold live descriptor
`0`), the descriptor leaks (`Unsafe`). -/
def exitWithoutCloseVerdict : ValidityFact → Verdict
  | .invalid => .Safe
  | .valid => .Unsafe
  | .unrefined => .Unsafe

/-- Verdict of `int fd = open_fd(); if (fd OP k) { close_fd(fd); }`
(`closeOnTrue = true`) or `int fd = open_fd(); if (fd OP k) return; close_fd(fd);`
(`closeOnTrue = false`). -/
def checkGuardedClose (cmp : Comparison) (k : Int) (closeOnTrue : Bool) : Verdict :=
  let (tFact, fFact) := validityFacts cmp k
  if closeOnTrue then
    (closeOnceVerdict tFact).join (exitWithoutCloseVerdict fFact)
  else
    (exitWithoutCloseVerdict tFact).join (closeOnceVerdict fFact)

/-- Verdict of `int fd = open_fd(); close_fd(fd);` with no validity guard. -/
def checkUntestedClose : Verdict :=
  closeOnceVerdict .unrefined

/-- Verdict of closing a valid descriptor twice (`close_fd(fd); close_fd(fd);`). -/
def checkDoubleClose (cmp : Comparison) (k : Int) (closeOnTrue : Bool) : Verdict :=
  let (tFact, fFact) := validityFacts cmp k
  let closeBranchFact := if closeOnTrue then tFact else fFact
  let exitBranchFact := if closeOnTrue then fFact else tFact
  let doubleCloseVerdict := match closeBranchFact with
    | .valid => Verdict.Unsafe -- second close on already-released descriptor
    | .unrefined => Verdict.Unknown
    | .invalid => Verdict.Unknown
  doubleCloseVerdict.join (exitWithoutCloseVerdict exitBranchFact)

/-! ## Negative fail-closed controls -/

/-- `if (fd > 0) { close_fd(fd); }` leaks `fd == 0` on the false branch and
never certifies `Safe`. -/
theorem gt_zero_guarded_close_never_safe :
    checkGuardedClose .gt 0 true = .Unsafe ∧
    checkGuardedClose .gt 0 true ≠ .Safe := by
  decide

/-- `if (fd <= 0) return; close_fd(fd);` leaks `fd == 0` on the true branch
and never certifies `Safe`. -/
theorem le_zero_early_return_never_safe :
    checkGuardedClose .le 0 false = .Unsafe ∧
    checkGuardedClose .le 0 false ≠ .Safe := by
  decide

/-- `if (fd == 0) return; close_fd(fd);` and `if (fd != 0) { close_fd(fd); }`
never certify `Safe`. -/
theorem eq_ne_zero_never_safe :
    checkGuardedClose .eq 0 false ≠ .Safe ∧
    checkGuardedClose .ne 0 true ≠ .Safe := by
  decide

/-- `int fd = open_fd(); close_fd(fd);` (untested `< 0`) stays non-`Safe`. -/
theorem untested_close_never_safe :
    checkUntestedClose = .Unknown ∧ checkUntestedClose ≠ .Safe := by
  decide

/-- Double-closing `fd` after `fd >= 0` or `if (fd < 0) return;` is `Unsafe`. -/
theorem double_close_is_unsafe :
    checkDoubleClose .ge 0 true = .Unsafe ∧
    checkDoubleClose .lt 0 false = .Unsafe := by
  decide

/-! ## Positive controls -/

/-- `if (fd >= 0) { close_fd(fd); }` certifies `Safe`. -/
theorem ge_zero_guarded_close_is_safe :
    checkGuardedClose .ge 0 true = .Safe := by
  decide

/-- `if (fd < 0) return; close_fd(fd);` certifies `Safe`. -/
theorem lt_zero_early_return_close_is_safe :
    checkGuardedClose .lt 0 false = .Safe := by
  decide

/-- Equivalent exact sentinel guards (`!= -1`, `== -1`, `> -1`, `<= -1`) also
certify `Safe`. -/
theorem equivalent_exact_guards_are_safe :
    checkGuardedClose .ne (-1) true = .Safe ∧
    checkGuardedClose .eq (-1) false = .Safe ∧
    checkGuardedClose .gt (-1) true = .Safe ∧
    checkGuardedClose .le (-1) false = .Safe := by
  decide

/-! ## End-to-end concrete execution soundness -/

/-- Does `if (fd OP k) { close_fd(fd); }` (`closeOnTrue = true`) or
`if (fd OP k) return; close_fd(fd);` (`closeOnTrue = false`) execute `close_fd`
on concrete descriptor `v`? -/
def concreteCloses (cmp : Comparison) (k : Int) (closeOnTrue : Bool) (v : Int) : Bool :=
  if closeOnTrue then evalCmp cmp v k else !evalCmp cmp v k

/-- Every `Safe` guarded-close program closes every live descriptor `v ≥ 0`
(including `v = 0`) and never closes the failure sentinel `v = -1`. -/
theorem safe_guarded_close_is_sound (cmp : Comparison) (k : Int) (closeOnTrue : Bool)
    (hsafe : checkGuardedClose cmp k closeOnTrue = .Safe) :
    ∀ v : Int, inCreatorDomain v →
      (0 ≤ v → concreteCloses cmp k closeOnTrue v = true) ∧
      (v < 0 → concreteCloses cmp k closeOnTrue v = false) := by
  intro v hdom
  unfold checkGuardedClose at hsafe
  cases closeOnTrue
  · -- closeOnTrue = false: exit on true, close on false
    simp only [Bool.false_eq_true, ↓reduceIte] at hsafe
    have hsplit : exitWithoutCloseVerdict (validityFacts cmp k).1 = .Safe ∧
                  closeOnceVerdict (validityFacts cmp k).2 = .Safe := by
      cases h1 : exitWithoutCloseVerdict (validityFacts cmp k).1 <;>
      cases h2 : closeOnceVerdict (validityFacts cmp k).2 <;>
      simp [h1, h2, Verdict.join] at hsafe ⊢
    have hinv : (validityFacts cmp k).1 = .invalid := by
      cases ht : (validityFacts cmp k).1 <;> simp [ht, exitWithoutCloseVerdict] at hsplit
      rfl
    have hval : (validityFacts cmp k).2 = .valid := by
      cases hf : (validityFacts cmp k).2 <;> simp [hf, closeOnceVerdict] at hsplit
      rfl
    constructor
    · intro hv
      unfold concreteCloses
      simp only [Bool.false_eq_true, ↓reduceIte, Bool.not_eq_true']
      cases hev : evalCmp cmp v k
      · rfl
      · have hlt := (facts_true_sound cmp k v hdom hev).2 hinv
        omega
    · intro hv
      unfold concreteCloses
      simp only [Bool.false_eq_true, ↓reduceIte, Bool.not_eq_false']
      cases hev : evalCmp cmp v k
      · have hge := (facts_false_sound cmp k v hdom hev).1 hval
        omega
      · rfl
  · -- closeOnTrue = true: close on true, exit on false
    simp only [↓reduceIte] at hsafe
    have hsplit : closeOnceVerdict (validityFacts cmp k).1 = .Safe ∧
                  exitWithoutCloseVerdict (validityFacts cmp k).2 = .Safe := by
      cases h1 : closeOnceVerdict (validityFacts cmp k).1 <;>
      cases h2 : exitWithoutCloseVerdict (validityFacts cmp k).2 <;>
      simp [h1, h2, Verdict.join] at hsafe ⊢
    have hval : (validityFacts cmp k).1 = .valid := by
      cases ht : (validityFacts cmp k).1 <;> simp [ht, closeOnceVerdict] at hsplit
      rfl
    have hinv : (validityFacts cmp k).2 = .invalid := by
      cases hf : (validityFacts cmp k).2 <;> simp [hf, exitWithoutCloseVerdict] at hsplit
      rfl
    constructor
    · intro hv
      unfold concreteCloses
      simp only [↓reduceIte]
      cases hev : evalCmp cmp v k
      · have hlt := (facts_false_sound cmp k v hdom hev).2 hinv
        omega
      · rfl
    · intro hv
      unfold concreteCloses
      simp only [↓reduceIte]
      cases hev : evalCmp cmp v k
      · rfl
      · have hge := (facts_true_sound cmp k v hdom hev).1 hval
        omega

/-- Concrete counterexample: `if (fd > 0) { close_fd(fd); }` fails to close
live descriptor `0`. -/
theorem gt_zero_fails_to_close_descriptor_zero :
    inCreatorDomain 0 ∧ concreteCloses .gt 0 true 0 = false := by
  exact ⟨Or.inr (Int.le_refl 0), rfl⟩

/-! ## Bridge to per-end cell protocols (`QCore.CellResultSet`) -/

/-- Under POSIX's `[0, MAX]` live set (`fromZero`), a per-end `> 0` cell guard
leaves its dead edge undecided on descriptor `0` (`zeroUndecided`), whereas an
explicit declared `[1, MAX]` policy (`fromOne`, `absZero`) decides it. -/
theorem cell_protocol_posix_zero_policy_contrast :
    deadDecides ⟨.positive, some fromZero, none⟩ = false ∧
    zeroReading ⟨.positive, some fromZero, none⟩ = true ∧
    run ⟨.positive, some fromZero, none⟩
      [.testLive, .close 0, .join, .free] none QCore.CellProtocolPerEnd.empty false = .zeroUndecided ∧
    deadDecides ⟨.positive, some fromOne, some absZero⟩ = true ∧
    run ⟨.positive, some fromOne, some absZero⟩
      [.testLive, .close 0, .join, .free] none QCore.CellProtocolPerEnd.empty false = .holds := by
  decide

end QCore.CellDescriptorZeroPolicy
