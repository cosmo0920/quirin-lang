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

import QCore.ResourceCalls

/-!
# Card `RESOURCE-HELPERS-SUBLOANS`: resource helper subloans and returned borrows

Formalizes lifetime containment, aliasing exclusivity, non-escaping local
borrows, and fail-closed refusal of invalid subloans and returned borrows for
resource helpers, paired with:

* `QCore.ResourceCalls` (access permissions, call-site aliasing compatibility,
  affine owned slots, minimum-extent obligations),
* `crates/qcore-core/src/resource_calls.rs` (closed `resource-calls.v1`
  fail-closed enforcement: whole-buffer shared/exclusive call-site borrows,
  refusal of borrowed return types, refusal of returning borrowed parameters as
  owned, refusal of transitive reborrowing/relending, and lexical bracketing of
  call-site borrows via `OwnershipOp::BorrowShared` / `OwnershipOp::BorrowMutable`),
* `crates/qcore-core/tests/resource_helpers_subloans.rs` (LLP64-safe integration
  suite exercising valid borrow-passing helper calls and fail-closed refusal of
  invalid subloan and returned-borrow patterns).

## What this module proves

1. **Lifetime containment & range rebasing (`lifetimeContained`, `rangeContained`)**:
   - Lexical scopes are ordered by depth (`ownerDepth ≤ loanDepth` means the
     owner outlives the loan).
   - Both lifetime containment and half-open range containment are transitive
     (`lifetimeContained_trans`, `rangeContained_trans`).
   - Every byte index inside a valid subloan range is strictly within the
     underlying resource's extent (`subloan_access_within_extent`).
2. **Aliasing exclusivity (`loansConflict`, `AliasingInvariant`, `admitSubloan`)**:
   - Two subloans of the same resource conflict iff their half-open byte ranges
     overlap and at least one is exclusive (`exclusive_overlapping_subloan_conflicts`,
     `overlapping_shared_subloans_compatible`,
     `disjoint_exclusive_subloans_compatible`).
   - Admitting a subloan preserves `AliasingInvariant` across the active loan
     set (`admitSubloan_preserves_aliasing`).
   - Invalid ranges, outliving lifetimes, and aliasing conflicts fail closed
     (`invalid_range_subloan_refused`, `outliving_subloan_refused`,
     `conflicting_subloan_refused`).
3. **Relending / subloan narrowing (`checkRelend`)**:
   - Relending from a parent loan is refused fail-closed if the subloan widens
     the parent range, escalates `.shared` to `.exclusive`, outlives the parent
     loan, or conflicts with an active loan
     (`relend_range_widening_refused`, `relend_privilege_escalation_refused`,
     `relend_outliving_parent_refused`).
   - Valid narrowed relends preserve range containment and lifetime containment
     (`valid_relend_preserves_containment`).
4. **Returned borrows & non-escaping local borrows (`checkReturnedBorrow`)**:
   - Any borrow originating from a callee-local resource (`originDepth ≥ calleeDepth`
     with `callerDepth < calleeDepth`) fails closed as a dangling local borrow
     (`local_borrow_cannot_escape`).
   - Any returned borrow conflicting with an active loan fails closed
     (`aliasing_returned_borrow_refused`).
   - Any admitted returned borrow is simultaneously non-dangling, in-bounds,
     and aliasing-exclusive (`admitted_returned_borrow_is_sound`).
5. **Closed `resource-calls.v1` fail-closed boundary (`checkV1Return`, `checkV1PassArg`)**:
   - Directly mirrors `crates/qcore-core/src/resource_calls.rs`: borrowed return
     types, escaping a borrowed parameter as owned, transitive reborrowing of a
     borrowed parameter, and incompatible multi-argument aliasing all fail
     closed (`v1_borrowed_return_refused`, `v1_borrow_escape_as_owned_refused`,
     `v1_relend_of_borrow_refused`, `v1_incompatible_aliasing_refused`).
-/

namespace QCore.ResourceHelpersSubloans

open QCore.ResourceCalls

/-- Access exclusivity mode of a subloan or returned borrow. -/
inductive SubloanMode where
  | shared
  | exclusive
  deriving DecidableEq, Repr

/-- Half-open byte range `[low, high)` within a resource buffer. -/
structure ByteRange where
  low : Nat
  high : Nat
  deriving DecidableEq, Repr

