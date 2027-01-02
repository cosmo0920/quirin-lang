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

import QCore.QrClosureEpochBoundary

/-! Audited parity for card `W48-QR-CLOSURE-EPOCH`. -/

#print axioms QCore.QrClosureEpochBoundary.epoch_routes_refuse_closures
#print axioms QCore.QrClosureEpochBoundary.closure_on_epoch_route_never_hosts
#print axioms QCore.QrClosureEpochBoundary.driver_refuses_closure_on_epoch_routes
#print axioms QCore.QrClosureEpochBoundary.plan_row_cannot_name_closure
#print axioms QCore.QrClosureEpochBoundary.closure_spawn_never_matches_plan_row
#print axioms QCore.QrClosureEpochBoundary.closure_on_pure_epoch_refused
#print axioms QCore.QrClosureEpochBoundary.closure_on_composed_epoch_refused
#print axioms QCore.QrClosureEpochBoundary.named_worker_on_pure_epoch_admitted
#print axioms QCore.QrClosureEpochBoundary.named_worker_on_composed_epoch_admitted
#print axioms QCore.QrClosureEpochBoundary.named_vs_closure_epoch_contrast
