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

namespace QCore.PointerPlaceSummary

/-! Card **CROSS-MODULE-POINTER-USE-SUMMARY**:
Formal model of per-unit pointer-place use summaries (`UnitPointerPlaceSummary`)
exporting every `PlaceUseKind` (`Store`, `Read`, `Borrow`, `Release`, `Escape`)
with `GuardContext` (lock set or unguarded) and `ThreadContext` (`MainInit`,
`Worker`, `Unknown`), bound to a canonical digest checked by
`verifySummaryReplay`.

Every unreadable access class (`UnreadableMacro`, `InlineAsm`, `IndirectCall`,
`OpaquePointerArith`, `RecordCast`, `UnparsedBody`, `DigestMismatch`) marks the
summary fail-closed `Open`.

Proved properties:
1. Any open cause keeps the standing and unit summary `Open` (even after adding
   new uses or merging with a closed summary).
2. Replay digest mismatch refuses with `.refused .digestMismatch` and marks the
   summary `Open` containing `.digestMismatch`.
3. Exporting and merging never drop an observed use.
4. Exporting and merging never hide an open cause.
5. Merging units with differing target/config metadata marks the merged summary
   `Open` with `.digestMismatch` fail-closed. -/

/-- Classification of one pointer use on a shared place. -/
inductive PlaceUseKind where
  | store
  | read
  | borrow
  | release
  | escape
  deriving DecidableEq, Repr

/-- Proven lock/mutex guard context at a pointer use site. -/
inductive GuardContext where
  | unguarded
  | guarded (locks : List Nat)
  deriving DecidableEq, Repr

/-- Thread execution context at a pointer use site. -/
inductive ThreadContext where
  | mainInit
  | worker
  | unknown
  deriving DecidableEq, Repr

/-- Fail-closed cause marking a place or unit summary as `Open`. -/
inductive SummaryOpenCause where
  | unreadableMacro
  | inlineAsm
  | indirectCall
  | opaquePointerArith
  | recordCast
  | unparsedBody
  | digestMismatch
  deriving DecidableEq, Repr

/-- Whether a place or unit summary is `closed` or fail-closed `openWith`. -/
inductive SummaryStanding where
  | closed
  | openWith (causes : List SummaryOpenCause)
  deriving DecidableEq, Repr

/-- Construct a `SummaryStanding` from a list of open causes (`closed` iff empty). -/
def SummaryStanding.ofCauses : List SummaryOpenCause → SummaryStanding
  | [] => .closed
  | c :: cs => .openWith (c :: cs)

/-- Extract the list of open causes carried by a `SummaryStanding`. -/
def SummaryStanding.causes : SummaryStanding → List SummaryOpenCause
  | .closed => []
  | .openWith cs => cs

/-- Returns `true` iff a `SummaryStanding` is `openWith` with at least one cause. -/
def SummaryStanding.isOpen : SummaryStanding → Bool
  | .closed => false
  | .openWith cs => !cs.isEmpty

/-- Add one open cause to a standing, irreversibly marking it `openWith`. -/
def SummaryStanding.addCause (s : SummaryStanding) (c : SummaryOpenCause) : SummaryStanding :=
  .openWith (c :: s.causes)

/-- Monotonic join of two standings: `open` is strictly absorbing and all open
causes from both sides are retained. -/
def SummaryStanding.merge (a b : SummaryStanding) : SummaryStanding :=
  SummaryStanding.ofCauses (a.causes ++ b.causes)

/-- One observed pointer use site on a shared pointer place. -/
structure PlaceUseSite where
  placeId : Nat
  functionId : Nat
  line : Nat
  kind : PlaceUseKind
  guard : GuardContext
  thread : ThreadContext
  sourceDigest : Nat
  deriving DecidableEq, Repr

/-- Per-unit pointer-place use summary bound to a canonical digest. -/
structure UnitPointerPlaceSummary where
  unitId : Nat
  target : Nat
  config : Nat
  uses : List PlaceUseSite
  openCauses : List SummaryOpenCause
  summaryDigest : Nat
  deriving DecidableEq, Repr

/-- Effective standing of a unit summary. -/
def UnitPointerPlaceSummary.standing (s : UnitPointerPlaceSummary) : SummaryStanding :=
  SummaryStanding.ofCauses s.openCauses

/-- Returns `true` iff the unit summary is `Open`. -/
def UnitPointerPlaceSummary.isOpen (s : UnitPointerPlaceSummary) : Bool :=
  s.standing.isOpen

