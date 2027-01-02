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

import QCore.JsonTextCanonicalOrder

/-! Audited companion to W45-JSON-TEXT-DUPLICATE: retiring the duplicate
`prepare_json::PyJson` writer in favor of `quirin_audit_plugin::json_text::JsonText`
preserves object key order, deterministic indented ASCII-escaped rendering,
fail-closed refusal of floats, and byte-for-byte equivalence with the retired writer. -/

#print axioms QCore.JsonTextCanonicalOrder.toUnified_toRetired_eq
#print axioms QCore.JsonTextCanonicalOrder.toUnified_toRetiredList_eq
#print axioms QCore.JsonTextCanonicalOrder.toUnified_toRetiredEntries_eq
#print axioms QCore.JsonTextCanonicalOrder.toRetired_toUnified_eq
#print axioms QCore.JsonTextCanonicalOrder.toRetired_toUnifiedList_eq
#print axioms QCore.JsonTextCanonicalOrder.toRetired_toUnifiedEntries_eq
#print axioms QCore.JsonTextCanonicalOrder.objSet_preserves_existing_key_order
#print axioms QCore.JsonTextCanonicalOrder.objSet_appends_new_key
#print axioms QCore.JsonTextCanonicalOrder.objGet_objSet_eq
#print axioms QCore.JsonTextCanonicalOrder.objGet_objSet_ne
#print axioms QCore.JsonTextCanonicalOrder.objRemove_preserves_remaining_key_order
#print axioms QCore.JsonTextCanonicalOrder.renderAt_toUnified_eq
#print axioms QCore.JsonTextCanonicalOrder.renderArrayElems_toUnified_eq
#print axioms QCore.JsonTextCanonicalOrder.renderObjectEntries_toUnified_eq
#print axioms QCore.JsonTextCanonicalOrder.unified_matches_retired
#print axioms QCore.JsonTextCanonicalOrder.retired_matches_unified
#print axioms QCore.JsonTextCanonicalOrder.render_deterministic
#print axioms QCore.JsonTextCanonicalOrder.float_refused
#print axioms QCore.JsonTextCanonicalOrder.render_ends_with_newline
#print axioms QCore.JsonTextCanonicalOrder.key_order_distinguishes_rendering
#print axioms QCore.JsonTextCanonicalOrder.rust_parity_vector_holds
#print axioms QCore.JsonTextCanonicalOrder.rust_set_order_vector_holds
