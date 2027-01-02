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

import QCore.ArmObligations
import QCore.CrossUnitObligationCarry

/-! Card `ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS`:
Obligations do not cross a unit export (beyond the checked one-hop premise
boundary) or a spawned thread silently.

This module models and proves the fail-closed boundary laws for both halves of
the follow-up:

1. **Spawned-thread boundary** (`crates/qcore-c-gateway/src/arm_obligations.rs`):
   unit frames live in thread-local storage (`FRAMES`). A spawned worker thread
   (`std::thread::scope`) begins with no open frame (`workerInitialFrame = none`).
   Any admission carrying an obligation asked on a worker thread is refused
   (`none`) rather than silently dropping its obligation, while obligation-free
   admissions continue to succeed and the parent thread's frame is never
   weakened or cleared by spawning workers.
2. **Unit-grain and declaration-grain attribution & open-obligation closure**:
   a frame entry attributed to `.unit` reaches every row of the unit; an entry
   attributed to `.declaration d` reaches every row whose derivation reaches `d`.
   Any open obligation reaching a row joins its verdict with `Unknown`, keeping
   it out of `Safe` (and never publishing `Pending`).
3. **Cross-unit export and import boundary** (`cross_unit_carry.rs`,
   `legacy_cross_unit.rs`):
   a home unit with an imported dependency (multi-hop), an open obligation, a
   diagnostic, or a non-`Safe` row never crosses (`crossUnitExport = none` and
   `crossUnitImportCheck = false`). An accepted one-hop import preserves every
   replayed premise in the caller's declaration-attributed frame and therefore
   in every reaching caller row. -/
namespace QCore.ArmObligationsCrossUnitAndThreads

open QCore.ArmObligations
open QCore.CrossUnitObligationCarry

/-! ## 1. Spawned-thread frame boundary -/

/-- A spawned worker thread starts with no open unit frame (thread-local
`FRAMES` is empty on a newly spawned thread). -/
def workerInitialFrame : Option Carried := none

/-- Execution state of a parent thread with an open frame and a spawned worker
thread consulting an admission `a`. The worker runs against `workerInitialFrame`
and returns its optional lowering; the parent's frame is untouched. -/
def spawnWorkerConsult {L : Type} (parentFrame : Carried) (a : Admission L) :
    Option L × Carried :=
  match carry workerInitialFrame a with
  | some (lowering, _) => (some lowering, parentFrame)
  | none => (none, parentFrame)

/-- Any obligation-bearing admission asked on a spawned thread is refused
fail-closed: it never yields a lowering without carrying its obligations. -/
theorem spawned_thread_refuses_obligation_bearing_admission {L : Type}
    (a : Admission L) (h : a.obligations ≠ []) :
    carry workerInitialFrame a = none := by
  exact an_uncarriable_obligation_is_refused a h

/-- An obligation-free admission still succeeds on a spawned thread without
opening a frame. -/
theorem spawned_thread_allows_obligation_free_admission {L : Type}
    (a : Admission L) (h : a.obligations = []) :
    carry workerInitialFrame a = some (a.lowering, none) := by
  exact an_admission_without_obligations_is_its_lowering none a h

/-- If a spawned worker obtains a lowering from `carry`, the admission had zero
obligations: no obligation is ever silently dropped across a thread boundary. -/
theorem spawned_thread_admission_implies_no_obligations {L : Type}
    (a : Admission L) (l : L) (after : Option Carried)
    (hc : carry workerInitialFrame a = some (l, after)) :
    a.obligations = [] := by
  by_cases h : a.obligations = []
  · exact h
  · rw [spawned_thread_refuses_obligation_bearing_admission a h] at hc
    cases hc

/-- Spawning a worker thread preserves every obligation already carried in the
parent thread's frame. -/
theorem parent_frame_preserved_across_worker_spawn {L : Type}
    (parentFrame : Carried) (a : Admission L) :
    (spawnWorkerConsult parentFrame a).2 = parentFrame := by
  unfold spawnWorkerConsult
  cases carry workerInitialFrame a <;> rfl

