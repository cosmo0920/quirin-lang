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

import QCore.MemberPrepassMixedSpelling

/-! Audited companion to MEMBER-PREPASS-MIXED-SPELLING (gateway rule 12n, amended in place): canonical path normalization in the member-facts pre-pass preserves unit identity and scope exclusion matching across symlinked and relative spellings, deduplicates and orders `TokensAbsent` evidence files by located path while keeping spelled paths for publication (making the first-cited file and re-check outcome spelling-invariant), and fails closed when a generator source or link-line path escapes its declared root or cannot be canonicalized. -/

#print axioms QCore.MemberPrepassMixedSpelling.located_matching_preserves_exclusion
#print axioms QCore.MemberPrepassMixedSpelling.escaping_symlink_not_falsely_excluded
#print axioms QCore.MemberPrepassMixedSpelling.dedupe_located_keys_mem
#print axioms QCore.MemberPrepassMixedSpelling.dedupe_located_keys_sorted
#print axioms QCore.MemberPrepassMixedSpelling.dedupe_located_keys_nodup
#print axioms QCore.MemberPrepassMixedSpelling.mixed_spelling_same_located_sequence
#print axioms QCore.MemberPrepassMixedSpelling.first_citing_located_file_invariant
#print axioms QCore.MemberPrepassMixedSpelling.recheck_invariant_under_mixed_spelling
#print axioms QCore.MemberPrepassMixedSpelling.escaping_source_drops_exclusion
#print axioms QCore.MemberPrepassMixedSpelling.unrelated_source_drops_exclusion
#print axioms QCore.MemberPrepassMixedSpelling.unresolved_path_drops_exclusion
#print axioms QCore.MemberPrepassMixedSpelling.refused_path_never_closes_member
