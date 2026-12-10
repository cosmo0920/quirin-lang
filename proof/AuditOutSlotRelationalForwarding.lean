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

import QCore.OutSlotRelationalForwarding

#print axioms QCore.OutSlotRelationalForwarding.borrowed_class_refuses_direct_store
#print axioms QCore.OutSlotRelationalForwarding.borrowed_class_refuses_forward_out
#print axioms QCore.OutSlotRelationalForwarding.borrowed_class_admits_forward_borrowed_unwritten
#print axioms QCore.OutSlotRelationalForwarding.borrowed_class_admitted_implies_unwritten
#print axioms QCore.OutSlotRelationalForwarding.forwarding_wrapper_both_classes_sound
