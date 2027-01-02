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

/-!
# Callback registry contract boundary
(card CG22-CALLBACK-REGISTRY-CONTRACT, gateway rules 11p, 12k, 13u–13y)

Formalizes the fail-closed conformance boundary for callback registration and
callback-member invocation without a callback-capture contract vocabulary,
corresponding to:

* `crates/qcore-c-gateway/src/indirect_calls.rs` (`resolve`, `Open`,
  `join_over`, `registrations`, `context_trace`, `callback_trace`)
* `crates/qcore-c-gateway/src/legacy_indirect_calls.rs` (`function_edits`,
  `rewrite_unit`)
* `crates/qcore-c-gateway/src/legacy_callback_member_attribution.rs`
  (`statement_member_refusal`, `callback_condition_refusal`)

Key invariants proved:
1. An uncontracted callback registration call (`register_cb(ctx, my_cb, p)`)
   stays fail-closed `Unknown` and never silently discharges or drops the
   tracked userdata's `owned` custody.
2. Storing a callback and userdata into a struct (`ctx->cb = my_cb;
   ctx->data = p;`) and invoking through the struct member
   (`ctx->cb(ctx->data)`) resolves to an open candidate set
   (`MemberThroughPointer`), is never rewritten, stays `Unknown` (never
   `Safe`), and never silently discharges custody.
3. Calling a contracted `Borrowed` registration function on a tracked
   `q_alloc()` userdata preserves `owned` custody; without an explicit release
   before exit, the exit custody check catches `Unsafe` (`Leak`, never `Safe`).
4. Positive control: a direct contracted `Borrowed` call on a tracked pointer
   followed by explicit release before exit certifies `Safe`.
5. Callback-member refusal re-attribution (`legacy_callback_member_attribution`)
   is strictly description-only over `Unknown` nodes and never lowers `Unknown`
   to `Safe` or alters userdata custody.
-/

namespace QCore.CallbackRegistryBoundary

open QCore.IndirectCalls (Verdict join joinOver Ev callbackTrace
  an_open_set_is_unknown an_escaped_registration_is_unknown
  invocation_after_release_is_never_safe)

/-! ## Userdata custody and registry boundary operations -/

/-- Custody state of a tracked `q_alloc()` userdata pointer. -/
inductive UserdataCustody where
  | owned
  | released
  deriving DecidableEq, Repr

/-- Operations along the `CG22-CALLBACK-REGISTRY-CONTRACT` boundary. -/
inductive RegistrySite where
  /-- Uncontracted `register_cb(ctx, my_cb, p)` passing a function designator
      and tracked userdata (no callback-capture contract). -/
  | uncontractedRegistration
  /-- Storing `ctx->cb = my_cb; ctx->data = p;` and invoking `ctx->cb(ctx->data)`
      through a struct member pointer (open `MemberThroughPointer` set). -/
  | memberCallbackInvoke
  /-- Contracted `Borrowed` registration call on tracked userdata. -/
  | borrowedRegistration
  /-- Positive control: direct contracted `Borrowed` call on tracked userdata. -/
  | directContractedBorrowed
  /-- Explicit `q_free(p)` releasing tracked userdata. -/
  | explicitRelease
  deriving DecidableEq, Repr

/-- Whether `legacy_indirect_calls::rewrite_unit` rewrites a site.
    Registrations are census-only (`record_row`); member-through-pointer
    invocations have an open candidate set (`Open::MemberThroughPointer`). -/
def siteRewritten : RegistrySite → Bool
  | .uncontractedRegistration => false
  | .memberCallbackInvoke => false
  | .borrowedRegistration => false
  | .directContractedBorrowed => false
  | .explicitRelease => false

/-- Local custody transition and call-site verdict for one `RegistrySite`.
    Only `explicitRelease` discharges `owned` custody. -/
def applySite (site : RegistrySite) (c : UserdataCustody) : UserdataCustody × Verdict :=
  match site with
  | .uncontractedRegistration => (c, .unknown)
  | .memberCallbackInvoke => (c, joinOver false [])
  | .borrowedRegistration => (c, .safe)
  | .directContractedBorrowed => (c, .safe)
  | .explicitRelease =>
    match c with
    | .owned => (.released, .safe)
    | .released => (.released, .unsafe_)

/-- Exit-time custody obligation: an `owned` pointer reaching function exit
    without release is a `Leak` (`Unsafe`). -/
def exitVerdict : UserdataCustody → Verdict
  | .owned => .unsafe_
  | .released => .safe

/-- Evaluate a sequence of boundary operations starting from custody `c`
    and accumulated verdict `acc`, finishing with the exit custody check. -/
