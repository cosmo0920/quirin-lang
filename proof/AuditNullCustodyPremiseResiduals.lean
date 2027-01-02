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

import QCore.NullCustodyPremiseResiduals

/-! Audited companion to NULL-CUSTODY-PREMISE-RESIDUALS. -/

-- Core boundary and state-immutability theorems.
#print axioms QCore.NullCustodyPremiseResiduals.premise_preserves_pointer_binding
#print axioms QCore.NullCustodyPremiseResiduals.tracked_nullable_alloc_never_premised
#print axioms QCore.NullCustodyPremiseResiduals.tracked_nullable_derived_never_premised
#print axioms QCore.NullCustodyPremiseResiduals.null_literal_local_never_premised
#print axioms QCore.NullCustodyPremiseResiduals.unadmitted_derived_never_premised

-- Fail-closed negative control theorems.
#print axioms QCore.NullCustodyPremiseResiduals.tracked_nullable_derived_deref_stays_unknown
#print axioms QCore.NullCustodyPremiseResiduals.null_literal_local_deref_stays_non_safe
#print axioms QCore.NullCustodyPremiseResiduals.unadmitted_derived_deref_stays_unknown
#print axioms QCore.NullCustodyPremiseResiduals.unguarded_nullable_to_nonnull_contract_stays_unknown
#print axioms QCore.NullCustodyPremiseResiduals.premised_deref_does_not_satisfy_nonnull_contract
#print axioms QCore.NullCustodyPremiseResiduals.unguarded_nullable_derived_never_combined_safe

-- Positive control theorems.
#print axioms QCore.NullCustodyPremiseResiduals.null_checked_tracked_derived_deref_certifies_safe
#print axioms QCore.NullCustodyPremiseResiduals.null_checked_target_free_derived_deref_certifies_safe
#print axioms QCore.NullCustodyPremiseResiduals.null_checked_derived_to_nonnull_contract_certifies_safe

-- Concrete soundness witness.
#print axioms QCore.NullCustodyPremiseResiduals.concrete_nullable_derived_witness