/-- Whether `[r.low, r.high)` is a well-formed subrange of `[0, extent)`. -/
def rangeValid (r : ByteRange) (extent : Nat) : Bool :=
  decide (r.low ≤ r.high ∧ r.high ≤ extent)

/-- Whether `sub` is contained within `parent` (`parent.low ≤ sub.low ≤ sub.high ≤ parent.high`). -/
def rangeContained (parent sub : ByteRange) : Bool :=
  decide (parent.low ≤ sub.low ∧ sub.low ≤ sub.high ∧ sub.high ≤ parent.high)

/-- Whether two half-open byte ranges share at least one byte. -/
def rangesOverlap (a b : ByteRange) : Bool :=
  decide (max a.low b.low < min a.high b.high)

/-- Lexical lifetime containment: `ownerDepth ≤ loanDepth` means the owner's
    lexical scope encloses (outlives) the loan's lexical scope. -/
def lifetimeContained (ownerDepth loanDepth : Nat) : Bool :=
  decide (ownerDepth ≤ loanDepth)

/-- A live subloan or returned borrow record. -/
structure Subloan where
  resource : Nat
  ownerDepth : Nat
  loanDepth : Nat
  mode : SubloanMode
  range : ByteRange
  deriving DecidableEq, Repr

/-- Decision returned by subloan admission and relending checks. -/
inductive SubloanDecision where
  | admitted
  | refusedInvalidRange
  | refusedLifetimeOutlivesOwner
  | refusedAliasingConflict
  | refusedRangeWidening
  | refusedPrivilegeEscalation
  deriving DecidableEq, Repr

/-- Decision returned by returned-borrow checks. -/
inductive ReturnBorrowDecision where
  | admitted
  | refusedDanglingLocalBorrow
  | refusedInvalidRange
  | refusedAliasingReturnedBorrow
  deriving DecidableEq, Repr

/-! ### 1. Lifetime containment and range rebasing -/

theorem lifetimeContained_refl (d : Nat) : lifetimeContained d d = true := by
  simp [lifetimeContained]

theorem lifetimeContained_trans (d0 d1 d2 : Nat)
    (h01 : lifetimeContained d0 d1 = true)
    (h12 : lifetimeContained d1 d2 = true) :
    lifetimeContained d0 d2 = true := by
  simp only [lifetimeContained, decide_eq_true_eq] at h01 h12 ⊢
  omega

theorem rangeContained_trans (r0 r1 r2 : ByteRange)
    (h01 : rangeContained r0 r1 = true)
    (h12 : rangeContained r1 r2 = true) :
    rangeContained r0 r2 = true := by
  simp only [rangeContained, decide_eq_true_eq] at h01 h12 ⊢
  omega

theorem subloan_access_within_extent (r : ByteRange) (extent idx : Nat)
    (hvalid : rangeValid r extent = true)
    (_hlow : r.low ≤ idx)
    (hhigh : idx < r.high) :
    idx < extent := by
  simp only [rangeValid, decide_eq_true_eq] at hvalid
  omega

theorem rangesOverlap_symm (a b : ByteRange) :
    rangesOverlap a b = rangesOverlap b a := by
  simp only [rangesOverlap, Nat.max_comm, Nat.min_comm]

theorem empty_range_never_overlaps (a b : ByteRange) (hempty : a.low = a.high) :
    rangesOverlap a b = false := by
  simp only [rangesOverlap, decide_eq_false_iff_not]
  omega

theorem disjoint_ranges_do_not_overlap (a b : ByteRange) (hdisj : a.high ≤ b.low) :
    rangesOverlap a b = false := by
  simp only [rangesOverlap, decide_eq_false_iff_not]
  omega

/-! ### 2. Aliasing exclusivity -/

/-- Two subloans conflict iff they target the same resource, their byte ranges
    overlap, and at least one of them holds exclusive (write) authority. -/
def loansConflict (a b : Subloan) : Bool :=
  (a.resource == b.resource) &&
    rangesOverlap a.range b.range &&
    (a.mode == .exclusive || b.mode == .exclusive)

theorem loansConflict_symm (a b : Subloan) :
    loansConflict a b = loansConflict b a := by
  by_cases h : a.resource = b.resource
  · simp [loansConflict, h, rangesOverlap_symm, Bool.or_comm]
  · have h1 : (a.resource == b.resource) = false := beq_eq_false_iff_ne.mpr h
    have h2 : (b.resource == a.resource) = false := beq_eq_false_iff_ne.mpr (Ne.symm h)
    simp [loansConflict, h1, h2]

