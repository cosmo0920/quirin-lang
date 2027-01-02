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

import QCore.UnionLeavesOtherCauses

/-! Audited Lean companion to card **CG13-UNION-LEAVES-OTHER-CAUSES**:
fail-closed composition of rule 10w (`QCore.UnionBitfieldPlace.decideStep`)
with co-occurring gateway causes (union pointer stores, freed owners,
`volatile`/`_Atomic` qualifiers, punned pointer reads, union bit-fields, and
other blocking causes), soundness, and positive controls for clean scalar
union and struct bit-field reads/writes. -/

-- Negative fail-closed refusals.
#print axioms QCore.UnionLeavesOtherCauses.union_pointer_store_never_safe
#print axioms QCore.UnionLeavesOtherCauses.freed_owner_access_never_safe
#print axioms QCore.UnionLeavesOtherCauses.volatile_or_atomic_access_never_safe
#print axioms QCore.UnionLeavesOtherCauses.punned_union_pointer_read_never_safe
#print axioms QCore.UnionLeavesOtherCauses.other_cause_blocks_even_when_rule10w_admits
#print axioms QCore.UnionLeavesOtherCauses.union_bitfield_and_unread_never_safe
#print axioms QCore.UnionLeavesOtherCauses.rule10w_admission_not_sufficient_for_safe

-- Soundness.
#print axioms QCore.UnionLeavesOtherCauses.safe_leaf_requires_all_gates

-- Positive controls.
#print axioms QCore.UnionLeavesOtherCauses.clean_union_scalar_write_certifies_safe
#print axioms QCore.UnionLeavesOtherCauses.clean_union_scalar_read_certifies_safe
#print axioms QCore.UnionLeavesOtherCauses.clean_bitfield_scalar_read_and_write_certify_safe
