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

import QCore.MemberClosureVoidPtrSetter

/-! Audited Lean companion to card `MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL`.

Proves fail-closed open closure when a callback member is populated from a
`void *` setter formal via an explicit cast (`ctx->log_cb = (log_cb_t)cb`), an
address-taken setter, a written formal, or any unresolved actual (caller
formal, variable, data member, call result, integer cast, or open function-
pointer member), keeping member invocations `Unknown` (never `Safe`), alongside
positive controls for closed known-function-constant member writes and direct
contracted logger calls.
-/

#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_cast_opens_member
#print axioms QCore.MemberClosureVoidPtrSetter.open_member_invocation_is_unknown
#print axioms QCore.MemberClosureVoidPtrSetter.open_member_invocation_never_safe
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_cast_invocation_never_safe
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_address_taken_opens_member
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_written_opens_member
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_caller_formal_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_variable_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_data_member_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_call_result_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_int_cast_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.void_ptr_formal_open_fp_member_actual_opens
#print axioms QCore.MemberClosureVoidPtrSetter.absent_run_facts_invocation_never_safe
#print axioms QCore.MemberClosureVoidPtrSetter.uncontracted_candidate_invocation_never_safe
#print axioms QCore.MemberClosureVoidPtrSetter.closed_known_fn_consts_contain_all_written
#print axioms QCore.MemberClosureVoidPtrSetter.closed_void_ptr_setter_resolved_actuals_overapproximate
#print axioms QCore.MemberClosureVoidPtrSetter.closed_known_fn_consts_contracted_certifies_safe
#print axioms QCore.MemberClosureVoidPtrSetter.direct_contracted_call_certifies_safe
