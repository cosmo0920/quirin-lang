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

import QCore.AcquireNominalTypeUnpublished

/-!
Audit manifest for card `ACQUIRE-NOMINAL-TYPE-UNPUBLISHED`.

Verifies zero `sorry` and zero project axioms across:
1. Unpublished nominal payload for legacy `qcore_acquire` across all lowering
   contexts (`topLevel`, `errorRegion`, `summarizedLoop`);
2. Fail-closed `OrdinaryTypes` (`Q020`) refusal of explicit `own<T>` and all
   other explicit annotations on `qcore_acquire`, plus non-existence of a
   self-evidencing `Compatible` derivation;
3. Exact discharge characterization: `own<T>` admission requires a checked
   operation or callee declaration independently publishing `T`;
4. Mismatched nominal refusal and `Usage` (`Q100`) pass separation;
5. Concrete control matrix.
-/

#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_publishes_opaque_owned
#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_publishes_no_nominal
#print axioms QCore.AcquireNominalTypeUnpublished.checked_nominal_op_publishes_nominal
#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_refuses_explicit_owned
#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_refuses_any_explicit_annotation
#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_admits_omitted
#print axioms QCore.AcquireNominalTypeUnpublished.legacy_acquire_annotation_cannot_supply_own_evidence
#print axioms QCore.AcquireNominalTypeUnpublished.region_and_loop_cannot_bypass_nominal_gate
#print axioms QCore.AcquireNominalTypeUnpublished.admitted_owned_requires_checked_nominal_origin
#print axioms QCore.AcquireNominalTypeUnpublished.checked_nominal_op_admits_matching_owned
#print axioms QCore.AcquireNominalTypeUnpublished.checked_nominal_op_refuses_mismatched_owned
#print axioms QCore.AcquireNominalTypeUnpublished.usage_annotation_refuses_at_usage_pass
#print axioms QCore.AcquireNominalTypeUnpublished.control_acquire_nominal_type_matrix
