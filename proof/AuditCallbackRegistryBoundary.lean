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

import QCore.CallbackRegistryBoundary

/-! Audited companion to CG22-CALLBACK-REGISTRY-CONTRACT (gateway rules 11p, 12k, 13u–13y). -/

-- Join monotonicity helpers.
#print axioms QCore.CallbackRegistryBoundary.join_non_safe_left
#print axioms QCore.CallbackRegistryBoundary.join_non_safe_right
#print axioms QCore.CallbackRegistryBoundary.evalTrace_preserves_non_safe

-- No silent custody discharge.
#print axioms QCore.CallbackRegistryBoundary.no_silent_custody_discharge
#print axioms QCore.CallbackRegistryBoundary.trace_without_explicit_release_never_safe

-- Negative fail-closed boundary theorems.
#print axioms QCore.CallbackRegistryBoundary.uncontracted_registration_fail_closed
#print axioms QCore.CallbackRegistryBoundary.uncontracted_registration_with_release_is_unknown
#print axioms QCore.CallbackRegistryBoundary.uncontracted_registration_without_release_never_safe
#print axioms QCore.CallbackRegistryBoundary.member_callback_invoke_fail_closed
#print axioms QCore.CallbackRegistryBoundary.member_callback_invoke_with_release_is_unknown
#print axioms QCore.CallbackRegistryBoundary.member_callback_invoke_without_release_never_safe
#print axioms QCore.CallbackRegistryBoundary.borrowed_registration_leaked_is_unsafe
#print axioms QCore.CallbackRegistryBoundary.trace_with_uncontracted_or_member_never_safe

-- Positive control theorems.
#print axioms QCore.CallbackRegistryBoundary.direct_contracted_borrowed_with_release_is_safe
#print axioms QCore.CallbackRegistryBoundary.borrowed_registration_with_release_is_safe

-- Callback lifecycle trace boundary.
#print axioms QCore.CallbackRegistryBoundary.escaped_registration_trace_is_unknown
#print axioms QCore.CallbackRegistryBoundary.release_while_registered_is_unsafe

-- Callback-member refusal attribution monotonicity.
#print axioms QCore.CallbackRegistryBoundary.attribution_preserves_unknown_and_custody
