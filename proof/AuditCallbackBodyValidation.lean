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

import QCore.CallbackBodyValidation
import QCore.Vectors.CallbackBodyValidationVectors

/-! Audited companion to GLP-3 (gateway rule 13y): direct invocation and
parameter-holder registration body validation for callback declarations. -/

#print axioms QCore.CallbackBodyValidation.invocation_missing_name_refused
#print axioms QCore.CallbackBodyValidation.invocation_rebound_formal_refused
#print axioms QCore.CallbackBodyValidation.invocation_null_default_refused
#print axioms QCore.CallbackBodyValidation.invocation_hand_on_refused
#print axioms QCore.CallbackBodyValidation.invocation_stored_refused
#print axioms QCore.CallbackBodyValidation.invocation_wrong_arity_refused
#print axioms QCore.CallbackBodyValidation.invocation_bad_actual_refused
#print axioms QCore.CallbackBodyValidation.invocation_other_mention_refused
#print axioms QCore.CallbackBodyValidation.invocation_non_admitted_actual_refused
#print axioms QCore.CallbackBodyValidation.validated_invocation_calls_only_directly
#print axioms QCore.CallbackBodyValidation.registration_missing_name_refused
#print axioms QCore.CallbackBodyValidation.registration_rebound_refused
#print axioms QCore.CallbackBodyValidation.registration_zero_stores_refused
#print axioms QCore.CallbackBodyValidation.registration_non_store_mention_refused
#print axioms QCore.CallbackBodyValidation.validated_registration_stores_only_in_holder
#print axioms QCore.Vectors.CallbackBodyValidationVectors.actual_admitted_vectors_hold
#print axioms QCore.Vectors.CallbackBodyValidationVectors.actual_admitted_vectors_count
#print axioms QCore.Vectors.CallbackBodyValidationVectors.invocation_validated_vectors_hold
#print axioms QCore.Vectors.CallbackBodyValidationVectors.invocation_validated_vectors_count
#print axioms QCore.Vectors.CallbackBodyValidationVectors.registration_validated_vectors_hold
#print axioms QCore.Vectors.CallbackBodyValidationVectors.registration_validated_vectors_count
