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

import QCore.IndirectCalls
import QCore.CallbackBodyValidation

/-!
# Callback stored into a frame-local map initializer
(card `CALLBACK-STORED-IN-FRAME-MAP`, gateway rules 11p, 13y)

Formalizes the fail-closed conformance boundary for callbacks stored into a
frame-local struct or array map initializer and invoked through that map
(`map.cb(p)` or `map[i].cb(p)`) when no closed registry contract covers it,
contrasted with direct contracted calls and rule 13y's direct-invocation
body check.

Corresponding Rust implementation:
* `crates/qcore-c-gateway/src/indirect_calls.rs` (`resolve`, `object`,
  `place_inits`, `const_pointer_place`, `Open`, `join_over`)
* `crates/qcore-c-gateway/src/legacy_indirect_calls.rs` (`function_edits`,
  `rewrite_unit`)
* `crates/qcore-c-gateway/src/legacy_callback_route.rs`
  (`invocation_validates`, `settle`)

Key invariants proved:
1. **Indirect-call resolution boundary (rule 11p):**
   * A mutable frame-local struct map initializer (`struct cb_map map = { h };
     map.cb(p);`) or mutable frame-local array-of-struct map initializer
     (`struct cb_map maps[2] = { { h }, ... }; maps[i].cb(p);`) fails
     `const_pointer_place` (`Open::MutableStatic`), is never rewritten by
     route G, and yields `Verdict.unknown` (never `Verdict.safe`).
   * A `const` frame-local struct or array map initializer storing a callback
     formal (`const struct cb_map map = { cb }; map.cb(p);` or
     `const struct cb_map maps[2] = { { cb }, { h } }; maps[i].cb(p);`)
     reaches `ParmVarDecl` (`Open::Formal`), is never rewritten by route G,
     and yields `Verdict.unknown` (never `Verdict.safe`).
   * Joining any refused frame-map call with a clean surrounding function
     (with or without tracked allocations) stays `Verdict.unknown` and never
     certifies `Verdict.safe`.
2. **Callback body-validation boundary (rule 13y):**
   * A callee body that stores its callback formal `cb` into a frame-local map
     initializer produces an `InvocationMention.stored` mention, so
     `invocationValidated` returns `false` and `settle` withdraws its
     `resource_callback_invoked` declaration (`callback-withdrawn`), keeping
     every caller `Verdict.unknown` (never `Verdict.safe`).
   * Positive control: a direct contracted call `h(p)` (or a rule 13y
     direct-invocation wrapper whose body only invokes `cb(p)` directly)
     certifies `Verdict.safe` when its contracted callee discharges.
3. **Soundness witness:**
   * A mutable frame-local map or a formal-initialized frame-local map can
     invoke an `unsafe_` runtime target even when the initializer names a
     `safe` helper; closing the candidate set without a checked closed-world
     proof would violate `Covers` and certify `Safe` while missing the
     violation.
-/

namespace QCore.CallbackStoredInFrameMap

open QCore.IndirectCalls (Verdict Covers join joinOver an_open_set_is_unknown)
open QCore.CallbackBodyValidation (InvocationMention invocationValidated)

/-! ## Callee shapes for frame-local map initializers vs. direct calls -/

/-- Provenance of an invocation site in the calling frame. -/
inductive FrameMapSite where
  /-- Mutable frame-local struct map initializer:
      `struct cb_map map = { helper }; map.cb(p);` (or designated `.cb = helper`). -/
  | mutableStructInit
  /-- Mutable frame-local array-of-struct map initializer:
      `struct cb_map maps[2] = { { helper }, { helper } }; maps[i].cb(p);`. -/
  | mutableArrayInit
  /-- `const` frame-local struct map initializer storing a callback formal:
      `const struct cb_map map = { cb }; map.cb(p);`. -/
  | constStructFormalInit
  /-- `const` frame-local array-of-struct map initializer storing a callback formal:
      `const struct cb_map maps[2] = { { cb }, { helper } }; maps[i].cb(p);`. -/
  | constArrayFormalInit
  /-- Direct call to a contracted function designator: `helper(p);`. -/
  | directContracted
  deriving DecidableEq, Repr

/-- Open-set refusal reasons matching `indirect_calls::Open`. -/
inductive FrameMapOpenReason where
  /-- Non-const member or element place (`!const_pointer_place(place)`). -/
  | mutablePlace
  /-- Initializer element resolves to a callback formal (`ParmVarDecl`). -/
  | formalCallback
  deriving DecidableEq, Repr

/-- Whether `site` is a callback invoked through a frame-local map initializer
    with no closed registry contract covering it. -/
