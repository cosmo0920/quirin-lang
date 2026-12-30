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

import QCore.FragmentFunctionLink

namespace QCore.FragmentLinkStanding

/-! Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET (gateway rule 110, with rule
40's conditions): which declarations a linked component reads, and when the
function linker admits a cross-unit summary import
(`fragment_link_target.rs`, `fragment_link_standing.rs`,
`fragment_link_facts.rs`). -/

/-! ## The target a component is read under -/

/-- A unit's target. `unknown` is a target nobody could read. -/
inductive Target where
  | unknown
  | linux
  | windows
  deriving DecidableEq, Repr

/-- The one known target all units of a component state, else `unknown`. -/
def componentTarget : List Target → Target
  | [] => .unknown
  | first :: rest => if rest.all (· == first) then first else .unknown

/-- What a component reads for one function. -/
inductive Read where
  | none
  | default
  | platform
  deriving DecidableEq, Repr

/-- The declaration in force for a function with (or without) a default and a
Windows declaration, under `target`. -/
def declarationRead (target : Target) (hasDefault hasWindows : Bool) : Read :=
  if hasWindows && target == .unknown then .none
  else if hasWindows && target == .windows then .platform
  else if hasDefault then .default
  else .none

theorem mixed_targets_are_unknown (a b : Target) (rest : List Target) (h : a ≠ b) :
    componentTarget (a :: b :: rest) = .unknown := by
  have hb : (b == a) = false := by simpa using fun e => h e.symm
  simp [componentTarget, hb]

theorem an_unknown_member_makes_the_component_unknown (units : List Target)
    (h : Target.unknown ∈ units) : componentTarget units = .unknown := by
  cases units with
  | nil => rfl
  | cons first rest =>
    by_cases same : rest.all (· == first) = true
    · have first_unknown : first = .unknown := by
        rcases List.mem_cons.mp h with e | e
        · exact e.symm
        · exact (eq_of_beq (List.all_eq_true.mp same _ e)).symm
      subst first_unknown
      simp [componentTarget]
    · simp only [componentTarget, same]
      rfl

/-- A known component target is every member's own target. -/
theorem a_known_component_target_is_each_units (units : List Target) (t : Target)
    (known : t ≠ .unknown) (h : componentTarget units = t) :
    ∀ u ∈ units, u = t := by
  cases units with
  | nil => intro u hu; cases hu
  | cons first rest =>
    by_cases same : rest.all (· == first) = true
    · simp only [componentTarget, same, ite_true] at h
      intro u hu
      rcases List.mem_cons.mp hu with e | e
      · exact e.trans h
      · exact (eq_of_beq (List.all_eq_true.mp same _ e)).trans h
    · simp only [componentTarget, same] at h
      exact absurd h.symm known

/-- Without a known target a function that has a platform declaration has no
contract, its default included. -/
theorem an_unknown_target_reads_no_varied_declaration (hasDefault : Bool) :
    declarationRead .unknown hasDefault true = .none := by
  cases hasDefault <;> rfl

theorem a_windows_component_never_reads_a_varied_default (hasDefault : Bool) :
    declarationRead .windows hasDefault true = .platform := by
  cases hasDefault <;> rfl

theorem a_platform_declaration_is_read_only_in_its_scope (t : Target) (d w : Bool)
    (h : declarationRead t d w = .platform) : t = .windows ∧ w = true := by
  cases t <;> cases d <;> cases w <;> simp_all [declarationRead]

theorem without_a_variant_every_target_reads_alike (t u : Target) (d : Bool) :
    declarationRead t d false = declarationRead u d false := by
  cases t <;> cases u <;> cases d <;> rfl

/-! ## The standing of one premised cross-unit call -/

/-- How the two units lay out the records the signature names: `agree` also
where one of them completes a record and the other does not. -/
inductive Layouts where
  | agree
  | differ
  | ambiguous
  deriving DecidableEq, Repr

inductive Standing where
  | admitted
  | targetMismatch
  | duplicateDefinition
  | unpremised
  | internalLinkage
  | binding
  | configMismatch
  | missingSignature
  | signatureMismatch
  | recordLayout
  deriving DecidableEq, Repr

/-- A unit's link configuration identity: `0`, which agrees with nothing, when
its target is unknown. -/
def configId (target : Target) (configuration : Nat) : Nat :=
  if target = .unknown then 0 else configuration + 1

/-- `check_linked_call`. `exported`: the premised home exports the symbol;
`others`: another unit defines it too; a signature is `0` when Clang gave no
type; a configuration is what remains of it beside the target. -/
def standing (enforce exported external strong others : Bool)
    (callerTarget homeTarget : Target) (callerConfig homeConfig declared defined : Nat)
    (layouts : Layouts) : Standing :=
  if callerTarget ≠ homeTarget then .targetMismatch
  else if !enforce then .admitted
  else if exported && external && others then .duplicateDefinition
  else if !exported then .unpremised
  else if !external then .internalLinkage
  else if !strong then .binding
  else if configId callerTarget callerConfig = 0 ∨ configId homeTarget homeConfig = 0 ∨
      configId callerTarget callerConfig ≠ configId homeTarget homeConfig then .configMismatch
  else if declared = 0 ∨ defined = 0 then .missingSignature
  else if declared ≠ defined then .signatureMismatch
  else if layouts ≠ .agree then .recordLayout
  else .admitted

/-- Different targets refuse whether or not the other conditions are enforced:
the home's summary was inferred under its own target's declarations. -/
theorem different_targets_refuse (e x l s o : Bool) (ct ht : Target) (cc hc cs hs : Nat)
    (r : Layouts) (h : ct ≠ ht) :
    standing e x l s o ct ht cc hc cs hs r = .targetMismatch := by
  simp [standing, h]

/-- The enforced admission is exactly every condition together. -/
theorem enforced_admission_iff (x l s o : Bool) (ct ht : Target) (cc hc cs hs : Nat)
    (r : Layouts) :
    standing true x l s o ct ht cc hc cs hs r = .admitted ↔
      x = true ∧ l = true ∧ s = true ∧ o = false ∧ ct = ht ∧ ct ≠ .unknown ∧
      cc = hc ∧ cs ≠ 0 ∧ cs = hs ∧ r = .agree := by
  constructor
  · intro admitted
    unfold standing at admitted
    split at admitted
    · cases admitted
    rename_i same
    have same : ct = ht := Decidable.not_not.mp same
    subst same
    cases x <;> cases l <;> cases s <;> cases o <;> simp at admitted
    split at admitted
    · cases admitted
    rename_i config
    split at admitted
    · cases admitted
    rename_i read
    have types : cs = hs := by
      by_cases e : cs = hs
      · exact e
      · simp [e] at admitted
    have layouts : r = .agree := by
      by_cases e : r = .agree
      · exact e
      · simp [types, e] at admitted
    have known : ct ≠ .unknown := by
      intro e
      simp [configId, e] at config
    simp [configId, known] at config
    simp_all
  · rintro ⟨rfl, rfl, rfl, rfl, rfl, known, rfl, read, rfl, rfl⟩
    simp [standing, configId, known, read]

/-- One failed condition is enough to refuse. -/
theorem a_failed_condition_refuses (x l s o : Bool) (ct ht : Target) (cc hc cs hs : Nat)
    (r : Layouts)
    (h : x = false ∨ l = false ∨ s = false ∨ o = true ∨ ct ≠ ht ∨ ct = .unknown ∨
      cc ≠ hc ∨ cs = 0 ∨ hs = 0 ∨ cs ≠ hs ∨ r ≠ .agree) :
    standing true x l s o ct ht cc hc cs hs r ≠ .admitted := by
  intro admitted
  obtain ⟨hx, hl, hs', ho, ht', hk, hcfg, hsig, heq, hr⟩ :=
    (enforced_admission_iff x l s o ct ht cc hc cs hs r).mp admitted
  subst heq
  rcases h with h | h | h | h | h | h | h | h | h | h | h <;> simp_all

/-- The changed rule admits nothing the four conditions of
`QCore.FragmentFunctionLink` refuse. -/
theorem enforced_admission_is_no_weaker (x l s o : Bool) (ct ht : Target)
    (cc hc cs hs : Nat) (r : Layouts)
    (h : standing true x l s o ct ht cc hc cs hs r = .admitted) :
    QCore.FragmentFunctionLink.LinkStandingAdmitted x l
      (decide (configId ct cc ≠ 0 ∧ configId ct cc = configId ht hc))
      (decide (cs ≠ 0 ∧ cs = hs)) = true := by
  obtain ⟨hx, hl, _, _, ht', hk, hcfg, hsig, heq, _⟩ :=
    (enforced_admission_iff x l s o ct ht cc hc cs hs r).mp h
  subst ht' hcfg heq
  simp [QCore.FragmentFunctionLink.LinkStandingAdmitted, hx, hl, hsig, configId, hk]

/-- What an admitted import carries was read under the caller's own target, so
the home and the caller read one declaration of every function. -/
theorem an_admitted_import_reads_the_callers_declarations (e x l s o : Bool)
    (ct ht : Target) (cc hc cs hs : Nat) (r : Layouts) (d w : Bool)
    (h : standing e x l s o ct ht cc hc cs hs r = .admitted) :
    declarationRead ht d w = declarationRead ct d w := by
  by_cases same : ct = ht
  · rw [same]
  · rw [different_targets_refuse e x l s o ct ht cc hc cs hs r same] at h
    cases h

/-- Rule 110's floor stays: an admitted import joins with the Stage 1 verdict
and cannot improve it. -/
theorem an_admitted_import_keeps_the_floor
    (stage1 linked : QCore.FragmentFunctionLink.Verdict) :
    QCore.FragmentFunctionLink.Verdict.le stage1
      (QCore.FragmentFunctionLink.floor stage1 linked) :=
  QCore.FragmentFunctionLink.link_respects_stage1_floor stage1 linked

/-! ## Derived link-resolution standing (`LINKER-LINK-STANDING`, rule 40) -/

/-- Outcome of `check_linked_call` when backed by a `quirin-link-resolution/1`
artifact (`DerivedLinkStanding`). Because one verified executable links both
units, exact macro-level `configId` equality is waived for harmless macro
diffs, while artifact digests, linked/reproduced caller & home, per-symbol
executable standing (dynamic relocations, unextracted duplicates), equal known
targets, external strong binding, Clang signatures and record layouts all
remain strictly fail-closed. -/
inductive DerivedStanding where
  | admitted
  | targetMismatch
  | derivedRefused
  | duplicateDefinition
  | unpremised
  | internalLinkage
  | binding
  | missingSignature
  | signatureMismatch
  | recordLayout
  deriving DecidableEq, Repr

/-- `check_linked_call` with `derived_standing = Some _`, `enforce = true`. -/
def standingDerived (artifactVerified callerLinked homeLinked symbolAdmitted
    exported external strong others : Bool)
    (callerTarget homeTarget : Target) (declared defined : Nat)
    (layouts : Layouts) : DerivedStanding :=
  if callerTarget ≠ homeTarget then .targetMismatch
  else if !artifactVerified || !callerLinked || !symbolAdmitted || !homeLinked then .derivedRefused
  else if callerTarget = .unknown then .targetMismatch
  else if exported && external && others then .duplicateDefinition
  else if !exported then .unpremised
  else if !external then .internalLinkage
  else if !strong then .binding
  else if declared = 0 ∨ defined = 0 then .missingSignature
  else if declared ≠ defined then .signatureMismatch
  else if layouts ≠ .agree then .recordLayout
  else .admitted

/-- Derived link-resolution admission holds iff every executable-level and
per-unit Clang condition holds. -/
theorem derived_admission_iff (av cl hl sa x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts) :
    standingDerived av cl hl sa x l s o ct ht cs hs r = .admitted ↔
      av = true ∧ cl = true ∧ hl = true ∧ sa = true ∧
      x = true ∧ l = true ∧ s = true ∧ o = false ∧
      ct = ht ∧ ct ≠ .unknown ∧ cs ≠ 0 ∧ cs = hs ∧ r = .agree := by
  constructor
  · intro admitted
    unfold standingDerived at admitted
    split at admitted
    · cases admitted
    rename_i same
    have same : ct = ht := Decidable.not_not.mp same
    subst same
    cases av <;> cases cl <;> cases sa <;> cases hl <;> simp at admitted
    split at admitted
    · cases admitted
    rename_i known
    cases x <;> cases l <;> cases s <;> cases o <;> simp at admitted
    split at admitted
    · cases admitted
    rename_i read
    have types : cs = hs := by
      by_cases e : cs = hs
      · exact e
      · simp [e] at admitted
    have layouts : r = .agree := by
      by_cases e : r = .agree
      · exact e
      · simp [types, e] at admitted
    simp_all
  · rintro ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, known, read, rfl, rfl⟩
    simp [standingDerived, known, read]

/-- Any single failed condition refuses derived cross-unit admission. -/
theorem derived_failed_condition_refuses (av cl hl sa x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts)
    (h : av = false ∨ cl = false ∨ hl = false ∨ sa = false ∨
      x = false ∨ l = false ∨ s = false ∨ o = true ∨
      ct ≠ ht ∨ ct = .unknown ∨ cs = 0 ∨ hs = 0 ∨ cs ≠ hs ∨ r ≠ .agree) :
    standingDerived av cl hl sa x l s o ct ht cs hs r ≠ .admitted := by
  intro admitted
  obtain ⟨hav, hcl, hhl, hsa, hx, hl', hs', ho, ht', hk, hsig, heq, hr⟩ :=
    (derived_admission_iff av cl hl sa x l s o ct ht cs hs r).mp admitted
  subst heq
  rcases h with h | h | h | h | h | h | h | h | h | h | h | h | h | h <;> simp_all

/-- An unverified artifact (e.g. tampered digest) refuses every cross-unit call. -/
theorem derived_unverified_artifact_refuses (cl hl sa x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts) :
    standingDerived false cl hl sa x l s o ct ht cs hs r ≠ .admitted :=
  derived_failed_condition_refuses false cl hl sa x l s o ct ht cs hs r (Or.inl rfl)

/-- An unlinked caller configuration refuses every cross-unit call. -/
theorem derived_unlinked_caller_refuses (av hl sa x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts) :
    standingDerived av false hl sa x l s o ct ht cs hs r ≠ .admitted :=
  derived_failed_condition_refuses av false hl sa x l s o ct ht cs hs r (Or.inr (Or.inl rfl))

/-- An unlinked home configuration refuses every cross-unit call. -/
theorem derived_unlinked_home_refuses (av cl sa x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts) :
    standingDerived av cl false sa x l s o ct ht cs hs r ≠ .admitted :=
  derived_failed_condition_refuses av cl false sa x l s o ct ht cs hs r
    (Or.inr (Or.inr (Or.inl rfl)))

/-- A symbol refused by the artifact (e.g. dynamic relocation or unextracted
duplicate definition) refuses every cross-unit call. -/
theorem derived_refused_symbol_refuses (av cl hl x l s o : Bool) (ct ht : Target)
    (cs hs : Nat) (r : Layouts) :
    standingDerived av cl hl false x l s o ct ht cs hs r ≠ .admitted :=
  derived_failed_condition_refuses av cl hl false x l s o ct ht cs hs r
    (Or.inr (Or.inr (Or.inr (Or.inl rfl))))

/-- An admitted derived import reads the caller's own target declarations. -/
theorem derived_admitted_import_reads_callers_declarations
    (av cl hl sa x l s o : Bool) (ct ht : Target) (cs hs : Nat) (r : Layouts) (d w : Bool)
    (h : standingDerived av cl hl sa x l s o ct ht cs hs r = .admitted) :
    declarationRead ht d w = declarationRead ct d w := by
  obtain ⟨_, _, _, _, _, _, _, _, ht', _, _, _, _⟩ :=
    (derived_admission_iff av cl hl sa x l s o ct ht cs hs r).mp h
  rw [ht']

end QCore.FragmentLinkStanding
