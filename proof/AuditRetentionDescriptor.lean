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

import QCore.RetentionDescriptor
import QCore.Vectors.RetentionDescriptorVectors

/-! Card **FQ-34** (`OPENSSL-DESCRIPTOR-RETENTION`; gateway rule 12t, amended
in place): a retained descriptor (`resource_retained_by(fd, H)` on an `i32`
carrying `resource_kind(fd, descriptor)`).

Only the caller's descriptor and a tracked one are decided; a constant (`0`
included) and every other actual are refused in every holder, the global
holder never holds a descriptor, and every decided actual is decided by
`QCore.RetentionPath.decide` unchanged, so a close of a held descriptor
refuses and a tracked holder still holding at the exit refuses. The Rust
boundary is pinned by `retention_descriptor.vectors.json`,
`retention_descriptor.rs`'s unit tests and
`crates/qcore-c-gateway/tests/retention_descriptor.rs`. -/

#print axioms QCore.RetentionDescriptor.a_descriptor_is_never_static
#print axioms QCore.RetentionDescriptor.only_a_name_is_decided
#print axioms QCore.RetentionDescriptor.a_descriptor_constant_is_undecided_in_every_holder
#print axioms QCore.RetentionDescriptor.the_global_holder_never_holds_a_descriptor
#print axioms QCore.RetentionDescriptor.a_foreign_holder_never_holds_a_descriptor
#print axioms QCore.RetentionDescriptor.a_descriptor_outlives_only_a_frame_holder_of_the_caller
#print axioms QCore.RetentionDescriptor.a_descriptor_is_decided_by_the_pointer_table
#print axioms QCore.RetentionDescriptor.closing_a_held_descriptor_is_refused
#print axioms QCore.RetentionDescriptor.closing_after_the_holder_ends_is_safe
#print axioms QCore.RetentionDescriptor.a_tracked_holder_still_holding_a_descriptor_is_refused
#print axioms QCore.RetentionDescriptor.releasing_the_holder_first_is_safe

#print axioms QCore.Vectors.RetentionDescriptorVectors.decision_vectors_hold
