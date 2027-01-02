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

import QCore.ContainerRootReachBoundary

/-! Audited companion to `W45-CONTAINER-ROOT-REACH` boundary proof. -/

-- Verdict lattice helpers.
#print axioms QCore.ContainerRootReachBoundary.joinStatus_safe_left
#print axioms QCore.ContainerRootReachBoundary.joinStatus_safe_right
#print axioms QCore.ContainerRootReachBoundary.joinStatus_unknown_never_safe
#print axioms QCore.ContainerRootReachBoundary.joinStatus_safe_unknown

-- Root admission and publication discharge soundness theorems.
#print axioms QCore.ContainerRootReachBoundary.containerRootAdmitted_iff
#print axioms QCore.ContainerRootReachBoundary.decidePublication_discharged_iff
#print axioms QCore.ContainerRootReachBoundary.refused_root_never_discharges_live
#print axioms QCore.ContainerRootReachBoundary.refused_root_verdict_never_safe
#print axioms QCore.ContainerRootReachBoundary.clean_refused_root_verdict_is_unknown
#print axioms QCore.ContainerRootReachBoundary.foldPublications_discharged_iff
#print axioms QCore.ContainerRootReachBoundary.any_refused_root_prevents_safe

-- Negative fail-closed control theorems.
#print axioms QCore.ContainerRootReachBoundary.rebound_formal_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.overwritten_derived_local_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.released_formal_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.pointer_global_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.callee_returned_container_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.local_unattached_container_publication_is_refused
#print axioms QCore.ContainerRootReachBoundary.body_acquired_container_publication_is_refused

-- Positive control theorems.
#print axioms QCore.ContainerRootReachBoundary.unrebound_formal_discharges_and_certifies_safe
#print axioms QCore.ContainerRootReachBoundary.derived_formal_discharges_and_certifies_safe
#print axioms QCore.ContainerRootReachBoundary.static_object_discharges_and_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.ContainerRootReachBoundary.concrete_container_root_reach_boundary_witness
