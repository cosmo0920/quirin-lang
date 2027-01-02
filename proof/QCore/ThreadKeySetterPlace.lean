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

import QCore.ThreadKeyStatic

/-!
# `pthread_setspecific` on a tracked automatic thread key (card CG25-THREAD-KEY-SETTER-PLACE)

Matches:
* `providers/quirin-provider-libc/contracts/libc/threads.qv` (`pthread_setspecific`
  carries `resource_kind(key, thread_key)` at its borrowed key position),
* `crates/qcore-c-gateway/src/legacy_in_place_custody.rs` (`body_mentions`,
  `in_place_actuals`, `admits`, `report_uncertified_key_uses`),
* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (`retaining_call`: a
  `global` retention on a call naming a tracked automatic `thread_key` is held
  by that key's tracked site rather than `global`, ended by `holder_released`
  at `pthread_key_delete(k)`).

## What is proved

* A certified setter with a null/static value changes no custody and adds no
  diagnostic (`certified_setter_null_or_static_is_identity`).
* A certified setter with a caller formal records the formal as held by the
  key's live site, and `pthread_key_delete(k)` clears all records held by that
  site (`delete_clears_holder_records`).
* A setter after `pthread_key_delete(k)` emits `useAfterClose` and is never
  `Safe` (`setter_after_delete_is_use_after_close`).
* An uncertified setter (before creation, before the status test, or on the
  failure edge) is refused and never `Safe` (`uncertified_setter_is_refused`,
  `uncertified_setter_is_never_safe`).
* Freeing an owned allocation while the key still holds it is refused and
  never `Safe` (`free_while_held_is_refused`).
* Diagnostics only grow (`diagnostics_only_grow`), so a `Safe` verdict used
  only certified keys (`safe_verdict_used_only_certified_keys`).
* Witness programs for positive (`Safe`) and negative (non-`Safe`) cases.
-/

namespace QCore.ThreadKeySetterPlace

open QCore.KindedCustody
open QCore.ResourceKinds
open QCore.ThreadKeyStatic

/-- What a `pthread_setspecific(k, val)` call stores into `k`. -/
inductive SVal where
  /-- `NULL` (`0`, `(void *)0`) or static storage (string literal, `&static`). -/
  | nullOrStatic
  /-- An untracked caller formal `val` (outlives the frame). -/
  | formal (id : Nat)
  /-- A tracked heap allocation site `pSite`. -/
  | ownedSite (pSite : Nat)
  deriving DecidableEq, Repr

/-- One recorded retention held by a tracked automatic key's site. -/
inductive HeldVal where
  | formal (id : Nat)
  | ownedSite (pSite : Nat)
  deriving DecidableEq, Repr

/-- Abstract state for the tracked automatic key plus its retained values. -/
structure SState where
  base : IState
  held : List (HeldVal × Nat)

/-- One instruction of the setter-aware key lifecycle. -/
inductive SInstr where
  | automaticCreate (k st site : Nat)
  | statusTest (st : Nat) (zero : Bool)
  | setSpecific (k : Nat) (val : SVal)
  | getSpecific (k : Nat)
  | deleteKey (k : Nat)
  | allocOwned (site : Nat)
  | freeOwned (site : Nat)
  deriving DecidableEq, Repr

def isHeldSite (held : List (HeldVal × Nat)) (site : Nat) : Bool :=
  held.any (fun p => decide (p.1 = .ownedSite site))

def endHolder (held : List (HeldVal × Nat)) (holderSite : Nat) : List (HeldVal × Nat) :=
  held.filter (fun p => decide (p.2 ≠ holderSite))

def refuseS (s : SState) : SState :=
  { s with base := refuse s.base }

/-- `pthread_setspecific(k, val)` on a tracked automatic key `k`. -/
def setSpecificS (s : SState) (k : Nat) (val : SVal) : SState :=
  match s.base.storage k with
  | some keySite =>
      if s.base.status keySite = some .released then
        { s with
          base :=
            { s.base with
              diagnostics := .useAfterClose keySite :: .unknown :: s.base.diagnostics } }
      else if certified s.base k then
        match val with
        | .nullOrStatic => s
        | .formal id => { s with held := (.formal id, keySite) :: s.held }
        | .ownedSite pSite =>
            if s.base.status pSite = some .live then
              { s with held := (.ownedSite pSite, keySite) :: s.held }
            else
              refuseS s
      else
        refuseS s
  | none => refuseS s

