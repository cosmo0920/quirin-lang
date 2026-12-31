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

import QCore.RevisionCompareIdentity

/-! Card **W45-REVISION-COMPARE-MATCHED-IDENTITY**: `quirin-audit compare`
reports every contract in force whose `matched_reviewed_at` identity differs
between the two runs, stays quiet on identical identities, and preserves all
mode, status and text-digest change detections.

The Rust boundary is pinned by `crates/qcore-audit/src/revision_compare.rs` and
`crates/qcore-audit/tests/revision_compare_identity.rs`. -/

#print axioms QCore.RevisionCompareIdentity.in_force_identity_transition_is_flagged
#print axioms QCore.RevisionCompareIdentity.same_text_distinct_identities_flagged
#print axioms QCore.RevisionCompareIdentity.identical_identities_are_quiet
#print axioms QCore.RevisionCompareIdentity.mode_status_digest_change_preserved
#print axioms QCore.RevisionCompareIdentity.in_force_changed_iff
#print axioms QCore.RevisionCompareIdentity.contract_added_in_force
#print axioms QCore.RevisionCompareIdentity.contract_removed_in_force
