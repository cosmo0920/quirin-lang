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

import QCore.AppRkCallbacks

/-!
# Constructor callback-parameter registration in the run closure (card FBA-3)

Model of the soundness fix `CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE`
beside `QCore.AppRkCallbacks` (gateway rule 12n, contract specification
C04.19.3 / C04.19.4). Abstract rule theorems, not an extraction of the Rust
analyzer (`crates/qcore-audit/src/callback_member_fold.rs::declared_stores`,
`crates/qcore-c-gateway/src/member_run_facts.rs::declarations_unit`).

Before FBA-3, `declared_stores` turned setter registrations
(`CallbackClause::MemberRegistered`) and a constructor's stated function
default (`MemberValue::Function`) into declared stores of the run's member
closure, but omitted a constructor's registration of its callback parameter
into its result's member (`MemberValue::Callback`,
`resource_callback_member_registered(result, TAG.FIELD, cb)`). When the
constructor's body was outside the run, the run's closure closed empty (E1:
invokes nothing), admitting effectful, uncontracted, or premise-carrying
candidates registered through the constructor.

Now `declared_stores` emits `DeclaredStore::Parameter` for every
`MemberValue::Callback`, so every call's actual at that parameter joins the
run's closure:
* an open call actual keeps the member open and refuses every invocation
  (`an_open_constructor_call_keeps_the_member_open`,
  `an_open_constructor_call_never_decides`);
* every closed call actual is a candidate of the run's closed set
  (`a_callback_registration_is_a_candidate`);
* an effectful or uncontracted candidate registered through the constructor
  refuses (`a_non_identity_registered_candidate_refuses`);
* a null-only call (empty closed set) or identity-only candidates still admit
  (`a_null_only_constructor_call_invokes_nothing`,
  `an_identity_registered_candidate_admits`);
* the pre-fix omission admitted an effectful candidate when no unit stored into
  the member (`the_legacy_omission_decided_effectful_candidates_as_identity`);
* `constructorRegistrationVectors` binds to `CONSTRUCTOR_REGISTRATION_VECTORS`
  in `crates/qcore-audit/src/callback_member_fold.rs`
  (`constructor_registration_vectors_hold`).
-/

namespace QCore.ConstructorCallbackRunStore

open QCore.CallbackContracts (Decision)
open QCore.OpCallbacks (Closure UnitReading SuppliedClass decideSupplied)
open QCore.AppRkCallbacks (registeredClosure runDecision defaultReading
  the_registered_set_is_exactly_the_read_and_registered_sets
  a_registration_closes_the_member_only_with_every_run_store)

/-- What a constructor states for a function-pointer member of its result
(`qcore_schemas::constructed_state::MemberValue`). -/
inductive ConstructorMemberValue where
  | callback (index : Nat)
  | absent
  | function (name : String)
  deriving DecidableEq, Repr

/-- What `callback_member_fold::declared_stores` emits
(`qcore_c_gateway::member_run_facts::DeclaredStore`). -/
inductive DeclaredStoreKind where
  | parameter (member : String) (ctor : String) (index : Nat)
  | defaultFn (member : String) (fn : String)
  deriving DecidableEq, Repr

/-- The declared store emitted for a constructor's stated member value. -/
def declaredStoreOf (ctor member : String) : ConstructorMemberValue → Option DeclaredStoreKind
  | .callback idx => some (.parameter member ctor idx)
  | .absent => none
  | .function fn => some (.defaultFn member fn)

/-- The closure reading contributed to the run by a constructor's stated member
value, where `callReading idx` is the closure of every call's actual at the
constructor's parameter `idx`. -/
def constructorMemberReading (callReading : Nat → Closure) : ConstructorMemberValue → Closure
  | .callback idx => callReading idx
  | .absent => .closed []
  | .function fn => defaultReading (some fn)

/-- The pre-fix reading, which omitted `MemberValue::Callback` from
`declared_stores` and therefore contributed no store for it. -/
def legacyConstructorMemberReading : ConstructorMemberValue → Closure
  | .callback _ => .closed []
  | .absent => .closed []
  | .function fn => defaultReading (some fn)

