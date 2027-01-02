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

import QCore.SupersessionOtherConsumers

/-! Card **SUPERSESSION-OTHER-CONSUMERS**: every environment consumer
(legacy-C gateway, checked extern-call route, unchecked-linkage waiver, FFI
route, and quant-variant route) fails closed on a conflicting contract
declaration and names `contract-conflict` (`Unknown`, never `Safe`, never
`Pending`, never `missing-premise`), while clean supersession admits the
winning declaration across all non-waiver consumers. -/

#print axioms QCore.SupersessionOtherConsumers.every_consumer_refuses_conflict_with_contract_conflict
#print axioms QCore.SupersessionOtherConsumers.all_consumers_agree_with_legacy_c_on_conflict
#print axioms QCore.SupersessionOtherConsumers.no_consumer_admits_on_conflict
#print axioms QCore.SupersessionOtherConsumers.conflict_never_misclassified_as_missing_premise
#print axioms QCore.SupersessionOtherConsumers.conflict_join_never_safe_or_pending
#print axioms QCore.SupersessionOtherConsumers.waiver_cannot_bypass_conflict
#print axioms QCore.SupersessionOtherConsumers.equal_stamp_tie_refused_on_every_consumer
#print axioms QCore.SupersessionOtherConsumers.unusable_stamp_refused_on_every_consumer
#print axioms QCore.SupersessionOtherConsumers.non_waiver_consumer_admits_in_force
#print axioms QCore.SupersessionOtherConsumers.in_force_never_emits_contract_conflict
#print axioms QCore.SupersessionOtherConsumers.resolve_congr
