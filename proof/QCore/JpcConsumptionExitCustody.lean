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

import QCore.CGatewayRefinements
import QCore.JoinedProvenanceCycles
import QCore.JpcOffCycleReach
import QCore.ReleaseSitePremises

/-!
# Soundness of consuming cyclic-derived joined-provenance facts at exit custody
# and in-body consumers (card `JPC-CONSUMPTION-ONLY-IN-EXIT-CUSTODY`)

`crates/qcore-c-gateway/src/legacy_joined_provenance.rs` derives per-site
conditional-naming facts over cyclic CFGs via a greatest fixed point restricted
to off-cycle creators (`acyclic_sites`). Those facts are consumed in two places
across `crates/qcore-c-gateway/src/`:

1. **In-body release & transfer consumers:**
   - `joined_provenance::release_site` + `joined_provenance::finish_release`
     (`legacy_transfer.rs` worklist loop & exit observation pass, and
     `legacy_joined_leak_witness.rs` uncut replay), which settles a conditional
     shallow release (`RELEASED` and removal from `unresolved_effect_sites`)
     while retaining the `UnknownAlias` diagnostic and `unmodeled` flag.
   - `refused_test::settle_absent_edge` (`legacy_transfer.rs` edge refinement
     and `legacy_joined_leak_witness.rs` replay), which excludes a tied site on
     the null/invalid edge of a refused test while retaining `UnknownAlias` and
     `unmodeled`.
2. **Exit custody & W4 summary consumers:**
   - `site_disposition`, `observe_exit`, `observe_residual`, `report_leaks`
     (`legacy_transfer.rs`), and W4 summary inference (`legacy_summary.rs`).
     Exit custody observes `SiteDisposition::Released` (instead of `Mixed`) for
     settled sites, but because `UnknownAlias` and `unmodeled` remain set,
     `observe_residual` keeps `ExitCustody::Unknown`, the function status stays
     non-`Safe` (`Unknown`), and W4 `infer_cfg_summary` refuses to publish a
     derived contract.

This module proves that:
- cyclic-derived off-cycle facts satisfy the concrete soundness preconditions of
  both in-body consumers (conditional release discharges `live` on every
  reachable world; refused-test absent edge guarantees `present = false`),
- exit-custody settlement clears `Mixed` to `Released` while preserving
  `ExitCustody::Unknown`, non-`Safe` certification, and W4 non-promotion, and
- unproved facts (on-cycle creators, unnamed/declined claims, extra diagnostics,
  or any of the seven `SitePremise` blockers) fail closed everywhere.
-/

namespace QCore.JpcConsumptionExitCustody

open QCore.CGatewayRefinements
open QCore.JoinedProvenanceCycles
open QCore.JpcOffCycleReach
open QCore.ReleaseSitePremises

/-! ## Abstract consumer models (matching `legacy_transfer.rs` and `legacy_joined_provenance.rs`) -/

/-- Per-site exit disposition (`SiteDisposition` in `legacy_c.rs`). -/
inductive SiteDisposition where
  | absent
  | live
  | released
  | escaped
  | contained
  | mixed
  deriving DecidableEq, Repr

/-- Per-exit custody summary (`ExitCustody` in `legacy_c.rs`). -/
inductive ExitCustody where
  | discharged
  | residual
  | unknown
  deriving DecidableEq, Repr

/-- Exit observation input to `observe_residual` (`legacy_transfer.rs`). -/
structure ExitState where
  unmodeled : Bool
  widened : Bool
  collectionBlocks : Bool
  siteDisp : SiteDisposition
  deriving DecidableEq, Repr

/-- `observe_residual`'s custody decision for one tracked site. -/
def observeExitCustody (e : ExitState) : ExitCustody :=
  if e.unmodeled || e.widened || e.collectionBlocks || (e.siteDisp == .mixed) then
    .unknown
  else if e.siteDisp == .live then
    .residual
  else
    .discharged

/-- Input to the `release_site` + `finish_release` consumer. -/
structure ReleaseConsumer where
  /-- The seven site-premise gates (`ReleaseSitePremises.Gate`), where
      `gate.unnamed = false` iff the derived provenance claims `source` at `site`. -/
  gate : Gate
  /-- Whether `diagnostics.len() == 1` and its sole entry is
      `UnknownAlias { variable == source }`. -/
  soleUnknownAliasDiag : Bool
  deriving DecidableEq, Repr