def isFrameMapSite : FrameMapSite → Bool
  | .mutableStructInit => true
  | .mutableArrayInit => true
  | .constStructFormalInit => true
  | .constArrayFormalInit => true
  | .directContracted => false

/-- Open-set refusal reason assigned by `indirect_calls::resolve`. -/
def openReason : FrameMapSite → Option FrameMapOpenReason
  | .mutableStructInit => some .mutablePlace
  | .mutableArrayInit => some .mutablePlace
  | .constStructFormalInit => some .formalCallback
  | .constArrayFormalInit => some .formalCallback
  | .directContracted => none

/-- Whether `indirect_calls::resolve` closes the candidate set when no closed
    registry contract covers the frame-local map. -/
def isClosedWithoutRegistry (site : FrameMapSite) : Bool :=
  !isFrameMapSite site

/-- Whether `legacy_indirect_calls::rewrite_unit` rewrites the call site. -/
def siteRewritten : FrameMapSite → Bool
  | .mutableStructInit => false
  | .mutableArrayInit => false
  | .constStructFormalInit => false
  | .constArrayFormalInit => false
  | .directContracted => false

/-- Call-site verdict decided by `join_over` over candidate verdicts. -/
def siteVerdict (site : FrameMapSite) (candidateVerdicts : List Verdict) : Verdict :=
  joinOver (isClosedWithoutRegistry site) candidateVerdicts

/-- Whole-function verdict joining the surrounding frame's base verdict
    (e.g., clean with or without tracked `q_alloc`/`q_free`) with the call site. -/
def functionVerdict (base : Verdict) (site : FrameMapSite)
    (candidateVerdicts : List Verdict) : Verdict :=
  join base (siteVerdict site candidateVerdicts)

/-! ## Fail-closed indirect-call theorems -/

theorem frame_map_site_has_open_reason (site : FrameMapSite)
    (h : isFrameMapSite site = true) :
    (openReason site).isSome = true := by
  cases site <;> simp_all [isFrameMapSite, openReason]

theorem frame_map_site_not_closed (site : FrameMapSite)
    (h : isFrameMapSite site = true) :
    isClosedWithoutRegistry site = false := by
  simp [isClosedWithoutRegistry, h]

theorem frame_map_site_never_rewritten (site : FrameMapSite)
    (h : isFrameMapSite site = true) :
    siteRewritten site = false := by
  cases site <;> simp_all [isFrameMapSite, siteRewritten]

theorem frame_map_site_verdict_unknown (site : FrameMapSite)
    (h : isFrameMapSite site = true) (vs : List Verdict) :
    siteVerdict site vs = .unknown := by
  unfold siteVerdict
  rw [frame_map_site_not_closed site h]
  exact an_open_set_is_unknown vs

theorem frame_map_site_never_safe (site : FrameMapSite)
    (h : isFrameMapSite site = true) (vs : List Verdict) :
    siteVerdict site vs ≠ .safe := by
  rw [frame_map_site_verdict_unknown site h vs]
  decide

theorem mutable_struct_init_is_unknown (vs : List Verdict) :
    siteVerdict .mutableStructInit vs = .unknown :=
  frame_map_site_verdict_unknown .mutableStructInit rfl vs

theorem mutable_array_init_is_unknown (vs : List Verdict) :
    siteVerdict .mutableArrayInit vs = .unknown :=
  frame_map_site_verdict_unknown .mutableArrayInit rfl vs

theorem const_struct_formal_init_is_unknown (vs : List Verdict) :
    siteVerdict .constStructFormalInit vs = .unknown :=
  frame_map_site_verdict_unknown .constStructFormalInit rfl vs

theorem const_array_formal_init_is_unknown (vs : List Verdict) :
    siteVerdict .constArrayFormalInit vs = .unknown :=
  frame_map_site_verdict_unknown .constArrayFormalInit rfl vs

theorem clean_function_with_frame_map_site_is_unknown (site : FrameMapSite)
    (h : isFrameMapSite site = true) (vs : List Verdict) :
    functionVerdict .safe site vs = .unknown := by
  unfold functionVerdict
  rw [frame_map_site_verdict_unknown site h vs]
  rfl

theorem function_with_frame_map_site_never_safe (base : Verdict)
    (site : FrameMapSite) (h : isFrameMapSite site = true) (vs : List Verdict) :
    functionVerdict base site vs ≠ .safe := by
  unfold functionVerdict
  rw [frame_map_site_verdict_unknown site h vs]
  cases base <;> decide

/-! ## Rule 13y body-validation boundary for frame-map callback wrappers -/

