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

import QCore.AtomicEnumeratorOrder

/-! Audited companion to card CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T. -/

#print axioms QCore.AtomicEnumeratorOrder.evalEnumeratorOrder_decodes_valid
#print axioms QCore.AtomicEnumeratorOrder.enumerator_matches_literal
#print axioms QCore.AtomicEnumeratorOrder.relaxed_load_admitted
#print axioms QCore.AtomicEnumeratorOrder.acquire_load_admitted
#print axioms QCore.AtomicEnumeratorOrder.release_store_admitted
#print axioms QCore.AtomicEnumeratorOrder.seq_cst_store_admitted
#print axioms QCore.AtomicEnumeratorOrder.consume_load_refused
#print axioms QCore.AtomicEnumeratorOrder.consume_rmw_refused
#print axioms QCore.AtomicEnumeratorOrder.consume_store_refused
#print axioms QCore.AtomicEnumeratorOrder.release_load_refused
#print axioms QCore.AtomicEnumeratorOrder.acquire_store_refused
#print axioms QCore.AtomicEnumeratorOrder.runtime_order_refused
#print axioms QCore.AtomicEnumeratorOrder.unknown_enumerator_refused
#print axioms QCore.AtomicEnumeratorOrder.routed_order_represented
