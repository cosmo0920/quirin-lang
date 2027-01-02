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

import QCore.MemberCustodyThroughFormalParent

/-! Audited Lean companion to card `MEMBER-CUSTODY-THROUGH-FORMAL-PARENT`.

Proves fail-closed refusal to publish a plain `Borrowed` summary (or enter the
ordinary function contract table) when a local helper mutates member custody
on a kept formal parent — releasing `parent->child`, releasing `&parent->child`,
releasing a formal array element `parent[i]`, storing an owned `q_alloc()` or
custody-carrying local pointer into `parent->child`, storing another formal
pointer into `parent->child`, or cascading through a member-effect callee —
ensuring local-parent callers remain `Unknown` (never `Safe`), alongside
positive validation for pure scalar-reading helpers and rule-5k P4 destructors.
-/

#print axioms QCore.MemberCustodyThroughFormalParent.unmodeled_body_never_publishes
#print axioms QCore.MemberCustodyThroughFormalParent.kept_custody_mutation_never_plain_borrowed
#print axioms QCore.MemberCustodyThroughFormalParent.kept_custody_mutation_local_caller_never_safe
#print axioms QCore.MemberCustodyThroughFormalParent.kept_member_release_never_plain_borrowed
#print axioms QCore.MemberCustodyThroughFormalParent.kept_member_address_release_refused
#print axioms QCore.MemberCustodyThroughFormalParent.kept_element_release_refused
#print axioms QCore.MemberCustodyThroughFormalParent.kept_owned_store_refused
#print axioms QCore.MemberCustodyThroughFormalParent.kept_local_pointer_store_refused
#print axioms QCore.MemberCustodyThroughFormalParent.kept_formal_store_never_plain_borrowed
#print axioms QCore.MemberCustodyThroughFormalParent.kept_member_effect_call_never_plain_borrowed
#print axioms QCore.MemberCustodyThroughFormalParent.plain_borrowed_implies_no_custody_mutation
#print axioms QCore.MemberCustodyThroughFormalParent.pure_scalar_reader_publishes_plain_borrowed
#print axioms QCore.MemberCustodyThroughFormalParent.member_release_with_parent_release_publishes_plain_released
