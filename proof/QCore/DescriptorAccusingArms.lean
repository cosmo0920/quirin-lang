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

import QCore.KindedCustody

/-!
# Descriptor & kinded-custody accusing arms (card W43-DESCRIPTOR-ACCUSING-ARMS-UNEXERCISED-IN-CORPUS)

Exact Lean parity model for `report_kind_violations` in
`crates/qcore-c-gateway/src/legacy_transfer.rs`.

Proves soundness and completeness of `reportKindViolations` across both
accusing arms (`KindMismatchedRelease` and `UseAfterClose`) and all
non-accusing / fail-closed controls:
* **Kind-mismatched release** (`KindMismatchedRelease`, published as
  `invalid_release`): releasing a single-target, known, identity-derived
  resource whose static kind differs from the release position's expected kind
  (heap pointer freed by `stream_close`, stream handle freed by `heap_free`,
  descriptor freed by `heap_free`, or direct `Release` instruction on a
  non-heap kind) always accuses with `kindMismatchedRelease`.
* **Use after close** (`UseAfterClose`, published as `use_after_release`):
  borrowing a single-target, known, identity-derived non-heap, non-reference
  resource whose settled status carries `released = true` (direct close-then-use
  or branch-joined partial close-then-use across descriptors and streams) always
  accuses with `useAfterClose`.
* **Non-accusing & fail-closed controls**: matching releases, live borrows,
  heap/reference borrows after release, unreachable nodes, non-call
  instructions, unbound places, unknown pointers, non-identity derivations, and
  ambiguous multi-target bindings (`targets.length ≠ 1`, e.g. cross-branch
  distinct-kind joins) never falsely accuse, and any accusing diagnostic never
  classifies as `safe`.
-/

namespace QCore.DescriptorAccusingArms

open QCore.KindedCustody (Kind)

/-- Resource status bitset (`LIVE`, `RELEASED`, `ESCAPED`). -/
structure Flags where
  live : Bool
  released : Bool
  escaped : Bool
  deriving DecidableEq, Repr

/-- Lattice join of resource status bitsets across CFG branches. -/
def joinFlags (a b : Flags) : Flags :=
  { live := a.live || b.live
    released := a.released || b.released
    escaped := a.escaped || b.escaped }

/-- Derivation kind matching `Derivation` in `legacy_transfer.rs`. -/
inductive Derivation where
  | identity
  | derivedInterior
  | derivedBorrowed
  | mixed
  deriving DecidableEq, Repr

def Derivation.isIdentity : Derivation → Bool
  | .identity => true
  | _ => false

/-- Abstract pointer binding for a place. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  derivation : Derivation
  deriving DecidableEq, Repr

/-- Parameter modes relevant to `report_kind_violations`. -/
inductive ParamMode where
  | borrowed
  | released
  | releasedIfHeap
  | consumed
  | out
  deriving DecidableEq, Repr

/-- One `(mode, expected_kind, place)` entry extracted from a CFG node. -/
structure UseSite where
  mode : ParamMode
  expected : Kind
  place : Nat
  deriving DecidableEq, Repr

/-- CFG instruction shapes inspected by `report_kind_violations`. -/
inductive Instruction where
  | contractCall (uses : List UseSite)
  | release (source : Nat)
  | other
  deriving DecidableEq, Repr

/-- Settled abstract state at a CFG node. -/
structure State where
  pointers : Nat → Option Binding
  resources : Nat → Option Flags
  siteKinds : Nat → Kind

/-- Diagnostics emitted by `report_kind_violations` (and verdict classification). -/
inductive Diag where
  | kindMismatchedRelease (site : Nat) (acquired released : Kind)
  | useAfterClose (site : Nat) (kind : Kind)
  | unknownAlias (place : Nat)
  | leak (site : Nat)
  deriving DecidableEq, Repr

def isSafetyIssue : Diag → Bool
  | .unknownAlias _ => false
  | _ => true

