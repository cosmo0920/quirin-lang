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

import QCore.CallbackStoredInFrameMap

/-! Audited companion to `CALLBACK-STORED-IN-FRAME-MAP` (gateway rules 11p, 13y). -/

-- Indirect-call resolution fail-closed theorems for frame-local map initializers.
#print axioms QCore.CallbackStoredInFrameMap.frame_map_site_has_open_reason
#print axioms QCore.CallbackStoredInFrameMap.frame_map_site_not_closed
#print axioms QCore.CallbackStoredInFrameMap.frame_map_site_never_rewritten
#print axioms QCore.CallbackStoredInFrameMap.frame_map_site_verdict_unknown
#print axioms QCore.CallbackStoredInFrameMap.frame_map_site_never_safe
#print axioms QCore.CallbackStoredInFrameMap.mutable_struct_init_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.mutable_array_init_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.const_struct_formal_init_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.const_array_formal_init_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.clean_function_with_frame_map_site_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.function_with_frame_map_site_never_safe

-- Rule 13y body-validation withdrawal theorems for frame-map callback wrappers.
#print axioms QCore.CallbackStoredInFrameMap.frame_map_wrapper_withdrawn_is_unknown
#print axioms QCore.CallbackStoredInFrameMap.frame_map_wrapper_withdrawn_never_safe

-- Positive controls: direct contracted calls and direct invocation wrappers.
#print axioms QCore.CallbackStoredInFrameMap.direct_contracted_safe_certifies_safe
#print axioms QCore.CallbackStoredInFrameMap.clean_function_direct_contracted_certifies_safe
#print axioms QCore.CallbackStoredInFrameMap.direct_contracted_unknown_stays_unknown
#print axioms QCore.CallbackStoredInFrameMap.direct_invocation_wrapper_safe_certifies_safe

-- Soundness and concrete conformance witnesses.
#print axioms QCore.CallbackStoredInFrameMap.frame_map_optimistic_closure_misses_unsafe_target
#print axioms QCore.CallbackStoredInFrameMap.concrete_callback_stored_in_frame_map_witness
