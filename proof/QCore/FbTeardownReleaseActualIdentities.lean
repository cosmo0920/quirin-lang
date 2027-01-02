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

/-!
# Declared Fluent Bit destroyer release actual identities (card `FB-TEARDOWN-RELEASE-ACTUAL-IDENTITIES`)

Formalizes the fail-closed actual-identity binding rules for declared Fluent Bit
teardown destroyers (`fluent_bit/teardown_destroy.qv`):

1. **Plain destroyer (`resource_released(p, nonnull/nullable)`)**:
   - Decides `AnalysisStatus.safe` when the released actual is a settled live
     local (or already-unlinked local) whose nullability satisfies the contract.
   - Fails closed to `AnalysisStatus.unknown` (never `safe`) when the actual is
     an unbound caller formal, a poisoned formal, an un-unlinked list entry,
     an unbound member read (such as `ic->task` or `ins->singleplex_queue`),
     or a nullable local passed to a non-null destroyer.
2. **Element destroyer (`resource_unpublished(p, M)` beside `resource_released(p, ...)`)**:
   - Decides `AnalysisStatus.safe` only when the actual is:
     (a) a settled live local whose link member `M` was self-initialised on
         every arriving path (rules 43 + 46 `held_admits`), and whose
         nullability satisfies the contract;
     (b) a local published into a caller/static container through the exact
         same link member `M` (rule 34 + FBA-4 `published_admits`); or
     (c) an admitted safe-iteration list entry whose `container_of` binding
         names the exact same link member `M` (rules 10f(2) + 43 + 46
         `foreign_admits`).
   - Fails closed to `AnalysisStatus.unknown` (never `safe`) for:
     - any unbound caller formal or poisoned formal;
     - any un-unlinked / unadmitted list entry;
     - any unbound member read;
     - any link-member mismatch or missing declared link member;
     - any already-unlinked local (no second unlink).
3. **Composition soundness**:
   - Joining any fail-closed `unknown` destroyer result with any other verdict
     in the four-value lattice (`§L21.2`) never yields `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs` (`apply_destroyers`, `apply_with`, `entry`, `settled_site`)
* `crates/qcore-c-gateway/src/legacy_element_release.rs` (`destroyer_takes_held`)
* `crates/qcore-c-gateway/src/legacy_link_member.rs` (`foreign_admits`, `held_admits`, `published_admits`)
* `crates/qcore-c-gateway/src/legacy_member_move_out.rs` (`decide`, `reading`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`apply_contract_call`, `apply_resource_action`)
* `crates/qcore-c-gateway/tests/fb_teardown_release_actual_identities.rs`
-/

namespace QCore.FbTeardownReleaseActualIdentities

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Destroyer contracts and released actual identities -/

/-- Intrusive list link member name (finite alphabet, avoiding string order). -/
inductive LinkMember where
  | head
  | rotateHead
  | other
  deriving DecidableEq, Repr

/-- Contract shape of a declared teardown destroyer. -/
inductive DestroyerContract where
  /-- Plain destroyer: `resource_released(p, nonnull/nullable)` only. -/
  | plain (nullable : Bool)
  /-- Element destroyer: `resource_unpublished(p, link)` + `resource_released(p, nonnull/nullable)`. -/
  | element (declLink : Option LinkMember) (nullable : Bool)
  deriving DecidableEq, Repr

/-- Abstract identity classification of the actual expression handed to a
    declared destroyer's released parameter. -/
inductive ActualBinding where
  /-- Settled live local allocation, never published or unlinked.
      `mayBeNull` records whether a null-check obligation remains;
      `linkInit` records the single link member self-initialised on all paths. -/
  | boundLocal (mayBeNull : Bool) (linkInit : Option LinkMember)
  /-- Live local that was already unlinked on an arriving path. -/
  | alreadyUnlinkedLocal (mayBeNull : Bool)
  /-- Local published into a caller/static container through `pubMember`. -/
  | publishedLocal (pubMember : Option LinkMember)
  /-- Admitted foreign element from a safe iteration over a formal's container,
      with every `container_of` binding naming `iterMember`. -/
  | admittedListEntry (iterMember : LinkMember)
  /-- Un-unlinked / unadmitted list entry (non-safe iteration, non-formal root,
      or raw `mk_list_entry` without container admission). -/
  | unadmittedListEntry
  /-- Caller's formal parameter with no settled binding in this body. -/
  | unboundFormal
  /-- Formal parameter whose binding was poisoned (`unknown = true`) by an
      earlier unmodelled step. -/
  | poisonedFormal
  /-- Unbound indirect member read (e.g. `ic->task`, `ins->singleplex_queue`)
      with no decided move-out binding (`Entry::Unnamed`). -/
  | unboundMemberRead
  deriving DecidableEq, Repr

/-! ## 3. Link-member admission predicates (rules 34, 43, 46, FBA-4) -/

