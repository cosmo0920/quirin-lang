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

import QCore.SlotMove
import QCore.ReallocCoActual

/-!
# In-out reallocated buffer slots (card R134-5, gateway rule 117)

The abstract rule implemented by `crates/qcore-c-gateway/src/inout_realloc_slot.rs`
(`classify_formal`, `decide_exit`, `decide_publication`, `MENTION_VECTORS`,
`EXIT_VECTORS`, `PUBLICATION_VECTORS`) and its route-G adapter
`legacy_inout_realloc_slot.rs`.

## The model

* `classifyFormal` qualifies a pointer formal `p` only when the body contains
  at least one `directRealloc` (`*p = f(*p, ...)`) or `readRealloc`
  (`tmp = f(*p, ...)`) with `Reallocated` `f` and zero `other` mentions.
* `decideExit` discharges the slot's exit obligation only when the synthetic
  slot local holds exactly one live non-null identity held nowhere else. A
  `nullOrEmpty` exit never discharges (leaving any live entry identity `s0` as
  a leak); anything else refuses fail-closed.
* `decidePublication` publishes `resource_slot_moved(slot, nonnull)` (rule 12x)
  only for a validated non-recursive body; a leaky (`Unsafe`), refused
  (`Unknown`), or recursive body publishes nothing.
* The operational slot-transfer model (`ReallocOutcome`, `tempGuardedStep`,
  `directOverwriteStep`) proves:
  - direct overwrite `*p = f(*p, ...)` with a nullable `Reallocated` callee
    leaks `s0` on the failure arm (`direct_nullable_realloc_failure_leaks`);
  - temp-guarded reallocation (`tmp = f(*p, ...); if (!tmp) return -1; *p = tmp;`)
    discharges the slot's single live obligation on both arms and agrees with
    `QCore.SlotMove.step` (`temp_guarded_realloc_preserves_obligation`,
    `temp_guarded_agrees_with_slot_move`);
  - non-nullable direct reallocation discharges the slot's single live
    obligation unconditionally (`nonnull_direct_realloc_preserves_obligation`).
* Shared vector theorems (`mention_vectors_hold`, `exit_vectors_hold`,
  `publication_vectors_hold`) pin the Rust/Lean correspondence.
-/

namespace QCore.InOutReallocSlot

open QCore.SlotMove

inductive SlotMention where
  | directRealloc (nullable : Bool)
  | readRealloc (nullable : Bool)
  | slotStore
  | slotRead
  | other
  deriving DecidableEq, Repr

/-- Maximum reallocating calls on one in-out slot formal (`MAX_SLOT_REALLOCS`). -/
def maxSlotReallocs : Nat := 8

/-- `inout_realloc_slot::classify_formal`. -/
def classifyFormalLoop (count : Nat) : List SlotMention → Bool
  | [] => count > 0
  | .directRealloc _ :: rest =>
      if count + 1 > maxSlotReallocs then false else classifyFormalLoop (count + 1) rest
  | .readRealloc _ :: rest =>
      if count + 1 > maxSlotReallocs then false else classifyFormalLoop (count + 1) rest
  | .slotStore :: rest => classifyFormalLoop count rest
  | .slotRead :: rest => classifyFormalLoop count rest
  | .other :: _ => false

def classifyFormal (ms : List SlotMention) : Bool :=
  classifyFormalLoop 0 ms

def isReallocMention : SlotMention → Bool
  | .directRealloc _ => true
  | .readRealloc _ => true
  | _ => false

def reallocCount : List SlotMention → Nat
  | [] => 0
  | m :: rest => (if isReallocMention m then 1 else 0) + reallocCount rest