inductive Verdict where
  | safe
  | defect
  | indeterminate
  deriving DecidableEq, Repr

def classify (diagnostics : List Diag) : Verdict :=
  if diagnostics.any isSafetyIssue then .defect
  else if diagnostics.any (fun d => match d with | .unknownAlias _ => true | _ => false) then
    .indeterminate
  else .safe

/-- `(mode, expected, place)` entries extracted from one CFG instruction by
`report_kind_violations`. -/
def instructionUses : Instruction → List UseSite
  | .contractCall uses => uses
  | .release source => [⟨.released, .heap, source⟩]
  | .other => []

/-- Per-use accusing decision matching the loop body of `report_kind_violations`
in `crates/qcore-c-gateway/src/legacy_transfer.rs`. -/
def reportUse (s : State) (u : UseSite) : Option Diag :=
  match s.pointers u.place with
  | none => none
  | some ptr =>
      if !ptr.derivation.isIdentity || ptr.unknown then none
      else
        match ptr.targets with
        | [site] =>
            let acquired := s.siteKinds site
            match u.mode with
            | .released | .releasedIfHeap =>
                if acquired ≠ u.expected then
                  some (.kindMismatchedRelease site acquired u.expected)
                else
                  none
            | .borrowed =>
                if acquired ≠ .heap ∧ acquired ≠ .reference then
                  match s.resources site with
                  | some flags =>
                      if flags.released then
                        some (.useAfterClose site acquired)
                      else
                        none
                  | none => none
                else
                  none
            | _ => none
        | _ => none

/-- Full node-level model of `report_kind_violations`. -/
def reportKindViolations (incoming : Option State) (instr : Instruction) : List Diag :=
  match incoming with
  | none => []
  | some s => (instructionUses instr).filterMap (reportUse s)

/-! ## Unreachable and non-call instructions -/

theorem unreachable_node_reports_nothing (instr : Instruction) :
    reportKindViolations none instr = [] := rfl

theorem other_instruction_reports_nothing (incoming : Option State) :
    reportKindViolations incoming .other = [] := by
  cases incoming <;> rfl

/-! ## Exact soundness and completeness (`iff`) for both accusing arms -/

theorem kindMismatchedRelease_iff (s : State) (u : UseSite) (site : Nat)
    (acquired expected : Kind) :
    reportUse s u = some (.kindMismatchedRelease site acquired expected) ↔
      ∃ ptr,
        s.pointers u.place = some ptr ∧
        ptr.derivation = .identity ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        s.siteKinds site = acquired ∧
        u.expected = expected ∧
        (u.mode = .released ∨ u.mode = .releasedIfHeap) ∧
        acquired ≠ expected := by
  constructor
  · intro h
    simp only [reportUse] at h
    cases hp : s.pointers u.place with
    | none => simp [hp] at h
    | some ptr =>
      simp only [hp] at h
      cases hd : ptr.derivation with
      | derivedInterior | derivedBorrowed | mixed =>
        simp [hd, Derivation.isIdentity] at h
      | identity =>
        simp only [hd, Derivation.isIdentity, Bool.not_true, Bool.false_or] at h
        cases hu : ptr.unknown with
        | true => simp [hu] at h
        | false =>
          simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
          cases ht : ptr.targets with
          | nil => simp [ht] at h
          | cons t rest =>
            cases rest with
            | cons _ _ => simp [ht] at h
            | nil =>
              simp only [ht] at h
              cases hm : u.mode with
              | released =>
                rw [hm] at h; dsimp only at h
                by_cases hne : s.siteKinds t ≠ u.expected
                · simp [hne] at h
                  rcases h with ⟨rfl, rfl, rfl⟩
                  exact ⟨ptr, rfl, hd, hu, ht, rfl, rfl, Or.inl rfl, hne⟩
                · simp [hne] at h
              | releasedIfHeap =>
                rw [hm] at h; dsimp only at h
                by_cases hne : s.siteKinds t ≠ u.expected
                · simp [hne] at h
                  rcases h with ⟨rfl, rfl, rfl⟩
                  exact ⟨ptr, rfl, hd, hu, ht, rfl, rfl, Or.inr rfl, hne⟩
                · simp [hne] at h
              | borrowed =>
                rw [hm] at h; dsimp only at h
                split at h
                · cases hr : s.resources t with
                  | none => simp [hr] at h
                  | some flags =>
                    simp only [hr] at h
                    split at h <;> simp at h
                · simp at h
              | consumed | out =>
                simp [hm] at h
  · rintro ⟨ptr, hp, hd, hu, ht, hsk, hexp, hmode, hne⟩
    subst hsk; subst hexp
    rcases hmode with hm | hm <;>
      simp [reportUse, hp, hd, Derivation.isIdentity, hu, ht, hm, hne]

