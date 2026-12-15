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

import QCore.NonNullArgumentPremise
import QCore.Vectors.NonNullArgumentPremiseVectors

/-! Card **FQ-35** (`OPENSSL-NONNULL-ARGUMENT-PREMISE`; contract specification
§C04.5, the non-null arm; gateway rule 57 amended): `requires
resource_literal_argument(p, nonnull);` bounds a declaration to call sites
whose actual at the pointer parameter `p` is an array object's name or
`&name`. Audited: literal premises unchanged; a met arm designates an object
and, under C11 6.3.2.1p3, 6.5.3.2p3 and 6.3.2.3p3, is never null; every other
actual, a missing one and a scalar parameter withdraw; the two arms are
disjoint; an applied contract is still the declared one; non-vacuity. The
classifier is `legacy_literal_premise::classify_nonnull_actual`, pinned by
its unit tests (trust boundary 28); `admits` is bound to
`nonnull_arm_admits` by `nonnull_argument_premise.vectors.json`. -/

#print axioms QCore.NonNullArgumentPremise.a_literal_premise_is_unchanged
#print axioms QCore.NonNullArgumentPremise.a_met_arm_designates_an_object
#print axioms QCore.NonNullArgumentPremise.a_met_arm_is_never_null
#print axioms QCore.NonNullArgumentPremise.an_unclassified_actual_withdraws
#print axioms QCore.NonNullArgumentPremise.a_missing_actual_withdraws
#print axioms QCore.NonNullArgumentPremise.a_scalar_parameter_withdraws
#print axioms QCore.NonNullArgumentPremise.the_two_arms_are_disjoint
#print axioms QCore.NonNullArgumentPremise.an_applied_contract_is_still_the_declared_one
#print axioms QCore.NonNullArgumentPremise.a_poisoned_environment_still_applies_nothing
#print axioms QCore.NonNullArgumentPremise.the_arm_is_met_by_an_array_and_an_address_only
#print axioms QCore.Vectors.NonNullArgumentPremiseVectors.admits_vectors_hold
