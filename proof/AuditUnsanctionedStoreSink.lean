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

import QCore.UnsanctionedStoreSink
import QCore.Vectors.UnsanctionedStoreSinkVectors

/-! Audited companion to CB-1 (gateway rule 74q): a refused out-slot store
withholds every live identity the stored binding may be. -/

#print axioms QCore.UnsanctionedStoreSink.stored_sites_are_live
#print axioms QCore.UnsanctionedStoreSink.a_known_binding_withholds_only_its_targets
#print axioms QCore.UnsanctionedStoreSink.agrees_with_the_hand_on_rule
#print axioms QCore.UnsanctionedStoreSink.the_rule_changes_no_status
#print axioms QCore.UnsanctionedStoreSink.the_rule_only_withdraws
#print axioms QCore.UnsanctionedStoreSink.an_unstored_site_keeps_its_report
#print axioms QCore.UnsanctionedStoreSink.a_widened_store_withholds_every_live_site
#print axioms QCore.UnsanctionedStoreSink.the_old_reading_withholds_nothing
#print axioms QCore.UnsanctionedStoreSink.the_old_reading_accuses
#print axioms QCore.UnsanctionedStoreSink.the_unknown_collateral
#print axioms QCore.UnsanctionedStoreSink.a_withheld_row_is_never_safe
#print axioms QCore.UnsanctionedStoreSink.withheld_site_agrees
#print axioms QCore.Vectors.UnsanctionedStoreSinkVectors.site_vectors_hold
