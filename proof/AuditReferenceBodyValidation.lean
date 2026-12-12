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

import QCore.ReferenceBodyValidation
import QCore.Vectors.ReferenceBodyValidationVectors

/-! Audited companion to GLP-3 (gateway rule 13c): structural body validation
of reference keep and drop declarations, and withdrawal refusal. -/

#print axioms QCore.ReferenceBodyValidation.a_missing_name_is_refused
#print axioms QCore.ReferenceBodyValidation.a_goto_is_refused
#print axioms QCore.ReferenceBodyValidation.an_assigned_formal_is_refused
#print axioms QCore.ReferenceBodyValidation.a_stored_formal_is_refused
#print axioms QCore.ReferenceBodyValidation.an_address_taken_formal_is_refused
#print axioms QCore.ReferenceBodyValidation.an_other_mention_is_refused
#print axioms QCore.ReferenceBodyValidation.an_untouched_body_is_refused
#print axioms QCore.ReferenceBodyValidation.a_drop_never_returns_a_value
#print axioms QCore.ReferenceBodyValidation.an_alias_keep_returns_only_the_formal
#print axioms QCore.ReferenceBodyValidation.a_non_alias_keep_never_returns_a_value
#print axioms QCore.ReferenceBodyValidation.an_unguarded_nullable_drop_never_dereferences
#print axioms QCore.ReferenceBodyValidation.an_unguarded_nullable_drop_needs_nullable_forward
#print axioms QCore.ReferenceBodyValidation.validated_body_has_no_goto_and_touches_object
#print axioms QCore.ReferenceBodyValidation.withdrawn_declaration_refuses_in_replay
#print axioms QCore.Vectors.ReferenceBodyValidationVectors.return_admitted_vectors_hold
#print axioms QCore.Vectors.ReferenceBodyValidationVectors.return_admitted_vectors_count
#print axioms QCore.Vectors.ReferenceBodyValidationVectors.body_validated_vectors_hold
#print axioms QCore.Vectors.ReferenceBodyValidationVectors.body_validated_vectors_count
