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

import QCore.RefcountMemberDrop

/-! Audited companion to REFCOUNT-MEMBER-REFERENCE-DROP (gateway rule 13b). -/

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountMemberDrop.member_field_drop_always_refused
#print axioms QCore.RefcountMemberDrop.member_copy_drop_always_refused
#print axioms QCore.RefcountMemberDrop.member_drop_never_safe
#print axioms QCore.RefcountMemberDrop.member_drop_under_null_guard_never_safe
#print axioms QCore.RefcountMemberDrop.member_copy_drop_never_safe
#print axioms QCore.RefcountMemberDrop.unbalanced_local_keep_never_safe

-- Positive control theorems.
#print axioms QCore.RefcountMemberDrop.balanced_local_keep_drop_is_safe
#print axioms QCore.RefcountMemberDrop.balanced_local_acquire_drop_is_safe

-- Master fail-closed soundness.
#print axioms QCore.RefcountMemberDrop.soundness_fail_closed
#print axioms QCore.RefcountMemberDrop.unverified_member_drop_never_safe
#print axioms QCore.RefcountMemberDrop.leak_never_safe
