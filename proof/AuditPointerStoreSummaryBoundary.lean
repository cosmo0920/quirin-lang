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

import QCore.PointerStoreSummaryBoundary

/-! Audited companion to card `CG11-POINTER-STORE-SUMMARY-MODE`
(gateway rule 10v W4 summary withholding boundary). -/

#print axioms QCore.PointerStoreSummaryBoundary.mem_pointerStore_implies_hasPointerStore
#print axioms QCore.PointerStoreSummaryBoundary.hasPointerStore_withholds_summary
#print axioms QCore.PointerStoreSummaryBoundary.caller_of_pointer_storing_callee_is_unknown
#print axioms QCore.PointerStoreSummaryBoundary.caller_of_pointer_storing_callee_never_safe
#print axioms QCore.PointerStoreSummaryBoundary.callee_safe_caller_unknown_split
#print axioms QCore.PointerStoreSummaryBoundary.scalar_only_has_no_pointer_store
#print axioms QCore.PointerStoreSummaryBoundary.caller_of_scalar_only_callee_certifies_safe
#print axioms QCore.PointerStoreSummaryBoundary.plain_borrowed_hides_caller_leak
#print axioms QCore.PointerStoreSummaryBoundary.pointer_store_summary_boundary_soundness
