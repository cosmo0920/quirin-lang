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

import Std

namespace QCore.ContractRequireBundle

/-! Rule model for syntax-level pinned requirement bundle shorthand
(conformance card `CONTRACT-REQUIRE-BUNDLE-SHORTHAND`).

`qcore_contract::require_bundle` parses provider-owned `require_bundle`
declarations and expands `require bundle` references in `extern fn` contracts.
This module proves:

* **Unique lookup & fail-closed refusals**: unknown or duplicate bundle names
  always refuse (`unknownBundle` / `duplicateBundle`).
* **Cycle detection**: direct or transitive cycles and fuel exhaustion refuse
  fail-closed (`cyclicBundle`).
* **Signature checking**: arity, parameter type, and return type mismatches
  refuse fail-closed (`signatureMismatch`).
* **Duplicate clause detection**: duplicate expanded clauses refuse fail-closed
  (`duplicateClause`).
* **Exact clause identity and order preservation**: expanding a leaf bundle
  preserves its exact clause identities in declared order.
* **Provenance preservation**: every expanded clause carries a non-empty
  provenance chain strictly extending the caller's origin prefix.
* **Non-alias for executable `resource_contract_v1`**: no bundle may name or
  emit the executable marker, and every expanded clause has
  `grantsCallPermission = false`.

Identifiers, types, expressions, providers, modules, and digests are modelled
as natural numbers. Correspondence with the Rust implementation is maintained
by review, not an extraction theorem. -/

abbrev BundleName := Nat
abbrev ParamName := Nat
abbrev TypeId := Nat
abbrev ClauseExpr := Nat
abbrev ProviderId := Nat
abbrev ModuleId := Nat
abbrev DigestId := Nat

/-- Reserved identifier representing the executable `resource_contract_v1` selector. -/
def executableResourceContractMarker : BundleName := 0

/-- Reserved clause expression representing `resource_contract_v1`. -/
def executableResourceContractExpr : ClauseExpr := 0

inductive Refusal where
  | malformed
  | unknownBundle
  | cyclicBundle
  | duplicateBundle
  | duplicateClause
  | signatureMismatch
  | aliasResourceContract
  | provenancePinMismatch
  deriving DecidableEq, Repr

structure BundleParam where
  name : ParamName
  ty : TypeId
  deriving DecidableEq, Repr

inductive BundleItem where
  | clause (expr : ClauseExpr) (itemIdx : Nat)
  | bundleRef (target : BundleName) (args : List ParamName) (itemIdx : Nat)
  deriving DecidableEq, Repr

structure BundleProvenance where
  provider : ProviderId
  moduleId : ModuleId
  digest : DigestId
  deriving DecidableEq, Repr

structure BundleDecl where
  name : BundleName
  params : List BundleParam
  retTy : Option TypeId
  items : List BundleItem
  prov : BundleProvenance
  deriving DecidableEq, Repr

structure OriginHop where
  prov : BundleProvenance
  bundleName : BundleName
  itemIdx : Nat
  deriving DecidableEq, Repr

structure ExpandedClause where
  expr : ClauseExpr
  origin : List OriginHop
  grantsCallPermission : Bool
  deriving DecidableEq, Repr

/-! ## 1. Unique bundle lookup -/

def lookupUnique (catalog : List BundleDecl) (name : BundleName) :
    Except Refusal BundleDecl :=
  match catalog.filter (fun b => b.name == name) with
  | [b] => .ok b
  | [] => .error .unknownBundle
  | _ :: _ :: _ => .error .duplicateBundle

theorem lookupUnique_sound {catalog : List BundleDecl} {name : BundleName} {b : BundleDecl}
    (h : lookupUnique catalog name = .ok b) :
    b ∈ catalog ∧ b.name = name := by
  unfold lookupUnique at h
  split at h
  · rename_i b' hfilt
    cases h
    have hmem : b ∈ catalog.filter (fun x => x.name == name) := by
      rw [hfilt]
      exact List.mem_singleton_self b
    rw [List.mem_filter] at hmem
    exact ⟨hmem.1, beq_iff_eq.mp hmem.2⟩
  · cases h
  · cases h

