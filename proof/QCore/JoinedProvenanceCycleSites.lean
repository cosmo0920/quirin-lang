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

import QCore.JoinedProvenanceCycles

/-!
# Joined-provenance cycle-site boundary
(card `JOINED-PROVENANCE-CYCLE-SITES`)

Formalizes the fail-closed conformance boundary for
`JOINED-PROVENANCE-CYCLE-SITES`: a resource site created inside a loop derives
NO conditional-provenance / joined-provenance fact (by the deliberate
`acyclic_sites` restriction in
`crates/qcore-c-gateway/src/legacy_joined_provenance.rs`), so a loop that
conditionally allocates and conditionally frees via a separate flag or
branch-joined pointer across iterations must stay fail-closed (never unsoundly
`Safe`), while an acyclic conditional acquire/release with proved joined
provenance certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`
  (`derive`, `fixed_point`, `iterate`, `acyclic_sites`, `release_site`,
  `site_premise_blockers`, `SitePremise::NotNamedByFacts`)
* `proof/QCore/JoinedProvenanceCycles.lean`
  (`Steps`, `an_off_cycle_node_does_not_return`, `weakening_stays_sound`,
  `claiming_nothing_is_sound`, `fixed_point_is_sound`)

Key invariants proved:
1. **Cycle-site exclusion (`acyclic_sites`):** any site whose creating node
   lies on a directed cycle (`Steps g n n`) derives no published
   joined-provenance claim at any CFG node.
2. **Soundness of filtering:** restricting raw fixed-point claims to off-cycle
   sites is a weakening and preserves `soundAt`; an eligible off-cycle site
   retains its claim while a co-occurring cycle-born site derives nothing.
3. **Fail-closed release gate:** `release_site` requires the joined-provenance
   fact (`NotNamedByFacts`); a cycle-born site has no joined-provenance fact,
   so conditional release never settles and the function stays non-`Safe`.
4. **Acyclic positive control:** on a ranked (acyclic) CFG, no creating node
   lies on a cycle, so `siteEligible` holds, the joined-provenance claim is
   preserved, and a non-null-guarded conditional release certifies `Safe`.
5. **Concrete soundness witness:** a loop-born allocation site can create
   multiple distinct dynamic objects across iterations (`0`, `1`, ...).
   Overwriting `p` across iterations and then freeing `p` (whether via
   `if (p) q_free(p)` or via a separate flag `if (flag) q_free(p)`) only
   releases the latest object and leaves earlier objects leaked; whereas an
   acyclic conditional allocation runs at most once, so `if (p) q_free(p)`
   leaves zero live objects on every path.
-/

namespace QCore.JoinedProvenanceCycleSites

open QCore.CGatewayRefinements
open QCore.JoinedProvenanceCycles

/-! ## Cycle-site eligibility filter (`acyclic_sites`) -/

/-- A CFG node lies on a directed cycle iff it can reach itself in one or more
    steps, matching `on_cycle` in `legacy_joined_provenance::acyclic_sites`. -/
def onCycle (g : Graph) (n : Node) : Prop :=
  Steps g n n

/-- Maps each abstract resource site to its creating CFG node. -/
structure SiteOrigin where
  creator : Nat → Node

/-- Eligibility predicate matching `acyclic_sites`: a site is eligible for
    joined-provenance facts iff its creating node lies on no cycle. -/
def siteEligible (g : Graph) (origin : SiteOrigin) (site : Nat) : Prop :=
  ¬ onCycle g (origin.creator site)

/-- The published joined-provenance claim for `site` after `iterate`'s
    `bindings.retain(|site, _| sites.contains(site))` filter. -/
def publishedClaim
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim) : Node → Claim :=
  fun n m => siteEligible g origin site ∧ raw n m

/-- **Cycle-site exclusion:** a site whose creating node lies on a cycle
    derives NO conditional-provenance fact at any node or for any name. -/
theorem cycle_site_derives_no_claim
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (hcycle : onCycle g (origin.creator site)) :
    ∀ n m, ¬ publishedClaim g origin site raw n m := by
  intro n m hpub
  exact hpub.1 hcycle

/-- Publishing only eligible sites is a weakening of the raw claim. -/
theorem published_claim_weakens_raw
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim) :
    ∀ n m, publishedClaim g origin site raw n m → raw n m :=
  fun _ _ h => h.2

/-- **Soundness preservation:** if `raw n` is sound at `w` for `site`, then
    the filtered `publishedClaim` is also sound at `w`. -/
theorem published_claim_is_sound
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (n : Node) (w : World) (hsound : soundAt site w (raw n)) :
    soundAt site w (publishedClaim g origin site raw n) :=
  weakening_stays_sound site w (raw n) (publishedClaim g origin site raw n)
    (published_claim_weakens_raw g origin site raw n) hsound

/-- For any cycle-born site, the published claim is unconditionally sound at
    every world because it claims nothing. -/
theorem cycle_site_published_claim_is_vacuously_sound
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (hcycle : onCycle g (origin.creator site)) (n : Node) (w : World) :
    soundAt site w (publishedClaim g origin site raw n) :=
  weakening_stays_sound site w (fun _ => False) (publishedClaim g origin site raw n)
    (fun m hm => False.elim (cycle_site_derives_no_claim g origin site raw hcycle n m hm))
    (claiming_nothing_is_sound site w)

/-- An off-cycle site preserves its raw claim unchanged. -/
theorem off_cycle_site_preserves_raw
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (hoff : ¬ onCycle g (origin.creator site)) (n : Node) (m : Nat) :
    publishedClaim g origin site raw n m ↔ raw n m :=
  ⟨fun h => h.2, fun h => ⟨hoff, h⟩⟩

/-- **Mixed-graph isolation:** in a cyclic CFG containing both an off-cycle
    site `s₁` and an on-cycle site `s₂`, `s₁` retains its claim while `s₂`
    derives nothing (mirroring
    `an_eligible_site_does_not_carry_an_ineligible_one_with_it`). -/
theorem eligible_site_does_not_admit_cycle_site
    (g : Graph) (origin : SiteOrigin) (s₁ s₂ : Nat)
    (raw₁ raw₂ : Node → Claim)
    (hoff : ¬ onCycle g (origin.creator s₁))
    (hcycle : onCycle g (origin.creator s₂))
    (n : Node) (m : Nat) :
    (publishedClaim g origin s₁ raw₁ n m ↔ raw₁ n m) ∧
    (¬ publishedClaim g origin s₂ raw₂ n m) :=
  ⟨off_cycle_site_preserves_raw g origin s₁ raw₁ hoff n m,
   cycle_site_derives_no_claim g origin s₂ raw₂ hcycle n m⟩

/-- **Acyclic-CFG eligibility:** on a graph with a strictly increasing rank
    (no cycles), every resource site is eligible. -/
theorem acyclic_graph_all_sites_eligible
    (g : Graph) (rank : Node → Nat)
    (increasing : ∀ p n, n ∈ g.succ p → rank p < rank n)
    (origin : SiteOrigin) (site : Nat) :
    siteEligible g origin site :=
  an_off_cycle_node_does_not_return g rank increasing (origin.creator site)

/-! ## Conditional-release premise gate (`release_site`) and verdict boundary -/

/-- Coarse custody verdict for a single function under `c.resource.custody.v1`. -/
inductive CustodyVerdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Premises checked by `legacy_joined_provenance::release_site` /
    `site_premise_blockers` for settling a conditional local release. -/
structure ReleasePremises where
  namedByJoinedFacts : Bool
  siteLive : Bool
  pointerNonNull : Bool
  notNullableSite : Bool
  noOtherBlockers : Bool
  deriving DecidableEq, Repr

/-- `release_site` settles a conditional release iff every premise holds, in
    particular `namedByJoinedFacts = true` (negation of
    `SitePremise::NotNamedByFacts`). -/
def conditionalReleaseSettles (p : ReleasePremises) : Bool :=
  p.namedByJoinedFacts && p.siteLive && p.pointerNonNull &&
  p.notNullableSite && p.noOtherBlockers

/-- Verdict of a conditional acquire/release function whose release depends on
    settling `p` (and which has no other unmodeled errors when `p` settles). -/
def conditionalReleaseVerdict (p : ReleasePremises) (leakedEarlierGen : Bool) : CustodyVerdict :=
  if leakedEarlierGen then
    .«unsafe»
  else if conditionalReleaseSettles p then
    .safe
  else
    .unknown

/-- If joined provenance does not name the released pointer for `site`,
    `release_site` refuses regardless of every other premise. -/
theorem missing_joined_fact_refuses_release (p : ReleasePremises)
    (hmissing : p.namedByJoinedFacts = false) :
    conditionalReleaseSettles p = false := by
  simp [conditionalReleaseSettles, hmissing]

/-- **Fail-closed negative control:** when `namedByJoinedFacts = false` (as
    forced for every cycle-born site), the conditional release never certifies
    `Safe` (it stays `Unknown` or `Unsafe`). -/
theorem missing_joined_fact_never_certifies_safe
    (p : ReleasePremises) (leakedEarlierGen : Bool)
    (hmissing : p.namedByJoinedFacts = false) :
    conditionalReleaseVerdict p leakedEarlierGen ≠ .safe := by
  cases leakedEarlierGen <;> simp [conditionalReleaseVerdict, conditionalReleaseSettles, hmissing]

/-- **Cycle-site fail-closed theorem:** if `p.namedByJoinedFacts = true`
    requires a `publishedClaim` to hold, then for any site created on a cycle,
    the function never certifies `Safe`. -/
theorem cycle_site_never_certifies_safe
    (g : Graph) (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (n : Node) (m : Nat)
    (p : ReleasePremises) (leakedEarlierGen : Bool)
    (hcycle : onCycle g (origin.creator site))
    (hpremise : p.namedByJoinedFacts = true → publishedClaim g origin site raw n m) :
    conditionalReleaseVerdict p leakedEarlierGen ≠ .safe := by
  have hfalse : p.namedByJoinedFacts = false := by
    cases h : p.namedByJoinedFacts with
    | false => rfl
    | true => exact False.elim (cycle_site_derives_no_claim g origin site raw hcycle n m (hpremise h))
  exact missing_joined_fact_never_certifies_safe p leakedEarlierGen hfalse

/-- **Acyclic positive control:** on an acyclic CFG where the raw analysis
    derives `raw n m` for the conditionally acquired site, the site is
    eligible, `publishedClaim` holds, and with all release premises satisfied
    and no earlier-generation leak, the function certifies `Safe`. -/
theorem acyclic_conditional_alloc_free_certifies_safe
    (g : Graph) (rank : Node → Nat)
    (increasing : ∀ u v, v ∈ g.succ u → rank u < rank v)
    (origin : SiteOrigin) (site : Nat) (raw : Node → Claim)
    (n : Node) (m : Nat) (hraw : raw n m) :
    publishedClaim g origin site raw n m ∧
    conditionalReleaseVerdict
      { namedByJoinedFacts := true
      , siteLive := true
      , pointerNonNull := true
      , notNullableSite := true
      , noOtherBlockers := true } false = .safe := by
  refine ⟨⟨acyclic_graph_all_sites_eligible g rank increasing origin site, hraw⟩, rfl⟩

/-! ## Concrete multi-object soundness witness -/

/-- Concrete dynamic object identifier (distinct per allocation execution). -/
abbrev DynamicObj := Nat

/-- Concrete state for a loop/branch that tracks live heap objects, a single
    pointer local `p`, and an auxiliary boolean flag `flag`. -/
structure ConcreteHeap where
  live : List DynamicObj
  ptr : Option DynamicObj
  flag : Bool
  deriving DecidableEq, Repr

def emptyHeap : ConcreteHeap :=
  { live := [], ptr := none, flag := false }

/-- Concrete step: `p = q_alloc(); flag = 1;` allocating fresh object `obj`. -/
def stepAlloc (h : ConcreteHeap) (obj : DynamicObj) : ConcreteHeap :=
  { live := obj :: h.live, ptr := some obj, flag := true }

/-- Concrete step: `if (p) { q_free(p); p = 0; flag = 0; }`. -/
def stepFreeByPtr (h : ConcreteHeap) : ConcreteHeap :=
  match h.ptr with
  | some obj => { live := h.live.filter (· != obj), ptr := none, flag := false }
  | none => h

/-- Concrete step: `if (flag) { q_free(p); p = 0; flag = 0; }`. -/
def stepFreeByFlag (h : ConcreteHeap) : ConcreteHeap :=
  if h.flag then stepFreeByPtr h else h

/-- **Concrete witness 1 (loop overwrite with `if (p) q_free(p)`):**
    executing the loop body twice with `c = true` allocates distinct objects
    `0` and `1` from the same syntactic site; overwriting `p` and freeing
    `if (p) q_free(p)` after the loop releases object `1` but leaves object `0`
    leaked. Thus a per-site identity fact for a loop-born site would be
    unsound. -/
theorem concrete_loop_overwrite_ptr_free_leaks_earlier_object :
    let h₁ := stepAlloc emptyHeap 0
    let h₂ := stepAlloc h₁ 1
    let hFinal := stepFreeByPtr h₂
    0 ∈ hFinal.live ∧ hFinal.live ≠ [] := by
  decide

/-- **Concrete witness 2 (loop overwrite with separate flag `if (flag) q_free(p)`):**
    even when a separate flag tracks whether an allocation occurred, two
    allocating iterations overwrite `p`, so `if (flag) q_free(p)` releases
    only object `1` and still leaks object `0`. -/
theorem concrete_loop_overwrite_flag_free_leaks_earlier_object :
    let h₁ := stepAlloc emptyHeap 0
    let h₂ := stepAlloc h₁ 1
    let hFinal := stepFreeByFlag h₂
    0 ∈ hFinal.live ∧ hFinal.live ≠ [] := by
  decide

/-- **Concrete witness 3 (acyclic conditional alloc/free):**
    when the conditional allocation executes at most once (`c = false` or
    `c = true`), `if (p) q_free(p)` leaves zero live objects on every path. -/
theorem concrete_acyclic_conditional_alloc_free_no_leak (c : Bool) :
    let hAfterBranch := if c then stepAlloc emptyHeap 0 else emptyHeap
    (stepFreeByPtr hAfterBranch).live = [] := by
  cases c <;> decide

end QCore.JoinedProvenanceCycleSites
