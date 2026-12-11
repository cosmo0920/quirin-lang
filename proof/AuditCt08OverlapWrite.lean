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

import QCore.Ct08OverlapWrite

-- Card `CTP-4`: CT08 case-bound proof leg (route (b), sequential range-wise
-- loan-overlap binding). Named runner:
-- `compiler/tests/ct08_proof_leg.rs::ct08_artifact_is_the_lean_proved_overlap_write_shape`.

#print axioms QCore.Ct08OverlapWrite.mixCt08
#print axioms QCore.Ct08OverlapWrite.ct08_overlap_digest
#print axioms QCore.Ct08OverlapWrite.ct08_loans_partition_byte_one
#print axioms QCore.Ct08OverlapWrite.ct08_overlapping_write_is_refused
#print axioms QCore.Ct08OverlapWrite.ct08_disjoint_middle_write_is_admitted
#print axioms QCore.Ct08OverlapWrite.ct08_write_after_loans_is_admitted