/-- When a worker consults an obligation-bearing admission, the worker receives
`none` and the parent's frame is unchanged. -/
theorem spawnWorkerConsult_refuses_obligation {L : Type}
    (parentFrame : Carried) (a : Admission L) (h : a.obligations ≠ []) :
    spawnWorkerConsult parentFrame a = (none, parentFrame) := by
  simp [spawnWorkerConsult, spawned_thread_refuses_obligation_bearing_admission a h]

/-! ## 2. Attribution grain and open-obligation fail-closed closure -/

/-- Any obligation attributed at unit grain reaches every row, regardless of
which declarations the row reaches. -/
theorem unit_grain_reaches_every_row (f : FrameCarriage) (c : Carried)
    (hf : (Anchor.unit, c) ∈ f) (reach : String → Bool)
    (o : Obligation) (ho : o ∈ c) :
    o ∈ rowGrain f reach := by
  exact mem_rowGrain.mpr ⟨(.unit, c), hf, rfl, ho⟩

/-- Any obligation attributed to a declaration reaches every row whose derivation
reaches that declaration. -/
theorem declaration_grain_reaches_reaching_rows (f : FrameCarriage) (d : String)
    (c : Carried) (hf : (Anchor.declaration d, c) ∈ f) (reach : String → Bool)
    (hr : reach d = true) (o : Obligation) (ho : o ∈ c) :
    o ∈ rowGrain f reach := by
  exact mem_rowGrain.mpr ⟨(.declaration d, c), hf, hr, ho⟩

/-- Helper: membership of an open obligation implies `hasOpen = true`. -/
theorem hasOpen_of_mem_open {c : Carried} {k : String} (h : Obligation.open k ∈ c) :
    hasOpen c = true := by
  simp only [hasOpen, List.any_eq_true]
  exact ⟨.open k, h, rfl⟩

/-- A unit-grain open obligation keeps every row of the unit out of `Safe`. -/
theorem unit_grain_open_obligation_never_safe (f : FrameCarriage) (c : Carried)
    (hf : (Anchor.unit, c) ∈ f) (k : String) (hk : Obligation.open k ∈ c)
    (reach : String → Bool) (r : Row) :
    (apply (rowGrain f reach) r).verdict ≠ .safe := by
  have hmem : Obligation.open k ∈ rowGrain f reach :=
    unit_grain_reaches_every_row f c hf reach (.open k) hk
  exact an_open_obligation_is_never_safe (rowGrain f reach) r (hasOpen_of_mem_open hmem)

/-- A declaration-grain open obligation keeps every reaching row out of `Safe`. -/
theorem declaration_grain_open_obligation_never_safe (f : FrameCarriage) (d : String)
    (c : Carried) (hf : (Anchor.declaration d, c) ∈ f) (k : String)
    (hk : Obligation.open k ∈ c) (reach : String → Bool) (hr : reach d = true) (r : Row) :
    (apply (rowGrain f reach) r).verdict ≠ .safe := by
  have hmem : Obligation.open k ∈ rowGrain f reach :=
    declaration_grain_reaches_reaching_rows f d c hf reach hr (.open k) hk
  exact an_open_obligation_is_never_safe (rowGrain f reach) r (hasOpen_of_mem_open hmem)

/-- Open obligations publish as `Unknown` (or `Unsafe` if already `Unsafe`),
never `Pending` and never `Safe`. -/
theorem open_obligation_never_pending_or_safe (carried : Carried) (r : Row)
    (h : hasOpen carried = true) :
    (apply carried r).verdict = .unknown ∨ (apply carried r).verdict = .«unsafe» := by
  simp only [apply, h, ite_true]
  cases r.verdict <;> simp [Verdict.join]

/-! ## 3. Cross-unit export and one-hop import boundary -/

