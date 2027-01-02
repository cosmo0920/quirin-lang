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

import QCore.SubObjectStoreFormalValue

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-FORMAL-VALUE**
(`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`).

Verifies that storing a formal parameter's pointer into a record member
(directly, through a cast, into a local struct, into a tracked base, through a
multi-hop chain, with pointer arithmetic offset, or via a local alias) keeps
its fail-closed refusal and prevents unsound `Borrowed` W4 summary inference
and hidden escapes in callers. -/

-- Formal-pointer value refusals.
#print axioms QCore.SubObjectStoreFormalValue.classify_bare_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.direct_formal_store_refused
#print axioms QCore.SubObjectStoreFormalValue.cast_formal_store_refused
#print axioms QCore.SubObjectStoreFormalValue.local_struct_formal_store_refused
#print axioms QCore.SubObjectStoreFormalValue.tracked_base_formal_store_refused
#print axioms QCore.SubObjectStoreFormalValue.tracked_base_any_pointer_store_refused
#print axioms QCore.SubObjectStoreFormalValue.chain_pointer_store_refused
#print axioms QCore.SubObjectStoreFormalValue.offset_formal_store_refused

-- Local alias of a formal.
#print axioms QCore.SubObjectStoreFormalValue.local_alias_of_formal_unknown_refused
#print axioms QCore.SubObjectStoreFormalValue.local_alias_of_formal_tracked_refused

-- W4 summary and caller-soundness theorems.
#print axioms QCore.SubObjectStoreFormalValue.formal_store_withholds_w4_summary
#print axioms QCore.SubObjectStoreFormalValue.cast_formal_store_withholds_w4_summary
#print axioms QCore.SubObjectStoreFormalValue.local_alias_of_formal_withholds_w4_summary
#print axioms QCore.SubObjectStoreFormalValue.refusal_prevents_unsound_caller_safe
#print axioms QCore.SubObjectStoreFormalValue.formal_store_caller_soundness

-- Positive controls.
#print axioms QCore.SubObjectStoreFormalValue.positive_null_into_direct_base_admitted
#print axioms QCore.SubObjectStoreFormalValue.positive_string_literal_into_local_struct_admitted

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStoreFormalValue.witness_direct_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_cast_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_local_struct_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_tracked_base_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_chain_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_local_alias_formal_refused
#print axioms QCore.SubObjectStoreFormalValue.witness_caller_escape_not_hidden
#print axioms QCore.SubObjectStoreFormalValue.witness_null_store_admitted
#print axioms QCore.SubObjectStoreFormalValue.witness_string_literal_admitted
