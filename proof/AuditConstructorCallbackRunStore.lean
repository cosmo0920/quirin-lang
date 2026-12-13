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

import QCore.ConstructorCallbackRunStore

/-! Audited companion to FBA-3 (`CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE`,
gateway rule 12n, beside `QCore.AppRkCallbacks`): a constructor's registration
of its callback parameter into its result's member (`MemberValue::Callback`)
emits a `DeclaredStore::Parameter` for the run's member closure, so every
call's actual joins the run closure, an open actual keeps the member open and
refuses, a non-identity candidate refuses, null-only and identity-only calls
admit, the legacy omission admitted effectful candidates when no unit stored
into the member, and the shared decision vectors hold. -/

#print axioms QCore.ConstructorCallbackRunStore.a_callback_registration_emits_a_parameter_store
#print axioms QCore.ConstructorCallbackRunStore.an_absent_member_emits_no_store
#print axioms QCore.ConstructorCallbackRunStore.a_callback_registration_is_a_candidate
#print axioms QCore.ConstructorCallbackRunStore.an_open_constructor_call_keeps_the_member_open
#print axioms QCore.ConstructorCallbackRunStore.an_open_constructor_call_never_decides
#print axioms QCore.ConstructorCallbackRunStore.a_non_identity_registered_candidate_refuses
#print axioms QCore.ConstructorCallbackRunStore.a_null_only_constructor_call_invokes_nothing
#print axioms QCore.ConstructorCallbackRunStore.an_identity_registered_candidate_admits
#print axioms QCore.ConstructorCallbackRunStore.the_legacy_omission_decided_effectful_candidates_as_identity
#print axioms QCore.ConstructorCallbackRunStore.constructor_registration_vectors_hold