theorem lookupUnique_unknown_refused {catalog : List BundleDecl} {name : BundleName}
    (h : ∀ b ∈ catalog, b.name ≠ name) :
    lookupUnique catalog name = .error .unknownBundle := by
  unfold lookupUnique
  have hnil : catalog.filter (fun b => b.name == name) = [] := by
    rw [List.filter_eq_nil_iff]
    intro b hb
    simp [h b hb]
  rw [hnil]

theorem lookupUnique_duplicate_refused {catalog : List BundleDecl} {name : BundleName}
    {b1 b2 : BundleDecl} {rest : List BundleDecl}
    (h : catalog.filter (fun b => b.name == name) = b1 :: b2 :: rest) :
    lookupUnique catalog name = .error .duplicateBundle := by
  unfold lookupUnique
  rw [h]

/-! ## 2. Signature checking -/

def lookupParamType (params : List BundleParam) (name : ParamName) : Option TypeId :=
  match params.find? (fun p => p.name == name) with
  | some p => some p.ty
  | none => none

def checkArgsTypes (expected : List BundleParam) (args : List ParamName)
    (callerParams : List BundleParam) : Except Refusal Unit :=
  match expected, args with
  | [], [] => .ok ()
  | bp :: bps, arg :: rest =>
    match lookupParamType callerParams arg with
    | some actualTy =>
      if actualTy == bp.ty then checkArgsTypes bps rest callerParams
      else .error .signatureMismatch
    | none => .error .signatureMismatch
  | _, _ => .error .signatureMismatch

def checkSignature (b : BundleDecl) (args : List ParamName)
    (callerParams : List BundleParam) (callerRet : TypeId) : Except Refusal Unit :=
  if args.length != b.params.length then
    .error .signatureMismatch
  else
    match checkArgsTypes b.params args callerParams with
    | .error e => .error e
    | .ok () =>
      match b.retTy with
      | none => .ok ()
      | some expectedRet =>
        if expectedRet == callerRet then .ok ()
        else .error .signatureMismatch

theorem checkSignature_arity_mismatch_refused {b : BundleDecl} {args : List ParamName}
    {callerParams : List BundleParam} {callerRet : TypeId}
    (h : args.length ≠ b.params.length) :
    checkSignature b args callerParams callerRet = .error .signatureMismatch := by
  unfold checkSignature
  have hne : (args.length != b.params.length) = true := bne_iff_ne.mpr h
  rw [hne]
  rfl

private theorem checkArgsTypes_error_eq {expected : List BundleParam} {args : List ParamName}
    {callerParams : List BundleParam} {e : Refusal}
    (h : checkArgsTypes expected args callerParams = .error e) :
    e = .signatureMismatch := by
  induction expected generalizing args with
  | nil =>
    cases args with
    | nil => simp [checkArgsTypes] at h
    | cons a as => simp [checkArgsTypes] at h; exact h.symm
  | cons bp bps ih =>
    cases args with
    | nil => simp [checkArgsTypes] at h; exact h.symm
    | cons a as =>
      simp only [checkArgsTypes] at h
      cases hlu : lookupParamType callerParams a with
      | none => simp [hlu] at h; exact h.symm
      | some ty =>
        simp only [hlu] at h
        by_cases hty : ty == bp.ty
        · simp only [hty, ↓reduceIte] at h
          exact ih h
        · simp [hty] at h; exact h.symm

theorem checkSignature_return_mismatch_refused {b : BundleDecl} {args : List ParamName}
    {callerParams : List BundleParam} {callerRet expectedRet : TypeId}
    (hret : b.retTy = some expectedRet) (hne : expectedRet ≠ callerRet) :
    checkSignature b args callerParams callerRet = .error .signatureMismatch := by
  unfold checkSignature
  by_cases hlen : args.length = b.params.length
  · have hlenB : (args.length != b.params.length) = false := by simp [hlen]
    rw [hlenB]
    cases hargs : checkArgsTypes b.params args callerParams with
    | error e =>
      have he := checkArgsTypes_error_eq hargs
      subst he
      rfl
    | ok u =>
      simp [hret, hne]
  · have hlenB : (args.length != b.params.length) = true := bne_iff_ne.mpr hlen
    rw [hlenB]
    rfl

