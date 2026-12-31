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

import QCore.MeasureConnect

/-!
# Current-digest verification for `measure compose` (card `CONNECT-COMPOSE-CURRENT-DIGESTS`)

Formal model and fail-closed parity proofs for checking each bundle's
`contracts.lock` reviewed digests against a host-written current-digest
inventory (`--current-digests` or report `assumptions.contract_revision.contracts`)
in `quirin-audit measure compose`:

* **Classification (`classify`)**: compares each `(bundle, function)` key's
  locked digest against its current normalised digest into `matched`,
  `unchecked` (locked entry absent from a partial/omitted inventory),
  `staleLock` (locked digest ≠ current digest), `unpinnedCurrent` (present in
  current inventory, absent from lock), or `absent`.
* **Admittance (`admitted`)**: a stale lock entry or unpinned current
  declaration is never admitted into the in-force composition
  (`stale_never_admitted`, `unpinned_never_admitted`).
* **Fail-closed verdict (`standingVerdict`, `composeWithCurrent`)**: every
  stale lock entry and every unpinned current declaration contributes
  `V.unknown`, so any composition resting on it has rank at least
  `V.unknown.rank` and is never `V.safe` (`stale_bounds_composed`,
  `unpinned_bounds_composed`, `stale_never_composed_safe`,
  `unpinned_never_composed_safe`).
* **Backwards compatibility (`matched_preserves_composition`,
  `no_inventory_preserves_composition`)**: matching digests and absent
  inventories preserve the existing composition identically.
* **Dependency propagation (`stale_holds_dependents`,
  `unpinned_holds_dependents`)**: a stale lock entry or unpinned current
  declaration maps to `HoldClass.unknown` in the Part C dependency environment,
  so any declaration depending on it is held `HeldUnknown` (and `Held`) in
  `QCore.MeasureConnect.Model`.
* **Inventory merge (`mergeEntry`)**: merging two current-digest inventories
  fails closed (`none`) whenever they disagree on any `(bundle, function)`.
-/

namespace QCore.MeasureComposeCurrentDigests

open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V
open QCore.MeasureConnect

/-- A normalised declaration digest. -/
abbrev Digest := Nat

/-- A `(bundle, function)` declaration key. -/
abbrev DeclKey := Node

/-- A bundle lock map from `(bundle, function)` to its reviewed digest. -/
abbrev LockMap := DeclKey → Option Digest

/-- A host-written current-digest inventory mapping `(bundle, function)` to its
current normalised digest. -/
abbrev CurrentInventory := DeclKey → Option Digest

/-- The standing of one `(bundle, function)` key against a current-digest
inventory. -/
inductive DigestStanding where
  | matched
  | unchecked
  | staleLock (locked current : Digest)
  | unpinnedCurrent (current : Digest)
  | absent
  deriving DecidableEq, Repr

/-- Classify one `(bundle, function)` key against `locked` and `current`. -/
def classify (locked : LockMap) (current : CurrentInventory) (k : DeclKey) : DigestStanding :=
  match locked k, current k with
  | some d1, some d2 => if d1 = d2 then .matched else .staleLock d1 d2
  | some _, none => .unchecked
  | none, some d => .unpinnedCurrent d
  | none, none => .absent

/-- Whether a `(bundle, function)` key may be admitted into the in-force
declaration set of `measure compose`. -/
def admitted (locked : LockMap) (current : CurrentInventory) (k : DeclKey) : Bool :=
  match classify locked current k with
  | .matched | .unchecked => true
  | .staleLock _ _ | .unpinnedCurrent _ | .absent => false

/-- The verdict contribution of a `DigestStanding`. -/
def standingVerdict : DigestStanding → V
  | .matched => .safe
  | .unchecked => .safe
  | .staleLock _ _ => .unknown
  | .unpinnedCurrent _ => .unknown
  | .absent => .safe

/-- The Part C environment hold class induced by a `DigestStanding`. -/
def holdClassOf : DigestStanding → Option HoldClass
  | .staleLock _ _ => some .unknown
  | .unpinnedCurrent _ => some .unknown
  | .matched | .unchecked | .absent => none

/-- Composed verdict of a function resting on a declaration with standing `s`. -/
def composeWithCurrent (host base : V) (s : DigestStanding) : V :=
  join (join host base) (standingVerdict s)

theorem classify_matched (locked : LockMap) (current : CurrentInventory)
    (k : DeclKey) (d : Digest)
    (hL : locked k = some d) (hC : current k = some d) :
    classify locked current k = .matched := by
  simp [classify, hL, hC]

theorem classify_stale (locked : LockMap) (current : CurrentInventory)
    (k : DeclKey) (d1 d2 : Digest)
    (hL : locked k = some d1) (hC : current k = some d2) (hne : d1 ≠ d2) :
    classify locked current k = .staleLock d1 d2 := by
  simp [classify, hL, hC, hne]

theorem classify_unpinned (locked : LockMap) (current : CurrentInventory)
    (k : DeclKey) (d : Digest)
    (hL : locked k = none) (hC : current k = some d) :
    classify locked current k = .unpinnedCurrent d := by
  simp [classify, hL, hC]

theorem classify_no_inventory_never_held (locked : LockMap) (k : DeclKey) :
    standingVerdict (classify locked (fun _ => none) k) = .safe := by
  unfold classify
  cases locked k <;> rfl

theorem admitted_no_inventory (locked : LockMap) (k : DeclKey) :
    admitted locked (fun _ => none) k = (locked k).isSome := by
  unfold admitted classify
  cases locked k <;> rfl