/-- Every `MemberValue::Callback` emits a `DeclaredStore::Parameter` naming the
constructor and its callback parameter index. -/
theorem a_callback_registration_emits_a_parameter_store (ctor member : String) (idx : Nat) :
    declaredStoreOf ctor member (.callback idx) = some (.parameter member ctor idx) := rfl

/-- `#absent` emits no declared store. -/
theorem an_absent_member_emits_no_store (ctor member : String) :
    declaredStoreOf ctor member .absent = none := rfl

/-- **A constructor's callback-parameter actual is a candidate** whenever the
run closes. -/
theorem a_callback_registration_is_a_candidate
    {us : List UnitReading} {regs : List Closure} {rs ns : List String}
    {callReading : Nat → Closure} {idx : Nat} {f : String}
    (hcall : callReading idx = .closed ns)
    (hf : f ∈ ns)
    (hrun : registeredClosure us
      (constructorMemberReading callReading (.callback idx) :: regs) = .closed rs) :
    f ∈ rs := by
  rw [the_registered_set_is_exactly_the_read_and_registered_sets hrun f]
  refine ⟨ns, Or.inr ?_, hf⟩
  simp only [constructorMemberReading, hcall]
  exact List.mem_cons_self ..

/-- **An open actual at a constructor's callback parameter keeps the member
open** (fail-closed). -/
theorem an_open_constructor_call_keeps_the_member_open
    (us : List UnitReading) (regs : List Closure)
    {callReading : Nat → Closure} {idx : Nat}
    (hopen : callReading idx = .opened) :
    registeredClosure us
      (constructorMemberReading callReading (.callback idx) :: regs) = .opened := by
  cases h : registeredClosure us
      (constructorMemberReading callReading (.callback idx) :: regs) with
  | opened => rfl
  | closed rs =>
    have ⟨_, hregs⟩ := a_registration_closes_the_member_only_with_every_run_store h
    obtain ⟨ns, hns⟩ := hregs (constructorMemberReading callReading (.callback idx))
      (List.mem_cons_self ..)
    simp only [constructorMemberReading, hopen] at hns
    cases hns

/-- **An open actual at a constructor's callback parameter never decides.** -/
theorem an_open_constructor_call_never_decides
    (us : List UnitReading) (regs : List Closure)
    {callReading : Nat → Closure} {idx : Nat}
    (hopen : callReading idx = .opened)
    (classOf : String → SuppliedClass) :
    runDecision
      (registeredClosure us (constructorMemberReading callReading (.callback idx) :: regs))
      classOf = .refused := by
  rw [an_open_constructor_call_keeps_the_member_open us regs hopen]
  rfl

