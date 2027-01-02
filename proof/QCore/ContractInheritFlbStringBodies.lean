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
# Card `CONTRACT-INHERIT-FLB-STRING-ASSUMPTIONS`: body-checking `static inline` allocator wrappers

Formalizes the body-checking and fail-closed settlement discipline for
`static inline` header bodies such as Fluent Bit's `flb_strndup` and
`flb_strdup` (`include/fluent-bit/flb_str.h`), paired with:

* `providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_string.qv`
  (`flb_strdup` / `flb_strndup` inheriting `libc::strdup` / `libc::strndup`),
* `crates/qcore-c-gateway/src/legacy_callee_scope.rs`
  (`has_internal_linkage`, `is_external_inline_definition`),
* `crates/qcore-c-gateway/src/legacy_summary.rs`
  (`derive_custody_summaries`, bottom-up W4 summary inference),
* `crates/qcore-c-gateway/src/legacy_declared_modes.rs`
  (`ModeGate::apply`, `summary_conflicts`, `mode_withdrawal`),
* `crates/qcore-c-gateway/src/legacy_checked_spec.rs`
  (`checked_spec::settle`, `requires resource_body_checked;`),
* `crates/qcore-c-gateway/tests/contract_inherit_flb_string_bodies.rs`
  (LLP64-safe integration test exercising `static inline` `strdup`/`strndup`
  bodies and caller sites with positive and negative controls).

## What this module proves

1. **Inline linkage admission (`InlineLinkage`, `bodyEligibleForW4`)**:
   - `static inline` definitions have internal linkage (C11 6.2.2p3) and are
     eligible for W4 bottom-up summary derivation; non-`static` `inline`
     definitions (C11 6.7.4p7) are never allowed to publish a derived summary.
2. **Discharge of inherited owned-nullable contracts**:
   - `strndup_shape_discharges_inherited_contract`: a `static inline` body with
     the `flb_strndup` shape (`flb_malloc(n + 1)` + NULL check + `memcpy` +
     terminator + return) validates to `([borrowed, borrowed], owned nullable)`,
     matching `libc::strndup` exactly.
   - `strdup_shape_discharges_inherited_contract`: bottom-up after
     `flb_strndup`, a `static inline` body with the `flb_strdup` shape
     (`strlen(s)` + `flb_strndup(s, len)`) validates to `([borrowed], owned nullable)`,
     matching `libc::strdup` exactly.
   - `w4_and_inherited_agree_on_valid_flb_strings`: W4 body-checking and
     inherited declarations produce the exact same effective caller contract
     and `Safe` defining rows on valid `flb_strndup`/`flb_strdup` bodies.
3. **Fail-closed behavior on leaking, mismatched, and unmodeled bodies**:
   - `leaking_body_never_safe`: a leaking body is always `Unsafe` on its own
     row across all checking modes.
   - `leaking_body_fails_closed_for_callers_when_body_checked`: under W4
     body-checking or `requires resource_body_checked`, a leaking body never
     discharges a contract for callers (`Unknown`, never `Safe`).
   - `mismatched_body_withdrawn_for_callers`: bodies that return a borrowed
     formal, release a borrowed formal, or return `NULL` unconditionally
     contradict the declared owned-nullable contract; `ModeGate` withdraws the
     contract at caller sites (`Unknown`) and the defining body is never `Safe`.
   - `unmodeled_body_fails_closed_when_body_checked`: unmodeled bodies fail
     closed (`Unknown`) for both body and callers under W4 or checked-spec mode.
   - `body_checked_soundness`: every contract discharged under W4 or
     checked-spec mode is backed by an internal-linkage-eligible body whose
     analysis validated that exact custody projection with zero leaks.
-/

namespace QCore.ContractInheritFlbStringBodies

/-! ## 1. Inline linkage and W4 body eligibility -/

/-- Linkage classification of a C function definition in a translation unit. -/
inductive InlineLinkage where
  /-- `static inline` (internal linkage, C11 6.2.2p3): body is fixed in the TU. -/
  | staticInline
  /-- Non-`static` `inline` (external linkage, C11 6.7.4p7): may be bypassed at link time. -/
  | externalInline
  /-- Ordinary non-`inline` definition. -/
  | externalNonInline
  deriving DecidableEq, Repr

/-- Whether W4 bottom-up summary derivation may publish a summary from this definition.
    Mirrors `!callee_scope::is_external_inline_definition`. -/
