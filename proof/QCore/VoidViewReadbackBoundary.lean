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

import QCore.VoidViewReadback

/-!
# `void *` readback boundary: non-admitted store bases (card CG12-READBACK-NO-STORE-BASE)

Formal boundary for gateway rule 11j (`CG12-VOID-VIEW-READBACK`), implemented in
`crates/qcore-c-gateway/src/void_view.rs`, `legacy_void_view.rs`, `legacy_c.rs`,
and `legacy_transfer.rs`.

Reading a `void *` member `owner->data` back as a tracked identity is admitted
**only** when:
1. `owner` is an admitted aggregate store base (`aggregate_store::admitted_field`
   with `opaque_pointer`),
2. stored and read-back pointee types agree (no type punning),
3. neither the owner nor the member escapes the function body (no unmodeled
   callee, alias, or address-of reaches `owner` or `owner->data`), and
4. the flow resolves the field link on every path (`bound_read_resolves`), with
   no intervening uncontracted call (`poison`), partial link (`join`), or
   already-released child.

When `owner` is a formal parameter, a caller's object, an array element, or an
owner that escapes to another callee — or when an intervening uncontracted call
poisons the member's binding — the readback stays a **target-free borrowed
alias** (`targets = ∅, unknown = true`). It never fabricates or guesses an
owned identity, so passing the read-back pointer to a release (`x_free(p)`)
refuses fail-closed (`Unknown`), while read-only borrowed observation
(`observe(p)`) remains `Safe`.
-/

namespace QCore.VoidViewReadbackBoundary

open QCore.VoidViewReadback

/-- Classification of the owner `R` in a `void *` member readback `R->F`. -/
inductive OwnerOrigin where
  /-- A formal parameter (`struct S *formal`): excluded by `store_bases`. -/
  | formal
  /-- A caller's object (not freshly acquired in this body). -/
  | callerObject
  /-- An array element (`arr[i]` / `elem` loaded from a container). -/
  | arrayElement
  /-- A local store base that escapes to another callee, alias, or cast. -/
  | escapedOwner
  /-- An admitted aggregate store base that stays within the body. -/
  | admittedStoreBase
  deriving DecidableEq, Repr

/-- Whether `aggregate_store::admitted_field` admits `origin` as a store base. -/
def isAdmittedStoreBase : OwnerOrigin → Bool
  | .admittedStoreBase => true
  | .escapedOwner => true
  | .formal => false
  | .callerObject => false
  | .arrayElement => false

/-- Whether `body_facts` marks `origin` as escaping (`owner_escapes`). -/
def ownerEscapesOf : OwnerOrigin → Bool
  | .escapedOwner => true
  | _ => false

/-- The pointer binding produced for the readback destination `p = owner->data`. -/
inductive BindingOutcome where
  /-- The member's stored live identity `id` is recovered. -/
  | tracked (id : Nat)
  /-- Target-free borrowed alias (`targets = ∅, unknown = true`): no identity guessed. -/
  | borrowedTargetFree
  /-- Type punning: the readback statement itself is refused. -/
  | refusedPun
  deriving DecidableEq, Repr

/-- Abstract verdict for a subsequent custody action on the read-back pointer. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Full readback outcome combining `decideReadback` (static premises 1–4) and
`readback` (flow premise 5, `bound_read_resolves`). -/
def readbackOutcome
    (origin : OwnerOrigin)
    (typesAgree : Bool)
    (memberEscapes : Bool)
    (st : QCore.VoidViewReadback.State) : BindingOutcome :=
  match decideReadback (isAdmittedStoreBase origin) typesAgree (ownerEscapesOf origin) memberEscapes with
  | .identity =>
    match QCore.VoidViewReadback.readback st with
    | some id => .tracked id
    | none => .borrowedTargetFree
  | .pun => .refusedPun
  | .noStoreBase => .borrowedTargetFree
  | .ownerEscapes => .borrowedTargetFree
  | .memberEscapes => .borrowedTargetFree

/-- Verdict when the read-back pointer is passed to a `Released` callee (`x_free(p)`).
Only a tracked identity can discharge a release; a target-free borrowed alias
refuses fail-closed (`Unknown`). -/
def releaseVerdict : BindingOutcome → Verdict
  | .tracked _ => .safe
  | .borrowedTargetFree => .unknown
  | .refusedPun => .unknown

/-- Verdict when the read-back pointer is passed to a `Borrowed` callee (`observe(p)`).
Both a tracked identity and a target-free borrowed alias are admitted for
read-only borrowed use; a type-pun refusal stays `Unknown`. -/
def borrowVerdict : BindingOutcome → Verdict
  | .tracked _ => .safe
  | .borrowedTargetFree => .safe
  | .refusedPun => .unknown

/-! ## 1. Non-admitted owners stay target-free borrowed aliases -/

/-- A formal owner is never an admitted store base: reading `formal->data`
always stays a target-free borrowed alias. -/
theorem formal_owner_stays_borrowed_target_free
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    readbackOutcome .formal typesAgree memberEscapes st = .borrowedTargetFree := by
  simp [readbackOutcome, isAdmittedStoreBase, decideReadback]

