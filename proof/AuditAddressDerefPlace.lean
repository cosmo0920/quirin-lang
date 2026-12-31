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

import QCore.AddressDerefPlace

/-! Card **SCALAR-FORMS-ADDRESS-DEREF-PLACE**: audit of reading `*(&X)`
(with optional parentheses and qualifier-only pointer conversions) as the
named object `X` with `X`'s own class and no dereference obligation, while
pointer arithmetic, type-punning/qualifier-violating casts, non-scalar
objects, and bare pointer dereferences stay fail-closed. -/

#print axioms QCore.AddressDerefPlace.address_deref_reads_as_named_object
#print axioms QCore.AddressDerefPlace.address_deref_parens_and_qualifier_cast
#print axioms QCore.AddressDerefPlace.address_deref_nested
#print axioms QCore.AddressDerefPlace.address_deref_has_no_deref_obligation
#print axioms QCore.AddressDerefPlace.unwrap_implies_no_deref_obligation
#print axioms QCore.AddressDerefPlace.pointer_arith_inside_deref_refused
#print axioms QCore.AddressDerefPlace.type_punning_cast_refused
#print axioms QCore.AddressDerefPlace.byte_view_cast_refused
#print axioms QCore.AddressDerefPlace.volatile_cast_refused
#print axioms QCore.AddressDerefPlace.const_removed_cast_refused
#print axioms QCore.AddressDerefPlace.bare_pointer_deref_not_rewritten
#print axioms QCore.AddressDerefPlace.bare_pointer_deref_needs_obligation
#print axioms QCore.AddressDerefPlace.non_scalar_named_object_refused
#print axioms QCore.AddressDerefPlace.pointer_object_address_deref_refused
#print axioms QCore.AddressDerefPlace.scalar_address_deref_store_refines_forget
#print axioms QCore.AddressDerefPlace.scalar_address_deref_preserves_frame
#print axioms QCore.AddressDerefPlace.refused_place_never_safe
