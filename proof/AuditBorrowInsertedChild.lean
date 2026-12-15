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

import QCore.BorrowInsertedChild
import QCore.Vectors.BorrowInsertedChildVectors

/-! Audited companion to BORROW-CREATED-INSERTED-CHILD (gateway rule 13a
amended): a fetched child and a created child a custody-taking insert
accepted, as validated borrowed results. -/

#print axioms QCore.BorrowInsertedChild.borrowed_call_admitted_iff
#print axioms QCore.BorrowInsertedChild.a_call_not_borrowed_from_the_base_is_refused
#print axioms QCore.BorrowInsertedChild.an_unreached_or_null_base_is_refused
#print axioms QCore.BorrowInsertedChild.a_withdrawn_callee_admits_nothing
#print axioms QCore.BorrowInsertedChild.inserted_admitted_iff
#print axioms QCore.BorrowInsertedChild.a_failure_path_not_exiting_null_is_refused
#print axioms QCore.BorrowInsertedChild.an_insert_not_consuming_on_success_is_refused
#print axioms QCore.BorrowInsertedChild.an_unreached_or_ambiguous_container_is_refused
#print axioms QCore.BorrowInsertedChild.a_child_used_after_the_insert_is_refused
#print axioms QCore.BorrowInsertedChild.a_null_guard_falling_through_is_refused
#print axioms QCore.BorrowInsertedChild.a_site_with_no_admission_is_refused
#print axioms QCore.BorrowInsertedChild.a_refused_site_withdraws_the_declaration
#print axioms QCore.BorrowInsertedChild.a_body_without_return_withdraws_the_declaration
#print axioms QCore.BorrowInsertedChild.the_measured_shape_stands
#print axioms QCore.Vectors.BorrowInsertedChildVectors.borrowed_call_admitted_vectors_hold
#print axioms QCore.Vectors.BorrowInsertedChildVectors.borrowed_call_admitted_vectors_count
#print axioms QCore.Vectors.BorrowInsertedChildVectors.inserted_child_admitted_vectors_hold
#print axioms QCore.Vectors.BorrowInsertedChildVectors.inserted_child_admitted_vectors_count
