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

import QCore.W44CalleeCrossUnitSummary

/-! Audited companion to `W44-CALLEE-CROSS-UNIT-SUMMARY`. -/

-- Verdict lattice helpers.
#print axioms QCore.W44CalleeCrossUnitSummary.joinStatus_safe_left
#print axioms QCore.W44CalleeCrossUnitSummary.joinStatus_safe_right
#print axioms QCore.W44CalleeCrossUnitSummary.joinStatus_unknown_never_safe
#print axioms QCore.W44CalleeCrossUnitSummary.joinStatus_safe_unknown

-- Pinned home admissibility.
#print axioms QCore.W44CalleeCrossUnitSummary.homeAdmissible_iff
#print axioms QCore.W44CalleeCrossUnitSummary.internalStatic_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.externalInline_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.unknown_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.unsafe_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.unvalidated_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.transitive_import_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.source_mismatch_home_inadmissible
#print axioms QCore.W44CalleeCrossUnitSummary.environment_mismatch_home_inadmissible

-- Core soundness and fail-closed standing theorems.
#print axioms QCore.W44CalleeCrossUnitSummary.declaration_precedence
#print axioms QCore.W44CalleeCrossUnitSummary.importAdmitted_iff
#print axioms QCore.W44CalleeCrossUnitSummary.unadmitted_undeclared_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.missing_home_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.ambiguous_home_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.unverified_link_standing_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.failed_link_condition_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.link_digest_mismatch_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.inadmissible_home_fails_closed
#print axioms QCore.W44CalleeCrossUnitSummary.caller_defined_refuses_import

-- Positive control and bridge to QCore.CrossUnitSummary.admitted.
#print axioms QCore.W44CalleeCrossUnitSummary.admitted_cross_unit_certifies_safe
#print axioms QCore.W44CalleeCrossUnitSummary.importAdmitted_discharges_cross_unit_admitted

-- Concrete conformance witness.
#print axioms QCore.W44CalleeCrossUnitSummary.concrete_w44_callee_cross_unit_summary_witness
