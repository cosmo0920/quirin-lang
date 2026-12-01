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

import QCore.QuantLiveNullableOwner

/-! Audited companion to QUANT-LIVE-NULLABLE-OWNER: `quant live #B;` is
unconditional liveness, backed only by `resource_owned(B, nonnull)` (contract
specification C09.3, language specification §L07.4, C04.2; ATS2 review
2026-12-01, §3). -/

#print axioms QCore.QuantLiveNullableOwner.null_fails_liveness
#print axioms QCore.QuantLiveNullableOwner.a_nonnull_owner_entails_liveness
#print axioms QCore.QuantLiveNullableOwner.a_nullable_owner_admits_a_non_live_actual
#print axioms QCore.QuantLiveNullableOwner.backs_iff_admission_entails_liveness
#print axioms QCore.QuantLiveNullableOwner.a_backed_part_holds
#print axioms QCore.QuantLiveNullableOwner.a_nullable_owner_is_live_on_the_non_null_branch
#print axioms QCore.QuantLiveNullableOwner.vectors
