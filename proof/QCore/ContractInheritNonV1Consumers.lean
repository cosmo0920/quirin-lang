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

import QCore.ContractInherit

/-!
# Card `CONTRACT-INHERIT-NON-V1-CONSUMERS`: non-v1 contract consumer soundness

Formalizes the fail-closed discipline for contract consumers in
`crates/qcore-contract/src/` when presented with `#include` / `contract inherit`
syntax, paired with:

* `QCore.ContractInherit` (`resolveInherit`, `meaning`, `renameClause`,
  `captures`, `structuralReading`, `consumerGate`, `rename_clauses_preserve_meaning`,
  `inherited_is_not_weaker`, `positional_reading_can_diverge`),
* `crates/qcore-contract/src/contract_loader.rs` (resource-v1 loader with
  `inherited_declarations_agree`, `QI012`, `QI013`, `QI016`),
* `crates/qcore-contract/src/bounds_contract.rs` (bounds-v1 loader with
  `bounds_inherited_declarations_agree`, `QI012`, `QI013`, `QI016`),
* `crates/qcore-contract/src/contract_observation.rs`,
  `crates/qcore-contract/src/contract_lifecycle.rs`,
  `crates/qcore-contract/src/chunk_contract.rs`, and the remaining source-bound
  interpreters (all refusing unresolved `#include` / `contract inherit` via
  `parse_source_program` `Q000` or `QI013`),
* `crates/qcore-contract/tests/contract_inherit_non_v1_consumers.rs`
  (LLP64-safe conformance suite exercising v1/bounds-v1 elaboration vs non-v1
  fail-closed refusals).

## What this module proves

1. **Consumer refusal taxonomy (`ConsumerKind`, `ConsumerError`, `ConsumerPolicy`)**:
   - Every non-v1, non-bounds consumer (`observation`, `lifecycle`,
     `chunkSourceBound`, `otherSourceBound`) runs under `failClosedRefuse`.
   - `non_v1_unelaborated_refused`: any unelaborated module using `#include` or
     `contract inherit` is refused with `.unresolvedInclusion` and never
     produces an `.ok` result.
   - `non_v1_never_accepts_empty_placeholder`: an unresolved `contract inherit`
     site is never silently read as an empty clause list `[]`.
2. **Gated elaboration soundness (`elaborateSiteForConsumer`,
   `elaborateModuleForConsumer`)**:
   - `elaborateSite_preserves_obligations`: if a gated consumer accepts an
     inherited declaration, its parent resolves uniquely in scope, the
     consumer's own reading of child and parent are equal, every parent
     clause's meaning is present in the child's clauses, and no clause is
     dropped (`cls.length = p.clauses.length`).
   - `elaborateModule_preserves_all_sites`: lifts clause and reading
     preservation to every inheriting site in a module.
   - `transitive_gated_preservation`: a two-step inheritance chain
     `root → mid → leaf` preserves both the consumer's reading and every root
     clause's meaning without dropping any clause.
3. **Necessity of the consumer reading-equality gate**:
   - `gated_consumer_refuses_structural_divergence`: a consumer with a
     structural reading guarded by `consumerGate` refuses the diverging rename
     from `positional_reading_can_diverge`.
   - `ungated_structural_consumer_can_diverge`: without `consumerGate`, a
     consumer reading elaborated text structurally can silently flip its
     reading even when `resolveInherit` succeeds.
4. **Unified consumer soundness dichotomy (`consumer_soundness_dichotomy`)**:
   - Every admissible consumer either fails closed on inherited contracts or
     resolves them through `elaborateModuleForConsumer`, preserving the
     consumer's reading and every inherited clause without dropping any premise.
-/

namespace QCore.ContractInheritNonV1Consumers

open QCore.ContractInherit

/-! ## 1. Consumer taxonomy and error codes -/

/-- Contract consumers in `crates/qcore-contract/src/`. -/
inductive ConsumerKind where
  | resourceV1
  | boundsV1
  | observation
  | lifecycle
  | chunkSourceBound
  | otherSourceBound
  deriving DecidableEq, Repr

/-- Whether a consumer is one of the non-v1 / non-bounds interpreters that
    does not wire a load-path elaborator and reading-equality gate. -/
def isRefusingNonV1Consumer : ConsumerKind → Bool
  | .resourceV1 => false
  | .boundsV1 => false
  | .observation => true
  | .lifecycle => true
  | .chunkSourceBound => true
  | .otherSourceBound => true

