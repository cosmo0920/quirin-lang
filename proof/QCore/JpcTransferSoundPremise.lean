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
import QCore.JoinedProvenanceCallFrames

/-! Direct discharge of the `TransferSound` premise of
`QCore.JoinedProvenanceCycles.fixed_point_is_sound` (card
`JPC-TRANSFERSOUND-UNNAMED-PREMISE`).

`QCore.JoinedProvenanceCycles.fixed_point_is_sound` proves soundness of the
greatest fixed point on cyclic CFGs under the hypothesis
`transfers : ∀ p n, TransferSound g site p n`. This module models the concrete
transfer rules of `legacy_joined_provenance.rs` — acquire, alias, clear,
release, framed call, bounded unknown refusal, unmodeled fail-closed refusal,
and null/invalid branch exclusion — proves `TransferSound` directly for each
rule and for any CFG assembled from them, and composes the result with
`fixed_point_is_sound`.

It also proves the fail-closed necessity theorem: treating an unmodeled
instruction that may overwrite a claimed name as a no-op violates
`TransferSound`. -/
namespace QCore.JpcTransferSoundPremise

open QCore.CGatewayRefinements
open QCore.JoinedProvenanceCycles
open QCore.JoinedProvenanceCallFrames

/-- Concrete instruction kinds modeled by the joined-provenance pre-pass. -/
inductive Instr where
  /-- Fresh acquisition of `site` into `destination`. -/
  | acquire (site destination : Nat)
  /-- Pointer copy `destination = source`. -/
  | alias (destination source : Nat)
  /-- Rebinding `destination` to null / an untracked value. -/
  | clear (destination : Nat)
  /-- Declared release of `source` (mutates `live` only). -/
  | release (source : Nat)
  /-- Contracted call or indirect write framed by `F` with concrete effect `e`. -/
  | framedCall (F : Nat → Prop) (e : World → World)
  /-- Refused/unknown statement with positive spared-name set `spared`. -/
  | unknownBounded (spared : Nat → Prop) (e : World → World)
  /-- Unmodeled / unbounded-write instruction: fail-closed clears all claims. -/
  | unmodeled (e : World → World)
  /-- Custody- and binding-neutral step. -/
  | noop

/-- Per-edge refinement applied after the node's instruction transfer. -/
inductive EdgeKind where
  /-- Ordinary control-flow edge. -/
  | normal
  /-- Null or invalid branch edge on `source`: excludes any site named by `source`. -/
  | nullBranch (source : Nat)
  /-- Explicit fail-closed decline on this edge. -/
  | decline

/-- Concrete world transition for one instruction. -/
def concreteStep : Instr → World → World
  | .acquire s dst, w => acquire w s dst
  | .alias dst src, w => assignValue w dst (w.value src)
  | .clear dst, w => assignValue w dst none
  | .release src, w => release w src
  | .framedCall _ e, w => e w
  | .unknownBounded _ e, w => e w
  | .unmodeled e, w => e w
  | .noop, w => w

/-- Abstract claim transfer for one instruction with respect to `site`. -/
def abstractStep (site : Nat) : Instr → Claim → Claim
  | .acquire s dst, c =>
      if s = site then
        fun n => n = dst
      else
        fun n => c n ∧ n ≠ dst
  | .alias dst src, c =>
      fun n => (c n ∧ n ≠ dst) ∨ (n = dst ∧ c src)
  | .clear dst, c =>
      fun n => c n ∧ n ≠ dst
  | .release _, c => c
  | .framedCall F _, c => callOut F c
  | .unknownBounded spared _, c => fun n => c n ∧ spared n
  | .unmodeled _, _ => fun _ => False
  | .noop, c => c

/-- Per-edge abstract refinement applied after `abstractStep`. -/
def edgeRefine : EdgeKind → Claim → Claim
  | .normal, c => c
  | .nullBranch source, c => fun n => c n ∧ ¬ c source
  | .decline, _ => fun _ => False

/-- Combined edge abstract transfer. -/
def abstractEdge (site : Nat) (instr : Instr) (edge : EdgeKind) (c : Claim) : Claim :=
  edgeRefine edge (abstractStep site instr c)

/-- Side conditions required for an instruction to respect `site`.
Acquire, alias, clear, release, unmodeled (fail-closed), and noop need no
extra premise; framed calls and bounded unknowns require their frame/spared
set to be respected and not to create `site`. -/
def InstrWellFormed (site : Nat) : Instr → Prop
  | .acquire _ _ => True
  | .alias _ _ => True
  | .clear _ => True
  | .release _ => True
  | .framedCall F e => FrameRespecting F e ∧ PreservesAbsence site e
  | .unknownBounded spared e => FrameRespecting spared e ∧ PreservesAbsence site e
  | .unmodeled _ => True
  | .noop => True

/-! ### Per-rule soundness theorems -/

