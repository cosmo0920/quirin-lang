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

import QCore.RecursiveComponentBoundary

/-! Audited companion to CG03-RECURSIVE-COMPONENT-ADMISSIONS (gateway rule 10u). -/

#print axioms QCore.RecursiveComponentBoundary.self_recursion_in_component
#print axioms QCore.RecursiveComponentBoundary.mutual_recursion_in_component
#print axioms QCore.RecursiveComponentBoundary.reaches_trans
#print axioms QCore.RecursiveComponentBoundary.cycle_in_component
#print axioms QCore.RecursiveComponentBoundary.standing_of_deterministic
#print axioms QCore.RecursiveComponentBoundary.recursive_component_has_provisional_standing
#print axioms QCore.RecursiveComponentBoundary.recursive_component_refused_in_every_use
#print axioms QCore.RecursiveComponentBoundary.self_recursive_callee_refused
#print axioms QCore.RecursiveComponentBoundary.mutually_recursive_callee_refused
#print axioms QCore.RecursiveComponentBoundary.unknown_caller_refused
#print axioms QCore.RecursiveComponentBoundary.cg03_never_admits_provisional_summary
#print axioms QCore.RecursiveComponentBoundary.validated_nonrecursive_local_admitted_in_condition
#print axioms QCore.RecursiveComponentBoundary.fixed_point_admission_does_not_widen_cg03