/-! ## 3. Acyclic, order-preserving, provenance-preserving expansion -/

mutual
  def expandItems (catalog : List BundleDecl) (visiting : List BundleName)
      (originPrefix : List OriginHop) (callerParams : List BundleParam)
      (callerRet : TypeId) (b : BundleDecl) (fuel : Nat) :
      List BundleItem → Except Refusal (List ExpandedClause)
    | [] => .ok []
    | .clause expr itemIdx :: rest =>
      if expr == executableResourceContractExpr then
        .error .aliasResourceContract
      else
        let hop : OriginHop := { prov := b.prov, bundleName := b.name, itemIdx := itemIdx }
        let entry : ExpandedClause :=
          { expr := expr, origin := originPrefix ++ [hop], grantsCallPermission := false }
        match expandItems catalog visiting originPrefix callerParams callerRet b fuel rest with
        | .error e => .error e
        | .ok tail => .ok (entry :: tail)
    | .bundleRef target subArgs itemIdx :: rest =>
      let hop : OriginHop := { prov := b.prov, bundleName := b.name, itemIdx := itemIdx }
      match expandBundle catalog (b.name :: visiting) (originPrefix ++ [hop])
          callerParams callerRet fuel target subArgs with
      | .error e => .error e
      | .ok head =>
        match expandItems catalog visiting originPrefix callerParams callerRet b fuel rest with
        | .error e => .error e
        | .ok tail => .ok (head ++ tail)

  def expandBundle (catalog : List BundleDecl) (visiting : List BundleName)
      (originPrefix : List OriginHop) (callerParams : List BundleParam)
      (callerRet : TypeId) :
      Nat → BundleName → List ParamName → Except Refusal (List ExpandedClause)
    | fuel, name, args =>
      if name == executableResourceContractMarker then
        .error .aliasResourceContract
      else if name ∈ visiting then
        .error .cyclicBundle
      else
        match fuel with
        | 0 => .error .cyclicBundle
        | fuel' + 1 =>
          match lookupUnique catalog name with
          | .error e => .error e
          | .ok b =>
            match checkSignature b args callerParams callerRet with
            | .error e => .error e
            | .ok () =>
              expandItems catalog visiting originPrefix callerParams callerRet b fuel' b.items
end

/-! ## 4. Duplicate clause detection -/

def checkNoDuplicateClauses (clauses : List ExpandedClause) :
    Except Refusal (List ExpandedClause) :=
  if (clauses.map (·.expr)).Nodup then
    .ok clauses
  else
    .error .duplicateClause

def expandAndCheck (catalog : List BundleDecl) (originPrefix : List OriginHop)
    (callerParams : List BundleParam) (callerRet : TypeId)
    (fuel : Nat) (name : BundleName) (args : List ParamName) :
    Except Refusal (List ExpandedClause) :=
  match expandBundle catalog [] originPrefix callerParams callerRet fuel name args with
  | .error e => .error e
  | .ok clauses => checkNoDuplicateClauses clauses

/-! ## 5. Refusal soundness theorems -/

theorem alias_bundle_name_refused (catalog : List BundleDecl) (visiting : List BundleName)
    (originPrefix : List OriginHop) (callerParams : List BundleParam)
    (callerRet : TypeId) (fuel : Nat) (args : List ParamName) :
    expandBundle catalog visiting originPrefix callerParams callerRet fuel
      executableResourceContractMarker args = .error .aliasResourceContract := by
  unfold expandBundle
  simp