theorem different_resources_never_conflict (a b : Subloan)
    (hne : a.resource ≠ b.resource) :
    loansConflict a b = false := by
  simp [loansConflict, hne]

theorem overlapping_shared_subloans_compatible (a b : Subloan)
    (ha : a.mode = .shared) (hb : b.mode = .shared) :
    loansConflict a b = false := by
  simp [loansConflict, ha, hb]

theorem disjoint_exclusive_subloans_compatible (a b : Subloan)
    (hdisj : a.range.high ≤ b.range.low) :
    loansConflict a b = false := by
  simp [loansConflict, disjoint_ranges_do_not_overlap a.range b.range hdisj]

theorem exclusive_overlapping_subloan_conflicts (a b : Subloan)
    (hres : a.resource = b.resource)
    (hoverlap : rangesOverlap a.range b.range = true)
    (hexcl : a.mode = .exclusive) :
    loansConflict a b = true := by
  simp [loansConflict, hres, hoverlap, hexcl]

theorem exclusive_subloan_blocks_shared_overlap (a b : Subloan)
    (hres : a.resource = b.resource)
    (hoverlap : rangesOverlap a.range b.range = true)
    (ha : a.mode = .shared) (hb : b.mode = .exclusive) :
    loansConflict a b = true := by
  simp [loansConflict, hres, hoverlap, ha, hb]

/-- Whether `candidate` conflicts with any loan in `active`. -/
def conflictsWithAny (active : List Subloan) (candidate : Subloan) : Bool :=
  active.any (loansConflict candidate)

theorem conflictsWithAny_false_iff (active : List Subloan) (candidate : Subloan) :
    conflictsWithAny active candidate = false ↔
      ∀ loan ∈ active, loansConflict candidate loan = false := by
  induction active with
  | nil => simp [conflictsWithAny]
  | cons x xs ih =>
    simp only [conflictsWithAny, List.any_cons, Bool.or_eq_false_iff, List.mem_cons,
      forall_eq_or_imp]
    constructor
    · intro ⟨hx, hxs⟩
      exact ⟨hx, ih.mp hxs⟩
    · intro ⟨hx, hxs⟩
      exact ⟨hx, ih.mpr hxs⟩

/-- Pairwise aliasing-exclusivity invariant over a list of active subloans. -/
def AliasingInvariant : List Subloan → Prop
  | [] => True
  | x :: xs => (∀ y ∈ xs, loansConflict x y = false) ∧ AliasingInvariant xs

/-- Check whether `candidate` may be admitted alongside `active` for a resource
    of `extent` bytes. -/
def admitSubloan (active : List Subloan) (candidate : Subloan) (extent : Nat) :
    SubloanDecision :=
  if !rangeValid candidate.range extent then
    .refusedInvalidRange
  else if !lifetimeContained candidate.ownerDepth candidate.loanDepth then
    .refusedLifetimeOutlivesOwner
  else if conflictsWithAny active candidate then
    .refusedAliasingConflict
  else
    .admitted

theorem invalid_range_subloan_refused (active : List Subloan) (candidate : Subloan)
    (extent : Nat) (hbad : rangeValid candidate.range extent = false) :
    admitSubloan active candidate extent = .refusedInvalidRange := by
  simp [admitSubloan, hbad]

theorem outliving_subloan_refused (active : List Subloan) (candidate : Subloan)
    (extent : Nat)
    (hvalid : rangeValid candidate.range extent = true)
    (houtlive : candidate.loanDepth < candidate.ownerDepth) :
    admitSubloan active candidate extent = .refusedLifetimeOutlivesOwner := by
  have hlc : lifetimeContained candidate.ownerDepth candidate.loanDepth = false := by
    simp only [lifetimeContained, decide_eq_false_iff_not]
    omega
  simp [admitSubloan, hvalid, hlc]

theorem conflicting_subloan_refused (active : List Subloan) (candidate : Subloan)
    (extent : Nat)
    (hvalid : rangeValid candidate.range extent = true)
    (hlc : lifetimeContained candidate.ownerDepth candidate.loanDepth = true)
    (hconf : conflictsWithAny active candidate = true) :
    admitSubloan active candidate extent = .refusedAliasingConflict := by
  simp [admitSubloan, hvalid, hlc, hconf]

