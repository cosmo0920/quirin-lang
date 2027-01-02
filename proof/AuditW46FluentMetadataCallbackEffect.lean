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

import QCore.W46FluentMetadataCallbackEffect

/-! Audited companion to `W46-FLUENT-METADATA-CALLBACK-EFFECT`. -/

-- Verdict lattice helpers.
#print axioms QCore.W46FluentMetadataCallbackEffect.joinStatus_safe_left
#print axioms QCore.W46FluentMetadataCallbackEffect.joinStatus_safe_right
#print axioms QCore.W46FluentMetadataCallbackEffect.joinStatus_unknown_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.joinStatus_safe_unknown

-- Fail-closed refusal theorems.
#print axioms QCore.W46FluentMetadataCallbackEffect.undeclared_query_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.undeclared_query_caller_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.interior_view_out_slot_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.interior_view_caller_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.open_log_callback_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.open_log_callback_caller_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.unit_empty_log_callback_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.uncontracted_log_callback_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.uncontracted_log_callback_caller_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.effectful_log_callback_blocks_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.effectful_log_callback_caller_never_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.releasing_log_callback_blocks_safe

-- Necessary and sufficient characterization & positive custody-preservation controls.
#print axioms QCore.W46FluentMetadataCallbackEffect.safe_requires_contracted_borrowed_callbacks
#print axioms QCore.W46FluentMetadataCallbackEffect.contracted_borrowed_log_callback_certifies_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.run_closed_empty_log_callback_certifies_safe
#print axioms QCore.W46FluentMetadataCallbackEffect.contracted_borrowed_callbacks_preserve_custody

-- Concrete conformance witness.
#print axioms QCore.W46FluentMetadataCallbackEffect.concrete_w46_fluent_metadata_callback_effect_witness