/-- A caller's object is never an admitted store base: reading `caller->data`
always stays a target-free borrowed alias. -/
theorem caller_object_owner_stays_borrowed_target_free
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    readbackOutcome .callerObject typesAgree memberEscapes st = .borrowedTargetFree := by
  simp [readbackOutcome, isAdmittedStoreBase, decideReadback]

/-- An array element is never an admitted store base: reading `elem->data`
always stays a target-free borrowed alias. -/
theorem array_element_owner_stays_borrowed_target_free
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    readbackOutcome .arrayElement typesAgree memberEscapes st = .borrowedTargetFree := by
  simp [readbackOutcome, isAdmittedStoreBase, decideReadback]

/-- An owner that reaches another callee (`escapedOwner`) never recovers a
tracked identity; when types agree it stays a target-free borrowed alias. -/
theorem escaped_owner_stays_borrowed_target_free
    (memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    readbackOutcome .escapedOwner true memberEscapes st = .borrowedTargetFree := by
  simp [readbackOutcome, isAdmittedStoreBase, ownerEscapesOf, decideReadback]

/-- No non-admitted owner (`isAdmittedStoreBase origin = false`) can ever
fabricate or guess a tracked identity. -/
theorem non_admitted_owner_never_fabricates_identity
    (origin : OwnerOrigin) (h : isAdmittedStoreBase origin = false)
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) (id : Nat) :
    readbackOutcome origin typesAgree memberEscapes st ≠ .tracked id := by
  simp [readbackOutcome, h, decideReadback]

/-- An escaped owner never fabricates a tracked identity, regardless of type
agreement or member escape. -/
theorem escaped_owner_never_fabricates_identity
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) (id : Nat) :
    readbackOutcome .escapedOwner typesAgree memberEscapes st ≠ .tracked id := by
  cases typesAgree <;> simp [readbackOutcome, isAdmittedStoreBase, ownerEscapesOf, decideReadback]

/-! ## 2. Intervening uncontracted calls invalidate readback -/

/-- After an intervening uncontracted call (`Event.poison`) with no subsequent
admitted store, readback from an admitted store base stays a target-free
borrowed alias. -/
theorem intervening_callee_poison_stays_borrowed_target_free
    (st : QCore.VoidViewReadback.State) (tail : List Event)
    (noStore : ∀ n, Event.store n ∉ tail) :
    readbackOutcome .admittedStoreBase true false
      (QCore.VoidViewReadback.run (QCore.VoidViewReadback.step st .poison) tail) =
      .borrowedTargetFree := by
  have hnone := an_intervening_unknown_store_yields_no_identity st tail noStore
  simp [readbackOutcome, isAdmittedStoreBase, ownerEscapesOf, decideReadback, hnone]

/-- After an intervening uncontracted call (`Event.poison`) with no subsequent
admitted store, no owner origin can recover a tracked identity. -/
theorem intervening_callee_never_fabricates_identity
    (origin : OwnerOrigin) (typesAgree memberEscapes : Bool)
    (st : QCore.VoidViewReadback.State) (tail : List Event)
    (noStore : ∀ n, Event.store n ∉ tail) (id : Nat) :
    readbackOutcome origin typesAgree memberEscapes
      (QCore.VoidViewReadback.run (QCore.VoidViewReadback.step st .poison) tail) ≠
      .tracked id := by
  have hnone := an_intervening_unknown_store_yields_no_identity st tail noStore
  unfold readbackOutcome
  cases decideReadback (isAdmittedStoreBase origin) typesAgree (ownerEscapesOf origin) memberEscapes <;>
    simp [hnone]

/-! ## 3. Releasing a target-free borrowed alias refuses fail-closed -/

/-- Releasing a target-free borrowed alias always yields `Unknown` (fail-closed). -/
theorem release_of_borrowed_target_free_refuses_fail_closed :
    releaseVerdict .borrowedTargetFree = .unknown := rfl

/-- Releasing a pointer read back from any non-admitted owner refuses fail-closed. -/
theorem release_after_non_admitted_readback_refuses_fail_closed
    (origin : OwnerOrigin) (h : isAdmittedStoreBase origin = false)
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    releaseVerdict (readbackOutcome origin typesAgree memberEscapes st) = .unknown := by
  simp [readbackOutcome, h, decideReadback, releaseVerdict]

/-- Releasing a pointer read back from an escaped owner refuses fail-closed. -/
theorem release_after_escaped_owner_readback_refuses_fail_closed
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    releaseVerdict (readbackOutcome .escapedOwner typesAgree memberEscapes st) = .unknown := by
  cases typesAgree <;>
    simp [readbackOutcome, isAdmittedStoreBase, ownerEscapesOf, decideReadback, releaseVerdict]

