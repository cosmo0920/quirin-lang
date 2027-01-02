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

import QCore.NullSystemConfigAmbiguity

/-! Audited companion to NULL-SYSTEM-CONFIGURATION-AMBIGUITY (gateway rule 14v). -/

#print axioms QCore.NullSystemConfigAmbiguity.exportAcrossConfigs_eq_some
#print axioms QCore.NullSystemConfigAmbiguity.export_agreeing_configs_sound
#print axioms QCore.NullSystemConfigAmbiguity.export_two_agreeing_configs
#print axioms QCore.NullSystemConfigAmbiguity.sole_external_config_exports
#print axioms QCore.NullSystemConfigAmbiguity.all_internal_configs_export_nothing
#print axioms QCore.NullSystemConfigAmbiguity.disagreeing_summaries_refuse_export
#print axioms QCore.NullSystemConfigAmbiguity.disagreeing_preconditions_refuse_export
#print axioms QCore.NullSystemConfigAmbiguity.disagreeing_return_nonnull_refuses_export
#print axioms QCore.NullSystemConfigAmbiguity.disagreeing_arity_refuses_export
#print axioms QCore.NullSystemConfigAmbiguity.disagreeing_identity_refuses_export
#print axioms QCore.NullSystemConfigAmbiguity.missing_identity_refuses_multi_config_export
#print axioms QCore.NullSystemConfigAmbiguity.mixed_linkage_refuses_export
#print axioms QCore.NullSystemConfigAmbiguity.config_scoped_precondition_soundness
#print axioms QCore.NullSystemConfigAmbiguity.unitOfRow_aligned
#print axioms QCore.NullSystemConfigAmbiguity.unitOfRow_unaligned_none
#print axioms QCore.NullSystemConfigAmbiguity.rowsOf_unaligned_broadcast
#print axioms QCore.NullSystemConfigAmbiguity.withTravelledChecks_monotone