/-- `pthread_key_delete(k)`: releases `k` and ends every retention held by `k`'s site. -/
def deleteKeyS (s : SState) (k : Nat) : SState :=
  let base' := transferI s.base (.finalise k .threadKey)
  let held' :=
    match s.base.storage k with
    | some keySite =>
        if s.base.kind keySite = .threadKey
            && decide (s.base.status keySite = some .live)
            && !(s.base.mayFail keySite) then
          endHolder s.held keySite
        else
          s.held
    | none => s.held
  { base := base', held := held' }

/-- `p = malloc(...)` succeeding into `site`. -/
def allocOwnedS (s : SState) (site : Nat) : SState :=
  { s with
    base :=
      { s.base with
        status := fun x => if x = site then some .live else s.base.status x
        kind := fun x => if x = site then .heap else s.base.kind x
        mayFail := fun x => if x = site then false else s.base.mayFail x } }

/-- `free(p)`: refuses if `p`'s site is still held by a live key. -/
def freeOwnedS (s : SState) (site : Nat) : SState :=
  if isHeldSite s.held site then
    refuseS s
  else
    match s.base.status site with
    | some .live =>
        { s with
          base :=
            { s.base with
              status := fun x => if x = site then some .released else s.base.status x } }
    | some .released =>
        { s with
          base :=
            { s.base with
              diagnostics := .doubleRelease site :: s.base.diagnostics } }
    | none => refuseS s

def transferS (s : SState) : SInstr → SState
  | .automaticCreate k st site =>
      { s with base := transferI s.base (.init k st site) }
  | .statusTest st zero =>
      { s with base := transferI s.base (.statusTest st zero) }
  | .setSpecific k val => setSpecificS s k val
  | .getSpecific k =>
      { s with base := useK s.base k }
  | .deleteKey k => deleteKeyS s k
  | .allocOwned site => allocOwnedS s site
  | .freeOwned site => freeOwnedS s site

def runS (s : SState) (program : List SInstr) : SState :=
  program.foldl transferS s

/-- Exit check: any remaining held record refuses, beside CG25's leak check. -/
def exitS (s : SState) (sites : List Nat) : List Diagnostic :=
  if s.held.isEmpty then
    exitI s.base sites
  else
    .unknown :: exitI s.base sites

/-! ### Core soundness properties -/

