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

import QCore.NeutralInitSummary

/-! Audited companion to R134-4 (gateway rule 116): summaries for neutral
struct initialisers whose every pointer store writes a neutral constant
(`NULL`, string literal, or function designator) into a member of an
unrebound formal. The call-site decision table is bound to
`neutral_init_summary.rs`'s `DECISION_VECTORS`; the soundness theorem proves
that applying a neutral-init summary at an admitted untracked-aggregate call
site preserves the caller's custody state identically. -/

#print axioms QCore.NeutralInitSummary.neutral_constant_is_rule_10v_neutral
#print axioms QCore.NeutralInitSummary.formal_pointer_not_neutral_constant
#print axioms QCore.NeutralInitSummary.decision_vectors_hold
#print axioms QCore.NeutralInitSummary.admitted_iff_untracked_aggregate_carrying_nothing
#print axioms QCore.NeutralInitSummary.clearOverwritten_eq_self_of_no_member
#print axioms QCore.NeutralInitSummary.apply_admitted_preserves_caller_custody
#print axioms QCore.NeutralInitSummary.apply_admitted_requires_untracked_clean_aggregate
#print axioms QCore.NeutralInitSummary.tracked_owner_is_refused
#print axioms QCore.NeutralInitSummary.formal_pointer_is_refused
#print axioms QCore.NeutralInitSummary.aggregate_holding_custody_is_refused