/-- Caller verdict when calling a `resource_callback_invoked` wrapper defined
    in the same translation unit: if rule 13y's `invocationValidated` rejects
    the body, `settle` withdraws the declaration (`callback-withdrawn`) and the
    caller stays `Verdict.unknown`; otherwise the callee's callback verdicts
    join normally. -/
def wrapperCallVerdict
    (hasName cbRebound nullDefault : Bool)
    (mentions : List InvocationMention)
    (callbackVerdicts : List Verdict) : Verdict :=
  joinOver (invocationValidated hasName cbRebound nullDefault mentions) callbackVerdicts

/-- Storing the callback formal into a frame-local map initializer produces
    `InvocationMention.stored`, so rule 13y withdraws the declaration and
    forces `wrapperCallVerdict` to `Verdict.unknown` regardless of the
    supplied callback's verdict. -/
theorem frame_map_wrapper_withdrawn_is_unknown
    (hasName cbRebound nullDefault : Bool)
    (mentions : List InvocationMention)
    (hm : InvocationMention.stored ∈ mentions)
    (callbackVerdicts : List Verdict) :
    wrapperCallVerdict hasName cbRebound nullDefault mentions callbackVerdicts = .unknown := by
  unfold wrapperCallVerdict
  rw [QCore.CallbackBodyValidation.invocation_stored_refused hasName cbRebound nullDefault mentions hm]
  exact an_open_set_is_unknown callbackVerdicts

theorem frame_map_wrapper_withdrawn_never_safe
    (hasName cbRebound nullDefault : Bool)
    (mentions : List InvocationMention)
    (hm : InvocationMention.stored ∈ mentions)
    (callbackVerdicts : List Verdict) :
    wrapperCallVerdict hasName cbRebound nullDefault mentions callbackVerdicts ≠ .safe := by
  rw [frame_map_wrapper_withdrawn_is_unknown hasName cbRebound nullDefault mentions hm callbackVerdicts]
  decide

/-! ## Positive controls: direct contracted calls and direct invocation wrappers -/

theorem direct_contracted_safe_certifies_safe :
    siteVerdict .directContracted [.safe] = .safe := by
  rfl

theorem clean_function_direct_contracted_certifies_safe :
    functionVerdict .safe .directContracted [.safe] = .safe := by
  rfl

theorem direct_contracted_unknown_stays_unknown :
    siteVerdict .directContracted [.unknown] = .unknown := by
  rfl

theorem direct_invocation_wrapper_safe_certifies_safe :
    wrapperCallVerdict true false false [.directCallMatch] [.safe] = .safe := by
  rfl

/-! ## Soundness witness and concrete conformance witness -/

/-- Even when a frame-local map initializer names a `safe` helper (`calleeId = 0`),
    an unguarded mutable map or formal-initialized map may invoke an `unsafe_`
    callee (`calleeId = 1`) at runtime. Optimistically closing the candidate set
    to `{0}` violates `Covers` and would certify `Safe` while missing the
    `unsafe_` target; refusing the frame-map site stays `Unknown`. -/
theorem frame_map_optimistic_closure_misses_unsafe_target :
    ∃ (verdict : Nat → Verdict) (runtimeVals initOnly : List Nat),
      ¬ Covers runtimeVals initOnly ∧
        joinOver true (initOnly.map verdict) = .safe ∧
        siteVerdict .mutableStructInit (initOnly.map verdict) = .unknown ∧
        siteVerdict .constStructFormalInit (initOnly.map verdict) = .unknown ∧
        ∃ x ∈ runtimeVals, verdict x = .unsafe_ := by
  refine ⟨fun n => if n = 0 then .safe else .unsafe_, [0, 1], [0], ?_, rfl, rfl, rfl, 1, by simp, rfl⟩
  intro h
  have := h 1 (by simp)
  simp at this

/-- Concrete conformance witness exercising all four negative frame-map shapes,
    the rule 13y withdrawal boundary, and both positive controls simultaneously. -/
theorem concrete_callback_stored_in_frame_map_witness :
    functionVerdict .safe .mutableStructInit [.safe] = .unknown ∧
      functionVerdict .safe .mutableArrayInit [.safe] = .unknown ∧
      functionVerdict .safe .constStructFormalInit [.safe] = .unknown ∧
      functionVerdict .safe .constArrayFormalInit [.safe] = .unknown ∧
      wrapperCallVerdict true false false [.stored] [.safe] = .unknown ∧
      functionVerdict .safe .directContracted [.safe] = .safe ∧
      wrapperCallVerdict true false false [.directCallMatch] [.safe] = .safe := by
  decide

end QCore.CallbackStoredInFrameMap
