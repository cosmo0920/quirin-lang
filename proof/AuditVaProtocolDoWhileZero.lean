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

import QCore.VaProtocolDoWhileZero

/-! Card **CG26-VA-PROTOCOL-PRECISION**: Lean audit of `do { ... } while (0)`
back-edge omission in `va_list_protocol`.

Zero `sorry`, zero project axioms. Every theorem in
`QCore.VaProtocolDoWhileZero` is audited below. -/

-- Condition classification.
#print axioms QCore.VaProtocolDoWhileZero.isLiteralZero_refutes_repeat
#print axioms QCore.VaProtocolDoWhileZero.canRepeat_implies_not_literal_zero

-- Graph helpers and feasible concrete reachability.
#print axioms QCore.VaProtocolDoWhileZero.addEdge_length
#print axioms QCore.VaProtocolDoWhileZero.nodeAt_addEdge_ops
#print axioms QCore.VaProtocolDoWhileZero.nodeAt_addEdge_succ_mem
#print axioms QCore.VaProtocolDoWhileZero.nodeAt_addEdge_back_edge
#print axioms QCore.VaProtocolDoWhileZero.feasible_reach_preserved
#print axioms QCore.VaProtocolDoWhileZero.certified_do_while_no_violation
#print axioms QCore.VaProtocolDoWhileZero.certified_do_while_exit_ok

-- Concrete precision and fail-closed refusal witnesses.
#print axioms QCore.VaProtocolDoWhileZero.do_while_zero_pass_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_cond_pass_reaches_second_pass
#print axioms QCore.VaProtocolDoWhileZero.do_while_cond_pass_never_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_zero_start_end_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_cond_start_reaches_second_start
#print axioms QCore.VaProtocolDoWhileZero.do_while_cond_start_never_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_zero_missing_end_never_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_zero_double_start_never_certified
#print axioms QCore.VaProtocolDoWhileZero.do_while_zero_use_after_end_never_certified
