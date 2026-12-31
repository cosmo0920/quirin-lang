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

import QCore.ContainerClauseBodyCheck

/-! Card **W45-CONTAINER-CLAUSE-BODY-CHECK**: per-path body check for declared
container clauses (`resource_published` / `resource_unpublished`, §C04.8),
wired as the third §C06.4 refutation arm
(`crates/qcore-c-gateway/src/container_body_check.rs`,
`crates/qcore-audit/src/refuted_contracts.rs`). -/

#print axioms QCore.ContainerClauseBodyCheck.empty_paths_fail_closed
#print axioms QCore.ContainerClauseBodyCheck.verified_implies_every_path_satisfied
#print axioms QCore.ContainerClauseBodyCheck.refuted_implies_reachable_contradiction
#print axioms QCore.ContainerClauseBodyCheck.contradicted_path_always_refutes
#print axioms QCore.ContainerClauseBodyCheck.opaque_path_never_verifies
#print axioms QCore.ContainerClauseBodyCheck.opaque_only_is_undecided
#print axioms QCore.ContainerClauseBodyCheck.undecided_neither_verifies_nor_refutes
#print axioms QCore.ContainerClauseBodyCheck.third_arm_monotone_over_existing_two_arms
#print axioms QCore.ContainerClauseBodyCheck.refuted_container_clause_withdraws_caller
#print axioms QCore.ContainerClauseBodyCheck.concrete_three_way_non_vacuity