theorem cycle_member_refused {catalog : List BundleDecl} {visiting : List BundleName}
    {originPrefix : List OriginHop} {callerParams : List BundleParam}
    {callerRet : TypeId} {fuel : Nat} {name : BundleName} {args : List ParamName}
    (hne : name ≠ executableResourceContractMarker)
    (hmem : name ∈ visiting) :
    expandBundle catalog visiting originPrefix callerParams callerRet fuel name args =
      .error .cyclicBundle := by
  unfold expandBundle
  simp [hne, hmem]

theorem fuel_exhausted_refused {catalog : List BundleDecl} {visiting : List BundleName}
    {originPrefix : List OriginHop} {callerParams : List BundleParam}
    {callerRet : TypeId} {name : BundleName} {args : List ParamName}
    (hne : name ≠ executableResourceContractMarker)
    (hnotmem : name ∉ visiting) :
    expandBundle catalog visiting originPrefix callerParams callerRet 0 name args =
      .error .cyclicBundle := by
  unfold expandBundle
  simp [hne, hnotmem]

theorem checkNoDuplicateClauses_sound {clauses out : List ExpandedClause}
    (h : checkNoDuplicateClauses clauses = .ok out) :
    out = clauses ∧ (clauses.map (·.expr)).Nodup := by
  unfold checkNoDuplicateClauses at h
  by_cases hnd : (clauses.map (·.expr)).Nodup
  · simp [hnd] at h
    exact ⟨h.symm, hnd⟩
  · simp [hnd] at h

theorem checkNoDuplicateClauses_refuses_duplicate {clauses : List ExpandedClause}
    (hdup : ¬ (clauses.map (·.expr)).Nodup) :
    checkNoDuplicateClauses clauses = .error .duplicateClause := by
  unfold checkNoDuplicateClauses
  simp [hdup]

/-! ## 6. Invariants of every expanded clause:
        non-permission, non-alias, and provenance preservation -/

private theorem expandItems_invariants
    (catalog : List BundleDecl) (fuel : Nat)
    (ihBundle : ∀ (visiting : List BundleName) (originPrefix : List OriginHop)
      (callerParams : List BundleParam) (callerRet : TypeId)
      (name : BundleName) (args : List ParamName) (out : List ExpandedClause),
      expandBundle catalog visiting originPrefix callerParams callerRet fuel name args = .ok out →
      ∀ c ∈ out,
        c.grantsCallPermission = false ∧
        c.expr ≠ executableResourceContractExpr ∧
        ∃ suffix, suffix ≠ [] ∧ c.origin = originPrefix ++ suffix) :
    ∀ (visiting : List BundleName) (originPrefix : List OriginHop)
      (callerParams : List BundleParam) (callerRet : TypeId)
      (b : BundleDecl) (items : List BundleItem) (out : List ExpandedClause),
      expandItems catalog visiting originPrefix callerParams callerRet b fuel items = .ok out →
      ∀ c ∈ out,
        c.grantsCallPermission = false ∧
        c.expr ≠ executableResourceContractExpr ∧
        ∃ suffix, suffix ≠ [] ∧ c.origin = originPrefix ++ suffix := by
  intro visiting originPrefix callerParams callerRet b items
  induction items with
  | nil =>
    intro out hout c hc
    simp [expandItems] at hout
    subst hout
    cases hc
  | cons item rest ih =>
    intro out hout c hc
    cases item with
    | clause expr itemIdx =>
      simp only [expandItems] at hout
      by_cases hexpr : expr == executableResourceContractExpr
      · simp [hexpr] at hout
      · simp only [hexpr] at hout
        cases htail : expandItems catalog visiting originPrefix callerParams callerRet b fuel rest with
        | error e => simp [htail] at hout
        | ok tail =>
          simp only [htail] at hout
          cases hout
          rcases List.mem_cons.mp hc with rfl | hmemTail
          · refine ⟨rfl, ?_, [⟨b.prov, b.name, itemIdx⟩], by simp, rfl⟩
            intro heq
            exact hexpr (beq_iff_eq.mpr heq)
          · exact ih tail htail c hmemTail
    | bundleRef target subArgs itemIdx =>
      simp only [expandItems] at hout
      cases hhead : expandBundle catalog (b.name :: visiting)
          (originPrefix ++ [{ prov := b.prov, bundleName := b.name, itemIdx := itemIdx }])
          callerParams callerRet fuel target subArgs with
      | error e => simp [hhead] at hout
      | ok head =>
        simp only [hhead] at hout
        cases htail : expandItems catalog visiting originPrefix callerParams callerRet b fuel rest with
        | error e => simp [htail] at hout
        | ok tail =>
          simp only [htail] at hout
          cases hout
          rcases List.mem_append.mp hc with hmemHead | hmemTail
          · obtain ⟨hperm, hne, suffix, _, horig⟩ :=
              ihBundle (b.name :: visiting)
                (originPrefix ++ [{ prov := b.prov, bundleName := b.name, itemIdx := itemIdx }])
                callerParams callerRet target subArgs head hhead c hmemHead
            refine ⟨hperm, hne, { prov := b.prov, bundleName := b.name, itemIdx := itemIdx } :: suffix, by simp, ?_⟩
            rw [horig, List.append_assoc]
            rfl
          · exact ih tail htail c hmemTail

