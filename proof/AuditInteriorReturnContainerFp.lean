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

import QCore.InteriorReturnContainerFp

-- Card FP-PLUG-INTERIOR-RETURN-AND-CONTAINER-ESCAPE (C-01, C-05, C-11).

-- Fail-closed bounds
#print axioms QCore.InteriorReturnContainerFp.releaseAfterEscapePostVerdict_never_safe
#print axioms QCore.InteriorReturnContainerFp.releaseAfterEscapePostVerdict_never_pending
#print axioms QCore.InteriorReturnContainerFp.containerEscapeLeakPostVerdict_never_safe
#print axioms QCore.InteriorReturnContainerFp.containerEscapeLeakPostVerdict_never_pending
#print axioms QCore.InteriorReturnContainerFp.interiorReturnLeakPostVerdict_never_safe
#print axioms QCore.InteriorReturnContainerFp.interiorReturnLeakPostVerdict_never_pending

-- C-01 soundness and TP D-7 preservation
#print axioms QCore.InteriorReturnContainerFp.c01_transfer_alias_downgrades_to_unknown
#print axioms QCore.InteriorReturnContainerFp.tp_d7_clean_transfer_stays_unsafe
#print axioms QCore.InteriorReturnContainerFp.c01_without_unknown_leaf_stays_unsafe

-- C-05 soundness and TP D-1..D-6 preservation
#print axioms QCore.InteriorReturnContainerFp.c05_container_escape_downgrades_to_unknown
#print axioms QCore.InteriorReturnContainerFp.tp_without_sibling_release_alias_stays_unsafe
#print axioms QCore.InteriorReturnContainerFp.tp_without_indirect_access_stays_unsafe

-- C-11 soundness and TP preservation
#print axioms QCore.InteriorReturnContainerFp.c11_interior_return_downgrades_to_unknown
#print axioms QCore.InteriorReturnContainerFp.tp_non_interior_return_stays_unsafe
#print axioms QCore.InteriorReturnContainerFp.c11_without_unsupported_leaf_stays_unsafe

-- Function-level verdict preservation
#print axioms QCore.InteriorReturnContainerFp.applyDowngrade_never_promotes_unknown_to_safe
#print axioms QCore.InteriorReturnContainerFp.applyDowngrade_never_promotes_unsafe_to_safe
#print axioms QCore.InteriorReturnContainerFp.applyDowngrade_never_promotes_unsafe_to_pending
#print axioms QCore.InteriorReturnContainerFp.applyDowngrade_preserves_safe
#print axioms QCore.InteriorReturnContainerFp.applyDowngrade_preserves_pending