/-- A candidate cross-unit home: its home row plus whether the home unit's own
environment depends on another imported summary or import obligation
(`legacy_cross_unit.rs` one-hop check). -/
structure CrossUnitHome where
  row : HomeRow
  hasImportedDependency : Bool

/-- Cross-unit export with the one-hop guard: multi-hop homes, non-`Safe`
homes, homes with diagnostics, and homes carrying an open obligation are all
refused (`none`). -/
def crossUnitExport (h : CrossUnitHome) : Option (List String) :=
  if h.hasImportedDependency then none else exportOf h.row

/-- Certificate check of a cross-unit import against its replayed home,
enforcing the one-hop guard in addition to link identity, home identity,
home safety/cleanliness, absence of open obligations, and exact slot equality. -/
def crossUnitImportCheck (i : Import) (replayed : CrossUnitHome) : Bool :=
  !replayed.hasImportedDependency && check i replayed.row

/-- Multi-hop homes are refused at export (fail-closed). -/
theorem multi_hop_home_is_refused (h : CrossUnitHome)
    (hm : h.hasImportedDependency = true) :
    crossUnitExport h = none := by
  simp [crossUnitExport, hm]

/-- Homes carrying an open obligation are refused at export (fail-closed). -/
theorem open_obligation_home_is_refused (h : CrossUnitHome)
    (ho : hasOpen h.row.carried = true) :
    crossUnitExport h = none := by
  unfold crossUnitExport
  cases h.hasImportedDependency
  · exact an_open_obligation_never_crosses h.row ho
  · rfl

/-- Non-`Safe` or diagnostic-bearing homes are refused at export (fail-closed). -/
theorem non_safe_or_unclean_home_is_refused (h : CrossUnitHome)
    (hb : h.row.safe = false ∨ h.row.clean = false) :
    crossUnitExport h = none := by
  unfold crossUnitExport
  cases h.hasImportedDependency
  · exact an_unsafe_or_unclean_home_never_crosses h.row hb
  · rfl

/-- Any home that crosses `crossUnitExport` is one-hop, `Safe`, clean, carries
no open obligation, and exports every one of its named premises. -/
theorem exported_home_is_one_hop_safe_clean_closed_and_complete (h : CrossUnitHome)
    (ps : List String) (he : crossUnitExport h = some ps) :
    h.hasImportedDependency = false ∧
      h.row.safe = true ∧
      h.row.clean = true ∧
      hasOpen h.row.carried = false ∧
      ∀ n, Obligation.premise n ∈ h.row.carried → n ∈ ps := by
  unfold crossUnitExport at he
  cases hd : h.hasImportedDependency with
  | true =>
    simp [hd] at he
  | false =>
    simp [hd] at he
    have hexp := he
    unfold exportOf at he
    cases hs : h.row.safe with
    | false => simp [hs] at he
    | true =>
      cases hc : h.row.clean with
      | false => simp [hs, hc] at he
      | true =>
        cases ho : hasOpen h.row.carried with
        | true => simp [hs, hc, ho] at he
        | false =>
          refine ⟨rfl, rfl, rfl, rfl, ?_⟩
          intro n hn
          exact every_premise_crosses h.row ps hexp n hn

/-- Multi-hop homes are refused by the certificate import check. -/
theorem multi_hop_import_check_refused (i : Import) (replayed : CrossUnitHome)
    (hm : replayed.hasImportedDependency = true) :
    crossUnitImportCheck i replayed = false := by
  simp [crossUnitImportCheck, hm]

/-- A tampered, dropped, or augmented obligation slot is refused by the
certificate import check. -/
theorem tampered_slot_import_check_refused (i : Import) (replayed : CrossUnitHome)
    (ps : List String) (he : exportOf replayed.row = some ps) (hne : i.slot ≠ ps) :
    crossUnitImportCheck i replayed = false := by
  simp [crossUnitImportCheck, a_mismatched_slot_is_refused i replayed.row ps he hne]