theorem expandBundle_invariants
    (catalog : List BundleDecl) (fuel : Nat) :
    ∀ (visiting : List BundleName) (originPrefix : List OriginHop)
      (callerParams : List BundleParam) (callerRet : TypeId)
      (name : BundleName) (args : List ParamName) (out : List ExpandedClause),
      expandBundle catalog visiting originPrefix callerParams callerRet fuel name args = .ok out →
      ∀ c ∈ out,
        c.grantsCallPermission = false ∧
        c.expr ≠ executableResourceContractExpr ∧
        ∃ suffix, suffix ≠ [] ∧ c.origin = originPrefix ++ suffix := by
  induction fuel with
  | zero =>
    intro visiting originPrefix callerParams callerRet name args out hout
    unfold expandBundle at hout
    by_cases h1 : name == executableResourceContractMarker
    · simp [h1] at hout
    · by_cases h2 : name ∈ visiting
      · simp [h1, h2] at hout
      · simp [h1, h2] at hout
  | succ fuel' ih =>
    intro visiting originPrefix callerParams callerRet name args out hout
    unfold expandBundle at hout
    by_cases h1 : name == executableResourceContractMarker
    · simp [h1] at hout
    · by_cases h2 : name ∈ visiting
      · simp [h1, h2] at hout
      · simp only [h1, h2, ↓reduceIte] at hout
        cases hlu : lookupUnique catalog name with
        | error e => simp [hlu] at hout
        | ok b =>
          simp only [hlu] at hout
          cases hsig : checkSignature b args callerParams callerRet with
          | error e => simp [hsig] at hout
          | ok u =>
            simp only [hsig] at hout
            exact expandItems_invariants catalog fuel' ih visiting originPrefix
              callerParams callerRet b b.items out hout

theorem expanded_never_grants_call_permission
    {catalog : List BundleDecl} {originPrefix : List OriginHop}
    {callerParams : List BundleParam} {callerRet : TypeId}
    {fuel : Nat} {name : BundleName} {args : List ParamName} {out : List ExpandedClause}
    (h : expandAndCheck catalog originPrefix callerParams callerRet fuel name args = .ok out) :
    ∀ c ∈ out, c.grantsCallPermission = false := by
  unfold expandAndCheck at h
  cases hexp : expandBundle catalog [] originPrefix callerParams callerRet fuel name args with
  | error e => simp [hexp] at h
  | ok clauses =>
    simp only [hexp] at h
    obtain ⟨rfl, _⟩ := checkNoDuplicateClauses_sound h
    intro c hc
    exact (expandBundle_invariants catalog fuel [] originPrefix callerParams callerRet
      name args out hexp c hc).1

