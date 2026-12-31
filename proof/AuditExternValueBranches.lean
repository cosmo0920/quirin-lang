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

import QCore.ExternValueBranches

/-! Audited companion to card `W48-QR-EXTERN-VALUE-BRANCHES`: branching on a
bound `bool` scalar value on `source.extern-call.v1` requires a `bool`
condition, enforces identical ending custody sets across both arms, refuses
intra-arm double-release and use-after-release, and keeps arm-local scalar
bindings scoped to their arm. -/

#print axioms QCore.ExternValueBranches.unbound_condition_refused
#print axioms QCore.ExternValueBranches.non_bool_condition_refused
#print axioms QCore.ExternValueBranches.branch_requires_bool_condition
#print axioms QCore.ExternValueBranches.branch_arms_agree_on_custody
#print axioms QCore.ExternValueBranches.custody_mismatch_refused
#print axioms QCore.ExternValueBranches.release_requires_live
#print axioms QCore.ExternValueBranches.borrow_requires_live
#print axioms QCore.ExternValueBranches.not_mem_removeLive
#print axioms QCore.ExternValueBranches.double_release_refused
#print axioms QCore.ExternValueBranches.arm_values_do_not_escape
#print axioms QCore.ExternValueBranches.balanced_empty_else_admitted
#print axioms QCore.ExternValueBranches.balanced_release_both_arms_admitted
#print axioms QCore.ExternValueBranches.balanced_local_alloc_free_admitted
