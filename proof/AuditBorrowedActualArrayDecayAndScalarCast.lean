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

import QCore.BorrowedActualArrayDecayAndScalarCast
import QCore.Vectors.BorrowedActualArrayDecayAndScalarCastVectors

/-! Audited companion to R135-5: borrowed-actual scalar array decay, scalar-member casts, and `(void *)&scalar` (gateway rule 121). -/

#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.deferred_root_refuses_custody
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.deferred_root_refuses_other_address
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.deferred_root_requires_eligible_root
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.deferred_root_vectors_hold
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.void_cast_refuses_non_scalar
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.void_cast_refuses_custody
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.void_cast_refuses_identity_or_protected
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.void_cast_admit_requires_all_premises
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.void_cast_vectors_hold
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.scalar_cast_element_refuses_non_scalar
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.scalar_cast_element_refuses_unmodeled_index
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.scalar_cast_element_refuses_custody
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.scalar_cast_element_refuses_pointer_cast
#print axioms QCore.BorrowedActualArrayDecayAndScalarCast.scalar_cast_element_vectors_hold

#print axioms QCore.Vectors.BorrowedActualArrayDecayAndScalarCastVectors.deferred_root_vectors_hold
#print axioms QCore.Vectors.BorrowedActualArrayDecayAndScalarCastVectors.void_cast_vectors_hold
#print axioms QCore.Vectors.BorrowedActualArrayDecayAndScalarCastVectors.scalar_cast_element_vectors_hold
