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

import QCore.W46FluentTlsRetainedResult

/-! Audited companion to `W46-FLUENT-TLS-RETAINED-RESULT`. -/

-- Verdict lattice helpers.
#print axioms QCore.W46FluentTlsRetainedResult.joinStatus_safe_left
#print axioms QCore.W46FluentTlsRetainedResult.joinStatus_safe_right
#print axioms QCore.W46FluentTlsRetainedResult.joinStatus_unknown_never_safe
#print axioms QCore.W46FluentTlsRetainedResult.joinStatus_unsafe_never_safe

-- Abstract state transfer and obligation preservation.
#print axioms QCore.W46FluentTlsRetainedResult.tlsRetainedCall_leaves_dest_unbound
#print axioms QCore.W46FluentTlsRetainedResult.tlsRetainedCall_preserves_other_bindings
#print axioms QCore.W46FluentTlsRetainedResult.tlsRetainedCall_preserves_obligations
#print axioms QCore.W46FluentTlsRetainedResult.release_of_tlsRetainedCall_refuses
#print axioms QCore.W46FluentTlsRetainedResult.return_of_tlsRetainedCall_escapes_nothing
#print axioms QCore.W46FluentTlsRetainedResult.independent_local_alloc_still_discharges
#print axioms QCore.W46FluentTlsRetainedResult.rule54_body_read_matches_tlsRetainedCall

-- Fail-closed soundness and refusal theorems.
#print axioms QCore.W46FluentTlsRetainedResult.undeclared_tls_getter_fails_closed
#print axioms QCore.W46FluentTlsRetainedResult.undeclared_tls_getter_caller_never_safe
#print axioms QCore.W46FluentTlsRetainedResult.release_of_retained_tls_result_never_safe
#print axioms QCore.W46FluentTlsRetainedResult.release_of_retained_tls_result_is_unsafe
#print axioms QCore.W46FluentTlsRetainedResult.release_of_retained_tls_caller_never_safe
#print axioms QCore.W46FluentTlsRetainedResult.borrowed_read_safe_iff_contracted
#print axioms QCore.W46FluentTlsRetainedResult.return_borrowed_safe_iff_contracted
#print axioms QCore.W46FluentTlsRetainedResult.balanced_local_alloc_with_tls_getter_safe
#print axioms QCore.W46FluentTlsRetainedResult.leaked_local_alloc_with_tls_getter_unsafe
#print axioms QCore.W46FluentTlsRetainedResult.rule54_copy_call_argument_withholds
#print axioms QCore.W46FluentTlsRetainedResult.rule54_object_write_withholds

-- Concrete conformance witness.
#print axioms QCore.W46FluentTlsRetainedResult.concrete_w46_fluent_tls_retained_result_witness
