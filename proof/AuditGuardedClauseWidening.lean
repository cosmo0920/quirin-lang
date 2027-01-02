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

import QCore.GuardedClauseWidening

/-!
Audit manifest for card `GUARDED-CLAUSE-WIDENING` (contract specification
`§C04.14.1`, gateway rule `12w`).

Verifies zero `sorry` and zero project axioms across:
1. Four-value verdict lattice join properties;
2. Contract-loader guard restriction (guards stand only on
   `resource_retained_by`; guards on parameter modes, result modes, holder
   resets, holder paths, retained descriptors, `!=`, non-integer parameters,
   and clause parameters reject);
3. Call-site guard evaluation, in-unit body settlement (`settle`), and
   cautious union fail-closed monotonicity;
4. Cautious reset-meet lemma for future widening;
5. Concrete loader and call-site control vectors.
-/

-- Four-value verdict lattice.
#print axioms QCore.GuardedClauseWidening.joinStatus_safe_left
#print axioms QCore.GuardedClauseWidening.joinStatus_safe_right
#print axioms QCore.GuardedClauseWidening.joinStatus_unknown_never_safe
#print axioms QCore.GuardedClauseWidening.joinStatus_unsafe_never_safe

-- Contract-loader guard restriction.
#print axioms QCore.GuardedClauseWidening.guard_only_on_retained_by
#print axioms QCore.GuardedClauseWidening.guard_on_parameter_mode_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_result_mode_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_holder_reset_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_path_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_descriptor_rejected
#print axioms QCore.GuardedClauseWidening.guard_with_ne_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_non_integer_rejected
#print axioms QCore.GuardedClauseWidening.guard_on_clause_param_rejected

-- Call-site evaluation, body settlement, and cautious union.
#print axioms QCore.GuardedClauseWidening.only_decided_failure_drops_retention
#print axioms QCore.GuardedClauseWidening.unvalidated_body_forces_cautious_retention
#print axioms QCore.GuardedClauseWidening.undecided_variable_keeps_retention
#print axioms QCore.GuardedClauseWidening.shadowed_enum_keeps_retention
#print axioms QCore.GuardedClauseWidening.out_of_range_keeps_retention
#print axioms QCore.GuardedClauseWidening.cautious_monotonicity
#print axioms QCore.GuardedClauseWidening.release_while_held_never_safe_when_active
#print axioms QCore.GuardedClauseWidening.caller_holder_never_safe_when_active
#print axioms QCore.GuardedClauseWidening.unvalidated_body_never_safe_on_release_while_held
#print axioms QCore.GuardedClauseWidening.undecided_variable_never_safe_on_release_while_held
#print axioms QCore.GuardedClauseWidening.shadowed_enum_never_safe_on_release_while_held

-- Cautious widening lattice and concrete controls.
#print axioms QCore.GuardedClauseWidening.cautious_reset_meet_never_assumes_reset_when_one_arm_skips
#print axioms QCore.GuardedClauseWidening.control_loader_acceptance
#print axioms QCore.GuardedClauseWidening.control_call_site_verdicts
