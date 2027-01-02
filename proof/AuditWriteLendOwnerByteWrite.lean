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

import QCore.WriteLendOwnerByteWrite

-- Card `WRITE-LEND-EXERCISE-OWNER-BYTE-WRITE`: owner write footprint is
-- whole-payload only (no unmodeled owner byte write), conflicting with any
-- active range write lease or read share until join, vs. post-join owner
-- whole-payload write admission.

#print axioms QCore.WriteLendOwnerByteWrite.decideWrite
#print axioms QCore.WriteLendOwnerByteWrite.reclaimLease
#print axioms QCore.WriteLendOwnerByteWrite.reclaimShare

-- 1. No unmodeled owner byte write.
#print axioms QCore.WriteLendOwnerByteWrite.owner_byte_write_always_refused
#print axioms QCore.WriteLendOwnerByteWrite.owner_byte_write_refused_even_outside_live_lease
#print axioms QCore.WriteLendOwnerByteWrite.owner_byte_write_refused_while_share_active
#print axioms QCore.WriteLendOwnerByteWrite.owner_byte_write_refused_even_when_exclusive
#print axioms QCore.WriteLendOwnerByteWrite.owner_only_admitted_write_is_whole_payload

-- 2. Whole-payload conflict with active leases and read shares.
#print axioms QCore.WriteLendOwnerByteWrite.whole_payload_overlaps_every_nonempty_lease
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_refused_while_lease_active
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_refused_while_share_active
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_refused_after_partial_lease_join
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_refused_after_partial_share_join
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_matches_write_lend_tasks_suspension

-- 3. Worker authority boundaries.
#print axioms QCore.WriteLendOwnerByteWrite.read_share_never_admits_write
#print axioms QCore.WriteLendOwnerByteWrite.lease_holder_whole_write_refused
#print axioms QCore.WriteLendOwnerByteWrite.lease_holder_byte_write_admitted_iff_below_extent

-- 4. Post-join owner whole-payload write admission.
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_admitted_when_exclusive
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_admitted_after_sole_lease_join
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_admitted_after_both_leases_join
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_admitted_after_sole_share_join
#print axioms QCore.WriteLendOwnerByteWrite.owner_whole_write_admitted_after_both_shares_join
