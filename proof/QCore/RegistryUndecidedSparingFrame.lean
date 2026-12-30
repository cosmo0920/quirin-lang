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

import QCore.RefusedBindingPoison

/-!
# Sparing frame for a `ContractCall` refused at transfer (`REGISTRY-UNDECIDED-CALL-POISONS-EVERY-BINDING`)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_c.rs`
(`Parser::call_refused_writes`) and `crates/qcore-c-gateway/src/legacy_transfer.rs`
(the unsanctioned-destination refusal arm of `LegacyInstruction::ContractCall`,
including calls refused as `callback-registry-undecided` under rule 13w such as
`*missing_topic_ids = rd_list_new(1, rd_list_Uuid_destroy);`).

## What is proved

* **Fail-closed poison (`callPoisons`).**
  - An unbounded refusal (`RefusedWrites::Unbounded`, the default) poisons every
    binding (`unbounded_call_always_poisons`).
  - Any binding outside `frame_protected_locals` (non-plain place, undeclared,
    static/`_Thread_local`/block-scope `extern`, file-scope, or address-taken
    anywhere in the body) is always poisoned (`unprotected_binding_always_poisons`,
    `address_taken_local_never_spared`).
  - Any binding mentioned anywhere in the call's statement text (destination,
    destination root, arguments, argument subexpressions, write positions) is
    always poisoned (`mentioned_in_call_always_poisons`).
  - Any binding equal to the destination or its root is always poisoned
    (`dest_or_root_always_poisons`).
  - A binding is spared if and only if all four positive premises hold
    (`call_spared_iff`), and an unrelated non-address-taken automatic local is
    spared (`unrelated_protected_local_spared`).
* **Refinement of rule 10a.** Whenever every written name is mentioned in the
  call text (`writtenInRefused = true → mentionedInCall = true`), `callPoisons`
  poisons at least every binding that rule 10a's `RefusedBindingPoison.poisons`
  poisons (`call_poisons_refines_rule_10a`).
* **Refusal preservation.** Applying the sparing frame never weakens the
  refusal: the `Unsupported` diagnostic (including `callback-registry-undecided`)
  remains and the function verdict is never `Safe` (`refused_call_never_safe`,
  `refusal_diagnostic_preserved`).
-/

namespace QCore.RegistryUndecidedSparingFrame

open QCore.RefusedBindingPoison

/-- Whether a `ContractCall` refused at transfer poisons a binding.
    `bounded = false` models `RefusedWrites::Unbounded` (the fail-closed default).
    `frameProtected` models membership in `frame_protected_locals`.
    `mentionedInCall` models whether the binding's identifier appears anywhere
    in the call's statement tokens (destination, destination root, arguments,
    argument subexpressions, or write positions).
    `isDestOrRoot` models whether the binding equals the destination or its
    `place_root`. -/
def callPoisons (bounded frameProtected mentionedInCall isDestOrRoot : Bool) : Bool :=
  !bounded || !frameProtected || mentionedInCall || isDestOrRoot

/-- Four-value verdict relevant to a refused call's function outcome. -/
inductive CallRefusalVerdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Outcome of transferring a refused `ContractCall` with a sparing frame:
    the `Unsupported` refusal is always emitted and the verdict is `unknown`
    (never `safe`), regardless of whether any unrelated binding is spared. -/
structure RefusalOutcome where
  refusalEmitted : Bool
  verdict : CallRefusalVerdict
  deriving DecidableEq, Repr

/-- Applying rule 10a's sparing frame to a refused `ContractCall` preserves
    both the refusal diagnostic and the `unknown` verdict. -/
def transferRefusedCall (_sparesSomeBinding : Bool) : RefusalOutcome :=
  { refusalEmitted := true, verdict := .unknown }

/-! ## Fail-closed poison theorems -/

theorem unbounded_call_always_poisons (fp mentioned destOrRoot : Bool) :
    callPoisons false fp mentioned destOrRoot = true := by
  simp [callPoisons]

theorem unprotected_binding_always_poisons (bounded mentioned destOrRoot : Bool) :
    callPoisons bounded false mentioned destOrRoot = true := by
  cases bounded <;> simp [callPoisons]

theorem mentioned_in_call_always_poisons (bounded fp destOrRoot : Bool) :
    callPoisons bounded fp true destOrRoot = true := by
  cases bounded <;> cases fp <;> simp [callPoisons]

theorem dest_or_root_always_poisons (bounded fp mentioned : Bool) :
    callPoisons bounded fp mentioned true = true := by
  cases bounded <;> cases fp <;> cases mentioned <;> rfl

theorem address_taken_local_never_spared
    (bounded pn df sd fs mentioned destOrRoot : Bool) :
    callPoisons bounded (isFrameProtected pn df sd fs true) mentioned destOrRoot = true := by
  rw [address_taken_not_protected]
  exact unprotected_binding_always_poisons bounded mentioned destOrRoot

theorem call_spared_iff (bounded fp mentioned destOrRoot : Bool) :
    callPoisons bounded fp mentioned destOrRoot = false ↔
      bounded = true ∧ fp = true ∧ mentioned = false ∧ destOrRoot = false := by
  cases bounded <;> cases fp <;> cases mentioned <;> cases destOrRoot <;> decide

theorem unrelated_protected_local_spared :
    callPoisons true (isFrameProtected true true false false false) false false = false := rfl

/-! ## Refinement of rule 10a -/

theorem call_poisons_refines_rule_10a
    (bounded fp written mentioned destOrRoot : Bool)
    (h_written_mentioned : written = true → mentioned = true)
    (h_10a : poisons bounded fp written = true) :
    callPoisons bounded fp mentioned destOrRoot = true := by
  cases bounded <;> cases fp <;> cases written <;> cases mentioned <;> cases destOrRoot <;>
    simp_all [poisons, callPoisons]

/-! ## Refusal preservation theorems -/

theorem refused_call_never_safe (sparesSomeBinding : Bool) :
    (transferRefusedCall sparesSomeBinding).verdict ≠ .safe := by
  simp [transferRefusedCall]

theorem refusal_diagnostic_preserved (sparesSomeBinding : Bool) :
    (transferRefusedCall sparesSomeBinding).refusalEmitted = true := rfl

end QCore.RegistryUndecidedSparingFrame
