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

import QCore.ContainerRootReach

/-!
# Formal-entry unlink soundness boundary (card W45-FORMAL-ENTRY-UNLINK)

Formal Lean 4 parity model for gateway constraint 10d's refusal of
`mk_list_del(&obj->_head)` on a formal parameter's own object whose container
is unnamed (`crates/qcore-c-gateway/src/legacy_container_publication.rs`,
`settle_foreign_unlinks` and `apply_container_effects`).

* **U1 container-naming requirement.** Card W45-CONTAINER-ROOT-REACH admits a
  foreign unlink only for an element reached through a named container that
  the body may modify (`ContainerRootReach.admitted`: an unrebound formal or
  a static object). A formal parameter's own object (`mk_list_del(&obj->_head)`),
  a local alias of a formal (`p = obj`), and a `container_of` over a formal
  (rule 5l(2)) name no container, so `foreignUnlinkAdmitted` is `false`.
* **Fail-closed refusal.** Without a named admitted container (and without the
  body having published the object itself), rule 10d refuses the unlink as
  `Unknown` and `derive_summary` withholds the destructor's summary.
* **Why a plain `Released` summary is unsound.** A destructor
  `mk_list_del(&obj->_head); free(obj);` unlinks `obj` before releasing it.
  If the gateway synthesized a plain `Released` summary (`resource_released(obj)`
  without an unlink effect), a caller that previously published `obj` into a
  container and then called the destructor would see a release of an `ESCAPED`
  object and falsely report `ReleaseAfterEscape` (`Unsafe`), even though the
  callee unlinked `obj` first. Withholding the summary keeps the caller
  fail-closed (`Unknown`): neither falsely `Safe` nor falsely `Unsafe`.

Pinned by `crates/qcore-c-gateway/tests/formal_entry_unlink.rs`.
-/

namespace QCore.FormalEntryUnlink

open QCore.ContainerRootReach

/-- Where the entry passed to `mk_list_del` originates inside the callee body. -/
inductive EntryOrigin where
  /-- Element reached through a named container rooted at `root` (rule 5l). -/
  | containerElement (root : Root)
  /-- The function's own formal parameter (`mk_list_del(&obj->_head)`). -/
  | formalOwnObject
  /-- `container_of(arg, ...)` over a formal parameter (rule 5l(2)): no named container. -/
  | formalContainerOf
  /-- A local alias initialised from a formal parameter (`p = obj`): no named container. -/
  | formalAlias
  /-- An object this path itself allocated and published into an admitted container. -/
  | selfPublished
  deriving DecidableEq, Repr

/-- The named container root reached by `origin`, if any (U1). -/
def namedContainerRoot : EntryOrigin → Option Root
  | .containerElement root => some root
  | _ => none

/-- U1 admission predicate for foreign unlink (`settle_foreign_unlinks::admissible`).
Only an element reached through a named container whose root `ContainerRootReach.admitted`
accepts is admitted. -/
def foreignUnlinkAdmitted : EntryOrigin → Bool
  | .containerElement root => admitted root
  | _ => false

/-- Outcome of rule 10d on `mk_list_del(&e->_head)` for a given `EntryOrigin`. -/
inductive UnlinkResult where
  | restoredSelfPublished
  | foreignCustody
  | refused
  deriving DecidableEq, Repr

/-- Rule 10d's decision on `mk_list_del` (`apply_container_effects`). -/
def rule10dUnlink : EntryOrigin → UnlinkResult
  | .selfPublished => .restoredSelfPublished
  | .containerElement root => if admitted root then .foreignCustody else .refused
  | .formalOwnObject => .refused
  | .formalContainerOf => .refused
  | .formalAlias => .refused

/-- Verdict of a destructor body `mk_list_del(&e->_head); free(e);` under rule 10d. -/
def destructorVerdict (origin : EntryOrigin) : Verdict :=
  match rule10dUnlink origin with
  | .restoredSelfPublished => .safe
  | .foreignCustody => .safe
  | .refused => .unknown

/-- Call-level summary vocabulary for a destructor taking an entry argument. -/
inductive SummaryKind where
  /-- No summary published (fail-closed: caller sees an uncontracted call). -/
  | withheld
  /-- Plain `resource_released(p)` without an unlink clause. -/
  | plainReleased
  /-- Unlink-then-release summary (operational semantics of `mk_list_del` + `free`). -/
  | unlinkAndRelease
  deriving DecidableEq, Repr

/-- Summary synthesized by `derive_summary` for a destructor body.
Rule 10d refuses any formal-entry unlink, so `derive_summary` withholds the
summary and never synthesizes `plainReleased`. -/
def synthesizedSummary (origin : EntryOrigin) : SummaryKind :=
  match origin with
  | .formalOwnObject => .withheld
  | .formalContainerOf => .withheld
  | .formalAlias => .withheld
  | .containerElement _ => .withheld
  | .selfPublished => .withheld