/-- Outcome errors when a consumer processes a contract module. -/
inductive ConsumerError where
  /-- Unresolved `#include` / `contract inherit` reached a non-elaborating
      consumer (`Q000` parse refusal or `QI013` missing load path). -/
  | unresolvedInclusion
  /-- Inclusion elaboration or consumer reading-equality gate refusal
      (`QI001`–`QI020`, including `QI012` consumer disagreement). -/
  | inclusion (r : Refusal)
  deriving DecidableEq, Repr

/-- A contract module input: either plain syntax (no inclusion/inheritance) or
    a module containing `#include` / `contract inherit` sites. -/
inductive ContractInput where
  | plain (decls : List Decl)
  | withInclusion (own : List Decl) (direct : List Module) (sites : List Site)
  deriving DecidableEq, Repr

/-- One resolved site emitted by an elaboration-enabled consumer. -/
structure ElaboratedSite where
  site : Site
  clauses : List Clause
  deriving DecidableEq, Repr

/-- The two sound handling strategies for a contract consumer on `withInclusion`:
    either fail closed without parsing, or elaborate and enforce a consumer
    reading-equality gate `read`. -/
inductive AdmissiblePolicy (β : Type) [DecidableEq β] where
  | failClosedRefuse
  | elaborateAndGate (read : List Word → List Clause → β)

/-! ## 2. Gated elaboration for one site and a whole module -/

/-- Elaborate one inheriting site and check the consumer's own reading-equality
    gate against the resolved immediate parent. -/
def elaborateSiteForConsumer {β : Type} [DecidableEq β]
    (read : List Word → List Clause → β)
    (own : List Decl) (direct : List Module) (site : Site) :
    Except ConsumerError ElaboratedSite :=
  match resolveInherit own direct site with
  | .error r => .error (.inclusion r)
  | .ok cls =>
    match lookup own direct site.parent with
    | .error r => .error (.inclusion r)
    | .ok p =>
      match consumerGate read p.params site.child.params p.clauses cls with
      | .error r => .error (.inclusion r)
      | .ok () => .ok { site := site, clauses := cls }

/-- Elaborate every inheriting site in a module under a gated consumer. -/
def elaborateSitesForConsumer {β : Type} [DecidableEq β]
    (read : List Word → List Clause → β)
    (own : List Decl) (direct : List Module) :
    List Site → Except ConsumerError (List ElaboratedSite)
  | [] => .ok []
  | s :: rest => do
    let head ← elaborateSiteForConsumer read own direct s
    let tail ← elaborateSitesForConsumer read own direct rest
    .ok (head :: tail)

/-- Run a consumer with an admissible policy on a `ContractInput`. -/
def runAdmissibleConsumer {β : Type} [DecidableEq β]
    (policy : AdmissiblePolicy β) :
    ContractInput → Except ConsumerError (List ElaboratedSite)
  | .plain _ => .ok []
  | .withInclusion own direct sites =>
    match policy with
    | .failClosedRefuse => .error .unresolvedInclusion
    | .elaborateAndGate read => elaborateSitesForConsumer read own direct sites

/-- Run a refusing non-v1 consumer on a `ContractInput`. -/
def runRefusingConsumer (k : ConsumerKind) (input : ContractInput) :
    Except ConsumerError (List ElaboratedSite) :=
  if isRefusingNonV1Consumer k then
    runAdmissibleConsumer (β := Unit) .failClosedRefuse input
  else
    match input with
    | .plain _ => .ok []
    | .withInclusion own direct sites =>
      elaborateSitesForConsumer (fun names cls => cls.map (meaning names)) own direct sites

/-! ## 3. Fail-closed theorems for non-v1 consumers -/

/-- Every non-v1, non-bounds consumer refuses any unelaborated module that uses
    `#include` or `contract inherit` with `.unresolvedInclusion`. -/
theorem non_v1_unelaborated_refused
    {k : ConsumerKind} (hk : isRefusingNonV1Consumer k = true)
    (own : List Decl) (direct : List Module) (sites : List Site) :
    runRefusingConsumer k (.withInclusion own direct sites) =
      .error .unresolvedInclusion := by
  simp [runRefusingConsumer, hk, runAdmissibleConsumer]

/-- A refusing non-v1 consumer never returns `.ok` (and in particular never
    silently treats an unresolved `contract inherit` site as an empty clause
    list `[]`). -/