def bodyEligibleForW4 : InlineLinkage → Bool
  | .staticInline => true
  | .externalInline => false
  | .externalNonInline => true

theorem static_inline_is_eligible :
    bodyEligibleForW4 .staticInline = true := rfl

theorem external_inline_never_publishes_summary :
    bodyEligibleForW4 .externalInline = false := rfl

/-! ## 2. Resource-v1 custody projection and inherited contracts -/

/-- Parameter custody mode in resource-v1. -/
inductive ParamMode where
  | borrowed
  | released (nullable : Bool)
  | consumed
  deriving DecidableEq, Repr

/-- Return custody mode in resource-v1. -/
inductive ReturnMode where
  | none
  | owned (nullable : Bool)
  | aliasParam (index : Nat) (nullable : Bool)
  deriving DecidableEq, Repr

/-- Custody projection of a resource-v1 function contract. -/
structure CustodyContract where
  params : List ParamMode
  ret : ReturnMode
  deriving DecidableEq, Repr

/-- `libc::strdup` / `flb_strdup` inherited custody contract:
    `s` borrowed, returns fresh owned allocation or NULL. -/
def flbStrdupContract : CustodyContract :=
  { params := [.borrowed], ret := .owned true }

/-- `libc::strndup` / `flb_strndup` inherited custody contract:
    `s` and `n` borrowed, returns fresh owned allocation or NULL. -/
def flbStrndupContract : CustodyContract :=
  { params := [.borrowed, .borrowed], ret := .owned true }

/-! ## 3. Abstract model of `static inline` allocator-wrapper bodies -/

/-- Four-value verdict of an analyzed function row. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Outcome of intraprocedural W4 body analysis on a function definition. -/
inductive BodyAnalysis where
  /-- Body is fully modeled, leak-free, and validates `summary`. -/
  | validated (summary : CustodyContract)
  /-- Body leaks an acquired resource on at least one exit (`Unsafe`). -/
  | leaked
  /-- Body contains an unmodeled construct or uncontracted call (`Unknown`). -/
  | unmodeled
  deriving DecidableEq, Repr

/-- Representative shapes of `static inline` string allocator wrappers. -/
inductive WrapperBody where
  /-- `flb_strndup`: `flb_malloc(n + 1)` + NULL check + `memcpy(str, s, n)` +
      `str[n] = '\0'` + `return str;`. -/
  | strndupShape
  /-- `flb_strdup`: `return flb_strndup(s, strlen(s));`, parameterized by the
      effective contract available for `flb_strndup`. -/
  | strdupForwardShape (callee : Option CustodyContract)
  /-- Allocates an extra heap buffer that is never freed before returning. -/
  | leakingWrapper
  /-- Returns the borrowed parameter `s` directly (alias, not fresh owned). -/
  | borrowingReturnMismatch
  /-- Frees the borrowed parameter `s` and returns NULL. -/
  | releasingParamMismatch
  /-- Returns NULL unconditionally without allocating. -/
  | nullOnlyMismatch
  /-- Contains an unsupported/unmodeled construct. -/
  | unmodeledBody
  deriving DecidableEq, Repr

/-- Intraprocedural W4 analysis of a wrapper body. -/
def analyzeBody : WrapperBody → BodyAnalysis
  | .strndupShape => .validated flbStrndupContract
  | .strdupForwardShape (some callee) =>
      if callee = flbStrndupContract then
        .validated flbStrdupContract
      else
        .unmodeled
  | .strdupForwardShape none => .unmodeled
  | .leakingWrapper => .leaked
  | .borrowingReturnMismatch =>
      .validated { params := [.borrowed, .borrowed], ret := .aliasParam 0 true }
  | .releasingParamMismatch =>
      .validated { params := [.released true], ret := .none }
  | .nullOnlyMismatch =>
      .validated { params := [.borrowed, .borrowed], ret := .none }
  | .unmodeledBody => .unmodeled

/-! ## 4. Contract checking modes and settlement -/

/-- Checking regime for a `static inline` header definition. -/
inductive CheckMode where
  /-- No declared contract: rely solely on W4 bottom-up body inference. -/
  | w4Derived
  /-- Declared/inherited contract `decl` in force; when `bodyChecked = true`,
      `requires resource_body_checked;` is active (`checked_spec::settle`). -/
  | declaredInherited (decl : CustodyContract) (bodyChecked : Bool)
  deriving DecidableEq, Repr

