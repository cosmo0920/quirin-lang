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

import QCore.ReallocatedReturnWrapper

/-! Card **R134-3** (gateway rule **115**): reallocated-result return-call
wrappers (`crates/qcore-c-gateway/src/legacy_reallocated_summary.rs`,
`crates/qcore-c-gateway/src/legacy_return_routes.rs`).

Audits:
* ordinary CFGs keep refusing `Reallocated` (`ordinary_cfg_refuses_reallocated`);
* every missing premise refuses (`missing_premise_refuses`);
* the re-targeted summary is the composition of the callee's `Reallocated`
  contract with the identity on the wrapper's formal, for both pending and
  resolved outcomes (`retarget_pending_is_direct_call`,
  `retarget_resolved_is_direct_call`);
* a pure guard branch returning `NULL` matches the failure outcome
  (`guarded_null_branch_matches_failure_outcome`);
* caller leak and safe-handling witnesses. -/

#print axioms QCore.ReallocatedReturnWrapper.ordinary_cfg_refuses_reallocated
#print axioms QCore.ReallocatedReturnWrapper.missing_premise_refuses
#print axioms QCore.ReallocatedReturnWrapper.retarget_summary_mode
#print axioms QCore.ReallocatedReturnWrapper.retarget_pending_is_direct_call
#print axioms QCore.ReallocatedReturnWrapper.retarget_resolved_is_direct_call
#print axioms QCore.ReallocatedReturnWrapper.guarded_null_branch_matches_failure_outcome
#print axioms QCore.ReallocatedReturnWrapper.caller_unhandled_null_keeps_old_live
#print axioms QCore.ReallocatedReturnWrapper.caller_handled_both_outcomes_releases_all