theorem admitSubloan_sound (active : List Subloan) (candidate : Subloan) (extent : Nat)
    (hadmit : admitSubloan active candidate extent = .admitted) :
    rangeValid candidate.range extent = true ∧
      lifetimeContained candidate.ownerDepth candidate.loanDepth = true ∧
      conflictsWithAny active candidate = false := by
  unfold admitSubloan at hadmit
  cases hrv : rangeValid candidate.range extent <;> simp [hrv] at hadmit
  cases hlc : lifetimeContained candidate.ownerDepth candidate.loanDepth <;> simp [hlc] at hadmit
  cases hca : conflictsWithAny active candidate <;> simp [hca] at hadmit
  exact ⟨rfl, rfl, rfl⟩

theorem admitSubloan_preserves_aliasing (active : List Subloan) (candidate : Subloan)
    (extent : Nat)
    (hinv : AliasingInvariant active)
    (hadmit : admitSubloan active candidate extent = .admitted) :
    AliasingInvariant (candidate :: active) := by
  have ⟨_, _, hnoConf⟩ := admitSubloan_sound active candidate extent hadmit
  exact ⟨(conflictsWithAny_false_iff active candidate).mp hnoConf, hinv⟩

/-! ### 3. Relending / subloan narrowing -/

/-- Whether a subloan mode `child` is permitted when reborrowing from `parent`.
    Shared borrows cannot escalate to exclusive borrows. -/
def modeDowngradeAllowed : SubloanMode → SubloanMode → Bool
  | .exclusive, _ => true
  | .shared, .shared => true
  | .shared, .exclusive => false

/-- Checked relending of a `parent` subloan into a `child` subloan. -/
def checkRelend (active : List Subloan) (parent child : Subloan) : SubloanDecision :=
  if parent.resource != child.resource then
    .refusedInvalidRange
  else if !rangeContained parent.range child.range then
    .refusedRangeWidening
  else if !modeDowngradeAllowed parent.mode child.mode then
    .refusedPrivilegeEscalation
  else if !lifetimeContained parent.loanDepth child.loanDepth then
    .refusedLifetimeOutlivesOwner
  else if conflictsWithAny active child then
    .refusedAliasingConflict
  else
    .admitted

theorem relend_range_widening_refused (active : List Subloan) (parent child : Subloan)
    (hres : parent.resource = child.resource)
    (hwiden : rangeContained parent.range child.range = false) :
    checkRelend active parent child = .refusedRangeWidening := by
  simp [checkRelend, hres, hwiden]

theorem relend_privilege_escalation_refused (active : List Subloan) (parent child : Subloan)
    (hres : parent.resource = child.resource)
    (hrc : rangeContained parent.range child.range = true)
    (hp : parent.mode = .shared) (hc : child.mode = .exclusive) :
    checkRelend active parent child = .refusedPrivilegeEscalation := by
  simp [checkRelend, hres, hrc, hp, hc, modeDowngradeAllowed]

theorem relend_outliving_parent_refused (active : List Subloan) (parent child : Subloan)
    (hres : parent.resource = child.resource)
    (hrc : rangeContained parent.range child.range = true)
    (hmode : modeDowngradeAllowed parent.mode child.mode = true)
    (houtlive : child.loanDepth < parent.loanDepth) :
    checkRelend active parent child = .refusedLifetimeOutlivesOwner := by
  have hlc : lifetimeContained parent.loanDepth child.loanDepth = false := by
    simp only [lifetimeContained, decide_eq_false_iff_not]
    omega
  simp [checkRelend, hres, hrc, hmode, hlc]

theorem valid_relend_preserves_containment (active : List Subloan)
    (parent child : Subloan) (extent : Nat)
    (hpRange : rangeValid parent.range extent = true)
    (hpLife : lifetimeContained parent.ownerDepth parent.loanDepth = true)
    (hadmit : checkRelend active parent child = .admitted) :
    rangeValid child.range extent = true ∧
      lifetimeContained parent.ownerDepth child.loanDepth = true := by
  unfold checkRelend at hadmit
  cases hres : (parent.resource != child.resource) <;> simp [hres] at hadmit
  cases hrc : rangeContained parent.range child.range <;> simp [hrc] at hadmit
  cases hmode : modeDowngradeAllowed parent.mode child.mode <;> simp [hmode] at hadmit
  cases hlc : lifetimeContained parent.loanDepth child.loanDepth <;> simp [hlc] at hadmit
  cases hca : conflictsWithAny active child <;> simp [hca] at hadmit
  constructor
  · simp only [rangeValid, rangeContained, decide_eq_true_eq] at hpRange hrc ⊢
    omega
  · exact lifetimeContained_trans parent.ownerDepth parent.loanDepth child.loanDepth hpLife hlc