theorem useAfterClose_iff (s : State) (u : UseSite) (site : Nat) (k : Kind) :
    reportUse s u = some (.useAfterClose site k) ↔
      ∃ ptr flags,
        s.pointers u.place = some ptr ∧
        ptr.derivation = .identity ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        u.mode = .borrowed ∧
        s.siteKinds site = k ∧
        k ≠ .heap ∧
        k ≠ .reference ∧
        s.resources site = some flags ∧
        flags.released = true := by
  constructor
  · intro h
    simp only [reportUse] at h
    cases hp : s.pointers u.place with
    | none => simp [hp] at h
    | some ptr =>
      simp only [hp] at h
      cases hd : ptr.derivation with
      | derivedInterior | derivedBorrowed | mixed =>
        simp [hd, Derivation.isIdentity] at h
      | identity =>
        simp only [hd, Derivation.isIdentity, Bool.not_true, Bool.false_or] at h
        cases hu : ptr.unknown with
        | true => simp [hu] at h
        | false =>
          simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
          cases ht : ptr.targets with
          | nil => simp [ht] at h
          | cons t rest =>
            cases rest with
            | cons _ _ => simp [ht] at h
            | nil =>
              simp only [ht] at h
              cases hm : u.mode with
              | released | releasedIfHeap =>
                rw [hm] at h; dsimp only at h
                split at h <;> simp at h
              | consumed | out =>
                simp [hm] at h
              | borrowed =>
                rw [hm] at h; dsimp only at h
                by_cases hk : s.siteKinds t ≠ .heap ∧ s.siteKinds t ≠ .reference
                · simp [hk] at h
                  cases hr : s.resources t with
                  | none => simp [hr] at h
                  | some flags =>
                    simp only [hr] at h
                    cases hrel : flags.released with
                    | false => simp [hrel] at h
                    | true =>
                      simp only [hrel, ↓reduceIte, Option.some.injEq,
                        Diag.useAfterClose.injEq] at h
                      rcases h with ⟨rfl, rfl⟩
                      exact ⟨ptr, flags, rfl, hd, hu, ht, rfl, rfl, hk.1, hk.2, hr, hrel⟩
                · simp [hk] at h
  · rintro ⟨ptr, flags, hp, hd, hu, ht, hm, hsk, hnh, hnr, hr, hrel⟩
    subst hsk
    simp [reportUse, hp, hd, Derivation.isIdentity, hu, ht, hm, hnh, hnr, hr, hrel]

theorem kindMismatchedRelease_sound (s : State) (instr : Instruction) (site : Nat)
    (acquired expected : Kind)
    (h : .kindMismatchedRelease site acquired expected ∈ reportKindViolations (some s) instr) :
    s.siteKinds site = acquired ∧ acquired ≠ expected := by
  simp only [reportKindViolations, List.mem_filterMap] at h
  rcases h with ⟨u, _, hu⟩
  rw [kindMismatchedRelease_iff] at hu
  rcases hu with ⟨_, _, _, _, _, hsk, _, _, hne⟩
  exact ⟨hsk, hne⟩