/-- **A non-identity, non-taking candidate (effectful, missing/uncontracted, or
keeping) registered through a constructor refuses the invocation.** -/
theorem a_non_identity_registered_candidate_refuses
    (us : List UnitReading) (regs : List Closure)
    {callReading : Nat → Closure} {idx : Nat} {ns : List String} {f : String}
    (hcall : callReading idx = .closed ns)
    (hf : f ∈ ns)
    (classOf : String → SuppliedClass)
    (hbad : classOf f = .effectful ∨ classOf f = .missing ∨ classOf f = .keepsSupplied) :
    runDecision
      (registeredClosure us (constructorMemberReading callReading (.callback idx) :: regs))
      classOf = .refused := by
  cases hrun : registeredClosure us
      (constructorMemberReading callReading (.callback idx) :: regs) with
  | opened => rfl
  | closed rs =>
    have hmem : f ∈ rs := a_callback_registration_is_a_candidate hcall hf hrun
    cases rs with
    | nil => cases hmem
    | cons r rs' =>
      change decideSupplied false ((r :: rs').map classOf) = .refused
      have hcm : classOf f ∈ (r :: rs').map classOf := List.mem_map_of_mem hmem
      unfold decideSupplied
      split
      · rfl
      · split
        · rfl
        · rename_i hm
          split
          · rfl
          · rename_i he
            split
            · rfl
            · rename_i hk
              rcases hbad with heff | hmiss | hkeep
              · exact absurd (List.any_eq_true.mpr ⟨classOf f, hcm, by simp [heff]⟩) he
              · exact absurd (List.any_eq_true.mpr ⟨classOf f, hcm, by simp [hmiss]⟩) hm
              · exact absurd (List.any_eq_true.mpr ⟨classOf f, hcm, by simp [hkeep]⟩) hk

/-- **Positive control (E1):** when no unit stores into the member and every
call to the constructor passes `NULL` (empty closed set), the invocation invokes
nothing. -/
theorem a_null_only_constructor_call_invokes_nothing
    {callReading : Nat → Closure} {idx : Nat}
    (hnull : callReading idx = .closed [])
    (classOf : String → SuppliedClass) :
    runDecision
      (registeredClosure [] [constructorMemberReading callReading (.callback idx)])
      classOf = .identity := by
  simp [registeredClosure, constructorMemberReading, hnull, QCore.OpCallbacks.runClosure,
    runDecision]

/-- **Positive control:** when the run closes over identity-only candidates
registered through the constructor, the invocation is admitted. -/
theorem an_identity_registered_candidate_admits
    {callReading : Nat → Closure} {idx : Nat} {f : String}
    (hcall : callReading idx = .closed [f])
    (classOf : String → SuppliedClass)
    (hid : classOf f = .identity) :
    runDecision
      (registeredClosure [] [constructorMemberReading callReading (.callback idx)])
      classOf = .identity := by
  simp [registeredClosure, constructorMemberReading, hcall, QCore.OpCallbacks.runClosure,
    runDecision, decideSupplied, hid]

/-- **The pre-fix soundness gap:** with no unit stores, omitting
`MemberValue::Callback` from `declared_stores` gave `.identity` even when the
constructor was handed an effectful candidate, while the fixed reading refuses
it. -/
theorem the_legacy_omission_decided_effectful_candidates_as_identity
    {callReading : Nat → Closure} {idx : Nat} {f : String}
    (hcall : callReading idx = .closed [f])
    (classOf : String → SuppliedClass)
    (heff : classOf f = .effectful) :
    runDecision (registeredClosure [] [legacyConstructorMemberReading (.callback idx)]) classOf =
        .identity ∧
      runDecision
        (registeredClosure [] [constructorMemberReading callReading (.callback idx)]) classOf =
        .refused := by
  refine ⟨?_, ?_⟩
  · simp [registeredClosure, legacyConstructorMemberReading, QCore.OpCallbacks.runClosure,
      runDecision]
  · exact a_non_identity_registered_candidate_refuses [] [] hcall (List.mem_singleton_self f)
      classOf (Or.inl heff)

/-- Classification of the vector candidate names. -/
def vectorClassOf : String → SuppliedClass
  | "id" => .identity
  | "eff" => .effectful
  | _ => .missing

/-- `CONSTRUCTOR_REGISTRATION_VECTORS`
(`crates/qcore-audit/src/callback_member_fold.rs`): a constructor's member
value, the call-site reading at parameter 0 (`none` = open), and whether the
run decision admits the invocation as `.identity`. -/
def constructorRegistrationVectors :
    List (ConstructorMemberValue × Option (List String) × Bool) := [
  (.callback 0, some ["eff"], false),
  (.callback 0, some ["uncon"], false),
  (.callback 0, none, false),
  (.callback 0, some ["id"], true),
  (.callback 0, some [], true),
  (.function "id", none, true),
  (.function "eff", some [], false),
  (.absent, some ["eff"], true)
]

theorem constructor_registration_vectors_hold :
    constructorRegistrationVectors.all (fun (val, calls, admitted) =>
      let reading : Nat → Closure := fun _ =>
        match calls with
        | none => .opened
        | some ns => .closed ns
      (runDecision (registeredClosure [] [constructorMemberReading reading val]) vectorClassOf ==
        .identity) == admitted) = true := by
  decide

end QCore.ConstructorCallbackRunStore