/-- Disposition produced by `finish_release` from a prior disposition (typically
    `mixed` after `transfer` marked `site` unresolved on `UnknownAlias`). -/
def finishReleaseDisposition (rc : ReleaseConsumer) (prior : SiteDisposition) : SiteDisposition :=
  if settles rc.gate && rc.soleUnknownAliasDiag then
    .released
  else
    prior

/-- Path-poisoning (`output.unmodeled`) after `finish_release`: `UnknownAlias`
    remains in `local` and is path-poisoning, so settling never clears it. -/
def finishReleaseUnmodeled (rc : ReleaseConsumer) (priorUnmodeled : Bool) : Bool :=
  priorUnmodeled || rc.soleUnknownAliasDiag

/-- W4 summary publication gate (`infer_cfg_summary` in `legacy_summary.rs`):
    requires `AnalysisStatus::Safe` and empty diagnostics. -/
def w4SummaryAdmissible (statusSafe : Bool) (diagnosticsEmpty : Bool) : Bool :=
  statusSafe && diagnosticsEmpty

/-! ## In-body consumer soundness for cyclic-derived facts -/

/-- **In-body conditional release consumer soundness on cyclic CFGs:**
    if `value` is a sound fixed point on a (possibly cyclic) graph `g` and
    `creator` lies on no cycle (`¬ Steps g creator creator`), then at ANY
    reachable program point `n` (in-body or exit) where the filtered claim
    `offCycleFilteredClaim g creator value n` names `source`, executing
    `release w source` leaves `site` non-live (`live site = false`) on every
    reachable concrete world `w` (assuming absent sites are non-live). -/
theorem cyclic_in_body_release_sound
    (g : Graph) (w₀ : World) (site source : Nat) (creator n : Node)
    (value : Node → Claim) (w : World)
    (hoff : ¬ Steps g creator creator)
    (transfers : ∀ p q, TransferSound g site p q)
    (entry_sound : soundAt site w₀ (value g.entry))
    (fp : ∀ p q, q ∈ g.succ p → ∀ m, value q m → g.abstractOut p q (value p) m)
    (hreach : Reach g w₀ n w)
    (hclaim : offCycleFilteredClaim g creator value n source)
    (hwf : w.present site = false → w.live site = false) :
    (release w source).live site = false := by
  have hsound : soundAt site w (offCycleFilteredClaim g creator value n) :=
    (off_cycle_site_sound_in_cyclic_graph g w₀ site creator value hoff transfers entry_sound fp).2
      n w hreach
  cases hp : w.present site with
  | true =>
      have hval : w.value source = some site := hsound source hclaim hp
      simp [release, hval]
  | false =>
      simp [release, hwf hp]

/-- **In-body refused-test absent-edge consumer soundness on cyclic CFGs:**
    under the same cyclic fixed-point hypotheses, at any reachable program point
    `n` where `offCycleFilteredClaim g creator value n` names `source`, taking
    the absent/null edge (`w.value source = none`) guarantees `w.present site = false`,
    justifying `refused_test::settle_absent_edge` removing `site` on that edge. -/
theorem cyclic_in_body_absent_edge_sound
    (g : Graph) (w₀ : World) (site source : Nat) (creator n : Node)
    (value : Node → Claim) (w : World)
    (hoff : ¬ Steps g creator creator)
    (transfers : ∀ p q, TransferSound g site p q)
    (entry_sound : soundAt site w₀ (value g.entry))
    (fp : ∀ p q, q ∈ g.succ p → ∀ m, value q m → g.abstractOut p q (value p) m)
    (hreach : Reach g w₀ n w)
    (hclaim : offCycleFilteredClaim g creator value n source)
    (hnull : w.value source = none) :
    w.present site = false := by
  have hsound : soundAt site w (offCycleFilteredClaim g creator value n) :=
    (off_cycle_site_sound_in_cyclic_graph g w₀ site creator value hoff transfers entry_sound fp).2
      n w hreach
  exact null_guard_excludes_a_conditionally_named_site w site source (hsound source hclaim) hnull

/-! ## Exit custody & W4 summary soundness -/

/-- **Exit custody settlement preserves `ExitCustody.unknown` and non-`Safe`:**
    when `finish_release` settles a conditional release (all 7 premises pass and
    the sole diagnostic is `UnknownAlias`), the site disposition moves to
    `released`, `unmodeled` remains `true`, `observeExitCustody` stays `unknown`
    (never `discharged`), `certifies` stays `false`, and W4 summary publication
    is refused. -/
