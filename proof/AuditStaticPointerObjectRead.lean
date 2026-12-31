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

import QCore.StaticPointerObjectRead

/-! Audited companion to STATIC-POINTER-OBJECT-READ (gateway rule 54). -/

#print axioms QCore.StaticPointerObjectRead.static_duration_outlives_frame
#print axioms QCore.StaticPointerObjectRead.thread_local_outlives_frame
#print axioms QCore.StaticPointerObjectRead.automatic_does_not_outlive_frame
#print axioms QCore.StaticPointerObjectRead.formal_destination_is_refused
#print axioms QCore.StaticPointerObjectRead.non_plain_pointer_is_refused
#print axioms QCore.StaticPointerObjectRead.write_to_static_object_is_refused
#print axioms QCore.StaticPointerObjectRead.address_deref_or_call_is_refused
#print axioms QCore.StaticPointerObjectRead.admitted_static_copy_preserves_frame
#print axioms QCore.StaticPointerObjectRead.admitted_static_copy_introduces_no_identity
#print axioms QCore.StaticPointerObjectRead.admitted_static_copy_is_return_none
#print axioms QCore.StaticPointerObjectRead.returning_static_copy_escapes_nothing
#print axioms QCore.StaticPointerObjectRead.release_of_static_copy_refuses
#print axioms QCore.StaticPointerObjectRead.withheld_static_copy_keeps_old_transfer