/-- Outcome of checking a definition against its checking mode. -/
inductive GateDecision where
  /-- Contract `effective` is discharged and available to callers. -/
  | discharged (effective : CustodyContract)
  /-- Body validated a contradicting custody projection: ModeGate withdraws
      the contract at caller sites and marks the body with `SummaryConflict`. -/
  | withdrawnConflict
  /-- Checked specification (`resource_body_checked`) not established by the
      body: withdrawn from the unit environment. -/
  | withdrawnNotEstablished
  /-- Unchecked trusted declaration whose body yielded no validated summary
      (constraint 8 boundary): stays trusted for callers, while the body's own
      row still reports its leak/unmodeled verdict. -/
  | trustedUncheckedAssumption (decl : CustodyContract)
  /-- No contract available to callers (W4 mode without a validated summary). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Settle a definition's contract under `mode`, combining linkage eligibility,
    W4 analysis, `ModeGate` conflict withdrawal, and `checked_spec::settle`. -/
def checkWrapper (linkage : InlineLinkage) (body : WrapperBody) (mode : CheckMode) :
    GateDecision :=
  let analysis := analyzeBody body
  match mode with
  | .w4Derived =>
      if bodyEligibleForW4 linkage then
        match analysis with
        | .validated summary => .discharged summary
        | .leaked => .uncontracted
        | .unmodeled => .uncontracted
      else
        .uncontracted
  | .declaredInherited decl bodyChecked =>
      if bodyEligibleForW4 linkage then
        match analysis with
        | .validated derived =>
            if derived = decl then
              .discharged decl
            else
              .withdrawnConflict
        | .leaked =>
            if bodyChecked then
              .withdrawnNotEstablished
            else
              .trustedUncheckedAssumption decl
        | .unmodeled =>
            if bodyChecked then
              .withdrawnNotEstablished
            else
              .trustedUncheckedAssumption decl
      else
        if bodyChecked then
          .withdrawnNotEstablished
        else
          .trustedUncheckedAssumption decl

/-- Effective contract visible to a caller of the wrapper, if any. -/
def callerEffectiveContract : GateDecision → Option CustodyContract
  | .discharged eff => some eff
  | .trustedUncheckedAssumption decl => some decl
  | .withdrawnConflict => none
  | .withdrawnNotEstablished => none
  | .uncontracted => none

/-- Verdict of a well-behaved caller that allocates via the wrapper and frees
    the returned pointer with `flb_free`. Fails closed to `unknown` whenever
    no matching owned-nullable contract is in force. -/
def callerVerdict (decision : GateDecision) (expected : CustodyContract) : Verdict :=
  match callerEffectiveContract decision with
  | some eff => if eff = expected then .safe else .unknown
  | none => .unknown

/-- Verdict of the wrapper's own defining function row. -/
def definingRowVerdict (linkage : InlineLinkage) (body : WrapperBody) (mode : CheckMode) :
    Verdict :=
  let analysis := analyzeBody body
  match checkWrapper linkage body mode with
  | .discharged _ => .safe
  | .withdrawnConflict => .unknown
  | .withdrawnNotEstablished =>
      match analysis with
      | .leaked => .violated
      | _ => .unknown
  | .trustedUncheckedAssumption _ =>
      match analysis with
      | .leaked => .violated
      | _ => .unknown
  | .uncontracted =>
      match analysis with
      | .leaked => .violated
      | _ => .unknown

/-! ## 5. Discharge theorems for `flb_strndup` and `flb_strdup` -/

/-- `static inline flb_strndup` discharges the inherited `libc::strndup`
    owned-nullable contract under both W4 and declared-inherited modes. -/
theorem strndup_shape_discharges_inherited_contract (bodyChecked : Bool) :
    checkWrapper .staticInline .strndupShape .w4Derived = .discharged flbStrndupContract
    ∧ checkWrapper .staticInline .strndupShape (.declaredInherited flbStrndupContract bodyChecked) =
        .discharged flbStrndupContract := by
  cases bodyChecked <;> constructor <;> rfl

/-- Bottom-up after `flb_strndup` is discharged, `static inline flb_strdup`
    discharges the inherited `libc::strdup` owned-nullable contract under
    both W4 and declared-inherited modes. -/
theorem strdup_shape_discharges_inherited_contract (bodyChecked : Bool) :
    let strndupEff :=
      callerEffectiveContract (checkWrapper .staticInline .strndupShape .w4Derived)
    checkWrapper .staticInline (.strdupForwardShape strndupEff) .w4Derived =
        .discharged flbStrdupContract
    ∧ checkWrapper .staticInline (.strdupForwardShape strndupEff)
        (.declaredInherited flbStrdupContract bodyChecked) =
        .discharged flbStrdupContract := by
  cases bodyChecked <;> constructor <;> rfl

