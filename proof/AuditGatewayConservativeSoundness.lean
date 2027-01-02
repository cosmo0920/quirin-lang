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

import QCore.GatewayConservativeSoundness

/-!
Audit manifest for card `GATEWAY-CONSERVATIVE-UNATTACHED` (Batch 89, Run 2 Cycle 20/20).

Verifies zero `sorry` and zero project axioms across:
1. Four-value verdict lattice order (`Safe < Pending < Unknown < Unsafe`) and
   join/fold monotonicity;
2. Non-promotion under conservative approximation and refusal (`Unknown` and
   every non-`Safe` verdict never become `Safe`);
3. Stage-level fail-closed soundness for projection, contract resolution and
   withdrawal, typed `reviewPending` holds, custody refutations, and
   independent certificate scope containment;
4. Top-level conservative-checker soundness theorem
   `gateway_conservative_soundness` (abstract gateway model) and unit
   composition monotonicity;
5. Concrete control matrix covering `Safe`, `Pending`, `Unknown`, `Unsafe`,
   and unverified-certificate refusal.
-/

#print axioms QCore.GatewayConservativeSoundness.le_refl
#print axioms QCore.GatewayConservativeSoundness.le_trans
#print axioms QCore.GatewayConservativeSoundness.le_antisymm
#print axioms QCore.GatewayConservativeSoundness.join_is_lub
#print axioms QCore.GatewayConservativeSoundness.join_monotone
#print axioms QCore.GatewayConservativeSoundness.fold_monotone
#print axioms QCore.GatewayConservativeSoundness.conservative_approx_never_promotes_unknown
#print axioms QCore.GatewayConservativeSoundness.conservative_approx_never_promotes_non_safe
#print axioms QCore.GatewayConservativeSoundness.join_unknown_never_promotes_to_safe
#print axioms QCore.GatewayConservativeSoundness.projection_failure_never_safe
#print axioms QCore.GatewayConservativeSoundness.contract_withdrawal_or_missing_never_safe
#print axioms QCore.GatewayConservativeSoundness.review_pending_never_safe
#print axioms QCore.GatewayConservativeSoundness.refuted_obligation_forces_unsafe
#print axioms QCore.GatewayConservativeSoundness.unverified_certificate_blocks_safe
#print axioms QCore.GatewayConservativeSoundness.gateway_conservative_soundness
#print axioms QCore.GatewayConservativeSoundness.unit_extension_monotone
#print axioms QCore.GatewayConservativeSoundness.non_safe_function_keeps_unit_non_safe
#print axioms QCore.GatewayConservativeSoundness.refuted_function_forces_unit_unsafe
#print axioms QCore.GatewayConservativeSoundness.control_gateway_conservative_matrix
