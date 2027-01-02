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

import QCore.VariadicTailUnmatched

/-! Card **CG26-TAIL-UNMATCHED-STATEMENTS**: audit of the fail-closed
boundary for declared-tail variadic statements that rule 11w's fallback never
matches to a unique Clang AST `CallExpr` node, or whose trailing actuals are
non-promoted, contain an uncontracted call, or are refused by rule 12g. -/

-- Uniqueness gate (`elaboration_node`).
#print axioms QCore.VariadicTailUnmatched.selectNode_nil
#print axioms QCore.VariadicTailUnmatched.selectNode_ambiguous
#print axioms QCore.VariadicTailUnmatched.selectNode_unique
#print axioms QCore.VariadicTailUnmatched.selectNode_some_iff

-- Fail-closed refusal preservation.
#print axioms QCore.VariadicTailUnmatched.no_tail_contract_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.unmatched_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.ambiguous_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.unmodeled_shape_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.callee_mismatch_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.non_promoted_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.uncontracted_tail_call_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.refused_tail_actual_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.pointer_arithmetic_tail_keeps_refusal
#print axioms QCore.VariadicTailUnmatched.generic_or_unread_tail_keeps_refusal

-- Verdict safety and positive certification.
#print axioms QCore.VariadicTailUnmatched.keepRefusal_is_unknown
#print axioms QCore.VariadicTailUnmatched.keepRefusal_never_safe
#print axioms QCore.VariadicTailUnmatched.unmatched_never_safe
#print axioms QCore.VariadicTailUnmatched.ambiguous_never_safe
#print axioms QCore.VariadicTailUnmatched.freed_borrowed_tail_never_safe
#print axioms QCore.VariadicTailUnmatched.clean_matched_tail_certifies_safe