theorem useAfterClose_sound (s : State) (instr : Instruction) (site : Nat) (k : Kind)
    (h : .useAfterClose site k ∈ reportKindViolations (some s) instr) :
    s.siteKinds site = k ∧ k ≠ .heap ∧ k ≠ .reference ∧
      ∃ flags, s.resources site = some flags ∧ flags.released = true := by
  simp only [reportKindViolations, List.mem_filterMap] at h
  rcases h with ⟨u, _, hu⟩
  rw [useAfterClose_iff] at hu
  rcases hu with ⟨_, flags, _, _, _, _, _, hsk, hnh, hnr, hr, hrel⟩
  exact ⟨hsk, hnh, hnr, flags, hr, hrel⟩

/-! ## Accusing arm completeness across descriptors, streams, and heap -/

theorem heap_released_by_stream_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .heap) :
    reportKindViolations (some s) (.contractCall [⟨.released, .stream, place⟩])
      = [.kindMismatchedRelease site .heap .stream] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, Derivation.isIdentity]

theorem stream_released_by_heap_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .stream) :
    reportKindViolations (some s) (.contractCall [⟨.released, .heap, place⟩])
      = [.kindMismatchedRelease site .stream .heap] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, Derivation.isIdentity]

theorem stream_released_by_release_instr_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .stream) :
    reportKindViolations (some s) (.release place)
      = [.kindMismatchedRelease site .stream .heap] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, Derivation.isIdentity]

theorem descriptor_released_by_heap_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .descriptor) :
    reportKindViolations (some s) (.contractCall [⟨.released, .heap, place⟩])
      = [.kindMismatchedRelease site .descriptor .heap] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, Derivation.isIdentity]

theorem released_descriptor_borrow_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (flags : Flags)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .descriptor)
    (hr : s.resources site = some flags) (hrel : flags.released = true) :
    reportKindViolations (some s) (.contractCall [⟨.borrowed, .descriptor, place⟩])
      = [.useAfterClose site .descriptor] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, hr, hrel, Derivation.isIdentity]

theorem released_stream_borrow_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (flags : Flags)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = .stream)
    (hr : s.resources site = some flags) (hrel : flags.released = true) :
    reportKindViolations (some s) (.contractCall [⟨.borrowed, .stream, place⟩])
      = [.useAfterClose site .stream] := by
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, hr, hrel, Derivation.isIdentity]

/-- Branch-joined close-then-use: joining a live branch with a released branch
retains `released = true`, so borrowing a non-heap, non-reference resource after
the join always accuses `useAfterClose`. -/
theorem branch_joined_close_then_use_accuses (s : State) (place site : Nat) (mayBeNull : Bool)
    (k : Kind) (liveBranch relBranch : Flags)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = k) (hnh : k ≠ .heap) (hnr : k ≠ .reference)
    (hr : s.resources site = some (joinFlags liveBranch relBranch))
    (hrel : relBranch.released = true) :
    reportKindViolations (some s) (.contractCall [⟨.borrowed, k, place⟩])
      = [.useAfterClose site k] := by
  have hj : (joinFlags liveBranch relBranch).released = true := by
    simp [joinFlags, hrel]
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, hnh, hnr, hr, hj,
    Derivation.isIdentity]

theorem branch_joined_close_then_use_symmetric (s : State) (place site : Nat) (mayBeNull : Bool)
    (k : Kind) (relBranch liveBranch : Flags)
    (hp : s.pointers place = some ⟨[site], false, mayBeNull, .identity⟩)
    (hk : s.siteKinds site = k) (hnh : k ≠ .heap) (hnr : k ≠ .reference)
    (hr : s.resources site = some (joinFlags relBranch liveBranch))
    (hrel : relBranch.released = true) :
    reportKindViolations (some s) (.contractCall [⟨.borrowed, k, place⟩])
      = [.useAfterClose site k] := by
  have hj : (joinFlags relBranch liveBranch).released = true := by
    simp [joinFlags, hrel]
  simp [reportKindViolations, instructionUses, reportUse, hp, hk, hnh, hnr, hr, hj,
    Derivation.isIdentity]

