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

import QCore.TypedErrorPayloads

-- Card `W48-QR-TYPES-ERROR-PAYLOAD`: typed `own<Buffer<T>>` error variant
-- payloads across §G02t scalar types.

-- Fail-closed refusal on payload type mismatch, missing/unexpected payload,
-- and uniform error row agreement.
#print axioms QCore.TypedErrorPayloads.typedRaise_refuses_type_mismatch
#print axioms QCore.TypedErrorPayloads.typedRaise_refuses_missing_payload
#print axioms QCore.TypedErrorPayloads.typedRaise_refuses_unexpected_payload
#print axioms QCore.TypedErrorPayloads.uniformRow_agrees

-- Type preservation across `raise` -> `join` -> `take`.
#print axioms QCore.TypedErrorPayloads.typedRaise_preserves_type
#print axioms QCore.TypedErrorPayloads.typedJoin_preserves_type
#print axioms QCore.TypedErrorPayloads.typedTake_preserves_type
#print axioms QCore.TypedErrorPayloads.raise_join_take_preserves_type

-- Custody conservation: no double-take, no leak, no double-drop.
#print axioms QCore.TypedErrorPayloads.second_typedTake_refused
#print axioms QCore.TypedErrorPayloads.no_leak_in_error
#print axioms QCore.TypedErrorPayloads.no_leak_while_owned
#print axioms QCore.TypedErrorPayloads.release_discharges_custody
#print axioms QCore.TypedErrorPayloads.no_double_drop

-- Conservative `i32` compatibility.
#print axioms QCore.TypedErrorPayloads.i32_matches_untyped_custody
