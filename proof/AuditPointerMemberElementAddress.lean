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

import QCore.PointerMemberElementAddress
import QCore.Vectors.PointerMemberElementAddressVectors

/-! Audited companion to card `W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS`:
element address `&p->f[n]` of a pointer-valued or array-valued member at a
`Borrowed` or variadic data-tail call actual. -/

#print axioms QCore.PointerMemberElementAddress.refuses_custody
#print axioms QCore.PointerMemberElementAddress.refuses_union_base
#print axioms QCore.PointerMemberElementAddress.refuses_other_base
#print axioms QCore.PointerMemberElementAddress.refuses_other_member
#print axioms QCore.PointerMemberElementAddress.refuses_withheld_array_member
#print axioms QCore.PointerMemberElementAddress.refuses_side_effecting_index
#print axioms QCore.PointerMemberElementAddress.refuses_other_index
#print axioms QCore.PointerMemberElementAddress.admit_characterization
#print axioms QCore.Vectors.PointerMemberElementAddressVectors.pointer_member_element_address_vectors_hold
