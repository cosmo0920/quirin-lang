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

import QCore.AliasTypedScalarNames

/-! Audited companion to `W47-ALIAS-TYPED-SCALAR-NAMES`. -/

-- Type-class disjointness theorems.
#print axioms QCore.AliasTypedScalarNames.scalar_is_declared_scalar
#print axioms QCore.AliasTypedScalarNames.scalar_never_pointer_root
#print axioms QCore.AliasTypedScalarNames.scalar_never_in_pointed_records
#print axioms QCore.AliasTypedScalarNames.declared_is_scalar_disjoint_from_pointer_root
#print axioms QCore.AliasTypedScalarNames.scalar_never_may_alias_peer_left
#print axioms QCore.AliasTypedScalarNames.scalar_never_may_alias_peer_right
#print axioms QCore.AliasTypedScalarNames.unreadable_or_undeclared_never_scalar

-- Verdict join helpers.
#print axioms QCore.AliasTypedScalarNames.joinVerdict_unknown_left
#print axioms QCore.AliasTypedScalarNames.joinVerdict_unknown_right
#print axioms QCore.AliasTypedScalarNames.joinVerdict_safe_safe

-- Fail-closed negative control theorems.
#print axioms QCore.AliasTypedScalarNames.scalar_cast_to_release_is_unknown
#print axioms QCore.AliasTypedScalarNames.scalar_cast_to_release_never_safe
#print axioms QCore.AliasTypedScalarNames.scalar_cast_deref_is_unknown
#print axioms QCore.AliasTypedScalarNames.scalar_cast_deref_never_safe
#print axioms QCore.AliasTypedScalarNames.scalar_cast_to_deref_is_unknown
#print axioms QCore.AliasTypedScalarNames.scalar_var_to_pointer_release_is_unknown
#print axioms QCore.AliasTypedScalarNames.scalar_var_to_pointer_release_never_safe
#print axioms QCore.AliasTypedScalarNames.scalar_var_to_pointer_deref_is_unknown
#print axioms QCore.AliasTypedScalarNames.undeclared_or_opaque_to_release_is_unknown

-- Frame preservation and positive control theorems.
#print axioms QCore.AliasTypedScalarNames.typed_scalar_to_borrowed_scalar_param_is_safe
#print axioms QCore.AliasTypedScalarNames.borrowed_scalar_preserves_alloc_live
#print axioms QCore.AliasTypedScalarNames.borrowed_scalar_preserves_safe_verdict
#print axioms QCore.AliasTypedScalarNames.positive_alloc_borrowed_scalars_free_certifies_safe
#print axioms QCore.AliasTypedScalarNames.negative_scalar_cast_alongside_alloc_free_never_safe

-- Concrete conformance witness.
#print axioms QCore.AliasTypedScalarNames.concrete_scalar_boundary_witness
