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

import QCore.LexicalTypedTailAppendActualIdentity

/-!
Audit manifest for card `LEXICAL-TYPED-TAIL-APPEND-ACTUAL-IDENTITY`.

Verifies zero `sorry` and zero project axioms across:
1. Verdict join commutativity and fail-closed monotonicity (`Unknown` never
   promotes to `Safe`; `Unsafe` is preserved);
2. Conservative leaf refinement (`genericIndirectAccess` -> `unknownAlias root`)
   preserving `Unknown` on non-live member-read actuals;
3. Fail-closed retention of `UnknownAlias root` and `Unknown` verdict after a
   lexical scalar route discharges via `QCore.ScalarPrecedence.select`;
4. Non-waiver of preceding call-effect refusals and custody leak preservation;
5. Positive controls (`scalarArg`, `directFormal`, `resolvedLive` member read)
   and exact `Safe` necessity characterization;
6. Concrete decidable control matrix.
-/

#print axioms QCore.LexicalTypedTailAppendActualIdentity.verdict_join_comm
#print axioms QCore.LexicalTypedTailAppendActualIdentity.verdict_join_unknown_ne_safe
#print axioms QCore.LexicalTypedTailAppendActualIdentity.verdict_join_unsafe_eq_unsafe
#print axioms QCore.LexicalTypedTailAppendActualIdentity.generic_refusal_refinement_preserves_unknown
#print axioms QCore.LexicalTypedTailAppendActualIdentity.unresolved_member_read_after_scalar_discharge_stays_unknown
#print axioms QCore.LexicalTypedTailAppendActualIdentity.preceding_effect_refusal_never_waived
#print axioms QCore.LexicalTypedTailAppendActualIdentity.custody_leak_never_suppressed
#print axioms QCore.LexicalTypedTailAppendActualIdentity.scalar_actual_positive_control_safe
#print axioms QCore.LexicalTypedTailAppendActualIdentity.direct_formal_positive_control_safe
#print axioms QCore.LexicalTypedTailAppendActualIdentity.resolved_member_read_positive_control_safe
#print axioms QCore.LexicalTypedTailAppendActualIdentity.safe_requires_all_premises
#print axioms QCore.LexicalTypedTailAppendActualIdentity.control_tail_append_actual_identity_matrix
