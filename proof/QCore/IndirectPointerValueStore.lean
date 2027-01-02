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

import QCore.PointerStore

/-!
# Indirect pointer-valued stores conformance boundary
(card `W43-INDIRECT-POINTER-VALUE-STORE`)

Formalizes the fail-closed conformance boundary for
`W43-INDIRECT-POINTER-VALUE-STORE`: pointer-valued stores through a single
indirect access (`s->p = ...`) whose RHS is an owned allocation into a tracked
owner, an address of a local stack variable (`s->p = &local_x`), a formal
pointer outside rule 70's retention premises (`s->p = formal_q`), or an
uncontracted call (`s->p = opaque_ptr()`) stay refused fail-closed (`Unknown`,
never `Safe`), while neutral pointer stores (`s->p = 0;`, `s->name = "ok";`)
into an untracked formal certify `Safe` and preserve the custody frame.

Corresponds to:
* `crates/qcore-c-gateway/src/pointer_store.rs` (`ValueClass`, `OwnerClass`,
  `Decision`, `classify_value`, `decide`, `read_store`)
* `crates/qcore-c-gateway/src/legacy_pointer_store.rs` (`owner_class`,
  `transfer`)
* `crates/qcore-c-gateway/src/legacy_sub_object_store.rs` (`read_destination`,
  `read_value`, `bases_resolve`, `stores_no_identity`, `transfer`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (`sub_object_store_statement`
  formal-parameter refusal and static-none call gate)
* `proof/QCore/PointerStore.lean` (`decideStore`, `store`, `frame_preserved`,
  `no_obligation_lost_on_overwrite`)

Key invariants proved:
1. **Typed AST route (`pointer_store.rs`):** lifting `QCore.PointerStore.decideStore`
   and `QCore.PointerStore.store` to the four-value verdict lattice proves that
   `&local_x` (`otherAddress`), `formal_q` (`formalPointer`), `opaque_ptr()`
   (`call`), any `localPointer` or identity-carrying value, any tracked owner
   (`s = q_alloc(); s->p = 0; q_free(s);`), any unresolved owner, and any
   tracked old value all yield `Verdict.unknown` (never `Verdict.safe`).
2. **Lexical sub-object store route (`legacy_sub_object_store.rs`):** mirroring
   `read_value`, `bases_resolve`, `stores_no_identity`, and the formal-parameter
   refusal proves the identical fail-closed boundary on the fallback route.
3. **Positive controls and composition:** `s->p = 0` and `s->name = "ok"` into
   an untracked formal certify `Verdict.safe`, preserve the live/link custody
   frame, and any single refused store in a statement sequence poisons the
   joined verdict to `Verdict.unknown`.
-/

namespace QCore.IndirectPointerValueStore

open QCore.PointerStore

/-! ## 1. Four-value verdict lattice and join (§L21.2) -/

/-- The four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Composition join of two verdicts. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_safe_safe : joinVerdict .safe .safe = .safe := rfl

theorem joinVerdict_unknown_left (v : Verdict) (h : v ≠ .unsafe_) :
    joinVerdict .unknown v = .unknown := by
  cases v <;> simp_all [joinVerdict, verdictRank]

theorem joinVerdict_unknown_right (v : Verdict) (h : v ≠ .unsafe_) :
    joinVerdict v .unknown = .unknown := by
  cases v <;> simp_all [joinVerdict, verdictRank]

theorem joinVerdict_unknown_never_safe_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_never_safe_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

/-! ## 2. Typed AST route verdict (`pointer_store.rs` / `legacy_pointer_store.rs`) -/

/-- Verdict of a single pointer-valued store on the typed AST route:
    `Safe` iff `decideStore v carries o = .admit` and `oldValueFree f = true`,
    otherwise fail-closed `Unknown`. -/
def typedStoreVerdict (f : Facts) (v : Value) (carries : Bool) (o : OwnerClass) : Verdict :=
  match store f v carries o with
  | some _ => .safe
  | none => .unknown

theorem typedStoreVerdict_safe_iff (f : Facts) (v : Value) (carries : Bool) (o : OwnerClass) :
    typedStoreVerdict f v carries o = .safe ↔
      (v.neutral = true ∧ carries = false ∧ o = .untracked ∧ oldValueFree f = true) := by
  unfold typedStoreVerdict store
  constructor
  · intro h
    by_cases hc : (decideStore v carries o == .admit && oldValueFree f) = true
    · simp only [Bool.and_eq_true, beq_iff_eq] at hc
      have ha := (admitted_exactly_when v carries o).mp hc.1
      exact ⟨ha.1, ha.2.1, ha.2.2, hc.2⟩
    · simp [hc] at h
  · rintro ⟨hn, hc, ho, hf⟩
    have ha : decideStore v carries o = .admit :=
      (admitted_exactly_when v carries o).mpr ⟨hn, hc, ho⟩
    simp [ha, hf]

/-! ### Fail-closed negative controls (typed AST route) -/

/-- Negative control: `s->p = &local_x` (`Value.otherAddress`) always refuses. -/
theorem address_of_local_refused_typed (f : Facts) (carries : Bool) (o : OwnerClass) :
    typedStoreVerdict f .otherAddress carries o = .unknown := by
  unfold typedStoreVerdict store
  cases carries <;> cases o <;> simp [decideStore, Value.neutral]

/-- Negative control: `s->p = formal_q` (`Value.formalPointer`, outside rule 70)
    always refuses. -/
theorem formal_pointer_refused_typed (f : Facts) (carries : Bool) (o : OwnerClass) :
    typedStoreVerdict f .formalPointer carries o = .unknown := by
  unfold typedStoreVerdict store
  simp [decideStore]

/-- Negative control: `s->p = opaque_ptr()` (`Value.call`) always refuses. -/
theorem uncontracted_call_refused_typed (f : Facts) (carries : Bool) (o : OwnerClass) :
    typedStoreVerdict f .call carries o = .unknown := by
  unfold typedStoreVerdict store
  cases carries <;> cases o <;> simp [decideStore, Value.neutral]

/-- Negative control: any pointer store (even neutral `s->p = 0`) into a
    tracked owner (`struct S *s = q_alloc(); s->p = 0; q_free(s);`) refuses. -/
theorem tracked_owner_refused_typed (f : Facts) (v : Value) (carries : Bool) :
    typedStoreVerdict f v carries .tracked = .unknown := by
  unfold typedStoreVerdict
  rw [an_owning_field_overwrite_refuses]

/-- Negative control: any pointer store into an unresolved owner refuses. -/
theorem unresolved_owner_refused_typed (f : Facts) (v : Value) (carries : Bool) :
    typedStoreVerdict f v carries .unresolved = .unknown := by
  unfold typedStoreVerdict store
  have h := an_unresolved_owner_refuses v carries
  simp [h]

/-- Negative control: a local pointer (`Value.localPointer`) or any named value
    carrying an identity (`carries = true`) always refuses. -/
theorem local_or_identity_carrying_refused_typed (f : Facts) (v : Value)
    (carries : Bool) (o : OwnerClass) (h : v = .localPointer ∨ carries = true) :
    typedStoreVerdict f v carries o = .unknown := by
  unfold typedStoreVerdict store
  have hna : decideStore v carries o ≠ .admit :=
    the_member_release_shape_is_refused o v carries (by
      rcases h with rfl | rfl
      · exact Or.inl rfl
      · exact Or.inr (Or.inr rfl))
  simp [hna]

/-- Negative control: when the destination's old value carries a tracked
    identity (`oldValueFree f = false`), even a neutral store refuses. -/
theorem tracked_old_value_refused_typed (f : Facts) (v : Value)
    (carries : Bool) (o : OwnerClass) (h : oldValueFree f = false) :
    typedStoreVerdict f v carries o = .unknown := by
  unfold typedStoreVerdict
  rw [a_tracked_old_value_refuses f v carries o h]

/-! ## 3. Lexical sub-object store route (`legacy_sub_object_store.rs`) -/

/-- Pointer-member RHS shapes seen by `legacy_sub_object_store::read_value`
    and `legacy_classify::sub_object_store_statement`. -/
inductive SubObjectRhs where
  /-- Null constant (`0`, `NULL`, `(void *)0`). -/
  | nullConst
  /-- String literal (`"ok"`). -/
  | stringLit
  /-- Formal parameter pointer (`formal_q`), refused by `sub_object_store_statement`. -/
  | formalName
  /-- Non-formal declared pointer local, checked by `stores_no_identity`. -/
  | localName (hasIdentity : Bool)
  /-- Address of a local stack variable (`&local_x`), refused by `read_value`. -/
  | addressOfLocal
  /-- Uncontracted call (`opaque_ptr()`), refused by `contract_is_static_none`. -/
  | uncontractedCall
  /-- Owned allocation call (`q_alloc()`), refused by `contract_is_static_none`. -/
  | ownedAllocCall
  deriving DecidableEq, Repr

/-- Mirror of `legacy_sub_object_store::transfer` + `bases_resolve` +
    `sub_object_store_statement` for a single indirect pointer-member store
    `s->p = rhs` (not a local pointer array). -/
def subObjectStoreVerdict (o : OwnerClass) (rhs : SubObjectRhs) : Verdict :=
  match o with
  | .tracked | .unresolved => .unknown
  | .untracked =>
    match rhs with
    | .nullConst | .stringLit => .safe
    | .localName false => .safe
    | .localName true | .formalName | .addressOfLocal
    | .uncontractedCall | .ownedAllocCall => .unknown

/-- Negative control (sub-object route): `s->p = &local_x` refuses. -/
theorem address_of_local_refused_subobject (o : OwnerClass) :
    subObjectStoreVerdict o .addressOfLocal = .unknown := by
  cases o <;> rfl

/-- Negative control (sub-object route): `s->p = formal_q` refuses. -/
theorem formal_pointer_refused_subobject (o : OwnerClass) :
    subObjectStoreVerdict o .formalName = .unknown := by
  cases o <;> rfl

/-- Negative control (sub-object route): `s->p = opaque_ptr()` refuses. -/
theorem uncontracted_call_refused_subobject (o : OwnerClass) :
    subObjectStoreVerdict o .uncontractedCall = .unknown := by
  cases o <;> rfl

/-- Negative control (sub-object route): `s->p = q_alloc()` refuses. -/
theorem owned_alloc_call_refused_subobject (o : OwnerClass) :
    subObjectStoreVerdict o .ownedAllocCall = .unknown := by
  cases o <;> rfl

/-- Negative control (sub-object route): storing a local carrying a tracked
    identity refuses (`stores_no_identity = false`). -/
theorem tracked_local_refused_subobject (o : OwnerClass) :
    subObjectStoreVerdict o (.localName true) = .unknown := by
  cases o <;> rfl

/-- Negative control (sub-object route): any pointer-member store into a
    tracked owner (`s = q_alloc(); s->p = 0; q_free(s);`) refuses
    (`bases_resolve` requires `!tracked_base` for `MemberKind::Pointer`). -/
theorem tracked_owner_refused_subobject (rhs : SubObjectRhs) :
    subObjectStoreVerdict .tracked rhs = .unknown := by
  cases rhs <;> rfl

/-- Negative control (sub-object route): an unresolved owner refuses. -/
theorem unresolved_owner_refused_subobject (rhs : SubObjectRhs) :
    subObjectStoreVerdict .unresolved rhs = .unknown := by
  cases rhs <;> rfl

/-! ## 4. Positive controls and frame preservation -/

/-- Positive control (typed AST route): `s->p = 0` on an untracked formal
    with an identity-free old value certifies `Safe`. -/
theorem neutral_null_store_certifies_safe_typed (f : Facts) (hf : oldValueFree f = true) :
    typedStoreVerdict f .null false .untracked = .safe := by
  exact (typedStoreVerdict_safe_iff f .null false .untracked).mpr ⟨rfl, rfl, rfl, hf⟩

/-- Positive control (typed AST route): `s->name = "ok"` on an untracked formal
    with an identity-free old value certifies `Safe`. -/
theorem neutral_string_store_certifies_safe_typed (f : Facts) (hf : oldValueFree f = true) :
    typedStoreVerdict f .string false .untracked = .safe := by
  exact (typedStoreVerdict_safe_iff f .string false .untracked).mpr ⟨rfl, rfl, rfl, hf⟩

/-- Positive control (sub-object route): `s->p = 0` on an untracked formal
    certifies `Safe`. -/
theorem neutral_null_store_certifies_safe_subobject :
    subObjectStoreVerdict .untracked .nullConst = .safe := rfl

/-- Positive control (sub-object route): `s->name = "ok"` on an untracked
    formal certifies `Safe`. -/
theorem neutral_string_store_certifies_safe_subobject :
    subObjectStoreVerdict .untracked .stringLit = .safe := rfl

/-- Positive control sequence: `s->p = 0; s->name = "ok";` on an untracked
    formal with identity-free old facts certifies `Safe` and preserves all live
    obligations and field links. -/
theorem positive_null_and_string_sequence_certifies_safe (f : Facts)
    (hf : oldValueFree f = true) :
    joinVerdict
      (typedStoreVerdict f .null false .untracked)
      (typedStoreVerdict (overwrite f) .string false .untracked) = .safe := by
  have h1 := neutral_null_store_certifies_safe_typed f hf
  have hof : oldValueFree (overwrite f) = true := rfl
  have h2 := neutral_string_store_certifies_safe_typed (overwrite f) hof
  rw [h1, h2]
  rfl

/-- Frame preservation for an admitted neutral pointer store: live obligations
    and field links are unchanged, and no identity escapes. -/
theorem admitted_neutral_store_preserves_frame (f g : Facts) (v : Value)
    (h : store f v false .untracked = some g) :
    g.live = f.live ∧ g.links = f.links ∧ storedIdentities v = [] :=
  frame_preserved f g v false .untracked h

/-- Any refused indirect pointer store in a function body poisons the joined
    verdict so the function never certifies `Safe`. -/
theorem refused_store_poisons_function_verdict (f : Facts)
    (href : typedStoreVerdict f v carries o = .unknown) (other : Verdict) :
    joinVerdict (typedStoreVerdict f v carries o) other ≠ .safe := by
  rw [href]
  exact joinVerdict_unknown_never_safe_left other

/-! ## 5. Concrete conformance witness -/

/-- Concrete decidable witness checking all W43-INDIRECT-POINTER-VALUE-STORE
    negative and positive controls on both routes. -/
theorem concrete_w43_indirect_pointer_value_store_witness :
    let emptyFacts : Facts := { live := [1], links := [], rooted := [] }
    -- Negative controls (typed AST route)
    typedStoreVerdict emptyFacts .otherAddress false .untracked = .unknown ∧
    typedStoreVerdict emptyFacts .formalPointer false .untracked = .unknown ∧
    typedStoreVerdict emptyFacts .call false .untracked = .unknown ∧
    typedStoreVerdict emptyFacts .null false .tracked = .unknown ∧
    typedStoreVerdict emptyFacts .localPointer false .tracked = .unknown ∧
    -- Negative controls (sub-object store route)
    subObjectStoreVerdict .untracked .addressOfLocal = .unknown ∧
    subObjectStoreVerdict .untracked .formalName = .unknown ∧
    subObjectStoreVerdict .untracked .uncontractedCall = .unknown ∧
    subObjectStoreVerdict .tracked .nullConst = .unknown ∧
    subObjectStoreVerdict .tracked .ownedAllocCall = .unknown ∧
    -- Positive controls (both routes)
    typedStoreVerdict emptyFacts .null false .untracked = .safe ∧
    typedStoreVerdict emptyFacts .string false .untracked = .safe ∧
    subObjectStoreVerdict .untracked .nullConst = .safe ∧
    subObjectStoreVerdict .untracked .stringLit = .safe := by
  decide

end QCore.IndirectPointerValueStore