theorem certified_setter_null_or_static_is_identity (s : SState) (k : Nat)
    (h : certified s.base k = true) :
    transferS s (.setSpecific k .nullOrStatic) = s := by
  have h' := h
  unfold certified at h'
  cases hb : s.base.storage k with
  | none => simp [hb] at h'
  | some site =>
      simp only [hb, Bool.and_eq_true, decide_eq_true_eq] at h'
      have hr : s.base.status site ≠ some .released := by
        rw [h'.1]; decide
      simp [transferS, setSpecificS, hb, hr, h]

theorem setter_after_delete_is_use_after_close (s : SState) (k site : Nat) (val : SVal)
    (hb : s.base.storage k = some site) (hr : s.base.status site = some .released) :
    .useAfterClose site ∈ (transferS s (.setSpecific k val)).base.diagnostics
      ∧ classify (transferS s (.setSpecific k val)).base.diagnostics ≠ .safe := by
  have hu : .unknown ∈ (transferS s (.setSpecific k val)).base.diagnostics := by
    simp [transferS, setSpecificS, hb, hr]
  exact ⟨by simp [transferS, setSpecificS, hb, hr], a_refusal_is_never_safe _ hu⟩

theorem uncertified_setter_is_refused (s : SState) (k : Nat) (val : SVal)
    (h : certified s.base k = false) :
    .unknown ∈ (transferS s (.setSpecific k val)).base.diagnostics := by
  cases hb : s.base.storage k with
  | none => simp [transferS, setSpecificS, hb, refuseS, refuse]
  | some site =>
      by_cases hr : s.base.status site = some .released
      · simp [transferS, setSpecificS, hb, hr]
      · simp [transferS, setSpecificS, hb, hr, h, refuseS, refuse]

theorem uncertified_setter_is_never_safe (s : SState) (k : Nat) (val : SVal)
    (h : certified s.base k = false) :
    classify (transferS s (.setSpecific k val)).base.diagnostics ≠ .safe :=
  a_refusal_is_never_safe _ (uncertified_setter_is_refused s k val h)

theorem free_while_held_is_refused (s : SState) (site : Nat)
    (h : isHeldSite s.held site = true) :
    .unknown ∈ (transferS s (.freeOwned site)).base.diagnostics
      ∧ classify (transferS s (.freeOwned site)).base.diagnostics ≠ .safe := by
  have hu : .unknown ∈ (transferS s (.freeOwned site)).base.diagnostics := by
    simp [transferS, freeOwnedS, h, refuseS, refuse]
  exact ⟨hu, a_refusal_is_never_safe _ hu⟩

theorem delete_clears_holder_records (s : SState) (k keySite : Nat)
    (hb : s.base.storage k = some keySite)
    (hk : s.base.kind keySite = .threadKey)
    (hl : s.base.status keySite = some .live)
    (hf : s.base.mayFail keySite = false) :
    ∀ p ∈ (transferS s (.deleteKey k)).held, p.2 ≠ keySite := by
  intro p hp
  simp only [transferS, deleteKeyS, hb, hk, hl, hf, decide_true, Bool.not_false, Bool.and_self,
    ↓reduceIte, endHolder, List.mem_filter, decide_eq_true_eq] at hp
  exact hp.2

theorem diagnostics_only_grow (s : SState) (i : SInstr) :
    ∃ l, (transferS s i).base.diagnostics = l ++ s.base.diagnostics := by
  cases i with
  | automaticCreate k st site => exact transferI_diagnostics_grow s.base (.init k st site)
  | statusTest st zero => exact transferI_diagnostics_grow s.base (.statusTest st zero)
  | setSpecific k val =>
      cases hb : s.base.storage k with
      | none => exact ⟨[.unknown], by simp [transferS, setSpecificS, hb, refuseS, refuse]⟩
      | some keySite =>
          by_cases hr : s.base.status keySite = some .released
          · exact ⟨[.useAfterClose keySite, .unknown], by simp [transferS, setSpecificS, hb, hr]⟩
          · by_cases hc : certified s.base k = true
            · cases val with
              | nullOrStatic =>
                  exact ⟨[], by simp [transferS, setSpecificS, hb, hr, hc]⟩
              | formal id =>
                  exact ⟨[], by simp [transferS, setSpecificS, hb, hr, hc]⟩
              | ownedSite pSite =>
                  by_cases hl : s.base.status pSite = some .live
                  · exact ⟨[], by simp [transferS, setSpecificS, hb, hr, hc, hl]⟩
                  · exact ⟨[.unknown], by
                      simp [transferS, setSpecificS, hb, hr, hc, hl, refuseS, refuse]⟩
            · exact ⟨[.unknown], by simp [transferS, setSpecificS, hb, hr, hc, refuseS, refuse]⟩
  | getSpecific k =>
      exact QCore.ThreadKeyStatic.diagnostics_only_grow s.base (.keyUse k)
  | deleteKey k =>
      exact transferI_diagnostics_grow s.base (.finalise k .threadKey)
  | allocOwned site =>
      exact ⟨[], rfl⟩
  | freeOwned site =>
      by_cases hh : isHeldSite s.held site = true
      · exact ⟨[.unknown], by simp [transferS, freeOwnedS, hh, refuseS, refuse]⟩
      · cases hs : s.base.status site with
        | none => exact ⟨[.unknown], by simp [transferS, freeOwnedS, hh, hs, refuseS, refuse]⟩
        | some st =>
            cases st with
            | live => exact ⟨[], by simp [transferS, freeOwnedS, hh, hs]⟩
            | released => exact ⟨[.doubleRelease site], by simp [transferS, freeOwnedS, hh, hs]⟩

theorem run_keeps_diagnostics (s : SState) (program : List SInstr) (d : Diagnostic)
    (h : d ∈ s.base.diagnostics) : d ∈ (runS s program).base.diagnostics := by
  induction program generalizing s with
  | nil => exact h
  | cons i rest ih =>
      show d ∈ (runS (transferS s i) rest).base.diagnostics
      apply ih
      obtain ⟨l, hl⟩ := diagnostics_only_grow s i
      rw [hl]
      exact List.mem_append_right _ h

/-- Every `pthread_setspecific` and `pthread_getspecific` in `program` met a certified key. -/
def usesCertifiedS : SState → List SInstr → Prop
  | _, [] => True
  | s, .setSpecific k val :: rest =>
      certified s.base k = true ∧ usesCertifiedS (transferS s (.setSpecific k val)) rest
  | s, .getSpecific k :: rest =>
      certified s.base k = true ∧ usesCertifiedS (transferS s (.getSpecific k)) rest
  | s, i :: rest => usesCertifiedS (transferS s i) rest

theorem a_run_without_refusal_used_only_certified_keys (s : SState) (program : List SInstr)
    (h : .unknown ∉ (runS s program).base.diagnostics) : usesCertifiedS s program := by
  induction program generalizing s with
  | nil => trivial
  | cons i rest ih =>
      have hrest : .unknown ∉ (runS (transferS s i) rest).base.diagnostics := h
      cases i with
      | setSpecific k val =>
          refine ⟨?_, ih _ hrest⟩
          cases hc : certified s.base k
          · exact absurd (run_keeps_diagnostics _ rest _
              (uncertified_setter_is_refused s k val hc)) hrest
          · rfl
      | getSpecific k =>
          refine ⟨?_, ih _ hrest⟩
          cases hc : certified s.base k
          · exact absurd (run_keeps_diagnostics _ rest _
              (an_uncertified_use_is_refused s.base k hc)) hrest
          · rfl
      | automaticCreate => exact ih _ hrest
      | statusTest => exact ih _ hrest
      | deleteKey => exact ih _ hrest
      | allocOwned => exact ih _ hrest
      | freeOwned => exact ih _ hrest

theorem safe_verdict_used_only_certified_keys (s : SState) (program : List SInstr)
    (sites : List Nat) (h : classify (exitS (runS s program) sites) = .safe) :
    usesCertifiedS s program := by
  apply a_run_without_refusal_used_only_certified_keys
  intro hu
  unfold exitS at h
  cases hh : (runS s program).held.isEmpty with
  | false =>
      simp only [hh] at h
      exact a_refusal_is_never_safe _ (List.mem_cons_self) h
  | true =>
      simp only [hh] at h
      exact a_refusal_is_never_safe _ (List.mem_append_right _ hu) h

/-! ### Witness programs -/

def startS : SState := { base := startK, held := [] }

def createdS : List SInstr := [.automaticCreate 0 1 0, .statusTest 1 true]

theorem create_set_null_delete_is_safe :
    classify (exitS (runS startS (createdS ++ [.setSpecific 0 .nullOrStatic, .deleteKey 0])) [0])
      = .safe := by
  decide

theorem create_set_formal_delete_is_safe :
    classify (exitS (runS startS (createdS ++ [.setSpecific 0 (.formal 42), .deleteKey 0])) [0])
      = .safe := by
  decide

theorem create_set_get_delete_is_safe :
    classify (exitS (runS startS (createdS ++ [.setSpecific 0 (.formal 42), .getSpecific 0,
      .deleteKey 0])) [0]) = .safe := by
  decide

theorem set_after_delete_is_not_safe :
    classify (exitS (runS startS (createdS ++ [.deleteKey 0, .setSpecific 0 .nullOrStatic])) [0])
      ≠ .safe := by
  decide

theorem set_before_create_is_not_safe :
    classify (exitS (runS startS (.setSpecific 0 .nullOrStatic :: createdS ++ [.deleteKey 0])) [0])
      ≠ .safe := by
  decide

theorem set_before_test_is_not_safe :
    classify (exitS (runS startS [.automaticCreate 0 1 0, .setSpecific 0 .nullOrStatic,
      .statusTest 1 true, .deleteKey 0]) [0]) ≠ .safe := by
  decide

theorem set_on_failure_edge_is_not_safe :
    classify (exitS (runS startS [.automaticCreate 0 1 0, .statusTest 1 false,
      .setSpecific 0 .nullOrStatic]) [0]) ≠ .safe := by
  decide

theorem set_owned_without_free_leaks :
    .leak 1 ∈ exitS (runS startS (createdS ++ [.allocOwned 1, .setSpecific 0 (.ownedSite 1),
      .deleteKey 0])) [0, 1] := by
  decide

theorem set_owned_free_while_held_is_refused :
    classify (exitS (runS startS (createdS ++ [.allocOwned 1, .setSpecific 0 (.ownedSite 1),
      .freeOwned 1, .deleteKey 0])) [0, 1]) ≠ .safe := by
  decide

theorem missing_delete_after_set_leaks :
    .leak 0 ∈ exitS (runS startS (createdS ++ [.setSpecific 0 .nullOrStatic])) [0] := by
  decide

end QCore.ThreadKeySetterPlace