theorem stale_never_admitted (locked : LockMap) (current : CurrentInventory)
    (k : DeclKey) (d1 d2 : Digest)
    (hL : locked k = some d1) (hC : current k = some d2) (hne : d1 ≠ d2) :
    admitted locked current k = false := by
  simp [admitted, classify_stale locked current k d1 d2 hL hC hne]

theorem unpinned_never_admitted (locked : LockMap) (current : CurrentInventory)
    (k : DeclKey) (d : Digest)
    (hL : locked k = none) (hC : current k = some d) :
    admitted locked current k = false := by
  simp [admitted, classify_unpinned locked current k d hL hC]

theorem stale_standing_is_unknown (d1 d2 : Digest) :
    standingVerdict (.staleLock d1 d2) = .unknown := rfl

theorem unpinned_standing_is_unknown (d : Digest) :
    standingVerdict (.unpinnedCurrent d) = .unknown := rfl

theorem stale_bounds_composed (host base : V) (d1 d2 : Digest) :
    V.unknown.rank ≤ (composeWithCurrent host base (.staleLock d1 d2)).rank := by
  simp only [composeWithCurrent, standingVerdict]
  cases host <;> cases base <;> decide

theorem unpinned_bounds_composed (host base : V) (d : Digest) :
    V.unknown.rank ≤ (composeWithCurrent host base (.unpinnedCurrent d)).rank := by
  simp only [composeWithCurrent, standingVerdict]
  cases host <;> cases base <;> decide

theorem stale_never_composed_safe (host base : V) (d1 d2 : Digest) :
    composeWithCurrent host base (.staleLock d1 d2) ≠ .safe := by
  simp only [composeWithCurrent, standingVerdict]
  cases host <;> cases base <;> decide

theorem unpinned_never_composed_safe (host base : V) (d : Digest) :
    composeWithCurrent host base (.unpinnedCurrent d) ≠ .safe := by
  simp only [composeWithCurrent, standingVerdict]
  cases host <;> cases base <;> decide

theorem matched_preserves_composition (host base : V) :
    composeWithCurrent host base .matched = join host base := by
  simp only [composeWithCurrent, standingVerdict]
  cases host <;> cases base <;> rfl

theorem no_inventory_preserves_composition (locked : LockMap) (host base : V) (k : DeclKey) :
    composeWithCurrent host base (classify locked (fun _ => none) k) = join host base := by
  unfold composeWithCurrent
  rw [classify_no_inventory_never_held]
  cases host <;> cases base <;> rfl

theorem composeWithCurrent_ge_host (host base : V) (s : DigestStanding) :
    host.rank ≤ (composeWithCurrent host base s).rank := by
  cases s <;> simp only [composeWithCurrent, standingVerdict] <;> cases host <;> cases base <;> decide

theorem composeWithCurrent_ge_base (host base : V) (s : DigestStanding) :
    base.rank ≤ (composeWithCurrent host base s).rank := by
  cases s <;> simp only [composeWithCurrent, standingVerdict] <;> cases host <;> cases base <;> decide

/-- A stale lock entry places `HoldClass.unknown` in the Part C environment,
holding every declaration that depends on it as `HeldUnknown` (and `Held`). -/
theorem stale_holds_dependents (m : Model) (ds : List Dep) (d : Dep) (d1 d2 : Digest)
    (hMem : d ∈ ds)
    (hEnv : m.env d.goal = holdClassOf (.staleLock d1 d2)) :
    m.HeldUnknown ds d.source ∧ m.Held ds d.source := by
  have hTgt : m.HeldUnknown ds d.goal := Model.HeldUnknown.env hEnv
  have hSrc : m.HeldUnknown ds d.source := Model.HeldUnknown.through hMem hTgt
  exact ⟨hSrc, m.heldUnknown_held hSrc⟩

/-- An unpinned current declaration places `HoldClass.unknown` in the Part C
environment, holding every declaration that depends on it as `HeldUnknown`
(and `Held`). -/
theorem unpinned_holds_dependents (m : Model) (ds : List Dep) (d : Dep) (cur : Digest)
    (hMem : d ∈ ds)
    (hEnv : m.env d.goal = holdClassOf (.unpinnedCurrent cur)) :
    m.HeldUnknown ds d.source ∧ m.Held ds d.source := by
  have hTgt : m.HeldUnknown ds d.goal := Model.HeldUnknown.env hEnv
  have hSrc : m.HeldUnknown ds d.source := Model.HeldUnknown.through hMem hTgt
  exact ⟨hSrc, m.heldUnknown_held hSrc⟩

/-- Pointwise fail-closed merge of two current-digest entries for one key. -/
def mergeEntry (a b : Option Digest) : Option (Option Digest) :=
  match a, b with
  | none, x => some x
  | x, none => some x
  | some d1, some d2 => if d1 = d2 then some (some d1) else none

theorem mergeEntry_conflict_refused (d1 d2 : Digest) (hne : d1 ≠ d2) :
    mergeEntry (some d1) (some d2) = none := by
  simp [mergeEntry, hne]

theorem mergeEntry_matching_idempotent (d : Digest) :
    mergeEntry (some d) (some d) = some (some d) := by
  simp [mergeEntry]

theorem mergeEntry_comm (a b : Option Digest) :
    mergeEntry a b = mergeEntry b a := by
  cases a with
  | none =>
    cases b <;> rfl
  | some d1 =>
    cases b with
    | none => rfl
    | some d2 =>
      unfold mergeEntry
      by_cases h : d1 = d2
      · subst h; simp
      · have h' : d2 ≠ d1 := Ne.symm h
        simp [h, h']

end QCore.MeasureComposeCurrentDigests