theorem acquire_same_site_sound (site dst : Nat) (w : World) (c : Claim) :
    soundAt site (acquire w site dst) (abstractStep site (.acquire site dst) c) := by
  intro n hn _
  simp only [abstractStep, ↓reduceIte] at hn
  rw [hn]
  exact (acquisition_establishes_its_own_conditional_name w site dst).2

theorem acquire_other_site_sound (site s dst : Nat) (hne : s ≠ site)
    (w : World) (c : Claim) (hs : soundAt site w c) :
    soundAt site (acquire w s dst) (abstractStep site (.acquire s dst) c) := by
  intro n hn hp
  simp only [abstractStep, hne, ↓reduceIte] at hn
  obtain ⟨hc, hndst⟩ := hn
  have hp' : w.present site = true := by
    have hsite : site ≠ s := Ne.symm hne
    simpa [acquire, hsite] using hp
  simpa [acquire, hndst] using hs n hc hp'

theorem alias_transfer_sound (site dst src : Nat) (w : World) (c : Claim)
    (hs : soundAt site w c) :
    soundAt site (assignValue w dst (w.value src)) (abstractStep site (.alias dst src) c) := by
  intro n hn hp
  cases hn with
  | inl h =>
      exact assignment_preserves_other_conditional_names w site n dst (w.value src) h.2 (hs n h.1) hp
  | inr h =>
      obtain ⟨hndst, hsrc⟩ := h
      rw [hndst]
      exact copying_a_conditional_name_establishes_the_destination w site src dst (hs src hsrc) hp

theorem clear_transfer_sound (site dst : Nat) (w : World) (c : Claim)
    (hs : soundAt site w c) :
    soundAt site (assignValue w dst none) (abstractStep site (.clear dst) c) := by
  intro n hn hp
  exact assignment_preserves_other_conditional_names w site n dst none hn.2 (hs n hn.1) hp

theorem release_transfer_sound (site src : Nat) (w : World) (c : Claim)
    (hs : soundAt site w c) :
    soundAt site (release w src) (abstractStep site (.release src) c) := by
  intro n hn hp
  exact hs n hn hp

theorem framed_call_transfer_sound (site : Nat) (F : Nat → Prop) (e : World → World)
    (hframe : FrameRespecting F e) (habs : PreservesAbsence site e)
    (w : World) (c : Claim) (hs : soundAt site w c) :
    soundAt site (e w) (abstractStep site (.framedCall F e) c) :=
  call_preserves_sound_claims site F e hframe habs w c hs

theorem unknown_bounded_transfer_sound (site : Nat) (spared : Nat → Prop) (e : World → World)
    (hframe : FrameRespecting spared e) (habs : PreservesAbsence site e)
    (w : World) (c : Claim) (hs : soundAt site w c) :
    soundAt site (e w) (abstractStep site (.unknownBounded spared e) c) :=
  call_preserves_sound_claims site spared e hframe habs w c hs

theorem unmodeled_refusal_transfer_sound (site : Nat) (e : World → World)
    (w : World) (c : Claim) :
    soundAt site (e w) (abstractStep site (.unmodeled e) c) :=
  claiming_nothing_is_sound site (e w)

theorem noop_transfer_sound (site : Nat) (w : World) (c : Claim)
    (hs : soundAt site w c) :
    soundAt site w (abstractStep site .noop c) := hs

/-- Unified instruction soundness across all eight concrete transfer rules. -/
theorem instr_step_transfer_sound (site : Nat) (instr : Instr)
    (hwf : InstrWellFormed site instr) (w : World) (c : Claim)
    (hs : soundAt site w c) :
    soundAt site (concreteStep instr w) (abstractStep site instr c) := by
  cases instr with
  | acquire s dst =>
      by_cases heq : s = site
      · subst heq
        exact acquire_same_site_sound s dst w c
      · exact acquire_other_site_sound site s dst heq w c hs
  | alias dst src =>
      exact alias_transfer_sound site dst src w c hs
  | clear dst =>
      exact clear_transfer_sound site dst w c hs
  | release src =>
      exact release_transfer_sound site src w c hs
  | framedCall F e =>
      exact framed_call_transfer_sound site F e hwf.1 hwf.2 w c hs
  | unknownBounded spared e =>
      exact unknown_bounded_transfer_sound site spared e hwf.1 hwf.2 w c hs
  | unmodeled e =>
      exact unmodeled_refusal_transfer_sound site e w c
  | noop =>
      exact noop_transfer_sound site w c hs

/-- Edge refinement only ever weakens a claim, so it always preserves soundness. -/
theorem edge_refine_preserves_soundness (site : Nat) (edge : EdgeKind)
    (w : World) (c : Claim) (hs : soundAt site w c) :
    soundAt site w (edgeRefine edge c) := by
  cases edge with
  | normal => exact hs
  | nullBranch source =>
      exact weakening_stays_sound site w c (fun n => c n ∧ ¬ c source) (fun _ h => h.1) hs
  | decline =>
      exact claiming_nothing_is_sound site w