theorem expanded_never_emits_executable_marker
    {catalog : List BundleDecl} {originPrefix : List OriginHop}
    {callerParams : List BundleParam} {callerRet : TypeId}
    {fuel : Nat} {name : BundleName} {args : List ParamName} {out : List ExpandedClause}
    (h : expandAndCheck catalog originPrefix callerParams callerRet fuel name args = .ok out) :
    ∀ c ∈ out, c.expr ≠ executableResourceContractExpr := by
  unfold expandAndCheck at h
  cases hexp : expandBundle catalog [] originPrefix callerParams callerRet fuel name args with
  | error e => simp [hexp] at h
  | ok clauses =>
    simp only [hexp] at h
    obtain ⟨rfl, _⟩ := checkNoDuplicateClauses_sound h
    intro c hc
    exact (expandBundle_invariants catalog fuel [] originPrefix callerParams callerRet
      name args out hexp c hc).2.1

theorem expanded_preserves_provenance
    {catalog : List BundleDecl} {originPrefix : List OriginHop}
    {callerParams : List BundleParam} {callerRet : TypeId}
    {fuel : Nat} {name : BundleName} {args : List ParamName} {out : List ExpandedClause}
    (h : expandAndCheck catalog originPrefix callerParams callerRet fuel name args = .ok out) :
    ∀ c ∈ out, ∃ suffix, suffix ≠ [] ∧ c.origin = originPrefix ++ suffix := by
  unfold expandAndCheck at h
  cases hexp : expandBundle catalog [] originPrefix callerParams callerRet fuel name args with
  | error e => simp [hexp] at h
  | ok clauses =>
    simp only [hexp] at h
    obtain ⟨rfl, _⟩ := checkNoDuplicateClauses_sound h
    intro c hc
    exact (expandBundle_invariants catalog fuel [] originPrefix callerParams callerRet
      name args out hexp c hc).2.2

/-! ## 7. Exact clause identity and order preservation for leaf bundles -/

def leafItems (clauses : List (ClauseExpr × Nat)) : List BundleItem :=
  clauses.map (fun p => BundleItem.clause p.1 p.2)

theorem expandItems_leaf_exact_order
    (catalog : List BundleDecl) (visiting : List BundleName)
    (originPrefix : List OriginHop) (callerParams : List BundleParam)
    (callerRet : TypeId) (b : BundleDecl) (fuel : Nat)
    (clauses : List (ClauseExpr × Nat))
    (hNoExec : ∀ p ∈ clauses, p.1 ≠ executableResourceContractExpr) :
    expandItems catalog visiting originPrefix callerParams callerRet b fuel (leafItems clauses) =
      .ok (clauses.map (fun p =>
        { expr := p.1
          origin := originPrefix ++ [{ prov := b.prov, bundleName := b.name, itemIdx := p.2 }]
          grantsCallPermission := false })) := by
  induction clauses with
  | nil => simp [leafItems, expandItems]
  | cons p ps ih =>
    simp only [leafItems, List.map_cons, expandItems]
    have hp : p.1 ≠ executableResourceContractExpr := hNoExec p (List.mem_cons_self ..)
    have hbeq : (p.1 == executableResourceContractExpr) = false := beq_false_of_ne hp
    rw [hbeq]
    simp only [Bool.false_eq_true, ↓reduceIte]
    have ih' := ih (fun q hq => hNoExec q (List.mem_cons_of_mem p hq))
    simp only [leafItems] at ih'
    rw [ih']

theorem expandItems_leaf_preserves_clause_identities
    (catalog : List BundleDecl) (visiting : List BundleName)
    (originPrefix : List OriginHop) (callerParams : List BundleParam)
    (callerRet : TypeId) (b : BundleDecl) (fuel : Nat)
    (clauses : List (ClauseExpr × Nat))
    (hNoExec : ∀ p ∈ clauses, p.1 ≠ executableResourceContractExpr) :
    (expandItems catalog visiting originPrefix callerParams callerRet b fuel (leafItems clauses)).map
      (List.map (·.expr)) = .ok (clauses.map Prod.fst) := by
  rw [expandItems_leaf_exact_order catalog visiting originPrefix callerParams callerRet b fuel
    clauses hNoExec]
  simp [Except.map, List.map_map, Function.comp_def]

end QCore.ContractRequireBundle
