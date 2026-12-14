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

import QCore.UntrackedMemberStore
import QCore.Vectors.UntrackedMemberStoreVectors

/-! Audited companion to card CB-3 (gateway rule 74aa): a body that stores a
pointer it never binds into a member of an aggregate it tracks publishes no
derived summary. The gate's decision vectors are single-source
(`untracked_member_store.vectors.json`); the hazard theorems show the
`Borrowed` reading the gate removes accepts a double release and accuses a
correct caller, and the refusal theorem that a withheld summary decides no
caller verdict. -/

#print axioms QCore.UntrackedMemberStore.withholds_iff_untracked_pointer
#print axioms QCore.UntrackedMemberStore.a_linked_store_is_unchanged
#print axioms QCore.UntrackedMemberStore.borrowed_reading_accepts_a_double_release
#print axioms QCore.UntrackedMemberStore.borrowed_reading_reports_a_false_leak
#print axioms QCore.UntrackedMemberStore.the_readings_differ_exactly_by_the_destructor
#print axioms QCore.UntrackedMemberStore.withheld_summary_never_decides
#print axioms QCore.UntrackedMemberStore.published_summary_calls_a_double_release_safe
#print axioms QCore.UntrackedMemberStore.published_summary_accuses_a_correct_caller
#print axioms QCore.Vectors.UntrackedMemberStoreVectors.decision_vectors_hold
