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

import QCore.IndexTraversalFormalCopy

/-! Card **W43-INDEX-TRAVERSAL-FORMAL-COPY**: audit of read-only/stepping
local cursor copies over unbound single-level object-pointer formals, proving
positive admissions, fail-closed refusals for custody/escaping/mutating/
uncontracted uses, obligation preservation, bound-formal exclusion, and W4
`bind_unresolved_formals` signal preservation when withheld. -/

#print axioms QCore.IndexTraversalFormalCopy.const_or_mut_string_walk_admitted
#print axioms QCore.IndexTraversalFormalCopy.stepped_deref_walk_admitted
#print axioms QCore.IndexTraversalFormalCopy.pointer_range_walk_admitted
#print axioms QCore.IndexTraversalFormalCopy.borrowed_call_during_walk_admitted
#print axioms QCore.IndexTraversalFormalCopy.multi_level_pointer_refused
#print axioms QCore.IndexTraversalFormalCopy.custody_contract_formal_refused
#print axioms QCore.IndexTraversalFormalCopy.non_formal_root_refused
#print axioms QCore.IndexTraversalFormalCopy.custody_call_on_copy_withholds
#print axioms QCore.IndexTraversalFormalCopy.store_to_memory_withholds
#print axioms QCore.IndexTraversalFormalCopy.return_of_copy_withholds
#print axioms QCore.IndexTraversalFormalCopy.pointee_write_withholds
#print axioms QCore.IndexTraversalFormalCopy.addr_taken_withholds
#print axioms QCore.IndexTraversalFormalCopy.external_rebind_withholds
#print axioms QCore.IndexTraversalFormalCopy.consumed_step_withholds
#print axioms QCore.IndexTraversalFormalCopy.escaping_arith_withholds
#print axioms QCore.IndexTraversalFormalCopy.admitted_cursor_copy_preserves_obligations
#print axioms QCore.IndexTraversalFormalCopy.admitted_cursor_copy_leaves_dest_unbound
#print axioms QCore.IndexTraversalFormalCopy.admitted_cursor_copy_reports_no_unresolved_alias
#print axioms QCore.IndexTraversalFormalCopy.bound_formal_never_uses_cursor_copy
#print axioms QCore.IndexTraversalFormalCopy.withheld_cursor_copy_preserves_w4_signal
#print axioms QCore.IndexTraversalFormalCopy.release_of_admitted_copy_refuses