/-- On valid `flb_strndup` and `flb_strdup` `static inline` bodies, W4
    body-checking and inherited declarations agree on both caller contracts
    and defining-row verdicts. -/
theorem w4_and_inherited_agree_on_valid_flb_strings (bodyChecked : Bool) :
    callerEffectiveContract (checkWrapper .staticInline .strndupShape .w4Derived) =
      callerEffectiveContract
        (checkWrapper .staticInline .strndupShape (.declaredInherited flbStrndupContract bodyChecked))
    ∧ definingRowVerdict .staticInline .strndupShape .w4Derived = .safe
    ∧ definingRowVerdict .staticInline .strndupShape
        (.declaredInherited flbStrndupContract bodyChecked) = .safe
    ∧ callerVerdict (checkWrapper .staticInline .strndupShape .w4Derived) flbStrndupContract = .safe
    ∧ callerVerdict
        (checkWrapper .staticInline (.strdupForwardShape (some flbStrndupContract)) .w4Derived)
        flbStrdupContract = .safe := by
  cases bodyChecked <;> refine ⟨rfl, rfl, rfl, rfl, rfl⟩

/-! ## 6. Fail-closed theorems on leaking, mismatched, and unmodeled bodies -/

/-- A leaking `static inline` wrapper is always `Unsafe` on its own row under
    every checking mode (never `Safe`). -/
theorem leaking_body_never_safe (mode : CheckMode) :
    definingRowVerdict .staticInline .leakingWrapper mode = .violated
    ∧ definingRowVerdict .staticInline .leakingWrapper mode ≠ .safe := by
  cases mode with
  | w4Derived => exact ⟨rfl, by decide⟩
  | declaredInherited decl bodyChecked =>
      cases bodyChecked <;>
        exact ⟨rfl, by simp [definingRowVerdict, checkWrapper, analyzeBody, bodyEligibleForW4]⟩

/-- Under W4 body-checking or a checked specification (`resource_body_checked`),
    a leaking `static inline` wrapper never discharges a contract for callers:
    callers fail closed to `Unknown`. -/
theorem leaking_body_fails_closed_for_callers_when_body_checked
    (decl expected : CustodyContract) :
    callerVerdict (checkWrapper .staticInline .leakingWrapper .w4Derived) expected = .unknown
    ∧ callerVerdict
        (checkWrapper .staticInline .leakingWrapper (.declaredInherited decl true)) expected =
        .unknown := by
  exact ⟨rfl, rfl⟩

/-- A `static inline` body returning a borrowed formal contradicts the declared
    `flb_strndup` owned-nullable contract: ModeGate withdraws it for callers
    (`Unknown`) and the defining body is `Unknown` (never `Safe`). -/
theorem borrowing_return_mismatch_withdrawn (bodyChecked : Bool) :
    checkWrapper .staticInline .borrowingReturnMismatch
        (.declaredInherited flbStrndupContract bodyChecked) = .withdrawnConflict
    ∧ callerVerdict
        (checkWrapper .staticInline .borrowingReturnMismatch
          (.declaredInherited flbStrndupContract bodyChecked))
        flbStrndupContract = .unknown
    ∧ definingRowVerdict .staticInline .borrowingReturnMismatch
        (.declaredInherited flbStrndupContract bodyChecked) = .unknown := by
  cases bodyChecked <;> refine ⟨rfl, rfl, rfl⟩

/-- A `static inline` body that releases its borrowed formal and returns NULL
    contradicts the declared `flb_strdup` contract: ModeGate withdraws it for
    callers (`Unknown`) and the defining body is `Unknown`. -/
theorem releasing_param_mismatch_withdrawn (bodyChecked : Bool) :
    checkWrapper .staticInline .releasingParamMismatch
        (.declaredInherited flbStrdupContract bodyChecked) = .withdrawnConflict
    ∧ callerVerdict
        (checkWrapper .staticInline .releasingParamMismatch
          (.declaredInherited flbStrdupContract bodyChecked))
        flbStrdupContract = .unknown
    ∧ definingRowVerdict .staticInline .releasingParamMismatch
        (.declaredInherited flbStrdupContract bodyChecked) = .unknown := by
  cases bodyChecked <;> refine ⟨rfl, rfl, rfl⟩

