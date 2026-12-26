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

namespace QCore.FragmentSymbolTable

/-! Soundness model for fragment symbol tables, target unification, and CLI
opt-in non-interference:
- `FRAGMENT-SYMBOL-TABLE`: symbol kinds, linkage bindings, and fail-closed
  cross-unit symbol resolution (`resolvesCrossUnit`).
- `FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET`: fail-closed target profile
  unification across fragments (`unifyTargets`).
- CLI opt-in non-interference: disabling opt-in linking flags reproduces the
  baseline verdict, and `--list-undefined` never alters verdicts. -/

/-! ## `FRAGMENT-SYMBOL-TABLE`: Cross-unit symbol resolution -/

/-- Kind of symbol tracked in a fragment symbol table. -/
inductive SymKind where
  | func
  | globalVar
  | recordField
  | callbackSlot
  deriving DecidableEq, Repr

/-- Linkage binding of a symbol entry. -/
inductive SymBinding where
  | internal
  | external
  | weak
  | common
  deriving DecidableEq, Repr

/-- Entry in a fragment's symbol table. -/
structure SymEntry where
  name : String
  kind : SymKind
  binding : SymBinding
  defined : Bool
  deriving DecidableEq, Repr

/-- Cross-unit symbol resolution predicate.
A symbol entry resolves a cross-unit use iff it is defined, has `external`
binding, and matches both `useName` and `useKind`. Internal, weak, common,
and undefined entries never resolve across translation units. -/
def resolvesCrossUnit (defEntry : SymEntry) (useName : String) (useKind : SymKind) : Bool :=
  defEntry.defined &&
  (defEntry.binding == .external) &&
  (defEntry.name == useName) &&
  (defEntry.kind == useKind)

theorem internal_never_resolves_cross_unit (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.binding = .internal) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem weak_never_resolves_cross_unit (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.binding = .weak) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem common_never_resolves_cross_unit (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.binding = .common) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem undefined_never_resolves_cross_unit (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.defined = false) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem kind_mismatch_never_resolves (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.kind ≠ useKind) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem name_mismatch_never_resolves (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : e.name ≠ useName) :
    resolvesCrossUnit e useName useKind = false := by
  simp [resolvesCrossUnit, h]

theorem resolves_implies_external_defined (e : SymEntry) (useName : String) (useKind : SymKind)
    (h : resolvesCrossUnit e useName useKind = true) :
    e.defined = true ∧ e.binding = .external ∧ e.name = useName ∧ e.kind = useKind := by
  simp [resolvesCrossUnit] at h
  exact ⟨h.1.1.1, h.1.1.2, h.1.2, h.2⟩

/-! ## `FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET`: Target unification -/

/-- Target profile identity attached to a translation unit or fragment. -/
structure TargetProfile where
  triple : String
  pointerBits : Nat
  deriving DecidableEq, Repr

/-- Fail-closed merge of two optional target profiles: succeeds only when both
profiles are present and identical. -/
def mergeTarget (a b : Option TargetProfile) : Option TargetProfile :=
  match a, b with
  | some t1, some t2 => if t1 == t2 then some t1 else none
  | _, _ => none

/-- Unify target profiles across a list of fragments/units.
Fail-closed on an empty list, any `none` entry, or any mismatch between two
present target profiles. -/
def unifyTargets : List (Option TargetProfile) → Option TargetProfile
  | [] => none
  | [x] => x
  | x :: rest => mergeTarget x (unifyTargets rest)

theorem unifyTargets_nil_none :
    unifyTargets [] = none :=
  rfl

theorem unifyTargets_sound (ts : List (Option TargetProfile)) (t : TargetProfile)
    (h : unifyTargets ts = some t) :
    ∀ x ∈ ts, x = some t := by
  induction ts with
  | nil =>
    simp [unifyTargets] at h
  | cons hd tl ih =>
    cases tl with
    | nil =>
      simp [unifyTargets] at h
      intro x hx
      simp at hx
      rw [hx, h]
    | cons hd2 tl2 =>
      simp only [unifyTargets, mergeTarget] at h
      cases hd with
      | none =>
        simp at h
      | some t1 =>
        cases hrest : unifyTargets (hd2 :: tl2) with
        | none =>
          simp [hrest] at h
        | some t2 =>
          simp [hrest] at h
          obtain ⟨hteq, rfl⟩ := h
          subst hteq
          have htl := ih hrest
          intro x hx
          rw [List.mem_cons] at hx
          rcases hx with rfl | hmem
          · rfl
          · exact htl x hmem

theorem unifyTargets_missing_none (ts : List (Option TargetProfile))
    (h : none ∈ ts) :
    unifyTargets ts = none := by
  cases hu : unifyTargets ts with
  | none => rfl
  | some t =>
    have hcontra := unifyTargets_sound ts t hu none h
    cases hcontra

theorem unifyTargets_mismatch_none (ts : List (Option TargetProfile))
    (t1 t2 : TargetProfile)
    (h1 : some t1 ∈ ts) (h2 : some t2 ∈ ts) (hne : t1 ≠ t2) :
    unifyTargets ts = none := by
  cases hu : unifyTargets ts with
  | none => rfl
  | some t =>
    have eq1 := unifyTargets_sound ts t hu (some t1) h1
    have eq2 := unifyTargets_sound ts t hu (some t2) h2
    injection eq1 with ht1
    injection eq2 with ht2
    exact absurd (ht1.trans ht2.symm) hne

/-! ## CLI opt-in non-interference -/

/-- Four-value verdict domain (§L21.2). -/
inductive LinkVerdict where
  | safe
  | pending
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- CLI configuration flags for fragment linking and cross-module pointer
linking. All semantic extensions are opt-in; `listUndefined` is a pure
reporting option that never alters verdicts. -/
structure CliLinkConfig where
  partialLinkEnabled : Bool
  crossModulePointersEnabled : Bool
  listUndefined : Bool
  deriving DecidableEq, Repr

/-- Baseline linker verdict when no opt-in linking extensions are enabled. -/
def cliBaselineVerdict (baseline : LinkVerdict) : LinkVerdict :=
  baseline

/-- Effective CLI linker verdict given the CLI configuration and the baseline,
partial-linked, and cross-module-pointer-linked verdicts. `listUndefined` is
intentionally ignored in verdict selection. -/
def cliVerdict (cfg : CliLinkConfig)
    (baseline partialLinked crossPtrLinked : LinkVerdict) : LinkVerdict :=
  if cfg.crossModulePointersEnabled then
    crossPtrLinked
  else if cfg.partialLinkEnabled then
    partialLinked
  else
    cliBaselineVerdict baseline

theorem cli_opt_in_disabled_eq_baseline (cfg : CliLinkConfig)
    (baseline partialLinked crossPtrLinked : LinkVerdict)
    (hPartial : cfg.partialLinkEnabled = false)
    (hCross : cfg.crossModulePointersEnabled = false) :
    cliVerdict cfg baseline partialLinked crossPtrLinked = cliBaselineVerdict baseline := by
  simp [cliVerdict, hPartial, hCross]

theorem list_undefined_never_changes_verdict (cfg : CliLinkConfig) (lu : Bool)
    (baseline partialLinked crossPtrLinked : LinkVerdict) :
    cliVerdict { cfg with listUndefined := lu } baseline partialLinked crossPtrLinked =
      cliVerdict cfg baseline partialLinked crossPtrLinked := by
  simp [cliVerdict]

end QCore.FragmentSymbolTable
