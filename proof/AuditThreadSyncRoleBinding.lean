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

import QCore.ThreadSyncRoleBinding

/-! Audited companion to RUST-SIDE-CONTRACT-MIGRATION (gateway rule 10q as amended). -/

#print axioms QCore.ThreadSyncRoleBinding.bindOne_ok
#print axioms QCore.ThreadSyncRoleBinding.bindOne_undeclared
#print axioms QCore.ThreadSyncRoleBinding.bindOne_ambiguous
#print axioms QCore.ThreadSyncRoleBinding.bindOne_positions
#print axioms QCore.ThreadSyncRoleBinding.bindAll_ok
#print axioms QCore.ThreadSyncRoleBinding.bindAll_refuses
#print axioms QCore.ThreadSyncRoleBinding.bound_roles_are_declared
#print axioms QCore.ThreadSyncRoleBinding.an_undeclared_role_refuses
#print axioms QCore.ThreadSyncRoleBinding.binding_vectors_hold
#print axioms QCore.ThreadSyncRoleBinding.the_vectors_are_counted