/-- Caller-side abstract custody state of an object before/after calling a destructor. -/
inductive CallerState where
  | live
  | published
  | released
  | releaseAfterEscape
  | unknown
  deriving DecidableEq, Repr

/-- Effect of applying a callee summary to a caller's tracked object. -/
def callerAppliesSummary : CallerState → SummaryKind → CallerState
  | .published, .withheld => .unknown
  | .published, .plainReleased => .releaseAfterEscape
  | .published, .unlinkAndRelease => .released
  | .live, .withheld => .unknown
  | .live, .plainReleased => .released
  | .live, .unlinkAndRelease => .released
  | .released, _ => .unknown
  | .releaseAfterEscape, _ => .releaseAfterEscape
  | .unknown, _ => .unknown

/-- Caller-side exit verdict for one tracked object. -/
def callerVerdict : CallerState → Verdict
  | .released => .safe
  | .published => .safe
  | .live => .provisionalUnsafe
  | .releaseAfterEscape => .provisionalUnsafe
  | .unknown => .unknown

-- ---- U1 container-naming theorems ------------------------------------------

theorem foreign_unlink_requires_named_admitted_container (origin : EntryOrigin) :
    foreignUnlinkAdmitted origin = true ↔
      ∃ r, origin = .containerElement r ∧ admitted r = true := by
  cases origin with
  | containerElement r =>
    simp [foreignUnlinkAdmitted]
  | formalOwnObject =>
    simp [foreignUnlinkAdmitted]
  | formalContainerOf =>
    simp [foreignUnlinkAdmitted]
  | formalAlias =>
    simp [foreignUnlinkAdmitted]
  | selfPublished =>
    simp [foreignUnlinkAdmitted]

theorem foreign_unlink_admitted_has_named_outliving_container (origin : EntryOrigin)
    (h : foreignUnlinkAdmitted origin = true) :
    ∃ r, namedContainerRoot origin = some r ∧ OutlivesCall r := by
  rcases (foreign_unlink_requires_named_admitted_container origin).mp h with ⟨r, rfl, hadm⟩
  exact ⟨r, rfl, an_admitted_root_outlives_the_call r hadm⟩

theorem formal_own_object_has_no_named_container :
    namedContainerRoot .formalOwnObject = none := rfl

theorem formal_own_object_not_admitted_for_foreign_unlink :
    foreignUnlinkAdmitted .formalOwnObject = false := rfl

theorem formal_container_of_not_admitted_for_foreign_unlink :
    foreignUnlinkAdmitted .formalContainerOf = false := rfl

theorem formal_alias_not_admitted_for_foreign_unlink :
    foreignUnlinkAdmitted .formalAlias = false := rfl

-- ---- Fail-closed destructor refusal & positive controls --------------------

theorem formal_entry_destructor_refuses_fail_closed :
    destructorVerdict .formalOwnObject = .unknown := rfl

theorem formal_container_of_destructor_refuses_fail_closed :
    destructorVerdict .formalContainerOf = .unknown := rfl

theorem formal_alias_destructor_refuses_fail_closed :
    destructorVerdict .formalAlias = .unknown := rfl

theorem local_container_destructor_refuses_fail_closed :
    destructorVerdict (.containerElement .localObject) = .unknown := rfl

theorem named_formal_container_destructor_is_safe :
    destructorVerdict (.containerElement .stableFormal) = .safe := rfl

theorem self_published_destructor_is_safe :
    destructorVerdict .selfPublished = .safe := rfl

-- ---- Summary withholding & ReleaseAfterEscape soundness conflict -----------

theorem formal_entry_never_synthesizes_plain_released :
    synthesizedSummary .formalOwnObject = .withheld ∧
      synthesizedSummary .formalOwnObject ≠ .plainReleased := by
  decide

theorem plain_released_summary_falsely_accuses_publishing_caller :
    callerAppliesSummary .published .plainReleased = .releaseAfterEscape ∧
      callerVerdict (callerAppliesSummary .published .plainReleased) = .provisionalUnsafe := by
  decide

theorem plain_released_conflicts_with_operational_unlink_then_release :
    callerVerdict (callerAppliesSummary .published .plainReleased) = .provisionalUnsafe ∧
      callerVerdict (callerAppliesSummary .published .unlinkAndRelease) = .safe := by
  decide

theorem withheld_summary_keeps_publishing_caller_fail_closed :
    callerAppliesSummary .published (synthesizedSummary .formalOwnObject) = .unknown ∧
      callerVerdict (callerAppliesSummary .published (synthesizedSummary .formalOwnObject)) =
        .unknown := by
  decide

theorem withheld_summary_never_certifies_safe_nor_falsely_accuses (st : CallerState)
    (h : st = .live ∨ st = .published) :
    callerVerdict (callerAppliesSummary st .withheld) = .unknown := by
  rcases h with rfl | rfl <;> rfl

end QCore.FormalEntryUnlink
