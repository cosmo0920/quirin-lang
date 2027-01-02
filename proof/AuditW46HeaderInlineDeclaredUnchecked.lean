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

import QCore.W46HeaderInlineDeclaredUnchecked

/-! Audited companion to card `W46-HEADER-INLINE-DECLARED-UNCHECKED`. -/

#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_never_rests_on_unchecked_premise
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.undeclared_never_rests_on_unchecked_premise
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_absent_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_external_inline_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_unmodeled_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_leaking_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_refuted_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_recursive_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.body_checked_discharges_iff_validated_agreeing_static_inline
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.trusted_contradicted_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.trusted_refuted_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.trusted_unread_base_fails_closed
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.trusted_absent_and_builtin_remain_unchecked_premises
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.trusted_vs_body_checked_strict_dominance
#print axioms QCore.W46HeaderInlineDeclaredUnchecked.premise_distinction_soundness
