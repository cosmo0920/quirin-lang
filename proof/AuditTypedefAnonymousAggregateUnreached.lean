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

import QCore.TypedefAnonymousAggregateUnreached

/-! Audited companion to card `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.TypedefAnonymousAggregateUnreached.joinVerdict_unknown_never_safe
#print axioms QCore.TypedefAnonymousAggregateUnreached.joinVerdict_right_unknown_never_safe
#print axioms QCore.TypedefAnonymousAggregateUnreached.joinVerdict_unsafe_dominates_left
#print axioms QCore.TypedefAnonymousAggregateUnreached.joinVerdict_unsafe_dominates_right
#print axioms QCore.TypedefAnonymousAggregateUnreached.joinVerdict_safe_iff

-- Tag-resolving reader and scalar whitelist properties.
#print axioms QCore.TypedefAnonymousAggregateUnreached.resolveTagOnly_never_scalar
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousStruct_unreached_by_tag_reader
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousUnion_always_opaque
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedUnion_always_opaque
#print axioms QCore.TypedefAnonymousAggregateUnreached.multiDeclaratorAnonymousStruct_always_opaque
#print axioms QCore.TypedefAnonymousAggregateUnreached.disagreeingRedeclaration_always_opaque
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_resolves_to_record
#print axioms QCore.TypedefAnonymousAggregateUnreached.resolveTagOnly_record_iff_taggedStruct
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousAggregate_never_scalar
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedAggregate_never_scalar

-- View-pointee cast boundary properties.
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousStruct_view_pointee_refused
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousUnion_view_pointee_refused
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedUnion_view_pointee_refused
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_declared_view_pointee_admitted
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_volatile_view_pointee_refused

-- Combined gateway verdict and custody preservation properties.
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousStruct_borrowed_view_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousStruct_pointer_copy_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousStruct_pointer_by_value_return_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousUnion_member_release_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousUnion_borrowed_view_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousUnion_copy_stays_unknown
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_scalar_access_certifies_safe
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_borrowed_view_certifies_safe
#print axioms QCore.TypedefAnonymousAggregateUnreached.taggedStruct_custody_leak_preserved_unsafe
#print axioms QCore.TypedefAnonymousAggregateUnreached.anonymousAggregate_unmodeled_ops_never_safe
#print axioms QCore.TypedefAnonymousAggregateUnreached.safe_implies_op_admitted_and_custody_clean