def evalTrace : List RegistrySite → UserdataCustody → Verdict → Verdict
  | [], c, acc => join acc (exitVerdict c)
  | op :: ops, c, acc =>
    let (c', v) := applySite op c
    evalTrace ops c' (join acc v)

/-- Evaluate a function body starting immediately after `void *p = q_alloc();`. -/
def evalFromOwned (ops : List RegistrySite) : Verdict :=
  evalTrace ops .owned .safe

/-! ## Join monotonicity helpers -/

theorem join_non_safe_left (a b : Verdict) (ha : a ≠ .safe) :
    join a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [join, Verdict.rank]

theorem join_non_safe_right (a b : Verdict) (hb : b ≠ .safe) :
    join a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [join, Verdict.rank]

theorem evalTrace_preserves_non_safe (ops : List RegistrySite) (c : UserdataCustody)
    (acc : Verdict) (hacc : acc ≠ .safe) :
    evalTrace ops c acc ≠ .safe := by
  induction ops generalizing c acc with
  | nil =>
    simp only [evalTrace]
    exact join_non_safe_left acc (exitVerdict c) hacc
  | cons op ops ih =>
    simp only [evalTrace]
    exact ih (applySite op c).1 (join acc (applySite op c).2)
      (join_non_safe_left acc (applySite op c).2 hacc)

/-! ## No silent custody discharge -/

/-- No non-release operation ever discharges `owned` custody. -/
theorem no_silent_custody_discharge (op : RegistrySite) (h : op ≠ .explicitRelease) :
    (applySite op .owned).1 = .owned := by
  cases op <;> simp_all [applySite]

/-- Any trace that omits `explicitRelease` keeps `owned` custody to exit and
    can never certify `Safe`. -/
theorem trace_without_explicit_release_never_safe (ops : List RegistrySite)
    (hno : RegistrySite.explicitRelease ∉ ops) :
    evalFromOwned ops ≠ .safe := by
  unfold evalFromOwned
  suffices ∀ acc, evalTrace ops .owned acc ≠ .safe from this .safe
  induction ops with
  | nil =>
    intro acc
    simp only [evalTrace, exitVerdict]
    exact join_non_safe_right acc .unsafe_ (by decide)
  | cons op ops ih =>
    intro acc
    have hne : op ≠ .explicitRelease := fun heq => hno (by simp [heq])
    have htail : RegistrySite.explicitRelease ∉ ops := fun hmem => hno (List.mem_cons_of_mem _ hmem)
    simp only [evalTrace]
    rw [no_silent_custody_discharge op hne]
    exact ih htail (join acc (applySite op .owned).2)

/-! ## Negative fail-closed boundary theorems -/

/-- Uncontracted `register_cb(ctx, my_cb, p)` is never rewritten, stays
    `Unknown`, and preserves `owned` custody. -/
theorem uncontracted_registration_fail_closed :
    siteRewritten .uncontractedRegistration = false ∧
      applySite .uncontractedRegistration .owned = (.owned, .unknown) := by
  decide

/-- Uncontracted registration followed by `q_free(p)` stays `Unknown` (never `Safe`). -/
theorem uncontracted_registration_with_release_is_unknown :
    evalFromOwned [.uncontractedRegistration, .explicitRelease] = .unknown ∧
      evalFromOwned [.uncontractedRegistration, .explicitRelease] ≠ .safe := by
  decide

/-- Uncontracted registration without release never certifies `Safe`. -/
theorem uncontracted_registration_without_release_never_safe :
    evalFromOwned [.uncontractedRegistration] = .unsafe_ ∧
      evalFromOwned [.uncontractedRegistration] ≠ .safe := by
  decide

/-- Invoking a registered callback through a struct member (`ctx->cb(ctx->data)`)
    is never rewritten, stays `Unknown` (open `MemberThroughPointer`), and
    preserves `owned` custody. -/
theorem member_callback_invoke_fail_closed :
    siteRewritten .memberCallbackInvoke = false ∧
      applySite .memberCallbackInvoke .owned = (.owned, .unknown) := by
  decide

/-- Member callback invocation followed by `q_free(p)` stays `Unknown` (never `Safe`). -/
theorem member_callback_invoke_with_release_is_unknown :
    evalFromOwned [.memberCallbackInvoke, .explicitRelease] = .unknown ∧
      evalFromOwned [.memberCallbackInvoke, .explicitRelease] ≠ .safe := by
  decide

/-- Member callback invocation without release never certifies `Safe`. -/
theorem member_callback_invoke_without_release_never_safe :
    evalFromOwned [.memberCallbackInvoke] = .unsafe_ ∧
      evalFromOwned [.memberCallbackInvoke] ≠ .safe := by
  decide

/-- A contracted `Borrowed` registration call preserves `owned` custody; when
    the userdata is not released before exit, it catches `Unsafe` (`Leak`,
    never `Safe`). -/
theorem borrowed_registration_leaked_is_unsafe :
    (applySite .borrowedRegistration .owned).1 = .owned ∧
      evalFromOwned [.borrowedRegistration] = .unsafe_ ∧
      evalFromOwned [.borrowedRegistration] ≠ .safe := by
  decide

/-- Any trace containing an uncontracted registration or a member-through-pointer
    callback invocation can never certify `Safe`. -/
theorem trace_with_uncontracted_or_member_never_safe (ops : List RegistrySite)
    (h : RegistrySite.uncontractedRegistration ∈ ops ∨
         RegistrySite.memberCallbackInvoke ∈ ops) :
    evalFromOwned ops ≠ .safe := by
  unfold evalFromOwned
  suffices ∀ c acc, evalTrace ops c acc ≠ .safe from this .owned .safe
  induction ops with
  | nil => simp at h
  | cons op ops ih =>
    intro c acc
    simp only [evalTrace]
    rcases h with hmem | hmem
    · rcases List.mem_cons.mp hmem with rfl | htail
      · have hns : (applySite .uncontractedRegistration c).2 ≠ .safe := by
          cases c <;> decide
        exact evalTrace_preserves_non_safe ops (applySite .uncontractedRegistration c).1
          (join acc (applySite .uncontractedRegistration c).2)
          (join_non_safe_right acc _ hns)
      · exact ih (Or.inl htail) (applySite op c).1 (join acc (applySite op c).2)
    · rcases List.mem_cons.mp hmem with rfl | htail
      · have hns : (applySite .memberCallbackInvoke c).2 ≠ .safe := by
          cases c <;> decide
        exact evalTrace_preserves_non_safe ops (applySite .memberCallbackInvoke c).1
          (join acc (applySite .memberCallbackInvoke c).2)
          (join_non_safe_right acc _ hns)
      · exact ih (Or.inr htail) (applySite op c).1 (join acc (applySite op c).2)

/-! ## Positive control theorems -/

/-- Positive control: a direct contracted `Borrowed` call on a `q_alloc()`
    pointer followed by explicit `q_free(p)` before exit certifies `Safe`. -/
theorem direct_contracted_borrowed_with_release_is_safe :
    evalFromOwned [.directContractedBorrowed, .explicitRelease] = .safe := by
  decide

/-- A contracted `Borrowed` registration call followed by explicit release
    before exit also discharges custody cleanly (`Safe`). -/
theorem borrowed_registration_with_release_is_safe :
    evalFromOwned [.borrowedRegistration, .explicitRelease] = .safe := by
  decide

/-! ## Callback lifecycle trace boundary (`QCore.IndirectCalls.callbackTrace`) -/

/-- A registration with no teardown (`[.register]` or `[.register, .invoke]`)
    is an escaped capture (`Unknown`, never `Safe`). -/
theorem escaped_registration_trace_is_unknown :
    callbackTrace [.register] = .unknown ∧
      callbackTrace [.register, .invoke] = .unknown ∧
      callbackTrace [.register] ≠ .safe := by
  decide

/-- Releasing userdata while still registered is `Unsafe` (never `Safe`). -/
theorem release_while_registered_is_unsafe :
    callbackTrace [.register, .release] = .unsafe_ ∧
      callbackTrace [.register, .release] ≠ .safe := by
  decide

/-! ## Callback-member refusal attribution monotonicity (`legacy_callback_member_attribution.rs`) -/

/-- Rule 12k amended (`legacy_callback_member_attribution.rs`) only re-attributes
    an `Unknown` refusal's description; it preserves both `Unknown` and custody. -/
def attributeMemberRefusal (state : UserdataCustody × Verdict) (memberRefused : Bool) :
    UserdataCustody × Verdict :=
  match state.2, memberRefused with
  | .unknown, true => (state.1, .unknown)
  | _, _ => state

theorem attribution_preserves_unknown_and_custody (c : UserdataCustody) (memberRefused : Bool) :
    attributeMemberRefusal (c, .unknown) memberRefused = (c, .unknown) ∧
      (attributeMemberRefusal (c, .unknown) memberRefused).2 ≠ .safe := by
  cases c <;> cases memberRefused <;> decide

end QCore.CallbackRegistryBoundary
