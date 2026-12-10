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

import QCore.BoundUntrackedStoreAndAddress

/-! Audited companion to card R135-2 (gateway rule 118). -/

#print axioms QCore.BoundUntrackedStoreAndAddress.store_vectors_hold
#print axioms QCore.BoundUntrackedStoreAndAddress.address_vectors_hold
#print axioms QCore.BoundUntrackedStoreAndAddress.premiseHolds_iff
#print axioms QCore.BoundUntrackedStoreAndAddress.admitScalarStore_iff
#print axioms QCore.BoundUntrackedStoreAndAddress.pointer_store_never_admitted
#print axioms QCore.BoundUntrackedStoreAndAddress.admitBorrowedAddress_iff
#print axioms QCore.BoundUntrackedStoreAndAddress.custody_position_never_admitted
#print axioms QCore.BoundUntrackedStoreAndAddress.multi_hop_address_never_admitted
#print axioms QCore.BoundUntrackedStoreAndAddress.bound_binding_never_admitted
#print axioms QCore.BoundUntrackedStoreAndAddress.widened_rooted_refused_or_ineligible_never_admitted
#print axioms QCore.BoundUntrackedStoreAndAddress.deferred_address_refuses_tracked_root
#print axioms QCore.BoundUntrackedStoreAndAddress.deferred_address_resolves_only_untracked
#print axioms QCore.BoundUntrackedStoreAndAddress.scalar_store_preserves_tracked_custody
