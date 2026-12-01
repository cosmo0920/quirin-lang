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

import QCore.DerefDecomposition

/-!
# Liveness is unconditional: a nullable owner does not back `quant live #B;` (card QUANT-LIVE-NULLABLE-OWNER)

Source: the ATS2 composable-contracts review (2026-12-01), §3, "Agreement
between properties". The language specification (§L07.4) read `quant live #B;`
against `resource_owned(B, nonnull)`; the contract specification (C09.3) and
the audit-route gate (`check_live_backing`) accepted any `resource_owned`
position, nullable included. Under C04.2 the NULL branch of
`resource_owned(B, nullable)` owes no live resource.

The definition chosen, fail-closed: **liveness is unconditional**. The part
`quant live #B;` means the identity behind every actual is live
(`QCore.DerefDecomposition.liveness`), which NULL fails, since NULL names no
identity (`Ptr.live .null = false`). This is the reading the existing model,
the shorthand (whose existence part already demands non-NULL), the result
form (`quant live #result` needs `resource_return_owned(nonnull)`) and the
hand-off binder (`resource_owned(P, nonnull)`) already share.

The custody admission of a position (C04.2, `ownerAdmits`): a non-NULL owner's
actual is a live identity; a nullable owner's actual is NULL or a live
identity. The gate backs a liveness part exactly when the position's admission
entails liveness of every admitted actual (`backs_iff_admission_entails_liveness`),
which is the non-NULL owner alone. The guarded reading (live on the non-NULL
branch only) is what a nullable owner already gives
(`a_nullable_owner_is_live_on_the_non_null_branch`); stating it is not
`quant live #B;`, and no clause spells it.

Vectors match `crates/qcore-contract/tests/deref_parts.rs`
(`a_nullable_owner_does_not_back_a_liveness_part`) and the gateway fixture
in `crates/qcore-c-gateway/tests/deref_parts_null.rs` (a caller passing NULL,
a caller passing a live object, both owner nullabilities).
-/

namespace QCore.QuantLiveNullableOwner

open QCore.DerefDecomposition (Ptr existence liveness)

/-- The nullability of a `resource_owned(B, _)` position. -/
inductive OwnerNullability where
  | nonnull
  | nullable
  deriving DecidableEq, Repr

/-- What custody admits at a `resource_owned` position (C04.2): a non-NULL
owner's actual is a live identity; a nullable owner's actual is NULL (a branch
that owes no live resource) or a live identity. -/
def ownerAdmits : OwnerNullability → Ptr → Prop
  | .nonnull, p => liveness p
  | .nullable, p => p = .null ∨ liveness p

/-- The gate (`check_live_backing`): a liveness part is backed by a
`resource_owned` position only when that position is non-NULL. -/
def backs : OwnerNullability → Bool
  | .nonnull => true
  | .nullable => false

/-- NULL fails liveness: it names no identity. -/
theorem null_fails_liveness : ¬ liveness .null := by decide

/-- A non-NULL owner's admission entails the liveness part. -/
theorem a_nonnull_owner_entails_liveness (p : Ptr) (h : ownerAdmits .nonnull p) :
    liveness p := h

/-- A nullable owner admits NULL, which fails the liveness part: the
nullable admission does not entail it. -/
theorem a_nullable_owner_admits_a_non_live_actual :
    ownerAdmits .nullable .null ∧ ¬ liveness .null :=
  ⟨Or.inl rfl, null_fails_liveness⟩

/-- **The gate is exact.** A position backs a liveness part iff every actual
its admission allows is live. -/
theorem backs_iff_admission_entails_liveness (o : OwnerNullability) :
    backs o = true ↔ ∀ p, ownerAdmits o p → liveness p := by
  cases o with
  | nonnull => exact ⟨fun _ p h => h, fun _ => rfl⟩
  | nullable =>
      refine ⟨fun h => by simp [backs] at h, fun h => ?_⟩
      exact absurd (h .null (Or.inl rfl)) null_fails_liveness

/-- **Soundness of a backed part.** Whatever the actual, a backed part's
liveness holds of every actual custody admits. -/
theorem a_backed_part_holds (o : OwnerNullability) (p : Ptr) (hb : backs o = true)
    (ha : ownerAdmits o p) : liveness p :=
  (backs_iff_admission_entails_liveness o).mp hb p ha

/-- The guarded reading, which a nullable owner already gives: on the non-NULL
branch the actual is live, and the NULL branch owes nothing. -/
theorem a_nullable_owner_is_live_on_the_non_null_branch (p : Ptr)
    (ha : ownerAdmits .nullable p) (hne : existence p) : liveness p := by
  rcases ha with h | h
  · subst h; exact absurd hne (by decide)
  · exact h

/-- A live object passed to either owner: both admissions hold and the part
holds (the caller passing a live object). -/
def liveObject : Ptr := .into 1 QCore.BorrowLiveness.Status.liveOnly

/-- **Vectors**, matching the Rust tests: the gate backs the non-NULL owner and
refuses the nullable one; a caller passing NULL is admitted by the nullable
owner alone and fails liveness; a caller passing a live object is admitted by
both and is live. -/
theorem vectors :
    backs .nonnull = true ∧ backs .nullable = false ∧
      (ownerAdmits .nullable .null ∧ ¬ ownerAdmits .nonnull .null ∧ ¬ liveness .null) ∧
      (ownerAdmits .nonnull liveObject ∧ ownerAdmits .nullable liveObject ∧
        liveness liveObject) := by
  have hlive : liveness liveObject := by decide
  exact ⟨rfl, rfl, ⟨Or.inl rfl, null_fails_liveness, null_fails_liveness⟩,
    ⟨hlive, Or.inr hlive, hlive⟩⟩

end QCore.QuantLiveNullableOwner
