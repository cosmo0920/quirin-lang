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

import QCore.CountedUserMemberInc

/-! Card **FP-PLUG-COUNTED-USER-DIRECT-MEMBER-INC**: fail-closed handling of
direct member increments on exit-clause-tracked formals whose record type has
no declared counter member (eliminating false positive C-14 on
`flb_hs_buf_acquire` while preserving genuine missing-increment refutations and
W47 distinct-record neutrality). -/

#print axioms QCore.CountedUserMemberInc.never_promotes_to_matched
#print axioms QCore.CountedUserMemberInc.exit_formal_distinct_declared_member_is_unresolved
#print axioms QCore.CountedUserMemberInc.exit_formal_undeclared_step_write_is_unresolved
#print axioms QCore.CountedUserMemberInc.flb_hs_buf_acquire_is_undecided_not_refuted
#print axioms QCore.CountedUserMemberInc.flb_hs_buf_acquire_restored_holds
#print axioms QCore.CountedUserMemberInc.missing_increment_stays_refuted
#print axioms QCore.CountedUserMemberInc.partial_missing_increment_stays_refuted
#print axioms QCore.CountedUserMemberInc.non_exit_formal_distinct_preserved
#print axioms QCore.CountedUserMemberInc.declared_counter_record_preserved
