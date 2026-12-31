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

import QCore.ScalarTypedErrors

/-! Exhaustive `ArithmeticError` variant inspection (card
`W48-QR-ERROR-VARIANT-INSPECTION`).

Models `match e { ArithmeticError::Overflow => … ArithmeticError::DivisionByZero => …
ArithmeticError::OutOfRange => … }` on `source.scalar-calls.v1`:

* `errorTag` maps each `ArithError` variant to its C11 integer tag
  (`1 = Overflow`, `2 = DivisionByZero`, `3 = OutOfRange`), with a proven
  round-trip and injectivity;
* `evalMatchError` models the closed evaluator's variant dispatch, and
  `cDispatchTag` models the emitted C11 tag dispatch (`if (e == 1) … else if
  (e == 2) … else if (e == 3) … else exit(86)`);
* `c_dispatch_agrees_with_eval` proves exact agreement between closed
  evaluation and C11 tag dispatch for every `ArithError` variant, and
  `c_dispatch_invalid_tag_fails_closed` proves any non-variant tag fails closed;
* `checkErrorArms` models the fail-closed arm checker over raw arm lists
  (where `none` represents an unknown variant name) and proves that unknown
  variants, duplicate variants, and non-exhaustive arm lists are always
  refused (`none`), while any permutation of all 3 variants succeeds and
  routes each variant to its exact arm. -/
namespace QCore.ErrorVariantInspection

open QCore.ScalarTypedErrors

/-- The C11 runtime tag of each `ArithError` variant (`0` is reserved for `Ok`). -/
def errorTag : ArithError → Nat
  | .overflow => 1
  | .divisionByZero => 2
  | .outOfRange => 3

/-- Partial inverse from a C11 tag to an `ArithError` variant. -/
def errorOfTag : Nat → Option ArithError
  | 1 => some .overflow
  | 2 => some .divisionByZero
  | 3 => some .outOfRange
  | _ => none

theorem errorTag_roundtrip (e : ArithError) : errorOfTag (errorTag e) = some e := by
  cases e <;> rfl

theorem errorTag_injective {e₁ e₂ : ArithError} (h : errorTag e₁ = errorTag e₂) : e₁ = e₂ := by
  cases e₁ <;> cases e₂ <;> simp [errorTag] at h <;> rfl

/-- Closed evaluator dispatch on a checked exhaustive `MatchError`. -/
def evalMatchError {β : Type} (e : ArithError) (ov dz oor : β) : β :=
  match e with
  | .overflow => ov
  | .divisionByZero => dz
  | .outOfRange => oor

/-- Emitted C11 tag dispatch (`if (e == 1) … else if (e == 2) … else if (e == 3) … else exit(86)`). -/
def cDispatchTag {β : Type} (tag : Nat) (ov dz oor : β) : Option β :=
  if tag == 1 then some ov
  else if tag == 2 then some dz
  else if tag == 3 then some oor
  else none

theorem evalMatchError_overflow {β : Type} (ov dz oor : β) :
    evalMatchError .overflow ov dz oor = ov := rfl

theorem evalMatchError_divisionByZero {β : Type} (ov dz oor : β) :
    evalMatchError .divisionByZero ov dz oor = dz := rfl

theorem evalMatchError_outOfRange {β : Type} (ov dz oor : β) :
    evalMatchError .outOfRange ov dz oor = oor := rfl

/-- Closed evaluator variant dispatch agrees with emitted C11 tag dispatch for
every `ArithmeticError` variant. -/
theorem c_dispatch_agrees_with_eval {β : Type} (e : ArithError) (ov dz oor : β) :
    cDispatchTag (errorTag e) ov dz oor = some (evalMatchError e ov dz oor) := by
  cases e <;> rfl