theorem cyclic_exit_custody_retains_unknown_and_settles_site
    (rc : ReleaseConsumer) (prior : SiteDisposition)
    (priorUnmodeled widened collectionBlocks : Bool)
    (hsettle : settles rc.gate = true)
    (hdiag : rc.soleUnknownAliasDiag = true) :
    finishReleaseDisposition rc prior = .released ∧
    finishReleaseUnmodeled rc priorUnmodeled = true ∧
    observeExitCustody
      ⟨finishReleaseUnmodeled rc priorUnmodeled, widened, collectionBlocks,
        finishReleaseDisposition rc prior⟩ = .unknown ∧
    certifies true true = false ∧
    w4SummaryAdmissible (certifies true true) false = false := by
  simp [finishReleaseDisposition, finishReleaseUnmodeled, observeExitCustody,
    certifies, w4SummaryAdmissible, hsettle, hdiag]

/-- Whenever an exit is unmodeled or any site is `mixed`, `observeExitCustody`
    returns `unknown` and can never report `discharged`. -/
theorem exit_custody_never_discharged_when_mixed_or_unmodeled
    (e : ExitState) (h : e.unmodeled = true ∨ e.siteDisp = .mixed) :
    observeExitCustody e = .unknown := by
  rcases h with hu | hm
  · simp [observeExitCustody, hu]
  · simp [observeExitCustody, hm]

/-- Retaining an `UnknownAlias` diagnostic always blocks W4 summary publication,
    even if a site's conditional release settled to `released`. -/
theorem unknown_alias_blocks_w4_summary (released : Bool) :
    w4SummaryAdmissible (certifies true released) false = false := rfl

/-! ## Fail-closed theorems when provenance or premises are unproved -/

/-- **Unproved provenance fails closed at `finish_release`:**
    if the provenance claim does not name `source` (`rc.gate.unnamed = true`,
    covering declined fixed-point iteration, on-cycle creators, and loop/branch
    overwrites), `finish_release` leaves the prior disposition unchanged. -/
theorem unproved_claim_refuses_release (rc : ReleaseConsumer) (prior : SiteDisposition)
    (hunnamed : rc.gate.unnamed = true) :
    finishReleaseDisposition rc prior = prior := by
  have href : settles rc.gate = false :=
    each_premise_alone_refuses .notNamedByFacts rc.gate hunnamed
  simp [finishReleaseDisposition, href]

/-- **Any of the seven site-premise blockers fails closed at `finish_release`.** -/
theorem any_site_premise_blocker_refuses_finish_release
    (rc : ReleaseConsumer) (prior : SiteDisposition) (p : SitePremise)
    (hblock : holds p rc.gate = true) :
    finishReleaseDisposition rc prior = prior := by
  have href : settles rc.gate = false := each_premise_alone_refuses p rc.gate hblock
  simp [finishReleaseDisposition, href]

/-- **Extra diagnostics fail closed at `finish_release`:**
    if any diagnostic other than the sole `UnknownAlias` is present
    (`soleUnknownAliasDiag = false`), `finish_release` leaves the prior
    disposition unchanged. -/
theorem extra_diagnostic_refuses_finish_release
    (rc : ReleaseConsumer) (prior : SiteDisposition)
    (hno : rc.soleUnknownAliasDiag = false) :
    finishReleaseDisposition rc prior = prior := by
  simp [finishReleaseDisposition, hno]

/-- **On-cycle creators fail closed at every consumer (in-body and exit):**
    if `Steps g creator creator`, then `offCycleFilteredClaim g creator value n`
    holds for NO name `source` at ANY node `n`, so neither the in-body release
    consumer nor the absent-edge consumer can fire. -/
theorem on_cycle_creator_refuses_all_consumers
    (g : Graph) (site : Nat) (creator n : Node) (value : Node → Claim)
    (hcyc : Steps g creator creator) (source : Nat) :
    ¬ offCycleFilteredClaim g creator value n source :=
  (on_cycle_site_filtered_vacuously_sound g site creator value hcyc n
    ⟨fun _ => false, fun _ => none, fun _ => false⟩).1 source

end QCore.JpcConsumptionExitCustody
