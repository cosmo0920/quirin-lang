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

import QCore.AbiEnumUnitFrontendFlags

/-! Audited companion to `ABI-ENUM-UNIT-FRONTEND-FLAGS` (gateway rule 12u). -/

-- Frontend flag admission (CTargetIdentity::admit_flags & closed CFrontendFlag).
#print axioms QCore.AbiEnumUnitFrontendFlags.shortEnums_refused
#print axioms QCore.AbiEnumUnitFrontendFlags.m32_refused
#print axioms QCore.AbiEnumUnitFrontendFlags.ilp32_target_refused
#print axioms QCore.AbiEnumUnitFrontendFlags.unknown_target_refused
#print axioms QCore.AbiEnumUnitFrontendFlags.target_and_arch_refused
#print axioms QCore.AbiEnumUnitFrontendFlags.duplicate_target_refused

-- Fail-closed ABI & verdict soundness.
#print axioms QCore.AbiEnumUnitFrontendFlags.unadmitted_flags_withdraw
#print axioms QCore.AbiEnumUnitFrontendFlags.unadmitted_flags_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.missing_source_scope_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.forged_probe_prefix_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.failed_clang_probe_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.mismatched_scalar_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.pointer_width_declaration_never_safe
#print axioms QCore.AbiEnumUnitFrontendFlags.safe_implies_admitted_and_exact_match
#print axioms QCore.AbiEnumUnitFrontendFlags.joinVerdict_unknown_never_safe

-- Concrete cross-target (LP64 vs LLP64) conformance witness.
#print axioms QCore.AbiEnumUnitFrontendFlags.cross_target_nonnegative_enum_distinguished
