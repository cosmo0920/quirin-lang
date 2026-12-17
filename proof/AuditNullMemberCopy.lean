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

import QCore.NullMemberCopy
import QCore.Vectors.NullMemberCopyVectors

/-! Audited companion to card FQ-79 (NULL-MEMBER-COPY-TEST-PATH, gateway rule 14z). -/

#print axioms QCore.NullMemberCopy.exact_gives_kept
#print axioms QCore.NullMemberCopy.a_link_survives_a_stable_write
#print axioms QCore.NullMemberCopy.assignments_end_the_link
#print axioms QCore.NullMemberCopy.nothing_survives_without_stability
#print axioms QCore.NullMemberCopy.only_non_null_is_carried
#print axioms QCore.NullMemberCopy.a_carried_fact_holds
#print axioms QCore.NullMemberCopy.join_is_sound
#print axioms QCore.NullMemberCopy.a_tested_copy_discharges_the_scope_entry
#print axioms QCore.NullMemberCopy.an_unstable_write_breaks_the_link
#print axioms QCore.NullMemberCopy.a_kept_link_carries_no_null
#print axioms QCore.NullMemberCopy.a_link_is_never_strengthened
#print axioms QCore.Vectors.NullMemberCopyVectors.after_vectors_hold
#print axioms QCore.Vectors.NullMemberCopyVectors.join_vectors_hold
#print axioms QCore.Vectors.NullMemberCopyVectors.transfer_vectors_hold
#print axioms QCore.Vectors.NullMemberCopyVectors.after_vectors_count
#print axioms QCore.Vectors.NullMemberCopyVectors.join_vectors_count
#print axioms QCore.Vectors.NullMemberCopyVectors.transfer_vectors_count