/-- Any tag outside `{1, 2, 3}` hits the fail-closed `else { exit(86); }` branch. -/
theorem c_dispatch_invalid_tag_fails_closed {β : Type} (tag : Nat) (ov dz oor : β)
    (h1 : tag ≠ 1) (h2 : tag ≠ 2) (h3 : tag ≠ 3) :
    cDispatchTag tag ov dz oor = none := by
  unfold cDispatchTag
  simp [h1, h2, h3]

/-- Helper that folds raw `(Option ArithError, β)` arms into the three checked
slots, refusing unknown variants (`none`) and duplicate variants fail-closed. -/
def collectArms {β : Type} :
    List (Option ArithError × β) →
    Option β × Option β × Option β →
    Option (Option β × Option β × Option β)
  | [], acc => some acc
  | (none, _) :: _, _ => none
  | (some .overflow, body) :: rest, (none, dz, oor) =>
      collectArms rest (some body, dz, oor)
  | (some .overflow, _) :: _, (some _, _, _) => none
  | (some .divisionByZero, body) :: rest, (ov, none, oor) =>
      collectArms rest (ov, some body, oor)
  | (some .divisionByZero, _) :: _, (_, some _, _) => none
  | (some .outOfRange, body) :: rest, (ov, dz, none) =>
      collectArms rest (ov, dz, some body)
  | (some .outOfRange, _) :: _, (_, _, some _) => none

/-- Fail-closed arm checker: requires every variant of `ArithError` exactly
once, with no unknown variant and no duplicate variant. -/
def checkErrorArms {β : Type} (arms : List (Option ArithError × β)) : Option (β × β × β) :=
  match collectArms arms (none, none, none) with
  | some (some ov, some dz, some oor) => some (ov, dz, oor)
  | _ => none

