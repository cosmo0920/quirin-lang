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

import QCore.F02TypedPayloads

-- Card `W48-QR-F02-TYPED-PAYLOADS`: typed `Buffer<T>` payload events in F02.

-- NaN canonical equivalence.
#print axioms QCore.F02TypedPayloads.canonical_isNan_f32
#print axioms QCore.F02TypedPayloads.canonical_isNan_f64
#print axioms QCore.F02TypedPayloads.canonical_idempotent
#print axioms QCore.F02TypedPayloads.sameValue_iff_canonical_eq
#print axioms QCore.F02TypedPayloads.sameValue_refl
#print axioms QCore.F02TypedPayloads.sameValue_symm
#print axioms QCore.F02TypedPayloads.sameValue_trans
#print axioms QCore.F02TypedPayloads.distinct_f32_nan_bits_match
#print axioms QCore.F02TypedPayloads.distinct_f64_nan_bits_match

-- Conservativity over the existing `i32` F02 relation.
#print axioms QCore.F02TypedPayloads.checkOrder_embed
#print axioms QCore.F02TypedPayloads.declare_embed
#print axioms QCore.F02TypedPayloads.i32_traces_relate_exactly_as_before

-- Typed payload class-8 soundness and non-vacuity.
#print axioms QCore.F02TypedPayloads.typed_write_then_read_sound
#print axioms QCore.F02TypedPayloads.valid_u8_write_then_read_is_admitted
#print axioms QCore.F02TypedPayloads.valid_f32_nan_equivalence_trace_is_admitted
#print axioms QCore.F02TypedPayloads.mutated_typed_read_value_is_refused_class8
#print axioms QCore.F02TypedPayloads.stale_typed_read_after_write_is_refused_class8
#print axioms QCore.F02TypedPayloads.typed_read_type_mismatch_is_refused_class8
#print axioms QCore.F02TypedPayloads.typed_write_type_mismatch_is_refused_class8
#print axioms QCore.F02TypedPayloads.cross_float_nan_type_mismatch_is_refused_class8
#print axioms QCore.F02TypedPayloads.i32_vs_typed_mismatch_is_refused_class8
#print axioms QCore.F02TypedPayloads.mutated_observed_typed_trace_refused_by_relate
