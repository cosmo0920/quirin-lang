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

import QCore.Rule36SourceHostTypedHostUnify

/-! Audited companion to `RULE36-SOURCEHOST-TYPEDHOST-UNIFY`. -/

-- Verdict lattice.
#print axioms QCore.Rule36SourceHostTypedHostUnify.joinVerdict_unknown_never_safe

-- Capability round-trip and gateway delegation identity.
#print axioms QCore.Rule36SourceHostTypedHostUnify.capability_roundtrip_unified
#print axioms QCore.Rule36SourceHostTypedHostUnify.capability_roundtrip_legacy
#print axioms QCore.Rule36SourceHostTypedHostUnify.delegatedHost_eq_arm
#print axioms QCore.Rule36SourceHostTypedHostUnify.delegatedHost_preserves_objectPointer
#print axioms QCore.Rule36SourceHostTypedHostUnify.delegatedHost_preserves_originalFormal

-- Behaviour-neutral capability unification.
#print axioms QCore.Rule36SourceHostTypedHostUnify.objectPointer_unify_eq
#print axioms QCore.Rule36SourceHostTypedHostUnify.originalFormal_unify_eq
#print axioms QCore.Rule36SourceHostTypedHostUnify.sourceAdmits_unify_eq
#print axioms QCore.Rule36SourceHostTypedHostUnify.unification_preserves_verdict_and_never_promotes_unknown

-- Fail-closed exact formal return guarantees.
#print axioms QCore.Rule36SourceHostTypedHostUnify.missing_nodeType_declines_objectPointer
#print axioms QCore.Rule36SourceHostTypedHostUnify.non_pointer_type_declines_objectPointer
#print axioms QCore.Rule36SourceHostTypedHostUnify.missing_referencedDecl_declines_originalFormal
#print axioms QCore.Rule36SourceHostTypedHostUnify.disallowed_castKind_declines_originalFormal
#print axioms QCore.Rule36SourceHostTypedHostUnify.declined_originalFormal_refuses_sourceAdmits

-- Concrete conformance witness.
#print axioms QCore.Rule36SourceHostTypedHostUnify.concrete_rule36_sourcehost_typedhost_unify_witness
