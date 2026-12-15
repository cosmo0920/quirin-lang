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

import QCore.OwnedNullableNullConstant
import QCore.Vectors.OwnedNullableNullConstantVectors

/-! Card **FQ-25** (OWNED-NULLABLE-NULL-CONSTANT-ACTUAL, gateway rule 122): a
§C04.5.1 null pointer constant at a `resource_owned(p, nullable)` heap position
no other clause names designates no object. The reading admits only that
combination, is a strict widening of the old check, meets the callee's
nullable precondition, never a nonnull one, and moves no obligation. The Rust
boundary is `owned_null_constant.rs`, bound by
`crates/qcore-c-gateway/tests/vectors/owned_null_constant.vectors.json`. -/

#print axioms QCore.OwnedNullableNullConstant.no_object_only_at_a_plain_nullable_owned_null_constant
#print axioms QCore.OwnedNullableNullConstant.every_old_admission_stands
#print axioms QCore.OwnedNullableNullConstant.a_new_admission_is_a_no_object_reading
#print axioms QCore.OwnedNullableNullConstant.a_nonnull_position_is_unchanged
#print axioms QCore.OwnedNullableNullConstant.a_named_position_is_unchanged
#print axioms QCore.OwnedNullableNullConstant.another_actual_is_unchanged
#print axioms QCore.OwnedNullableNullConstant.a_no_object_reading_meets_the_requirement
#print axioms QCore.OwnedNullableNullConstant.null_never_meets_a_nonnull_requirement
#print axioms QCore.OwnedNullableNullConstant.a_no_object_reading_changes_no_obligation

#print axioms QCore.Vectors.OwnedNullableNullConstantVectors.position_vectors_hold