/-- Exact match between a destroyer's declared link member and an observed member. -/
def linkMemberMatches (declLink : Option LinkMember) (observed : Option LinkMember) : Bool :=
  match declLink, observed with
  | some m1, some m2 => m1 == m2
  | _, _ => false

/-- Nullability check for `resource_released(p, nullable)`. -/
def nullabilityAdmits (contractNullable : Bool) (actualMayBeNull : Bool) : Bool :=
  contractNullable || !actualMayBeNull

/-- Fail-closed destroyer decision on one released actual. -/
def decideDestroyer (contract : DestroyerContract) (actual : ActualBinding) : AnalysisStatus :=
  match contract, actual with
  -- Plain destroyer (`resource_released` only).
  | .plain nullable, .boundLocal mayBeNull _ =>
      if nullabilityAdmits nullable mayBeNull then .safe else .unknown
  | .plain nullable, .alreadyUnlinkedLocal mayBeNull =>
      if nullabilityAdmits nullable mayBeNull then .safe else .unknown
  | .plain _, .publishedLocal _ =>
      -- Releasing a still-published (escaped) object without unlinking.
      .unsafe_
  | .plain _, .admittedListEntry _ =>
      -- Plain destroyer does not unlink; the list entry has no bound identity.
      .unknown
  | .plain _, .unadmittedListEntry => .unknown
  | .plain _, .unboundFormal => .unknown
  | .plain _, .poisonedFormal => .unknown
  | .plain _, .unboundMemberRead => .unknown

  -- Element destroyer (`resource_unpublished` + `resource_released`).
  | .element declLink nullable, .boundLocal mayBeNull linkInit =>
      if linkMemberMatches declLink linkInit && nullabilityAdmits nullable mayBeNull then
        .safe
      else
        .unknown
  | .element _ _, .alreadyUnlinkedLocal _ =>
      -- Rule 43: an already-unlinked local cannot be unlinked a second time.
      .unknown
  | .element declLink _, .publishedLocal pubMember =>
      -- Rule 34 + FBA-4: declared link member must match publication member.
      if linkMemberMatches declLink pubMember then .safe else .unknown
  | .element declLink _, .admittedListEntry iterMember =>
      -- Rules 10f(2) + 43 + 46: declared link member must match container_of member.
      if linkMemberMatches declLink (some iterMember) then .safe else .unknown
  | .element _ _, .unadmittedListEntry => .unknown
  | .element _ _, .unboundFormal => .unknown
  | .element _ _, .poisonedFormal => .unknown
  | .element _ _, .unboundMemberRead => .unknown

/-! ## 4. Fail-closed theorems for unbound actuals -/

theorem unboundFormal_always_unknown (c : DestroyerContract) :
    decideDestroyer c .unboundFormal = .unknown := by
  cases c <;> rfl

theorem unboundFormal_never_safe (c : DestroyerContract) :
    decideDestroyer c .unboundFormal ≠ .safe := by
  rw [unboundFormal_always_unknown]
  decide

theorem poisonedFormal_always_unknown (c : DestroyerContract) :
    decideDestroyer c .poisonedFormal = .unknown := by
  cases c <;> rfl

theorem poisonedFormal_never_safe (c : DestroyerContract) :
    decideDestroyer c .poisonedFormal ≠ .safe := by
  rw [poisonedFormal_always_unknown]
  decide

theorem unadmittedListEntry_always_unknown (c : DestroyerContract) :
    decideDestroyer c .unadmittedListEntry = .unknown := by
  cases c <;> rfl

theorem unadmittedListEntry_never_safe (c : DestroyerContract) :
    decideDestroyer c .unadmittedListEntry ≠ .safe := by
  rw [unadmittedListEntry_always_unknown]
  decide

theorem unboundMemberRead_always_unknown (c : DestroyerContract) :
    decideDestroyer c .unboundMemberRead = .unknown := by
  cases c <;> rfl

theorem unboundMemberRead_never_safe (c : DestroyerContract) :
    decideDestroyer c .unboundMemberRead ≠ .safe := by
  rw [unboundMemberRead_always_unknown]
  decide

theorem plain_destroyer_on_list_entry_unknown (nullable : Bool) (m : LinkMember) :
    decideDestroyer (.plain nullable) (.admittedListEntry m) = .unknown := by
  rfl

theorem element_destroyer_without_declared_link_never_safe
    (nullable : Bool) (actual : ActualBinding) :
    decideDestroyer (.element none nullable) actual ≠ .safe := by
  cases actual <;> simp [decideDestroyer, linkMemberMatches]

theorem element_destroyer_mismatched_list_entry_unknown
    (nullable : Bool) (m1 m2 : LinkMember) (h : m1 ≠ m2) :
    decideDestroyer (.element (some m1) nullable) (.admittedListEntry m2) = .unknown := by
  have hbeq : (m1 == m2) = false := beq_false_of_ne h
  simp [decideDestroyer, linkMemberMatches, hbeq]