/-- An accepted cross-unit import guarantees the home is one-hop and carries
every replayed premise into every caller row that reaches the imported name. -/
theorem accepted_cross_unit_import_carries_every_premise (i : Import)
    (replayed : CrossUnitHome) (name : String)
    (hcheck : crossUnitImportCheck i replayed = true)
    (f : FrameCarriage) (hf : frameEntry name i.slot ∈ f)
    (reach : String → Bool) (hr : reach name = true)
    (n : String) (hn : Obligation.premise n ∈ replayed.row.carried) :
    replayed.hasImportedDependency = false ∧
      Obligation.premise n ∈ rowGrain f reach := by
  unfold crossUnitImportCheck at hcheck
  cases hd : replayed.hasImportedDependency with
  | true => simp [hd] at hcheck
  | false =>
    simp [hd] at hcheck
    exact ⟨rfl, a_carried_obligation_is_never_dropped i replayed.row name hcheck f hf reach hr n hn⟩

/-! ## 4. Concrete conformance witness -/

/-- Concrete decidable witness exercising:
- spawned-thread refusal on an obligation-bearing admission and acceptance on
  an obligation-free admission;
- parent frame preservation across worker spawn;
- unit-grain and declaration-grain open obligations keeping rows out of `Safe`;
- one-hop cross-unit export/check acceptance, open-obligation export refusal,
  tampered-slot refusal, and multi-hop refusal. -/
def concreteWitness : Bool :=
  let admPremise : Admission Nat := ⟨7, [.premise "asserted_allocation"]⟩
  let admOpen : Admission Nat := ⟨7, [.open "unproved_bound"]⟩
  let admEmpty : Admission Nat := ⟨7, []⟩
  let parent : Carried := [.premise "outer"]
  let workerRefusesPremise := (spawnWorkerConsult parent admPremise) == (none, parent)
  let workerRefusesOpen := (spawnWorkerConsult parent admOpen) == (none, parent)
  let workerAllowsEmpty := (spawnWorkerConsult parent admEmpty) == (some 7, parent)
  let frame : FrameCarriage :=
    [(.declaration "callee_open", [.open "unproved_bound"]),
     (.declaration "callee_prem", [.premise "p"])]
  let reachOpen : String → Bool := fun s => s == "callee_open"
  let reachPrem : String → Bool := fun s => s == "callee_prem"
  let openRow := apply (rowGrain frame reachOpen) ⟨.safe, []⟩
  let premRow := apply (rowGrain frame reachPrem) ⟨.safe, []⟩
  let openRowNotSafe := openRow.verdict == .unknown
  let premRowStaysSafe := premRow.verdict == .safe
  let oneHopHome : CrossUnitHome :=
    ⟨⟨true, true, [.premise "asserted_allocation"]⟩, false⟩
  let openHome : CrossUnitHome :=
    ⟨⟨true, true, [.open "unproved_bound"]⟩, false⟩
  let multiHopHome : CrossUnitHome :=
    ⟨⟨true, true, [.premise "asserted_allocation"]⟩, true⟩
  let exportOneHop := crossUnitExport oneHopHome == some ["asserted_allocation"]
  let refuseOpenHome := crossUnitExport openHome == none
  let refuseMultiHop := crossUnitExport multiHopHome == none
  let checkValid := crossUnitImportCheck ⟨true, true, ["asserted_allocation"]⟩ oneHopHome
  let checkTampered := !(crossUnitImportCheck ⟨true, true, []⟩ oneHopHome)
  let checkMultiHop := !(crossUnitImportCheck ⟨true, true, ["asserted_allocation"]⟩ multiHopHome)
  workerRefusesPremise && workerRefusesOpen && workerAllowsEmpty &&
    openRowNotSafe && premRowStaysSafe &&
    exportOneHop && refuseOpenHome && refuseMultiHop &&
    checkValid && checkTampered && checkMultiHop

theorem concrete_arm_obligations_cross_unit_and_threads_witness :
    concreteWitness = true := by
  decide

end QCore.ArmObligationsCrossUnitAndThreads