theorem non_v1_never_accepts_empty_placeholder
    {k : ConsumerKind} (hk : isRefusingNonV1Consumer k = true)
    (own : List Decl) (direct : List Module) (sites : List Site)
    (out : List ElaboratedSite) :
    runRefusingConsumer k (.withInclusion own direct sites) ≠ .ok out := by
  rw [non_v1_unelaborated_refused hk own direct sites]
  intro h
  cases h

/-- Any `failClosedRefuse` consumer refuses `withInclusion` inputs. -/
theorem failClosedRefuse_rejects_inheritance {β : Type} [DecidableEq β]
    (own : List Decl) (direct : List Module) (sites : List Site) :
    runAdmissibleConsumer (β := β) .failClosedRefuse (.withInclusion own direct sites) =
      .error .unresolvedInclusion := rfl

/-! ## 4. Obligation and reading preservation for gated consumers -/

/-- If a gated consumer admits an inherited site, then:
    1. its parent resolves uniquely in scope,
    2. the consumer's own reading of child and parent agree,
    3. every parent clause's name-resolving meaning is present in the child's
       elaborated clauses,
    4. no clause is dropped (`out.clauses.length = p.clauses.length`). -/
theorem elaborateSite_preserves_obligations {β : Type} [DecidableEq β]
    {read : List Word → List Clause → β}
    {own : List Decl} {direct : List Module} {site : Site}
    {out : ElaboratedSite}
    (h : elaborateSiteForConsumer read own direct site = .ok out) :
    out.site = site ∧
    ∃ p, lookup own direct site.parent = .ok p ∧
      read site.child.params out.clauses = read p.params p.clauses ∧
      out.clauses.map (meaning site.child.params) = p.clauses.map (meaning p.params) ∧
      (∀ cl ∈ p.clauses, meaning p.params cl ∈ out.clauses.map (meaning site.child.params)) ∧
      out.clauses.length = p.clauses.length := by
  unfold elaborateSiteForConsumer at h
  cases hres : resolveInherit own direct site with
  | error r =>
    simp [hres] at h
  | ok cls =>
    simp [hres] at h
    cases hlook : lookup own direct site.parent with
    | error r =>
      simp [hlook] at h
    | ok p =>
      simp [hlook] at h
      cases hgate : consumerGate read p.params site.child.params p.clauses cls with
      | error r =>
        simp [hgate] at h
      | ok u =>
        cases u
        simp [hgate] at h
        subst h
        have hread := consumerGate_sound hgate
        have ⟨p', hp', hmap, hmem⟩ := inherited_is_not_weaker hres
        have hp_eq : p' = p := by
          have : Except.ok p' = Except.ok p := hp'.symm.trans hlook
          cases this
          rfl
        rw [hp_eq] at hmap hmem
        have hlen : cls.length = p.clauses.length := by
          have hml := congrArg List.length hmap
          simpa using hml
        exact ⟨rfl, p, rfl, hread, hmap, hmem, hlen⟩

/-- Every elaborated site returned by `elaborateSitesForConsumer` satisfies
    `elaborateSiteForConsumer`, preserving all inherited obligations and the
    consumer's reading. -/
theorem elaborateSites_preserves_all {β : Type} [DecidableEq β]
    {read : List Word → List Clause → β}
    {own : List Decl} {direct : List Module}
    {sites : List Site} {outs : List ElaboratedSite}
    (h : elaborateSitesForConsumer read own direct sites = .ok outs) :
    outs.length = sites.length ∧
    ∀ out ∈ outs,
      ∃ p, lookup own direct out.site.parent = .ok p ∧
        read out.site.child.params out.clauses = read p.params p.clauses ∧
        out.clauses.map (meaning out.site.child.params) = p.clauses.map (meaning p.params) ∧
        (∀ cl ∈ p.clauses,
          meaning p.params cl ∈ out.clauses.map (meaning out.site.child.params)) ∧
        out.clauses.length = p.clauses.length := by
  induction sites generalizing outs with
  | nil =>
    simp [elaborateSitesForConsumer] at h
    subst h
    exact ⟨rfl, fun _ hmem => by cases hmem⟩
  | cons s rest ih =>
    unfold elaborateSitesForConsumer at h
    cases hhead : elaborateSiteForConsumer read own direct s with
    | error e =>
      simp [hhead, bind, Except.bind] at h
    | ok hd =>
      simp [hhead, bind, Except.bind] at h
      cases htail : elaborateSitesForConsumer read own direct rest with
      | error e =>
        simp [htail] at h
      | ok tl =>
        simp [htail] at h
        subst h
        have ⟨hsite, hhd⟩ := elaborateSite_preserves_obligations hhead
        have ⟨hlen, htl⟩ := ih htail
        refine ⟨by simp [hlen], ?_⟩
        intro out hmem
        cases hmem with
        | head =>
          rw [hsite]
          exact hhd
        | tail _ hmem' =>
          exact htl out hmem'