/-! ### 4. Returned borrows and non-escaping local borrows -/

/-- Specification of a borrow that a helper attempts to return to its caller. -/
structure ReturnedBorrow where
  resource : Nat
  originDepth : Nat
  callerDepth : Nat
  calleeDepth : Nat
  mode : SubloanMode
  range : ByteRange
  deriving DecidableEq, Repr

/-- Convert a returned borrow into the caller-side `Subloan` it would establish. -/
def ReturnedBorrow.toCallerSubloan (rb : ReturnedBorrow) : Subloan :=
  { resource := rb.resource
    ownerDepth := rb.originDepth
    loanDepth := rb.callerDepth
    mode := rb.mode
    range := rb.range }

/-- Check whether returning `rb` to the caller is sound (non-dangling,
    in-bounds, and aliasing-exclusive against caller-active loans). -/
def checkReturnedBorrow (callerActive : List Subloan) (rb : ReturnedBorrow)
    (extent : Nat) : ReturnBorrowDecision :=
  if !lifetimeContained rb.originDepth rb.callerDepth then
    .refusedDanglingLocalBorrow
  else if !rangeValid rb.range extent then
    .refusedInvalidRange
  else if conflictsWithAny callerActive rb.toCallerSubloan then
    .refusedAliasingReturnedBorrow
  else
    .admitted

/-- Any resource allocated inside the callee (`rb.originDepth ≥ rb.calleeDepth`)
    strictly inside the caller (`rb.callerDepth < rb.calleeDepth`) can never
    escape as a returned borrow. -/
theorem local_borrow_cannot_escape (callerActive : List Subloan) (rb : ReturnedBorrow)
    (extent : Nat)
    (hframe : rb.callerDepth < rb.calleeDepth)
    (hlocal : rb.calleeDepth ≤ rb.originDepth) :
    checkReturnedBorrow callerActive rb extent = .refusedDanglingLocalBorrow := by
  have hnot : lifetimeContained rb.originDepth rb.callerDepth = false := by
    simp only [lifetimeContained, decide_eq_false_iff_not]
    omega
  simp [checkReturnedBorrow, hnot]

theorem aliasing_returned_borrow_refused (callerActive : List Subloan)
    (rb : ReturnedBorrow) (extent : Nat)
    (hlc : lifetimeContained rb.originDepth rb.callerDepth = true)
    (hrv : rangeValid rb.range extent = true)
    (hconf : conflictsWithAny callerActive rb.toCallerSubloan = true) :
    checkReturnedBorrow callerActive rb extent = .refusedAliasingReturnedBorrow := by
  simp [checkReturnedBorrow, hlc, hrv, hconf]

theorem admitted_returned_borrow_is_sound (callerActive : List Subloan)
    (rb : ReturnedBorrow) (extent : Nat)
    (hinv : AliasingInvariant callerActive)
    (hadmit : checkReturnedBorrow callerActive rb extent = .admitted) :
    rb.originDepth ≤ rb.callerDepth ∧
      rangeValid rb.range extent = true ∧
      AliasingInvariant (rb.toCallerSubloan :: callerActive) := by
  unfold checkReturnedBorrow at hadmit
  cases hlc : lifetimeContained rb.originDepth rb.callerDepth <;> simp [hlc] at hadmit
  cases hrv : rangeValid rb.range extent <;> simp [hrv] at hadmit
  cases hca : conflictsWithAny callerActive rb.toCallerSubloan <;> simp [hca] at hadmit
  refine ⟨?_, rfl, ?_⟩
  · simpa [lifetimeContained] using hlc
  · exact ⟨(conflictsWithAny_false_iff callerActive rb.toCallerSubloan).mp hca, hinv⟩

/-! ### 5. Closed `resource-calls.v1` fail-closed boundary (`resource_calls.rs`) -/

/-- Return types matching `qcore_core::resource_calls::Type`. -/
inductive V1Type where
  | unit
  | i32
  | ownedBytes
  | readBytes
  | writeBytes
  deriving DecidableEq, Repr

/-- Binding custody states matching `qcore_core::resource_calls::Binding`. -/
inductive V1Binding where
  | owned
  | readParam
  | writeParam
  | scalar
  | moved
  | dropped
  deriving DecidableEq, Repr