/-- On a null/invalid branch edge (`w.value source = none`), any site whose
sound claim contains `source` is guaranteed absent, justifying removing it
from the presence set at downstream joins. -/
theorem null_branch_excludes_site (site source : Nat) (w : World) (c : Claim)
    (hs : soundAt site w c) (hsrc : c source) (hnull : w.value source = none) :
    w.present site = false :=
  null_guard_excludes_a_conditionally_named_site w site source (hs source hsrc) hnull

/-- Join/meet of two incoming claims: intersecting two sound claims stays sound. -/
theorem join_claims_sound (site : Nat) (w : World) (c₁ c₂ : Claim)
    (h₁ : soundAt site w c₁) (_h₂ : soundAt site w c₂) :
    soundAt site w (fun n => c₁ n ∧ c₂ n) :=
  weakening_stays_sound site w c₁ (fun n => c₁ n ∧ c₂ n) (fun _ h => h.1) h₁

/-- When an incoming branch establishes `w.present site = false`, any claim is
vacuously sound on that branch, so absence is neutral at a join. -/
theorem absent_branch_is_sound_for_any_claim (site : Nat) (w : World) (c : Claim)
    (habs : w.present site = false) :
    soundAt site w c := by
  intro n _ hp
  rw [habs] at hp
  cases hp

/-! ### Direct discharge of `JoinedProvenanceCycles.TransferSound` -/

/-- A concrete CFG assembled from per-node instructions and per-edge refinements. -/
def mkGraph (succ : Node → List Node) (entry : Node)
    (instrAt : Node → Instr) (edgeAt : Node → Node → EdgeKind) (site : Nat) : Graph where
  succ := succ
  entry := entry
  transfer := fun p w => concreteStep (instrAt p) w
  abstractOut := fun p n c => abstractEdge site (instrAt p) (edgeAt p n) c

/-- **Direct discharge of `TransferSound`.** Every edge of `mkGraph` satisfies
`QCore.JoinedProvenanceCycles.TransferSound` whenever the source node's
instruction satisfies `InstrWellFormed`. -/
theorem concrete_edge_is_transfer_sound
    (succ : Node → List Node) (entry : Node)
    (instrAt : Node → Instr) (edgeAt : Node → Node → EdgeKind)
    (site : Nat) (p n : Node)
    (hwf : InstrWellFormed site (instrAt p)) :
    TransferSound (mkGraph succ entry instrAt edgeAt site) site p n := by
  intro w c hs
  exact edge_refine_preserves_soundness site (edgeAt p n)
    (concreteStep (instrAt p) w) (abstractStep site (instrAt p) c)
    (instr_step_transfer_sound site (instrAt p) hwf w c hs)

/-- **End-to-end cyclic fixed-point soundness with `TransferSound` discharged.**
Plugs `concrete_edge_is_transfer_sound` directly into
`QCore.JoinedProvenanceCycles.fixed_point_is_sound`, eliminating the unnamed
`TransferSound` premise for any CFG whose nodes satisfy `InstrWellFormed`. -/
theorem concrete_graph_fixed_point_is_sound
    (succ : Node → List Node) (entry : Node)
    (instrAt : Node → Instr) (edgeAt : Node → Node → EdgeKind)
    (w₀ : World) (site : Nat) (value : Node → Claim)
    (wf : ∀ p, InstrWellFormed site (instrAt p))
    (entry_sound : soundAt site w₀ (value entry))
    (fp : ∀ p n, n ∈ succ p → ∀ m, value n m →
      abstractEdge site (instrAt p) (edgeAt p n) (value p) m) :
    ∀ n w, Reach (mkGraph succ entry instrAt edgeAt site) w₀ n w →
      soundAt site w (value n) :=
  fixed_point_is_sound
    (mkGraph succ entry instrAt edgeAt site)
    w₀ site value
    (fun p n => concrete_edge_is_transfer_sound succ entry instrAt edgeAt site p n (wf p))
    entry_sound
    fp

/-! ### Fail-closed necessity for unmodeled instructions -/

/-- Treating an unmodeled instruction (e.g., an unmodeled callback or fallback
write that rebinds `name` to `other ≠ site`) as a no-op violates
`TransferSound`. This is why unmodeled / fallback-bearing instructions must
fail closed rather than falling through to a wildcard no-op arm. -/
theorem unmodeled_noop_violates_transfer_sound
    (site name other : Nat) (hne : other ≠ site) :
    let e : World → World := fun w => assignValue w name (some other)
    let g : Graph :=
      { succ := fun _ => [0]
        entry := 0
        transfer := fun _ w => e w
        abstractOut := fun _ _ c => c }
    ¬ TransferSound g site 0 0 := by
  intro e g hts
  let w : World :=
    { present := fun _ => true
      value := fun _ => some site
      live := fun _ => true }
  let c : Claim := fun m => m = name
  have hsound : soundAt site w c := by
    intro m _ _
    rfl
  have hafter := hts w c hsound name rfl rfl
  simp only [g, e, assignValue, ↓reduceIte] at hafter
  injection hafter with hEq
  exact hne hEq

end QCore.JpcTransferSoundPremise