/-- Two-step transitive inheritance (`root → mid → leaf`) admitted by a gated
    consumer preserves both the consumer's reading and every root clause's
    meaning without dropping any clause. -/
theorem transitive_gated_preservation {β : Type} [DecidableEq β]
    {read : List Word → List Clause → β}
    {own1 own2 : List Decl} {dir1 dir2 : List Module}
    {s1 s2 : Site} {o1 o2 : ElaboratedSite}
    {root : Decl}
    (h1 : elaborateSiteForConsumer read own1 dir1 s1 = .ok o1)
    (h2 : elaborateSiteForConsumer read own2 dir2 s2 = .ok o2)
    (hroot : lookup own1 dir1 s1.parent = .ok root)
    (hlink : lookup own2 dir2 s2.parent = .ok
      { s1.child with clauses := o1.clauses }) :
    read s2.child.params o2.clauses = read root.params root.clauses ∧
    o2.clauses.map (meaning s2.child.params) = root.clauses.map (meaning root.params) ∧
    (∀ cl ∈ root.clauses,
      meaning root.params cl ∈ o2.clauses.map (meaning s2.child.params)) ∧
    o2.clauses.length = root.clauses.length := by
  have ⟨_, p1, hp1, hread1, hmap1, _, hlen1⟩ := elaborateSite_preserves_obligations h1
  have ⟨_, p2, hp2, hread2, hmap2, _, hlen2⟩ := elaborateSite_preserves_obligations h2
  rw [hroot] at hp1; cases hp1
  rw [hlink] at hp2; cases hp2
  have hread : read s2.child.params o2.clauses = read root.params root.clauses :=
    hread2.trans hread1
  have hmap : o2.clauses.map (meaning s2.child.params) =
      root.clauses.map (meaning root.params) :=
    hmap2.trans hmap1
  have hlen : o2.clauses.length = root.clauses.length := hlen2.trans hlen1
  refine ⟨hread, hmap, ?_, hlen⟩
  intro cl hcl
  rw [hmap]
  exact List.mem_map_of_mem hcl

/-! ## 5. Unified soundness dichotomy -/

/-- Every admissible consumer on an input with contract inclusion either:
    - fails closed with an error (`unresolvedInclusion` or `inclusion`), OR
    - succeeds via `elaborateAndGate`, preserving the consumer's reading,
      every parent clause's meaning, and the exact clause count for every site. -/
theorem consumer_soundness_dichotomy {β : Type} [DecidableEq β]
    (policy : AdmissiblePolicy β)
    (own : List Decl) (direct : List Module) (sites : List Site) :
    (∃ err, runAdmissibleConsumer policy (.withInclusion own direct sites) = .error err) ∨
    (∃ (read : List Word → List Clause → β) (outs : List ElaboratedSite),
      policy = .elaborateAndGate read ∧
      runAdmissibleConsumer policy (.withInclusion own direct sites) = .ok outs ∧
      outs.length = sites.length ∧
      ∀ out ∈ outs,
        ∃ p, lookup own direct out.site.parent = .ok p ∧
          read out.site.child.params out.clauses = read p.params p.clauses ∧
          out.clauses.map (meaning out.site.child.params) = p.clauses.map (meaning p.params) ∧
          (∀ cl ∈ p.clauses,
            meaning p.params cl ∈ out.clauses.map (meaning out.site.child.params)) ∧
          out.clauses.length = p.clauses.length) := by
  cases policy with
  | failClosedRefuse =>
    exact Or.inl ⟨.unresolvedInclusion, rfl⟩
  | elaborateAndGate read =>
    cases h : elaborateSitesForConsumer read own direct sites with
    | error e =>
      exact Or.inl ⟨e, h⟩
    | ok outs =>
      have ⟨hlen, hall⟩ := elaborateSites_preserves_all h
      exact Or.inr ⟨read, outs, rfl, h, hlen, hall⟩