/-- Closed `resource-calls.v1` return-type admission: borrowed return types are
    always refused fail-closed (`"borrowed results are unsupported"`). -/
def v1ReturnTypeAdmitted : V1Type → Bool
  | .unit | .i32 | .ownedBytes => true
  | .readBytes | .writeBytes => false

/-- Closed `resource-calls.v1` borrow/lend argument admission: passing a
    borrowed argument requires live owned bytes (`"borrow requires live owned bytes"`),
    so transitive reborrowing/relending of a borrowed parameter fails closed. -/
def v1BorrowArgAdmitted : V1Binding → Bool
  | .owned => true
  | .readParam | .writeParam | .scalar | .moved | .dropped => false

/-- Closed `resource-calls.v1` owned-return admission: returning a value as
    `OwnedBytes` requires live owned bytes (`"owned return requires live owned bytes"`). -/
def v1OwnedReturnAdmitted : V1Binding → Bool
  | .owned => true
  | .readParam | .writeParam | .scalar | .moved | .dropped => false

theorem v1_read_return_refused : v1ReturnTypeAdmitted .readBytes = false := by decide
theorem v1_write_return_refused : v1ReturnTypeAdmitted .writeBytes = false := by decide

theorem v1_relend_of_read_param_refused : v1BorrowArgAdmitted .readParam = false := by decide
theorem v1_relend_of_write_param_refused : v1BorrowArgAdmitted .writeParam = false := by decide
theorem v1_borrow_of_moved_refused : v1BorrowArgAdmitted .moved = false := by decide
theorem v1_borrow_of_dropped_refused : v1BorrowArgAdmitted .dropped = false := by decide

theorem v1_borrow_escape_as_owned_refused (b : V1Binding)
    (hborrow : b = .readParam ∨ b = .writeParam) :
    v1OwnedReturnAdmitted b = false := by
  rcases hborrow with rfl | rfl <;> decide

theorem v1_incompatible_write_write_aliasing_refused :
    aliasesCompatible [.writeLoan, .writeLoan] = false := by decide

theorem v1_incompatible_owned_write_aliasing_refused :
    aliasesCompatible [.owned, .writeLoan] = false := by decide

theorem v1_incompatible_owned_owned_aliasing_refused :
    aliasesCompatible [.owned, .owned] = false := by decide

/-! ### 6. Concrete positive & negative control witnesses -/

/-- Positive control: two disjoint exclusive subloans `[0, 4)` and `[4, 8)` of
    an 8-byte buffer at depth 1 (owner at depth 0) are both admitted and satisfy
    `AliasingInvariant`. -/
theorem disjoint_exclusive_subloans_admitted_witness :
    let s1 : Subloan := ⟨1, 0, 1, .exclusive, ⟨0, 4⟩⟩
    let s2 : Subloan := ⟨1, 0, 1, .exclusive, ⟨4, 8⟩⟩
    admitSubloan [] s1 8 = .admitted ∧
      admitSubloan [s1] s2 8 = .admitted := by
  decide

/-- Positive control: a helper returning a shared borrow of a caller-owned
    buffer (origin depth 0, caller depth 1, callee depth 2) with no conflicting
    active loans is admitted. -/
theorem valid_returned_borrow_witness :
    let rb : ReturnedBorrow := ⟨1, 0, 1, 2, .shared, ⟨0, 4⟩⟩
    checkReturnedBorrow [] rb 8 = .admitted := by
  decide

/-- Negative control: a helper attempting to return a borrow of a callee-local
    buffer (origin depth 2, caller depth 1, callee depth 2) fails closed as a
    dangling local borrow. -/
theorem dangling_local_returned_borrow_refused_witness :
    let rb : ReturnedBorrow := ⟨2, 2, 1, 2, .shared, ⟨0, 4⟩⟩
    checkReturnedBorrow [] rb 8 = .refusedDanglingLocalBorrow := by
  decide

/-- Negative control: overlapping exclusive subloans `[0, 5)` and `[4, 8)` on
    the same resource fail closed with `.refusedAliasingConflict`. -/
theorem overlapping_exclusive_subloans_refused_witness :
    let s1 : Subloan := ⟨1, 0, 1, .exclusive, ⟨0, 5⟩⟩
    let s2 : Subloan := ⟨1, 0, 1, .exclusive, ⟨4, 8⟩⟩
    admitSubloan [s1] s2 8 = .refusedAliasingConflict := by
  decide

end QCore.ResourceHelpersSubloans