private theorem collectArms_preserves_some {β : Type}
    (arms : List (Option ArithError × β))
    (ov dz oor ov' dz' oor' : Option β)
    (h : collectArms arms (ov, dz, oor) = some (ov', dz', oor')) :
    (ov.isSome → ov' = ov) ∧ (dz.isSome → dz' = dz) ∧ (oor.isSome → oor' = oor) := by
  induction arms generalizing ov dz oor with
  | nil =>
      simp [collectArms] at h
      rcases h with ⟨rfl, rfl, rfl⟩
      exact ⟨fun _ => rfl, fun _ => rfl, fun _ => rfl⟩
  | cons hd tl ih =>
      rcases hd with ⟨v, body⟩
      cases v with
      | none => simp [collectArms] at h
      | some e =>
          cases e with
          | overflow =>
              cases ov with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih (some body) dz oor h
                  exact ⟨by simp, hrec.2.1, hrec.2.2⟩
          | divisionByZero =>
              cases dz with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih ov (some body) oor h
                  exact ⟨hrec.1, by simp, hrec.2.2⟩
          | outOfRange =>
              cases oor with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih ov dz (some body) h
                  exact ⟨hrec.1, hrec.2.1, by simp⟩

private theorem collectArms_unknown_refuses {β : Type}
    (arms : List (Option ArithError × β)) (acc : Option β × Option β × Option β)
    (hmem : ∃ b, (none, b) ∈ arms) :
    collectArms arms acc = none := by
  induction arms generalizing acc with
  | nil =>
      rcases hmem with ⟨_, h⟩
      cases h
  | cons hd tl ih =>
      rcases hd with ⟨v, body⟩
      rcases acc with ⟨ov, dz, oor⟩
      cases v with
      | none => rfl
      | some e =>
          have htl : ∃ b, (none, b) ∈ tl := by
            rcases hmem with ⟨b, hb⟩
            rcases List.mem_cons.mp hb with heq | hmem'
            · injection heq with hv _
              cases hv
            · exact ⟨b, hmem'⟩
          cases e with
          | overflow =>
              cases ov with
              | some _ => rfl
              | none => exact ih (some body, dz, oor) htl
          | divisionByZero =>
              cases dz with
              | some _ => rfl
              | none => exact ih (ov, some body, oor) htl
          | outOfRange =>
              cases oor with
              | some _ => rfl
              | none => exact ih (ov, dz, some body) htl

/-- An arm list containing any unknown variant (`none`) is refused fail-closed. -/
theorem checkErrorArms_unknown_refuses {β : Type}
    (arms : List (Option ArithError × β))
    (hmem : ∃ b, (none, b) ∈ arms) :
    checkErrorArms arms = none := by
  unfold checkErrorArms
  rw [collectArms_unknown_refuses arms (none, none, none) hmem]

private theorem collectArms_missing_variant {β : Type}
    (arms : List (Option ArithError × β))
    (ov dz oor ov' dz' oor' : Option β)
    (h : collectArms arms (ov, dz, oor) = some (ov', dz', oor')) :
    ((∀ b, (some .overflow, b) ∉ arms) → ov' = ov) ∧
    ((∀ b, (some .divisionByZero, b) ∉ arms) → dz' = dz) ∧
    ((∀ b, (some .outOfRange, b) ∉ arms) → oor' = oor) := by
  induction arms generalizing ov dz oor with
  | nil =>
      simp [collectArms] at h
      rcases h with ⟨rfl, rfl, rfl⟩
      exact ⟨fun _ => rfl, fun _ => rfl, fun _ => rfl⟩
  | cons hd tl ih =>
      rcases hd with ⟨v, body⟩
      cases v with
      | none => simp [collectArms] at h
      | some e =>
          cases e with
          | overflow =>
              cases ov with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih (some body) dz oor h
                  refine ⟨?_, ?_, ?_⟩
                  · intro hno
                    exact False.elim (hno body (List.mem_cons_self ..))
                  · intro hno
                    exact hrec.2.1 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
                  · intro hno
                    exact hrec.2.2 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
          | divisionByZero =>
              cases dz with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih ov (some body) oor h
                  refine ⟨?_, ?_, ?_⟩
                  · intro hno
                    exact hrec.1 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
                  · intro hno
                    exact False.elim (hno body (List.mem_cons_self ..))
                  · intro hno
                    exact hrec.2.2 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
          | outOfRange =>
              cases oor with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have hrec := ih ov dz (some body) h
                  refine ⟨?_, ?_, ?_⟩
                  · intro hno
                    exact hrec.1 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
                  · intro hno
                    exact hrec.2.1 (fun b hb => hno b (List.mem_cons_of_mem _ hb))
                  · intro hno
                    exact False.elim (hno body (List.mem_cons_self ..))

/-- Any non-exhaustive arm list (missing at least one `ArithError` variant) is
refused fail-closed. -/
theorem checkErrorArms_nonexhaustive_refuses {β : Type}
    (arms : List (Option ArithError × β))
    (e : ArithError)
    (hmiss : ∀ b, (some e, b) ∉ arms) :
    checkErrorArms arms = none := by
  unfold checkErrorArms
  cases h : collectArms arms (none, none, none) with
  | none => rfl
  | some acc =>
      rcases acc with ⟨ov', dz', oor'⟩
      have hm := collectArms_missing_variant arms none none none ov' dz' oor' h
      cases e with
      | overflow =>
          have := hm.1 hmiss
          subst this
          rfl
      | divisionByZero =>
          have := hm.2.1 hmiss
          subst this
          cases ov' <;> rfl
      | outOfRange =>
          have := hm.2.2 hmiss
          subst this
          cases ov' <;> cases dz' <;> rfl

private theorem collectArms_length {β : Type}
    (arms : List (Option ArithError × β))
    (ov dz oor ov' dz' oor' : Option β)
    (h : collectArms arms (ov, dz, oor) = some (ov', dz', oor')) :
    arms.length + (if ov.isSome then 1 else 0) + (if dz.isSome then 1 else 0) + (if oor.isSome then 1 else 0) =
    (if ov'.isSome then 1 else 0) + (if dz'.isSome then 1 else 0) + (if oor'.isSome then 1 else 0) := by
  induction arms generalizing ov dz oor with
  | nil =>
      simp [collectArms] at h
      rcases h with ⟨rfl, rfl, rfl⟩
      simp
  | cons hd tl ih =>
      rcases hd with ⟨v, body⟩
      cases v with
      | none => simp [collectArms] at h
      | some e =>
          cases e with
          | overflow =>
              cases ov with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have := ih (some body) dz oor h
                  simp at this ⊢
                  omega
          | divisionByZero =>
              cases dz with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have := ih ov (some body) oor h
                  simp at this ⊢
                  omega
          | outOfRange =>
              cases oor with
              | some _ => simp [collectArms] at h
              | none =>
                  simp only [collectArms] at h
                  have := ih ov dz (some body) h
                  simp at this ⊢
                  omega

/-- Any arm list whose length is not 3 (too few or duplicate/extra arms) is
refused fail-closed. -/
theorem checkErrorArms_length_must_be_three {β : Type}
    (arms : List (Option ArithError × β))
    (hne : arms.length ≠ 3) :
    checkErrorArms arms = none := by
  unfold checkErrorArms
  cases h : collectArms arms (none, none, none) with
  | none => rfl
  | some acc =>
      rcases acc with ⟨ov', dz', oor'⟩
      have hlen := collectArms_length arms none none none ov' dz' oor' h
      cases ov' <;> cases dz' <;> cases oor' <;> simp at hlen ⊢
      exact absurd hlen hne

private def seenSlot {β : Type} (e : ArithError) (acc : Option β × Option β × Option β) : Bool :=
  match e with
  | .overflow => acc.1.isSome
  | .divisionByZero => acc.2.1.isSome
  | .outOfRange => acc.2.2.isSome

/-- If a variant appears twice in the arm list, `checkErrorArms` refuses fail-closed. -/
theorem checkErrorArms_duplicate_refuses {β : Type}
    (pre mid post : List (Option ArithError × β))
    (e : ArithError) (b₁ b₂ : β) :
    checkErrorArms (pre ++ (some e, b₁) :: mid ++ (some e, b₂) :: post) = none := by
  unfold checkErrorArms
  suffices ∀ (xs : List (Option ArithError × β)) (acc : Option β × Option β × Option β),
      seenSlot e acc = true →
      (∃ b, (some e, b) ∈ xs) →
      collectArms xs acc = none by
    have hsplit : ∀ (p q : List (Option ArithError × β)) (acc : Option β × Option β × Option β),
        collectArms (p ++ q) acc = (collectArms p acc).bind (collectArms q) := by
      intro p
      induction p with
      | nil => intro q acc; rfl
      | cons hd tl ih =>
          intro q acc
          rcases hd with ⟨v, body⟩
          rcases acc with ⟨ov, dz, oor⟩
          cases v with
          | none => rfl
          | some ev =>
              cases ev with
              | overflow =>
                  cases ov with
                  | some _ => rfl
                  | none => exact ih q (some body, dz, oor)
              | divisionByZero =>
                  cases dz with
                  | some _ => rfl
                  | none => exact ih q (ov, some body, oor)
              | outOfRange =>
                  cases oor with
                  | some _ => rfl
                  | none => exact ih q (ov, dz, some body)
    have hcol : collectArms (pre ++ (some e, b₁) :: (mid ++ (some e, b₂) :: post)) (none, none, none) = none := by
      rw [hsplit pre ((some e, b₁) :: (mid ++ (some e, b₂) :: post)) (none, none, none)]
      cases hpre : collectArms pre (none, none, none) with
      | none => rfl
      | some acc =>
          simp only [Option.bind]
          rcases acc with ⟨ov, dz, oor⟩
          have hmem : ∃ b, (some e, b) ∈ mid ++ (some e, b₂) :: post :=
            ⟨b₂, List.mem_append_right mid (List.mem_cons_self ..)⟩
          cases e with
          | overflow =>
              cases ov with
              | some _ => rfl
              | none =>
                  simp only [collectArms]
                  exact this (mid ++ (some .overflow, b₂) :: post) (some b₁, dz, oor) rfl hmem
          | divisionByZero =>
              cases dz with
              | some _ => rfl
              | none =>
                  simp only [collectArms]
                  exact this (mid ++ (some .divisionByZero, b₂) :: post) (ov, some b₁, oor) rfl hmem
          | outOfRange =>
              cases oor with
              | some _ => rfl
              | none =>
                  simp only [collectArms]
                  exact this (mid ++ (some .outOfRange, b₂) :: post) (ov, dz, some b₁) rfl hmem
    have hassoc : pre ++ (some e, b₁) :: mid ++ (some e, b₂) :: post =
        pre ++ (some e, b₁) :: (mid ++ (some e, b₂) :: post) := by
      simp [List.append_assoc]
    rw [hassoc, hcol]
  intro xs
  induction xs with
  | nil =>
      intro _ _ hmem
      rcases hmem with ⟨_, h⟩
      cases h
  | cons hd tl ih =>
      intro acc hseen hmem
      rcases hd with ⟨v, body⟩
      rcases acc with ⟨ov, dz, oor⟩
      cases v with
      | none => rfl
      | some ev =>
          cases heq : decide (ev = e) with
          | true =>
              have : ev = e := of_decide_eq_true heq
              subst this
              cases ev with
              | overflow =>
                  cases ov with
                  | none => simp [seenSlot] at hseen
                  | some _ => rfl
              | divisionByZero =>
                  cases dz with
                  | none => simp [seenSlot] at hseen
                  | some _ => rfl
              | outOfRange =>
                  cases oor with
                  | none => simp [seenSlot] at hseen
                  | some _ => rfl
          | false =>
              have hne : ev ≠ e := of_decide_eq_false heq
              have htl : ∃ b, (some e, b) ∈ tl := by
                rcases hmem with ⟨b, hb⟩
                rcases List.mem_cons.mp hb with hhd | htl'
                · injection hhd with hv _
                  injection hv with hve
                  exact False.elim (hne hve.symm)
                · exact ⟨b, htl'⟩
              cases ev with
              | overflow =>
                  cases ov with
                  | some _ => rfl
                  | none =>
                      apply ih (some body, dz, oor) _ htl
                      cases e <;> simp_all [seenSlot]
              | divisionByZero =>
                  cases dz with
                  | some _ => rfl
                  | none =>
                      apply ih (ov, some body, oor) _ htl
                      cases e <;> simp_all [seenSlot]
              | outOfRange =>
                  cases oor with
                  | some _ => rfl
                  | none =>
                      apply ih (ov, dz, some body) _ htl
                      cases e <;> simp_all [seenSlot]

/-- Every permutation of the three `ArithError` variants passes `checkErrorArms`
and maps each variant to its exact arm body. -/
theorem checkErrorArms_all_permutations_agree {β : Type} (ov dz oor : β) :
    checkErrorArms [(some .overflow, ov), (some .divisionByZero, dz), (some .outOfRange, oor)] = some (ov, dz, oor) ∧
    checkErrorArms [(some .overflow, ov), (some .outOfRange, oor), (some .divisionByZero, dz)] = some (ov, dz, oor) ∧
    checkErrorArms [(some .divisionByZero, dz), (some .overflow, ov), (some .outOfRange, oor)] = some (ov, dz, oor) ∧
    checkErrorArms [(some .divisionByZero, dz), (some .outOfRange, oor), (some .overflow, ov)] = some (ov, dz, oor) ∧
    checkErrorArms [(some .outOfRange, oor), (some .overflow, ov), (some .divisionByZero, dz)] = some (ov, dz, oor) ∧
    checkErrorArms [(some .outOfRange, oor), (some .divisionByZero, dz), (some .overflow, ov)] = some (ov, dz, oor) := by
  exact ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.ErrorVariantInspection