private theorem classifyFormalLoop_iff (count : Nat) (ms : List SlotMention)
    (hle : count ≤ maxSlotReallocs) :
    classifyFormalLoop count ms = true ↔
      (count + reallocCount ms > 0 ∧ count + reallocCount ms ≤ maxSlotReallocs) ∧ (.other ∉ ms) := by
  induction ms generalizing count with
  | nil =>
      simp only [classifyFormalLoop, reallocCount, Nat.add_zero, List.not_mem_nil,
        not_false_eq_true, and_true, decide_eq_true_eq]
      exact ⟨fun h => ⟨h, hle⟩, fun h => h.1⟩
  | cons m rest ih =>
      cases m with
      | directRealloc n =>
          simp only [classifyFormalLoop, reallocCount, isReallocMention, ↓reduceIte,
            List.mem_cons, not_or]
          by_cases hgt : count + 1 > maxSlotReallocs
          · simp only [hgt, ↓reduceIte, Bool.false_eq_true, false_iff, not_and]
            intro ⟨_, hbound⟩
            omega
          · have hle' : count + 1 ≤ maxSlotReallocs := by omega
            simp only [hgt, ↓reduceIte, ih (count + 1) hle']
            constructor
            · intro ⟨⟨hp, hb⟩, hnot⟩
              exact ⟨⟨by omega, by omega⟩, ⟨(by intro heq; cases heq), hnot⟩⟩
            · intro ⟨⟨hp, hb⟩, ⟨_, hnot⟩⟩
              exact ⟨⟨by omega, by omega⟩, hnot⟩
      | readRealloc n =>
          simp only [classifyFormalLoop, reallocCount, isReallocMention, ↓reduceIte,
            List.mem_cons, not_or]
          by_cases hgt : count + 1 > maxSlotReallocs
          · simp only [hgt, ↓reduceIte, Bool.false_eq_true, false_iff, not_and]
            intro ⟨_, hbound⟩
            omega
          · have hle' : count + 1 ≤ maxSlotReallocs := by omega
            simp only [hgt, ↓reduceIte, ih (count + 1) hle']
            constructor
            · intro ⟨⟨hp, hb⟩, hnot⟩
              exact ⟨⟨by omega, by omega⟩, ⟨(by intro heq; cases heq), hnot⟩⟩
            · intro ⟨⟨hp, hb⟩, ⟨_, hnot⟩⟩
              exact ⟨⟨by omega, by omega⟩, hnot⟩
      | slotStore =>
          simp only [classifyFormalLoop, reallocCount, isReallocMention, Bool.false_eq_true,
            ↓reduceIte, Nat.zero_add, ih count hle, List.mem_cons, not_or]
          constructor
          · intro ⟨hb, hnot⟩
            exact ⟨hb, ⟨by decide, hnot⟩⟩
          · intro ⟨hb, _, hnot⟩
            exact ⟨hb, hnot⟩
      | slotRead =>
          simp only [classifyFormalLoop, reallocCount, isReallocMention, Bool.false_eq_true,
            ↓reduceIte, Nat.zero_add, ih count hle, List.mem_cons, not_or]
          constructor
          · intro ⟨hb, hnot⟩
            exact ⟨hb, ⟨by decide, hnot⟩⟩
          · intro ⟨hb, _, hnot⟩
            exact ⟨hb, hnot⟩
      | other =>
          simp [classifyFormalLoop]

/-- A formal qualifies iff it has between 1 and `maxSlotReallocs` (8)
    reallocating calls and no `other` mention. -/
theorem classifyFormal_requires_realloc_and_no_other (ms : List SlotMention) :
    classifyFormal ms = true ↔
      (reallocCount ms > 0 ∧ reallocCount ms ≤ maxSlotReallocs) ∧ (.other ∉ ms) := by
  simpa [classifyFormal] using classifyFormalLoop_iff 0 ms (by decide)

inductive SlotExitState where
  | oneLiveNonNull (siteIsLive heldElsewhere : Bool)
  | nullOrEmpty
  | other
  deriving DecidableEq, Repr

inductive SlotExitOutcome where
  | discharge
  | noDischarge
  | refuse
  deriving DecidableEq, Repr

/-- `inout_realloc_slot::decide_exit`. -/
def decideExit : SlotExitState → SlotExitOutcome
  | .oneLiveNonNull true false => .discharge
  | .nullOrEmpty => .noDischarge
  | .oneLiveNonNull _ _ => .refuse
  | .other => .refuse

/-- Only a single live non-null identity held nowhere else discharges the slot. -/
theorem discharge_requires_one_live_unheld (st : SlotExitState) :
    decideExit st = .discharge ↔ st = .oneLiveNonNull true false := by
  cases st with
  | oneLiveNonNull live held => cases live <;> cases held <;> simp [decideExit]
  | nullOrEmpty => simp [decideExit]
  | other => simp [decideExit]

/-- An empty/NULL slot at exit never discharges an obligation. -/
theorem null_exit_never_discharges : decideExit .nullOrEmpty = .noDischarge := rfl

inductive SlotPublication where
  | ordinary
  | nothing
  | slotMove (moves : List (Nat × Bool))
  deriving DecidableEq, Repr

def movesFrom : Nat → List (List SlotMention) → List (Nat × Bool)
  | _, [] => []
  | i, ms :: rest =>
      if classifyFormal ms then (i, false) :: movesFrom (i + 1) rest
      else movesFrom (i + 1) rest

/-- `inout_realloc_slot::decide_publication`. -/
def decidePublication (formals : List (List SlotMention)) (recursive validated : Bool) :
    SlotPublication :=
  match movesFrom 0 formals with
  | [] => .ordinary
  | moves => if recursive || !validated then .nothing else .slotMove moves

private theorem movesFrom_all_nonnull (i : Nat) (fs : List (List SlotMention)) :
    ∀ p ∈ movesFrom i fs, p.2 = false := by
  induction fs generalizing i with
  | nil => simp [movesFrom]
  | cons ms rest ih =>
      simp only [movesFrom]
      split
      · intro p hp
        simp only [List.mem_cons] at hp
        rcases hp with rfl | hp
        · rfl
        · exact ih (i + 1) p hp
      · exact ih (i + 1)

/-- A published slot-move summary requires a validated, non-recursive body, and
    every published slot clause is `nonnull` (`nullable = false`). -/
theorem published_summary_requires_validated_nonrecursive
    (fs : List (List SlotMention)) (recursive validated : Bool)
    (moves : List (Nat × Bool))
    (h : decidePublication fs recursive validated = .slotMove moves) :
    recursive = false ∧ validated = true ∧ (∀ p ∈ moves, p.2 = false) := by
  unfold decidePublication at h
  cases hm : movesFrom 0 fs with
  | nil => simp [hm] at h
  | cons hd tl =>
      simp only [hm] at h
      cases recursive <;> cases validated <;> simp at h
      subst h
      exact ⟨rfl, rfl, fun p hp => movesFrom_all_nonnull 0 fs p (by rw [hm]; exact hp)⟩

/-- Because every published rule-117 summary is `nonnull`, a caller passing a
    definitely-NULL slot is refused by rule 12x (`QCore.SlotMove.decideSlot`). -/
theorem published_slot_refuses_null_caller
    (fs : List (List SlotMention)) (recursive validated : Bool)
    (moves : List (Nat × Bool)) (p : Nat × Bool)
    (h : decidePublication fs recursive validated = .slotMove moves)
    (hp : p ∈ moves) :
    QCore.SlotMove.decideSlot .definitelyNull p.2 = .refuse := by
  have ⟨_, _, hnn⟩ := published_summary_requires_validated_nonrecursive fs recursive validated moves h
  rw [hnn p hp]
  rfl

/-! ## Operational slot-reallocation model -/

/-- Minimal body state for one in-out reallocated slot:
    `slotTarget` is what `*p` currently points to (`some id` or `none` for NULL),
    `liveSites` is the list of currently live owned sites. -/
structure BodyState where
  slotTarget : Option Nat
  liveSites : List Nat
  deriving DecidableEq, Repr

/-- Whether `st` has a leaked live site (a live site not currently held in `*p`). -/
def hasLeak (st : BodyState) : Bool :=
  st.liveSites.any fun s => st.slotTarget != some s

/-- Whether `st` cleanly discharges the slot (exactly one live site, held in `*p`). -/
def cleanlyDischarges (st : BodyState) : Bool :=
  match st.slotTarget with
  | some s => st.liveSites == [s]
  | none => false

/-- Direct overwrite `*p = f(*p, ...)` where `f` is `Reallocated` with entry
    identity `s0` and new identity `s1`:
    - `succeeded = true`: `s0` is consumed, `s1` is live, `*p = some s1`.
    - `succeeded = false`: `s0` stays live (`Reallocated` failure leaves input owned),
      `*p = none` (overwritten with NULL). -/
def directOverwriteStep (s0 s1 : Nat) (succeeded : Bool) : BodyState :=
  if succeeded then
    { slotTarget := some s1, liveSites := [s1] }
  else
    { slotTarget := none, liveSites := [s0] }

/-- Temp-guarded reallocation `tmp = f(*p, ...); if (!tmp) return -1; *p = tmp;`:
    - `succeeded = true`: `s0` is consumed, `s1` is live, `*p = some s1`.
    - `succeeded = false`: `s0` stays live, `*p` is NOT overwritten (`some s0`). -/
def tempGuardedStep (s0 s1 : Nat) (succeeded : Bool) : BodyState :=
  if succeeded then
    { slotTarget := some s1, liveSites := [s1] }
  else
    { slotTarget := some s0, liveSites := [s0] }

/-- **Soundness of leak detection on direct overwrite:**
    when `*p = flb_sds_cat(*p, ...)` fails (`succeeded = false`), `s0` stays live
    while `*p` is overwritten with `NULL`, so `hasLeak` is `true` and
    `cleanlyDischarges` is `false`. -/
theorem direct_nullable_realloc_failure_leaks (s0 s1 : Nat) :
    hasLeak (directOverwriteStep s0 s1 false) = true ∧
      cleanlyDischarges (directOverwriteStep s0 s1 false) = false := by
  simp [directOverwriteStep, hasLeak, cleanlyDischarges]

/-- **Soundness of non-nullable direct reallocation:**
    when `f` is non-nullable (`succeeded = true` is the only outcome), `*p = f(*p, ...)`
    discharges the slot's single obligation with no leak. -/
theorem nonnull_direct_realloc_preserves_obligation (s0 s1 : Nat) :
    hasLeak (directOverwriteStep s0 s1 true) = false ∧
      cleanlyDischarges (directOverwriteStep s0 s1 true) = true := by
  simp [directOverwriteStep, hasLeak, cleanlyDischarges]

/-- **Soundness of temp-guarded slot reallocation:**
    on both the success and failure arms, `tmp = f(*p, ...); if (!tmp) return -1; *p = tmp;`
    leaves `*p` holding exactly one live owned site with no leak. -/
theorem temp_guarded_realloc_preserves_obligation (s0 s1 : Nat) (succeeded : Bool) :
    hasLeak (tempGuardedStep s0 s1 succeeded) = false ∧
      cleanlyDischarges (tempGuardedStep s0 s1 succeeded) = true := by
  cases succeeded <;> simp [tempGuardedStep, hasLeak, cleanlyDischarges]

/-- **Caller-side agreement with rule 12x (`QCore.SlotMove`):**
    when a validated helper runs on a caller's slot `slot` holding `site`, the
    caller's post-state under `QCore.SlotMove.step` keeps `slot` bound to its
    live obligation and invalidates every old alias (on success) or keeps the
    original untouched (on failure). -/
theorem temp_guarded_agrees_with_slot_move (st : QCore.SlotMove.State) (slot site : Nat)
    (failed : Bool)
    (hbind : QCore.SlotMove.lookup st.bound slot = some site) :
    let st' := QCore.SlotMove.step st (.move slot failed)
    QCore.SlotMove.lookup st'.bound slot = some site ∧ st'.live = st.live :=
  QCore.SlotMove.the_slot_keeps_its_identity_and_its_obligation st slot site hbind failed

/-! ## Shared vectors with Rust (`inout_realloc_slot.rs`) -/

private def spellMentions (s : String) : List SlotMention :=
  s.toList.map fun c =>
    match c with
    | 'd' => .directRealloc true
    | 'D' => .directRealloc false
    | 'r' => .readRealloc true
    | 'R' => .readRealloc false
    | 's' => .slotStore
    | 'q' => .slotRead
    | _ => .other

private def formatPub : SlotPublication → String
  | .ordinary => "ordinary"
  | .nothing => "nothing"
  | .slotMove moves =>
      String.intercalate "," (moves.map fun p => s!"{p.1}:{if p.2 then 'n' else 'f'}")

def mentionVectors : List (String × Bool) :=
  [ ("dq", true), ("D", true), ("rs", true), ("rsq", true), ("Rsq", true),
    ("dddddddd", true), ("ddddddddd", false),
    ("q", false), ("sq", false), ("", false), ("dqo", false) ]

theorem mention_vectors_hold :
    mentionVectors.all (fun v => classifyFormal (spellMentions v.1) == v.2) = true := by
  decide

def exitVectors : List (SlotExitState × SlotExitOutcome) :=
  [ (.oneLiveNonNull true false, .discharge),
    (.oneLiveNonNull false false, .refuse),
    (.oneLiveNonNull true true, .refuse),
    (.oneLiveNonNull false true, .refuse),
    (.nullOrEmpty, .noDischarge),
    (.other, .refuse) ]

theorem exit_vectors_hold :
    exitVectors.all (fun v => decideExit v.1 == v.2) = true := by
  decide

def publicationVectors : List (List String × Bool × Bool × String) :=
  [ (["rs"], false, true, "0:f"),
    (["D"], false, true, "0:f"),
    (["", "rsq"], false, true, "1:f"),
    (["rs", "D"], false, true, "0:f,1:f"),
    (["dq"], false, false, "nothing"),
    (["rs"], true, true, "nothing"),
    (["rso"], false, true, "ordinary"),
    (["q"], false, true, "ordinary"),
    ([""], false, true, "ordinary") ]

theorem publication_vectors_hold :
    publicationVectors.all (fun v =>
      formatPub (decidePublication (v.1.map spellMentions) v.2.1 v.2.2.1) == v.2.2.2) = true := by
  decide

end QCore.InOutReallocSlot
