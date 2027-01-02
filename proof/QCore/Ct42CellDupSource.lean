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

import QCore.DisjointFootprint

/-!
# CT42-CELL-DUP-SOURCE — fail-closed descriptor duplication & alias boundary

Formalizes the fail-closed conformance boundary for card `CT42-CELL-DUP-SOURCE`
("No source form creates two names over one open description — the `dup`/`fdopen`
shape"):

1. **Protocol-cell identity (disjointness algebra)**:
   Two names created over one open file description — whether via `dup(fd)`
   (distinct descriptor slots sharing one open description cell) or `fdopen(fd, "r")`
   (a stream handle wrapping the same open description cell) — share one
   `ProtocolCellId`. Composing with the unedited `QCore.DisjointFootprint.decideDisjoint`
   proves that they are **never** disjoint (`shared_open_description_never_disjoint`,
   `dup_pair_refused_as_shared_cell`, `fdopen_pair_refused_as_shared_cell`),
   contrasting with two independently opened descriptors on distinct cells
   (`distinct_open_descriptions_are_disjoint`).
2. **Gateway custody & fail-closed verdict boundary**:
   Because no source form or contract creates two names over one open
   description with a custody story for the second name:
   - `dup`-shaped uncontracted calls on a live descriptor always fail closed
     to `Verdict.unknown` (never `Verdict.safe`), regardless of whether the
     caller closes the original, the duplicate, both, or neither
     (`dup_never_certifies_safe`).
   - `fdopen`-shaped uncontracted calls on a live descriptor always fail closed
     to `Verdict.unknown` (never `Verdict.safe`), regardless of close
     combinations (`fdopen_never_certifies_safe`).
   - Copying a descriptor slot (`int fd2 = fd;`) and closing both names
     (`k_close(fd); k_close(fd2);`) is detected as a double close
     (`Verdict.unsafe`, never `Verdict.safe`), and closing neither is a leak
     (`Verdict.unsafe`, never `Verdict.safe`) (`copy_double_close_never_safe`,
     `copy_leak_never_safe`).
   - Closing a sentinel-returning descriptor (`k_open`) without a validity guard
     (`fd >= 0`) stays non-`Safe` (`unguarded_single_close_never_safe`).
   - Positive control: a single-name contracted `k_open` guarded by `fd >= 0`
     and closed once by `k_close(fd)` certifies `Verdict.safe`
     (`single_name_guarded_open_close_certifies_safe`).
3. **Monotonicity of fail-closed unmodeled duplication**:
   In the small-step custody state machine, once an unmodeled `dup` or `fdopen`
   step occurs on a live descriptor, no subsequent sequence of guards or closes
   can ever restore `Verdict.safe` (`unmodeled_dup_is_irreversibly_non_safe`).

## Scope boundary

Models the abstract protocol-cell and custody-verdict boundary corresponding to
`crates/qcore-c-gateway/tests/ct42_cell_dup_source.rs`. Does not model POSIX
kernel descriptor tables, `O_CLOEXEC`, threads, or Clang's C AST.
-/

namespace QCore.Ct42CellDupSource

open QCore.DisjointFootprint (Decision Footprint Refusal decideDisjoint)

/-- Coarse safety verdict for descriptor custody analysis. -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- A descriptor name bound to an OS slot and an underlying open file description
cell. `dup` mints a fresh slot with the same `openDescriptionCell`; `fdopen`
wraps the same `openDescriptionCell` in a stream handle. -/
structure DescriptorBinding where
  slot : Nat
  openDescriptionCell : Nat
  deriving DecidableEq, Repr

/-- Project a descriptor binding into the unedited T09 footprint algebra. -/
def toFootprint (b : DescriptorBinding) : Footprint :=
  .descriptor b.slot b.openDescriptionCell

/-- Create a `dup`-shaped second binding: distinct descriptor slot, same open
file description cell. -/
def dupBinding (orig : DescriptorBinding) (freshSlot : Nat) : DescriptorBinding :=
  { slot := freshSlot, openDescriptionCell := orig.openDescriptionCell }

/-- Create an `fdopen`-shaped stream binding over the same open file description
cell. -/
def fdopenBinding (orig : DescriptorBinding) (streamHandle : Nat) : DescriptorBinding :=
  { slot := streamHandle, openDescriptionCell := orig.openDescriptionCell }

/-! ## 1. Protocol-cell identity theorems (composition with `QCore.DisjointFootprint`) -/

/-- Any two descriptor bindings sharing an open file description cell are
refused as `.sharedProtocolCell` by `decideDisjoint`, even when their slots
differ. -/
theorem shared_open_description_never_disjoint (a b : DescriptorBinding)
    (hSame : a.openDescriptionCell = b.openDescriptionCell) :
    decideDisjoint (toFootprint a) (toFootprint b) = .refused .sharedProtocolCell := by
  unfold toFootprint decideDisjoint
  simp [hSame]

/-- A `dup` pair (`orig` and `dupBinding orig freshSlot`) is always refused as
`sharedProtocolCell`. -/
theorem dup_pair_refused_as_shared_cell (orig : DescriptorBinding) (freshSlot : Nat) :
    decideDisjoint (toFootprint orig) (toFootprint (dupBinding orig freshSlot)) =
      .refused .sharedProtocolCell :=
  shared_open_description_never_disjoint orig (dupBinding orig freshSlot) rfl

/-- An `fdopen` pair (`orig` and `fdopenBinding orig streamHandle`) is always
refused as `sharedProtocolCell`. -/
theorem fdopen_pair_refused_as_shared_cell (orig : DescriptorBinding) (streamHandle : Nat) :
    decideDisjoint (toFootprint orig) (toFootprint (fdopenBinding orig streamHandle)) =
      .refused .sharedProtocolCell :=
  shared_open_description_never_disjoint orig (fdopenBinding orig streamHandle) rfl

/-- Positive control: two independently opened descriptors on distinct open
description cells decide `.disjoint`. -/
theorem distinct_open_descriptions_are_disjoint (a b : DescriptorBinding)
    (hDistinct : a.openDescriptionCell ≠ b.openDescriptionCell) :
    decideDisjoint (toFootprint a) (toFootprint b) = .disjoint := by
  unfold toFootprint decideDisjoint
  simp [hDistinct]

/-! ## 2. Source-form custody & fail-closed verdict boundary -/

/-- Canonical descriptor source shapes tested by `ct42_cell_dup_source.rs`. -/
inductive DescriptorSourceForm where
  /-- Single-name `int fd = k_open(p); if (fd >= 0) { k_close(fd); }`. -/
  | singleOpenGuardedClose
  /-- Single-name `int fd = k_open(p); k_close(fd);` (missing `>= 0` guard). -/
  | singleOpenUnguardedClose
  /-- Single-name `int fd = k_open(p); if (fd >= 0) { /* leak */ }`. -/
  | singleOpenLeak
  /-- `dup(fd)` on a live descriptor (no contracted two-name source form). -/
  | dupCall (closesOriginal closesDup : Bool)
  /-- `fdopen(fd, "r")` on a live descriptor (no contracted two-name source form). -/
  | fdopenCall (closesStream closesFd : Bool)
  /-- Slot copy `int fd2 = fd;` with subsequent close choices. -/
  | copyAlias (closesOriginal closesCopy : Bool)
  deriving DecidableEq, Repr

/-- Whether a source form attempts to create two names over one open file
description (the `dup`/`fdopen` shape). -/
def createsTwoNamesOverOneOpenDescription : DescriptorSourceForm → Bool
  | .dupCall _ _ => true
  | .fdopenCall _ _ => true
  | _ => false

/-- Gateway verdict for each descriptor source form. -/
def verdictOf : DescriptorSourceForm → Verdict
  | .singleOpenGuardedClose => .safe
  | .singleOpenUnguardedClose => .unsafeVerdict
  | .singleOpenLeak => .unsafeVerdict
  | .dupCall _ _ => .unknown
  | .fdopenCall _ _ => .unknown
  | .copyAlias true true => .unsafeVerdict
  | .copyAlias false false => .unsafeVerdict
  | .copyAlias true false => .safe
  | .copyAlias false true => .safe

/-- Positive control: single-name contracted `k_open`/`k_close` with `>= 0`
guard certifies `Safe`. -/
theorem single_name_guarded_open_close_certifies_safe :
    verdictOf .singleOpenGuardedClose = .safe := rfl

/-- `dup(fd)` stays fail-closed (`Unknown`, never `Safe`) for every close
combination. -/
theorem dup_never_certifies_safe (closesOriginal closesDup : Bool) :
    verdictOf (.dupCall closesOriginal closesDup) = .unknown ∧
      verdictOf (.dupCall closesOriginal closesDup) ≠ .safe := by
  cases closesOriginal <;> cases closesDup <;> decide

/-- `fdopen(fd, "r")` stays fail-closed (`Unknown`, never `Safe`) for every
close combination. -/
theorem fdopen_never_certifies_safe (closesStream closesFd : Bool) :
    verdictOf (.fdopenCall closesStream closesFd) = .unknown ∧
      verdictOf (.fdopenCall closesStream closesFd) ≠ .safe := by
  cases closesStream <;> cases closesFd <;> decide

/-- Closing both `fd` and its copy `fd2 = fd` is `Unsafe` (never `Safe`). -/
theorem copy_double_close_never_safe :
    verdictOf (.copyAlias true true) = .unsafeVerdict ∧
      verdictOf (.copyAlias true true) ≠ .safe := by
  decide

/-- Copying `fd2 = fd` and closing neither is a leak (`Unsafe`, never `Safe`). -/
theorem copy_leak_never_safe :
    verdictOf (.copyAlias false false) = .unsafeVerdict ∧
      verdictOf (.copyAlias false false) ≠ .safe := by
  decide

/-- Closing a sentinel-returning descriptor without a `>= 0` guard is never
`Safe`. -/
theorem unguarded_single_close_never_safe :
    verdictOf .singleOpenUnguardedClose ≠ .safe := by
  decide

/-- No source form that creates two names over one open description (`dup` or
`fdopen`) ever certifies `Safe`. -/
theorem no_two_name_open_description_source_form_certifies_safe (f : DescriptorSourceForm)
    (hTwo : createsTwoNamesOverOneOpenDescription f = true) :
    verdictOf f ≠ .safe := by
  cases f <;> simp [createsTwoNamesOverOneOpenDescription, verdictOf] at hTwo ⊢

/-! ## 3. Small-step custody machine and fail-closed monotonicity -/

/-- Abstract custody state of a single descriptor slot in a function body. -/
inductive SlotStatus where
  | unopened
  | maybeValid
  | valid
  | closed
  deriving DecidableEq, Repr

/-- Abstract steps along a descriptor path. -/
inductive Step where
  | openSentinel
  | guardValid
  | copySlot
  | closeSlot
  | dupUnmodeled
  | fdopenUnmodeled
  deriving DecidableEq, Repr

/-- Path state tracking slot status, unmodeled duplication, and custody faults. -/
structure CustodyState where
  status : SlotStatus
  unmodeledDup : Bool
  fault : Bool
  deriving DecidableEq, Repr

def CustodyState.initial : CustodyState :=
  { status := .unopened, unmodeledDup := false, fault := false }

def stepState (s : CustodyState) : Step → CustodyState
  | .openSentinel =>
      { s with
        status := .maybeValid
        fault := s.fault || (s.status == .valid || s.status == .maybeValid) }
  | .guardValid =>
      match s.status with
      | .maybeValid => { s with status := .valid }
      | _ => s
  | .copySlot => s
  | .closeSlot =>
      match s.status with
      | .valid => { s with status := .closed }
      | _ => { s with fault := true }
  | .dupUnmodeled => { s with unmodeledDup := true }
  | .fdopenUnmodeled => { s with unmodeledDup := true }

def runSteps (s : CustodyState) (steps : List Step) : CustodyState :=
  steps.foldl stepState s

def finalVerdict (s : CustodyState) : Verdict :=
  if s.unmodeledDup then .unknown
  else if s.fault then .unsafeVerdict
  else match s.status with
    | .unopened | .closed => .safe
    | .maybeValid | .valid => .unsafeVerdict

/-- `stepState` preserves `unmodeledDup = true`. -/
theorem step_preserves_unmodeled_dup (s : CustodyState) (st : Step)
    (h : s.unmodeledDup = true) :
    (stepState s st).unmodeledDup = true := by
  cases st <;> cases hStat : s.status <;> simp [stepState, hStat, h]

/-- `runSteps` preserves `unmodeledDup = true`. -/
theorem run_preserves_unmodeled_dup (steps : List Step) (s : CustodyState)
    (h : s.unmodeledDup = true) :
    (runSteps s steps).unmodeledDup = true := by
  induction steps generalizing s with
  | nil => exact h
  | cons st rest ih =>
      exact ih (stepState s st) (step_preserves_unmodeled_dup s st h)

/-- Once an unmodeled `dup` or `fdopen` step executes, no subsequent sequence
of steps can ever certify `Verdict.safe`. -/
theorem unmodeled_dup_is_irreversibly_non_safe (s : CustodyState) (rest : List Step)
    (h : s.unmodeledDup = true) :
    finalVerdict (runSteps s rest) = .unknown ∧
      finalVerdict (runSteps s rest) ≠ .safe := by
  have hDup := run_preserves_unmodeled_dup rest s h
  simp [finalVerdict, hDup]

/-- Positive control trace: `openSentinel`, `guardValid`, `closeSlot` reaches
`Verdict.safe`. -/
theorem single_name_trace_certifies_safe :
    finalVerdict (runSteps CustodyState.initial [.openSentinel, .guardValid, .closeSlot]) =
      .safe := by
  decide

/-- Negative control trace: `openSentinel`, `guardValid`, `copySlot`,
`closeSlot`, `closeSlot` reaches `Verdict.unsafe`. -/
theorem copy_double_close_trace_is_unsafe :
    finalVerdict
        (runSteps CustodyState.initial
          [.openSentinel, .guardValid, .copySlot, .closeSlot, .closeSlot]) =
      .unsafeVerdict := by
  decide

/-- Negative control trace: `openSentinel`, `guardValid`, `dupUnmodeled`,
`closeSlot` stays `Verdict.unknown`. -/
theorem dup_trace_stays_unknown :
    finalVerdict
        (runSteps CustodyState.initial
          [.openSentinel, .guardValid, .dupUnmodeled, .closeSlot]) =
      .unknown := by
  decide

/-- Negative control trace: `openSentinel`, `guardValid`, `fdopenUnmodeled`,
`closeSlot` stays `Verdict.unknown`. -/
theorem fdopen_trace_stays_unknown :
    finalVerdict
        (runSteps CustodyState.initial
          [.openSentinel, .guardValid, .fdopenUnmodeled, .closeSlot]) =
      .unknown := by
  decide

end QCore.Ct42CellDupSource