/-- Releasing a pointer read back after an intervening uncontracted call refuses
fail-closed. -/
theorem release_after_intervening_callee_refuses_fail_closed
    (origin : OwnerOrigin) (typesAgree memberEscapes : Bool)
    (st : QCore.VoidViewReadback.State) (tail : List Event)
    (noStore : ∀ n, Event.store n ∉ tail) :
    releaseVerdict (readbackOutcome origin typesAgree memberEscapes
      (QCore.VoidViewReadback.run (QCore.VoidViewReadback.step st .poison) tail)) = .unknown := by
  have hnone := an_intervening_unknown_store_yields_no_identity st tail noStore
  unfold readbackOutcome
  cases decideReadback (isAdmittedStoreBase origin) typesAgree (ownerEscapesOf origin) memberEscapes <;>
    simp [hnone, releaseVerdict]

/-! ## 4. Positive controls: read-only borrow and sound admitted readback -/

/-- Borrowing (`observe(p)`) a pointer read back from a formal owner is `Safe`. -/
theorem borrow_of_formal_readback_is_safe
    (typesAgree memberEscapes : Bool) (st : QCore.VoidViewReadback.State) :
    borrowVerdict (readbackOutcome .formal typesAgree memberEscapes st) = .safe := by
  simp [formal_owner_stays_borrowed_target_free, borrowVerdict]

/-- Readback from an admitted store base right after an admitted store of a live
child soundly recovers that stored identity. -/
theorem admitted_store_base_recovers_stored_identity
    (st : QCore.VoidViewReadback.State) (n : Nat) (live : n ∉ st.released) :
    readbackOutcome .admittedStoreBase true false (QCore.VoidViewReadback.step st (.store n)) =
      .tracked n := by
  have hrb := a_readback_returns_the_stored_identity st n live
  simp [readbackOutcome, isAdmittedStoreBase, ownerEscapesOf, decideReadback, hrb]

/-- Soundness converse: whenever readback from `init` recovers `.tracked n`,
the owner must be an admitted store base, types must agree, the member must not
escape, and `Event.store n` must have occurred in the trace. -/
theorem admitted_store_base_readback_sound
    (origin : OwnerOrigin) (typesAgree memberEscapes : Bool)
    (es : List Event) (n : Nat)
    (h : readbackOutcome origin typesAgree memberEscapes
           (QCore.VoidViewReadback.run init es) = .tracked n) :
    origin = .admittedStoreBase ∧
      typesAgree = true ∧
      memberEscapes = false ∧
      Event.store n ∈ es := by
  unfold readbackOutcome at h
  cases hd : decideReadback (isAdmittedStoreBase origin) typesAgree (ownerEscapesOf origin) memberEscapes with
  | identity =>
    rw [hd] at h
    cases hr : QCore.VoidViewReadback.readback (QCore.VoidViewReadback.run init es) with
    | none => simp [hr] at h
    | some m =>
      rw [hr] at h
      injection h with hmn
      subst hmn
      have hprem := (identity_exactly_when
        (isAdmittedStoreBase origin) typesAgree (ownerEscapesOf origin) memberEscapes).mp hd
      rcases hprem with ⟨hbase, hty, hoesc, hmesc⟩
      have horigin : origin = .admittedStoreBase := by
        cases origin <;> simp [isAdmittedStoreBase, ownerEscapesOf] at hbase hoesc ⊢
      exact ⟨horigin, hty, hmesc, a_readback_returns_only_a_stored_identity es m hr⟩
  | noStoreBase => rw [hd] at h; cases h
  | pun => rw [hd] at h; cases h
  | ownerEscapes => rw [hd] at h; cases h
  | memberEscapes => rw [hd] at h; cases h

/-! ## 5. Non-vacuity concrete witnesses -/

theorem witness_formal_owner_release_unknown :
    releaseVerdict (readbackOutcome .formal true false (QCore.VoidViewReadback.run init [.store 1])) =
      .unknown := by decide

theorem witness_formal_owner_borrow_safe :
    borrowVerdict (readbackOutcome .formal true false init) = .safe := by decide

theorem witness_array_element_release_unknown :
    releaseVerdict (readbackOutcome .arrayElement true false (QCore.VoidViewReadback.run init [.store 1])) =
      .unknown := by decide

theorem witness_escaped_owner_release_unknown :
    releaseVerdict (readbackOutcome .escapedOwner true false (QCore.VoidViewReadback.run init [.store 1])) =
      .unknown := by decide

theorem witness_intervening_poison_release_unknown :
    releaseVerdict (readbackOutcome .admittedStoreBase true false
      (QCore.VoidViewReadback.run init [.store 1, .poison])) = .unknown := by decide

theorem witness_admitted_store_base_recovers_and_releases_safe :
    readbackOutcome .admittedStoreBase true false (QCore.VoidViewReadback.run init [.store 1]) =
      .tracked 1 ∧
    releaseVerdict (readbackOutcome .admittedStoreBase true false
      (QCore.VoidViewReadback.run init [.store 1])) = .safe := by decide

end QCore.VoidViewReadbackBoundary