/-- A `static inline` body that returns NULL unconditionally without allocating
    contradicts the declared `flb_strndup` owned-nullable contract: ModeGate
    withdraws it for callers (`Unknown`) and the defining body is `Unknown`. -/
theorem null_only_mismatch_withdrawn (bodyChecked : Bool) :
    checkWrapper .staticInline .nullOnlyMismatch
        (.declaredInherited flbStrndupContract bodyChecked) = .withdrawnConflict
    ∧ callerVerdict
        (checkWrapper .staticInline .nullOnlyMismatch
          (.declaredInherited flbStrndupContract bodyChecked))
        flbStrndupContract = .unknown
    ∧ definingRowVerdict .staticInline .nullOnlyMismatch
        (.declaredInherited flbStrndupContract bodyChecked) = .unknown := by
  cases bodyChecked <;> refine ⟨rfl, rfl, rfl⟩

/-- An unmodeled `static inline` body fails closed (`Unknown`) for both body
    and callers under W4 or checked-specification mode. -/
theorem unmodeled_body_fails_closed_when_body_checked
    (decl expected : CustodyContract) :
    callerVerdict (checkWrapper .staticInline .unmodeledBody .w4Derived) expected = .unknown
    ∧ definingRowVerdict .staticInline .unmodeledBody .w4Derived = .unknown
    ∧ callerVerdict
        (checkWrapper .staticInline .unmodeledBody (.declaredInherited decl true)) expected =
        .unknown
    ∧ definingRowVerdict .staticInline .unmodeledBody (.declaredInherited decl true) =
        .unknown := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- A non-`static` `inline` definition (C11 6.7.4p7) never publishes a W4
    summary, even if its body has the valid `flb_strndup` shape: callers fail
    closed to `Unknown` under W4 and under `resource_body_checked`. -/
theorem external_inline_never_discharges_w4 (expected : CustodyContract) :
    checkWrapper .externalInline .strndupShape .w4Derived = .uncontracted
    ∧ callerVerdict (checkWrapper .externalInline .strndupShape .w4Derived) expected = .unknown
    ∧ checkWrapper .externalInline .strndupShape (.declaredInherited flbStrndupContract true) =
        .withdrawnNotEstablished
    ∧ callerVerdict
        (checkWrapper .externalInline .strndupShape (.declaredInherited flbStrndupContract true))
        expected = .unknown := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-! ## 7. General body-checking soundness theorem -/

/-- Whenever body-checking (W4 or `resource_body_checked`) discharges an
    effective contract `eff`, the definition is eligible for W4, its body
    analysis validated `eff` (zero leaks, fully modeled), and in checked-spec
    mode `eff` equals the declared contract. -/
theorem body_checked_soundness
    (linkage : InlineLinkage) (body : WrapperBody) (mode : CheckMode)
    (eff : CustodyContract)
    (h_discharged : checkWrapper linkage body mode = .discharged eff) :
    bodyEligibleForW4 linkage = true
    ∧ analyzeBody body = .validated eff
    ∧ (∀ decl bc, mode = .declaredInherited decl bc → eff = decl) := by
  cases mode with
  | w4Derived =>
      unfold checkWrapper at h_discharged
      cases h_elig : bodyEligibleForW4 linkage with
      | false =>
          simp [h_elig] at h_discharged
      | true =>
          simp [h_elig] at h_discharged
          cases h_an : analyzeBody body with
          | validated s =>
              simp [h_an] at h_discharged
              refine ⟨rfl, by rw [← h_discharged], fun _ _ h => nomatch h⟩
          | leaked =>
              simp [h_an] at h_discharged
          | unmodeled =>
              simp [h_an] at h_discharged
  | declaredInherited decl bodyChecked =>
      unfold checkWrapper at h_discharged
      cases h_elig : bodyEligibleForW4 linkage with
      | false =>
          cases bodyChecked <;> simp [h_elig] at h_discharged
      | true =>
          simp [h_elig] at h_discharged
          cases h_an : analyzeBody body with
          | validated derived =>
              simp [h_an] at h_discharged
              split at h_discharged
              · rename_i h_eq
                injection h_discharged with h_eff
                subst h_eff
                subst h_eq
                exact ⟨rfl, rfl, fun d _ h => by injection h⟩
              · cases h_discharged
          | leaked =>
              cases bodyChecked <;> simp [h_an] at h_discharged
          | unmodeled =>
              cases bodyChecked <;> simp [h_an] at h_discharged

end QCore.ContractInheritFlbStringBodies
