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

import QCore.LexicalGateNonAccess

/-! Audited parity for card W46-LEXICAL-GATE-NON-ACCESS. -/

#print axioms QCore.LexicalGateNonAccess.boundary_gate_refuses_asm_and_label
#print axioms QCore.LexicalGateNonAccess.braced_expr_blocked_at_every_gate
#print axioms QCore.LexicalGateNonAccess.opaque_ptr_int_arith_stays_refused
#print axioms QCore.LexicalGateNonAccess.typed_plan_noop_requires_positive_admission
#print axioms QCore.LexicalGateNonAccess.non_access_opaque_never_noop
#print axioms QCore.LexicalGateNonAccess.positive_controls_certify_safe
#print axioms QCore.LexicalGateNonAccess.safe_implies_not_opaque_non_access