/-- Any diagnostic emitted by `reportKindViolations` classifies as `.defect`
(never `.safe`). -/
theorem accusing_report_is_never_safe (s : State) (instr : Instruction) (d : Diag)
    (h : d ∈ reportKindViolations (some s) instr) :
    classify (reportKindViolations (some s) instr) = .defect := by
  have his : isSafetyIssue d = true := by
    simp only [reportKindViolations, List.mem_filterMap] at h
    rcases h with ⟨u, _, hu⟩
    cases d with
    | kindMismatchedRelease _ _ _ => rfl
    | useAfterClose _ _ => rfl
    | unknownAlias _ =>
      unfold reportUse at hu
      cases hp : s.pointers u.place with
      | none => simp [hp] at hu
      | some ptr =>
        rw [hp] at hu; dsimp only at hu
        split at hu
        · simp at hu
        · cases ht : ptr.targets with
          | nil => simp [ht] at hu
          | cons t rest =>
            cases rest with
            | cons _ _ => simp [ht] at hu
            | nil =>
              rw [ht] at hu; dsimp only at hu
              cases hm : u.mode <;> rw [hm] at hu <;> dsimp only at hu
              · split at hu
                · cases hr : s.resources t with
                  | none => simp [hr] at hu
                  | some flags =>
                    rw [hr] at hu; dsimp only at hu
                    split at hu <;> simp at hu
                · simp at hu
              · split at hu <;> simp at hu
              · split at hu <;> simp at hu
              · simp at hu
              · simp at hu
    | leak _ => rfl
  unfold classify
  have hany : (reportKindViolations (some s) instr).any isSafetyIssue = true := by
    rw [List.any_eq_true]
    exact ⟨d, h, his⟩
  simp [hany]

/-! ## Safe controls and fail-closed non-accusing guards -/

theorem matching_release_never_accuses (s : State) (u : UseSite) (site : Nat) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (ht : ptr.targets = [site])
    (hm : u.mode = .released ∨ u.mode = .releasedIfHeap)
    (hk : s.siteKinds site = u.expected) :
    reportUse s u = none := by
  rcases hm with hm | hm <;>
    cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
    simp [reportUse, hp, ht, hm, hk, hd, hu, Derivation.isIdentity]

theorem live_borrow_never_accuses (s : State) (u : UseSite) (site : Nat) (ptr : Binding)
    (flags : Flags)
    (hp : s.pointers u.place = some ptr) (ht : ptr.targets = [site])
    (hm : u.mode = .borrowed) (hr : s.resources site = some flags)
    (hlive : flags.released = false) :
    reportUse s u = none := by
  cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
    simp [reportUse, hp, ht, hm, hr, hlive, hd, hu, Derivation.isIdentity]

theorem heap_borrow_after_release_never_accuses_useAfterClose (s : State) (u : UseSite)
    (site : Nat) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (ht : ptr.targets = [site])
    (hm : u.mode = .borrowed) (hk : s.siteKinds site = .heap) :
    reportUse s u = none := by
  cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
    simp [reportUse, hp, ht, hm, hk, hd, hu, Derivation.isIdentity]

theorem reference_borrow_after_release_never_accuses_useAfterClose (s : State) (u : UseSite)
    (site : Nat) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (ht : ptr.targets = [site])
    (hm : u.mode = .borrowed) (hk : s.siteKinds site = .reference) :
    reportUse s u = none := by
  cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
    simp [reportUse, hp, ht, hm, hk, hd, hu, Derivation.isIdentity]

theorem unbound_place_never_accuses (s : State) (u : UseSite)
    (hp : s.pointers u.place = none) :
    reportUse s u = none := by
  simp [reportUse, hp]

theorem unknown_pointer_never_accuses (s : State) (u : UseSite) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (hu : ptr.unknown = true) :
    reportUse s u = none := by
  simp [reportUse, hp, hu]