/-! ## 6. Why an ungated structural consumer is unsound and a gated one refuses -/

/-- Lift `structuralReading` to a whole clause list. -/
def structuralClauseReading (names : List Word) (cls : List Clause) :
    List (Option (Nat × Word)) :=
  cls.map (structuralReading names)

/-- Concrete parent/child pair from `positional_reading_can_diverge`:
    parent `p` has params `[1, 3]` and clause `[3, 1]`;
    child `c` has params `[2, 4]` and inherits `p` unqualified. -/
private def divergingParent : Decl :=
  { name := 10
  , params := [1, 3]
  , types := [100, 101]
  , result := 200
  , clauses := [{ intro := [], body := [3, 1] }]
  , inheritable := true }

private def divergingSite : Site :=
  { child :=
      { name := 11
      , params := [2, 4]
      , types := [100, 101]
      , result := 200
      , clauses := []
      , inheritable := true }
  , parent := .own 10
  , extension := [] }

/-- Without a consumer gate, `resolveInherit` succeeds on the diverging pair
    even though the structural reading of the child differs from the parent's. -/
theorem ungated_structural_consumer_can_diverge :
    ∃ cls,
      resolveInherit [divergingParent] [] divergingSite = .ok cls ∧
      structuralClauseReading divergingSite.child.params cls ≠
        structuralClauseReading divergingParent.params divergingParent.clauses := by
  refine ⟨[{ intro := [], body := [4, 2] }], ?_, ?_⟩
  · simp [resolveInherit, divergingParent, divergingSite, lookup, unique,
      namedLikeQualifiedParent, captures, renameClause, renameWord, indexOf?]
  · decide

/-- With `consumerGate structuralClauseReading`, the same diverging rename is
    refused with `.inclusion .consumerDisagrees` (`QI012`). -/
theorem gated_consumer_refuses_structural_divergence :
    elaborateSiteForConsumer structuralClauseReading [divergingParent] [] divergingSite =
      .error (.inclusion .consumerDisagrees) := by
  simp [elaborateSiteForConsumer, resolveInherit, divergingParent, divergingSite, lookup, unique,
    namedLikeQualifiedParent, captures, renameClause, renameWord, indexOf?, consumerGate,
    structuralClauseReading, structuralReading]

/-! ## 7. Concrete conformance witnesses -/

/-- A clean agreeing parent/child pair where parameter `1` is renamed to `2`
    and keyword `9` is preserved. -/
private def agreeingParent : Decl :=
  { name := 20
  , params := [1]
  , types := [100]
  , result := 200
  , clauses := [{ intro := [7], body := [1, 9] }]
  , inheritable := true }

private def agreeingSite : Site :=
  { child :=
      { name := 21
      , params := [2]
      , types := [100]
      , result := 200
      , clauses := []
      , inheritable := true }
  , parent := .own 20
  , extension := [] }

theorem observation_refuses_inherited :
    runRefusingConsumer .observation (.withInclusion [agreeingParent] [] [agreeingSite]) =
      .error .unresolvedInclusion := rfl

theorem lifecycle_refuses_inherited :
    runRefusingConsumer .lifecycle (.withInclusion [agreeingParent] [] [agreeingSite]) =
      .error .unresolvedInclusion := rfl

theorem chunk_source_bound_refuses_inherited :
    runRefusingConsumer .chunkSourceBound (.withInclusion [agreeingParent] [] [agreeingSite]) =
      .error .unresolvedInclusion := rfl

theorem other_source_bound_refuses_inherited :
    runRefusingConsumer .otherSourceBound (.withInclusion [agreeingParent] [] [agreeingSite]) =
      .error .unresolvedInclusion := rfl

theorem gated_structural_accepts_agreeing_inherited :
    elaborateSiteForConsumer structuralClauseReading [agreeingParent] [] agreeingSite =
      .ok { site := agreeingSite, clauses := [{ intro := [7], body := [2, 9] }] } := by
  simp [elaborateSiteForConsumer, resolveInherit, agreeingParent, agreeingSite, lookup, unique,
    namedLikeQualifiedParent, captures, renameClause, renameWord, indexOf?, consumerGate,
    structuralClauseReading, structuralReading]

end QCore.ContractInheritNonV1Consumers
