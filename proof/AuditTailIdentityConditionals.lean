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

import QCore.TailIdentityConditionals

/-! Audited companion to card **CG26-TAIL-IDENTITY-CONDITIONALS** (gateway rule 12g):
a declared-tail conditional whose condition, then-arm, or else-arm may carry a
tracked identity (owned, freed, address-taken, or derived) refuses fail-closed,
while a pure data conditional (`flag ? "yes" : "no"`, `n > 0 ? a : b`) is
admitted. -/

-- Tracked-identity origins.
#print axioms QCore.TailIdentityConditionals.pureData_carries_no_identity
#print axioms QCore.TailIdentityConditionals.owned_carries_identity
#print axioms QCore.TailIdentityConditionals.freed_carries_identity
#print axioms QCore.TailIdentityConditionals.addressTaken_carries_identity
#print axioms QCore.TailIdentityConditionals.derived_carries_identity

-- General conditional boundary.
#print axioms QCore.TailIdentityConditionals.cond_never_borrowed
#print axioms QCore.TailIdentityConditionals.cond_admitted_iff_all_data
#print axioms QCore.TailIdentityConditionals.cond_with_identity_condition_refused_by_name
#print axioms QCore.TailIdentityConditionals.cond_with_identity_then_arm_refused_by_name
#print axioms QCore.TailIdentityConditionals.cond_with_identity_else_arm_refused_by_name
#print axioms QCore.TailIdentityConditionals.cond_with_any_carrying_name_refused

-- Per-origin fail-closed refusals.
#print axioms QCore.TailIdentityConditionals.cond_self_fallback_refused
#print axioms QCore.TailIdentityConditionals.cond_address_taken_condition_refused
#print axioms QCore.TailIdentityConditionals.cond_owned_then_arm_refused
#print axioms QCore.TailIdentityConditionals.cond_owned_else_arm_refused
#print axioms QCore.TailIdentityConditionals.cond_freed_arm_refused
#print axioms QCore.TailIdentityConditionals.cond_derived_arm_refused
#print axioms QCore.TailIdentityConditionals.cond_both_arms_owned_refused

-- Positive controls.
#print axioms QCore.TailIdentityConditionals.pure_data_cond_admitted
#print axioms QCore.TailIdentityConditionals.flag_string_cond_admitted
#print axioms QCore.TailIdentityConditionals.scalar_comparison_cond_admitted

-- Fail-closed verdict soundness.
#print axioms QCore.TailIdentityConditionals.identity_cond_is_fail_closed