theorem non_identity_derivation_never_accuses (s : State) (u : UseSite) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (hd : ptr.derivation ≠ .identity) :
    reportUse s u = none := by
  cases h : ptr.derivation with
  | identity => exact absurd h hd
  | derivedInterior | derivedBorrowed | mixed =>
    simp [reportUse, hp, h, Derivation.isIdentity]

theorem ambiguous_multi_target_never_accuses (s : State) (u : UseSite) (ptr : Binding)
    (hp : s.pointers u.place = some ptr) (hlen : ptr.targets.length ≠ 1) :
    reportUse s u = none := by
  cases ht : ptr.targets with
  | nil =>
    cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
      simp [reportUse, hp, ht, hd, hu, Derivation.isIdentity]
  | cons a rest =>
    cases rest with
    | nil => simp [ht] at hlen
    | cons b more =>
      cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
        simp [reportUse, hp, ht, hd, hu, Derivation.isIdentity]

/-! ## Concrete decidable witnesses -/

private def sampleState : State :=
  { pointers := fun x =>
      match x with
      | 0 => some ⟨[0], false, false, .identity⟩   -- descriptor fd (released)
      | 1 => some ⟨[1], false, false, .identity⟩   -- stream fp (released)
      | 2 => some ⟨[2], false, false, .identity⟩   -- heap ptr (live)
      | 3 => some ⟨[3], false, false, .identity⟩   -- descriptor fd2 (branch-joined live|released)
      | 4 => some ⟨[1, 2], false, false, .identity⟩ -- ambiguous cross-branch stream|heap
      | _ => none
    resources := fun site =>
      match site with
      | 0 => some ⟨false, true, false⟩
      | 1 => some ⟨false, true, false⟩
      | 2 => some ⟨true, false, false⟩
      | 3 => some (joinFlags ⟨true, false, false⟩ ⟨false, true, false⟩)
      | _ => none
    siteKinds := fun site =>
      match site with
      | 0 => .descriptor
      | 1 => .stream
      | 2 => .heap
      | 3 => .descriptor
      | _ => .heap }

theorem witness_heap_freed_by_stream_close :
    reportKindViolations (some sampleState) (.contractCall [⟨.released, .stream, 2⟩])
      = [.kindMismatchedRelease 2 .heap .stream] := by
  decide

theorem witness_stream_freed_by_heap_free :
    reportKindViolations (some sampleState) (.contractCall [⟨.released, .heap, 1⟩])
      = [.kindMismatchedRelease 1 .stream .heap] := by
  decide

theorem witness_stream_freed_by_release_instr :
    reportKindViolations (some sampleState) (.release 1)
      = [.kindMismatchedRelease 1 .stream .heap] := by
  decide

theorem witness_descriptor_read_after_close :
    reportKindViolations (some sampleState) (.contractCall [⟨.borrowed, .descriptor, 0⟩])
      = [.useAfterClose 0 .descriptor] := by
  decide

theorem witness_stream_flush_after_close :
    reportKindViolations (some sampleState) (.contractCall [⟨.borrowed, .stream, 1⟩])
      = [.useAfterClose 1 .stream] := by
  decide

theorem witness_branch_joined_descriptor_use_after_close :
    reportKindViolations (some sampleState) (.contractCall [⟨.borrowed, .descriptor, 3⟩])
      = [.useAfterClose 3 .descriptor] := by
  decide

theorem witness_matching_releases_silent :
    reportKindViolations (some sampleState)
      (.contractCall [⟨.released, .descriptor, 0⟩, ⟨.released, .stream, 1⟩,
        ⟨.released, .heap, 2⟩])
      = [] := by
  decide

theorem witness_ambiguous_cross_branch_not_accused :
    reportKindViolations (some sampleState) (.contractCall [⟨.released, .heap, 4⟩])
      = [] := by
  decide

end QCore.DescriptorAccusingArms
