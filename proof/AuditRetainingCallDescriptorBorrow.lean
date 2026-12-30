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

import QCore.RetainingCallDescriptorBorrow

/-! Card **RETAINING-CALL-DESCRIPTOR-BORROW**: the W43 descriptor guard
(`classify_simple_descriptors`) resolves a retaining call's minted name
(`qcore_retained__<declared>`) to `<declared>` only when `<declared>` is
declared, has a retaining contract in force, and every tracked descriptor
argument sits at a declared `Borrowed` parameter position. Non-borrowed,
consuming, variadic-tail, and undeclared/derived retaining calls keep their
minted name and refuse fail-closed. -/

#print axioms QCore.RetainingCallDescriptorBorrow.descriptorArgsBorrowed_iff
#print axioms QCore.RetainingCallDescriptorBorrow.plain_callee_unchanged
#print axioms QCore.RetainingCallDescriptorBorrow.retaining_declared_borrowed_admitted
#print axioms QCore.RetainingCallDescriptorBorrow.undeclared_retaining_refused
#print axioms QCore.RetainingCallDescriptorBorrow.without_retaining_contract_refused
#print axioms QCore.RetainingCallDescriptorBorrow.non_borrowed_descriptor_arg_refused
#print axioms QCore.RetainingCallDescriptorBorrow.consuming_descriptor_arg_refused
#print axioms QCore.RetainingCallDescriptorBorrow.variadic_tail_descriptor_arg_refused
#print axioms QCore.RetainingCallDescriptorBorrow.admitted_minted_call_is_declared_retaining_and_borrowed
#print axioms QCore.RetainingCallDescriptorBorrow.guard_never_admits_undeclared
#print axioms QCore.RetainingCallDescriptorBorrow.mk_event_add_borrowed_fd_admitted
#print axioms QCore.RetainingCallDescriptorBorrow.retaining_consumed_fd_refused
#print axioms QCore.RetainingCallDescriptorBorrow.derived_retaining_summary_refused
