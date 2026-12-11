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

import QCore.CtEpochProofLegs

-- Card CTP-5: audit of the epoch-route proof legs (CT35, CT36, CT38, CT39).
#print axioms QCore.CtEpochProofLegs.certFigures
#print axioms QCore.CtEpochProofLegs.creditRefusalFigures
#print axioms QCore.CtEpochProofLegs.wallClockRefusalFigures
#print axioms QCore.CtEpochProofLegs.mixNats

-- CT35
#print axioms QCore.CtEpochProofLegs.ct35_wellformed
#print axioms QCore.CtEpochProofLegs.ct35_shared_cell_counted_once
#print axioms QCore.CtEpochProofLegs.ct35_residency_bounded
#print axioms QCore.CtEpochProofLegs.ct35_all_running_attains_peak
#print axioms QCore.CtEpochProofLegs.ct35_two_cells_control_counts_8192
#print axioms QCore.CtEpochProofLegs.ct35_cert_digest

-- CT36
#print axioms QCore.CtEpochProofLegs.ct36_wellformed
#print axioms QCore.CtEpochProofLegs.ct36_peaks_summed_not_maximized
#print axioms QCore.CtEpochProofLegs.ct36_all_running_exceeds_max_plus_overhead
#print axioms QCore.CtEpochProofLegs.ct36_residency_bounded
#print axioms QCore.CtEpochProofLegs.ct36_maximized_control_exceeds_allocation
#print axioms QCore.CtEpochProofLegs.ct36_cert_digest

-- CT38
#print axioms QCore.CtEpochProofLegs.ct38_each_task_fits_its_own_credit
#print axioms QCore.CtEpochProofLegs.ct38_credits_exceed_allocation
#print axioms QCore.CtEpochProofLegs.ct38_control_credits_fit_allocation
#print axioms QCore.CtEpochProofLegs.ct38_refusal_digest

-- CT39
#print axioms QCore.CtEpochProofLegs.ct39_epoch_itself_is_well_accounted
#print axioms QCore.CtEpochProofLegs.ct39_same_work_different_finish_times
#print axioms QCore.CtEpochProofLegs.ct39_no_wall_clock_bound_from_work
#print axioms QCore.CtEpochProofLegs.ct39_refusal_digest
