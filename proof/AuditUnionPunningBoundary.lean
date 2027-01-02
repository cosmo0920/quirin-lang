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

import QCore.UnionPunningBoundary

/-! Audited Lean companion to card **CG13-UNION-PUNNING-FLOW-INSENSITIVE**:
rule 10w's flow- and tag-insensitive union punning refusal, soundness of
admitted union pointer reads, and positive controls for unpunned scalar and
same-member-only reads. -/

-- Characterization and flow-insensitivity.
#print axioms QCore.UnionPunningBoundary.isPunned_eq_true_iff
#print axioms QCore.UnionPunningBoundary.isPunned_eq_false_iff
#print axioms QCore.UnionPunningBoundary.punsRead_position_irrelevant
#print axioms QCore.UnionPunningBoundary.isPunned_monotone

-- Negative fail-closed refusals.
#print axioms QCore.UnionPunningBoundary.conflicting_member_site_refuses_pointer_read
#print axioms QCore.UnionPunningBoundary.whole_union_site_refuses_pointer_read
#print axioms QCore.UnionPunningBoundary.conflicting_site_refuses_pointer_hop
#print axioms QCore.UnionPunningBoundary.missing_function_refuses_pointer_read

-- Soundness.
#print axioms QCore.UnionPunningBoundary.admitted_pointer_read_is_sound

-- Positive controls.
#print axioms QCore.UnionPunningBoundary.union_scalar_read_is_neutral
#print axioms QCore.UnionPunningBoundary.empty_sites_pointer_read_is_borrow
#print axioms QCore.UnionPunningBoundary.same_member_or_unrelated_sites_keep_pointer_read_borrow