/-- Record a pointer use in a unit summary without clearing any open causes. -/
def recordUse (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (u : PlaceUseSite) : UnitPointerPlaceSummary :=
  let next := { s with uses := u :: s.uses }
  { next with summaryDigest := digestFn next }

/-- Record an open cause in a unit summary without dropping any recorded uses. -/
def recordOpenCause (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (c : SummaryOpenCause) : UnitPointerPlaceSummary :=
  let next := { s with openCauses := c :: s.openCauses }
  { next with summaryDigest := digestFn next }

/-- Export a canonically digested unit summary, preserving all uses and open
causes. -/
def exportSummary (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) : UnitPointerPlaceSummary :=
  { s with summaryDigest := digestFn s }

/-- Result of replaying a unit summary's digest. -/
inductive ReplayResult where
  | verified
  | refused (cause : SummaryOpenCause)
  deriving DecidableEq, Repr

/-- Replay verifier: accepts iff `s.summaryDigest` equals `digestFn s`,
otherwise refuses fail-closed with `.digestMismatch`. -/
def verifySummaryReplay (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) : ReplayResult :=
  if s.summaryDigest == digestFn s then
    .verified
  else
    .refused .digestMismatch

/-- Apply replay verification fail-closed: on mismatch, adds `.digestMismatch`
to `openCauses` without dropping any recorded uses. -/
def applyReplayCheck (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) : UnitPointerPlaceSummary :=
  match verifySummaryReplay digestFn s with
  | .verified => s
  | .refused cause => { s with openCauses := cause :: s.openCauses }

/-- Merge two unit summaries monotonically, preserving every use and every open
cause from both sides and marking `.digestMismatch` fail-closed if target or
configuration metadata disagrees. -/
def mergeUnitSummaries (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) : UnitPointerPlaceSummary :=
  let baseCauses := a.openCauses ++ b.openCauses
  let causes :=
    if a.target != b.target || a.config != b.config then
      SummaryOpenCause.digestMismatch :: baseCauses
    else
      baseCauses
  let next : UnitPointerPlaceSummary := {
    unitId := a.unitId
    target := a.target
    config := a.config
    uses := a.uses ++ b.uses
    openCauses := causes
    summaryDigest := 0
  }
  { next with summaryDigest := digestFn next }

/-! ## Helper Lemmas -/

private theorem ofCauses_isOpen_of_mem {cs : List SummaryOpenCause} {c : SummaryOpenCause}
    (hc : c ∈ cs) : (SummaryStanding.ofCauses cs).isOpen = true := by
  cases cs with
  | nil => cases hc
  | cons x xs => rfl

private theorem ofCauses_causes (cs : List SummaryOpenCause) :
    (SummaryStanding.ofCauses cs).causes = cs := by
  cases cs with
  | nil => rfl
  | cons x xs => rfl

private theorem exists_mem_of_isOpen {s : SummaryStanding} (hs : s.isOpen = true) :
    ∃ c, c ∈ s.causes := by
  cases s with
  | closed => simp [SummaryStanding.isOpen] at hs
  | openWith cs =>
    cases cs with
    | nil => simp [SummaryStanding.isOpen] at hs
    | cons x xs => exact ⟨x, by simp [SummaryStanding.causes]⟩

/-! ## Fail-Closed Open-Cause Theorems -/

theorem addCause_keeps_open (s : SummaryStanding) (c : SummaryOpenCause) :
    (s.addCause c).isOpen = true := by
  rfl

theorem addCause_preserves_existing_causes (s : SummaryStanding)
    (c existing : SummaryOpenCause) (h : existing ∈ s.causes) :
    existing ∈ (s.addCause c).causes := by
  exact List.mem_cons_of_mem c h

theorem merge_standing_open_left_stays_open (a b : SummaryStanding)
    (ha : a.isOpen = true) :
    (SummaryStanding.merge a b).isOpen = true := by
  rcases exists_mem_of_isOpen ha with ⟨c, hc⟩
  exact ofCauses_isOpen_of_mem (List.mem_append_left b.causes hc)

theorem merge_standing_open_right_stays_open (a b : SummaryStanding)
    (hb : b.isOpen = true) :
    (SummaryStanding.merge a b).isOpen = true := by
  rcases exists_mem_of_isOpen hb with ⟨c, hc⟩
  exact ofCauses_isOpen_of_mem (List.mem_append_right a.causes hc)

theorem merge_standing_preserves_cause_left (a b : SummaryStanding)
    (c : SummaryOpenCause) (hc : c ∈ a.causes) :
    c ∈ (SummaryStanding.merge a b).causes := by
  rw [SummaryStanding.merge, ofCauses_causes]
  exact List.mem_append_left b.causes hc

theorem merge_standing_preserves_cause_right (a b : SummaryStanding)
    (c : SummaryOpenCause) (hc : c ∈ b.causes) :
    c ∈ (SummaryStanding.merge a b).causes := by
  rw [SummaryStanding.merge, ofCauses_causes]
  exact List.mem_append_right a.causes hc

theorem any_open_cause_keeps_unit_open (s : UnitPointerPlaceSummary)
    (c : SummaryOpenCause) (hc : c ∈ s.openCauses) :
    s.isOpen = true := by
  exact ofCauses_isOpen_of_mem hc

theorem recordOpenCause_keeps_unit_open (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (c : SummaryOpenCause) :
    (recordOpenCause digestFn s c).isOpen = true := by
  exact ofCauses_isOpen_of_mem (c := c) (by simp [recordOpenCause])

theorem recordUse_never_closes_open_unit (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (u : PlaceUseSite) (hopen : s.isOpen = true) :
    (recordUse digestFn s u).isOpen = true := by
  simpa [recordUse, UnitPointerPlaceSummary.isOpen, UnitPointerPlaceSummary.standing] using hopen

/-! ## Replay Verification Theorems -/

theorem replay_mismatch_refuses (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (hmismatch : s.summaryDigest ≠ digestFn s) :
    verifySummaryReplay digestFn s = .refused .digestMismatch := by
  have hbeq : (s.summaryDigest == digestFn s) = false := beq_false_of_ne hmismatch
  simp [verifySummaryReplay, hbeq]

theorem replay_mismatch_marks_unit_open (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (hmismatch : s.summaryDigest ≠ digestFn s) :
    (applyReplayCheck digestFn s).isOpen = true ∧
      SummaryOpenCause.digestMismatch ∈ (applyReplayCheck digestFn s).openCauses := by
  have href := replay_mismatch_refuses digestFn s hmismatch
  constructor
  · rw [applyReplayCheck, href]
    exact ofCauses_isOpen_of_mem (c := .digestMismatch) (by simp)
  · rw [applyReplayCheck, href]
    simp

/-! ## Export and Merge Monotonicity Theorems -/

theorem export_preserves_all_uses (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (u : PlaceUseSite) (hu : u ∈ s.uses) :
    u ∈ (exportSummary digestFn s).uses := by
  simpa [exportSummary] using hu

theorem export_preserves_all_open_causes (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (c : SummaryOpenCause) (hc : c ∈ s.openCauses) :
    c ∈ (exportSummary digestFn s).openCauses := by
  simpa [exportSummary] using hc

theorem export_keeps_open (digestFn : UnitPointerPlaceSummary → Nat)
    (s : UnitPointerPlaceSummary) (hopen : s.isOpen = true) :
    (exportSummary digestFn s).isOpen = true := by
  simpa [exportSummary, UnitPointerPlaceSummary.isOpen, UnitPointerPlaceSummary.standing] using hopen

theorem merge_never_drops_use_left (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (u : PlaceUseSite) (hu : u ∈ a.uses) :
    u ∈ (mergeUnitSummaries digestFn a b).uses := by
  simp [mergeUnitSummaries, hu]

theorem merge_never_drops_use_right (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (u : PlaceUseSite) (hu : u ∈ b.uses) :
    u ∈ (mergeUnitSummaries digestFn a b).uses := by
  simp [mergeUnitSummaries, hu]

theorem merge_never_hides_open_cause_left (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (c : SummaryOpenCause) (hc : c ∈ a.openCauses) :
    c ∈ (mergeUnitSummaries digestFn a b).openCauses := by
  dsimp [mergeUnitSummaries]
  split
  · exact List.mem_cons_of_mem _ (List.mem_append_left b.openCauses hc)
  · exact List.mem_append_left b.openCauses hc

theorem merge_never_hides_open_cause_right (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (c : SummaryOpenCause) (hc : c ∈ b.openCauses) :
    c ∈ (mergeUnitSummaries digestFn a b).openCauses := by
  dsimp [mergeUnitSummaries]
  split
  · exact List.mem_cons_of_mem _ (List.mem_append_right a.openCauses hc)
  · exact List.mem_append_right a.openCauses hc

theorem merge_unit_open_left_stays_open (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (ha : a.isOpen = true) :
    (mergeUnitSummaries digestFn a b).isOpen = true := by
  rcases exists_mem_of_isOpen ha with ⟨c, hc⟩
  rw [UnitPointerPlaceSummary.standing, ofCauses_causes] at hc
  exact ofCauses_isOpen_of_mem (merge_never_hides_open_cause_left digestFn a b c hc)

theorem merge_unit_open_right_stays_open (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary) (hb : b.isOpen = true) :
    (mergeUnitSummaries digestFn a b).isOpen = true := by
  rcases exists_mem_of_isOpen hb with ⟨c, hc⟩
  rw [UnitPointerPlaceSummary.standing, ofCauses_causes] at hc
  exact ofCauses_isOpen_of_mem (merge_never_hides_open_cause_right digestFn a b c hc)

theorem merge_target_or_config_mismatch_opens (digestFn : UnitPointerPlaceSummary → Nat)
    (a b : UnitPointerPlaceSummary)
    (hdiff : a.target ≠ b.target ∨ a.config ≠ b.config) :
    (mergeUnitSummaries digestFn a b).isOpen = true ∧
      SummaryOpenCause.digestMismatch ∈ (mergeUnitSummaries digestFn a b).openCauses := by
  have hcond : (a.target != b.target || a.config != b.config) = true := by
    rcases hdiff with ht | hc
    · have h1 : (a.target != b.target) = true := bne_iff_ne.mpr ht
      simp [h1]
    · have h2 : (a.config != b.config) = true := bne_iff_ne.mpr hc
      simp [h2]
  have hmem : SummaryOpenCause.digestMismatch ∈ (mergeUnitSummaries digestFn a b).openCauses := by
    simp [mergeUnitSummaries, hcond]
  exact ⟨ofCauses_isOpen_of_mem hmem, hmem⟩

end QCore.PointerPlaceSummary