theorem element_destroyer_mismatched_published_unknown
    (nullable : Bool) (m1 m2 : LinkMember) (h : m1 ≠ m2) :
    decideDestroyer (.element (some m1) nullable) (.publishedLocal (some m2)) = .unknown := by
  have hbeq : (m1 == m2) = false := beq_false_of_ne h
  simp [decideDestroyer, linkMemberMatches, hbeq]

theorem element_destroyer_uninitialised_held_local_unknown
    (declLink : Option LinkMember) (nullable mayBeNull : Bool) :
    decideDestroyer (.element declLink nullable) (.boundLocal mayBeNull none) = .unknown := by
  cases declLink <;> simp [decideDestroyer, linkMemberMatches]

theorem element_destroyer_already_unlinked_unknown
    (declLink : Option LinkMember) (nullable mayBeNull : Bool) :
    decideDestroyer (.element declLink nullable) (.alreadyUnlinkedLocal mayBeNull) = .unknown := by
  rfl

theorem nullable_local_nonnull_plain_destroyer_unknown (linkInit : Option LinkMember) :
    decideDestroyer (.plain false) (.boundLocal true linkInit) = .unknown := by
  rfl

theorem nullable_local_nonnull_element_destroyer_unknown
    (declLink linkInit : Option LinkMember) :
    decideDestroyer (.element declLink false) (.boundLocal true linkInit) = .unknown := by
  cases declLink <;> cases linkInit <;> simp [decideDestroyer, linkMemberMatches, nullabilityAdmits]

/-! ## 5. Positive-control theorems (bound and admitted actuals certify `Safe`) -/

theorem boundLocal_nonnull_plain_destroyer_safe
    (nullable : Bool) (linkInit : Option LinkMember) :
    decideDestroyer (.plain nullable) (.boundLocal false linkInit) = .safe := by
  cases nullable <;> rfl

theorem alreadyUnlinkedLocal_nonnull_plain_destroyer_safe (nullable : Bool) :
    decideDestroyer (.plain nullable) (.alreadyUnlinkedLocal false) = .safe := by
  cases nullable <;> rfl

theorem boundLocal_matching_link_init_element_destroyer_safe
    (m : LinkMember) (nullable : Bool) :
    decideDestroyer (.element (some m) nullable) (.boundLocal false (some m)) = .safe := by
  cases m <;> cases nullable <;> rfl

theorem publishedLocal_matching_member_element_destroyer_safe
    (m : LinkMember) (nullable : Bool) :
    decideDestroyer (.element (some m) nullable) (.publishedLocal (some m)) = .safe := by
  cases m <;> cases nullable <;> rfl

theorem admittedListEntry_matching_member_element_destroyer_safe
    (m : LinkMember) (nullable : Bool) :
    decideDestroyer (.element (some m) nullable) (.admittedListEntry m) = .safe := by
  cases m <;> cases nullable <;> rfl

/-! ## 6. Enclosing caller composition soundness -/

theorem caller_with_unbound_actual_never_safe
    (other : AnalysisStatus) (c : DestroyerContract) :
    joinStatus other (decideDestroyer c .unboundFormal) ≠ .safe ∧
    joinStatus other (decideDestroyer c .poisonedFormal) ≠ .safe ∧
    joinStatus other (decideDestroyer c .unadmittedListEntry) ≠ .safe ∧
    joinStatus other (decideDestroyer c .unboundMemberRead) ≠ .safe := by
  rw [unboundFormal_always_unknown, poisonedFormal_always_unknown,
      unadmittedListEntry_always_unknown, unboundMemberRead_always_unknown]
  exact ⟨joinStatus_unknown_never_safe other,
         joinStatus_unknown_never_safe other,
         joinStatus_unknown_never_safe other,
         joinStatus_unknown_never_safe other⟩

/-! ## 7. Concrete conformance witness (matching the Rust integration tests) -/

theorem concrete_fb_teardown_release_actual_identities_witness :
    -- Positive controls: bound local, published local, safe-iterated matching entry.
    decideDestroyer (.plain false) (.boundLocal false none) = .safe ∧
    decideDestroyer (.element (some .head) false) (.publishedLocal (some .head)) = .safe ∧
    decideDestroyer (.element (some .head) false) (.admittedListEntry .head) = .safe ∧
    decideDestroyer (.element (some .head) false) (.boundLocal false (some .head)) = .safe ∧
    -- Fail-closed refusals: unbound formal, un-unlinked list entry, mismatched member,
    -- unbound member read, nullable local at non-null destroyer.
    decideDestroyer (.plain false) .unboundFormal = .unknown ∧
    decideDestroyer (.element (some .head) false) .unboundFormal = .unknown ∧
    decideDestroyer (.plain false) (.admittedListEntry .head) = .unknown ∧
    decideDestroyer (.element (some .head) false) (.admittedListEntry .rotateHead) = .unknown ∧
    decideDestroyer (.plain false) .unboundMemberRead = .unknown ∧
    decideDestroyer (.plain false) (.boundLocal true none) = .unknown := by
  decide

end QCore.FbTeardownReleaseActualIdentities
