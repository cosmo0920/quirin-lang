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

import QCore.SetterHandoff

/-! Audited companion to card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (rules 70,
38k): reading a pure same-unit rule-70 setter call handed the caller's own
allocation as rule 38k's hand-off under H1–H3 and `mes_caller_slot`. -/

#print axioms QCore.SetterHandoff.admitted_exactly_when
#print axioms QCore.SetterHandoff.admitted_implies_member_handoff
#print axioms QCore.SetterHandoff.not_derived_rule70_is_refused
#print axioms QCore.SetterHandoff.non_borrowed_formal_is_refused
#print axioms QCore.SetterHandoff.extra_body_effects_is_refused
#print axioms QCore.SetterHandoff.a_handoff_refusal_keeps_the_call_refused
#print axioms QCore.SetterHandoff.h1_place_used_is_refused
#print axioms QCore.SetterHandoff.h2_local_used_is_refused
#print axioms QCore.SetterHandoff.h3_stale_value_is_refused
#print axioms QCore.SetterHandoff.non_formal_holder_is_refused
#print axioms QCore.SetterHandoff.admitted_setter_requires_premise
#print axioms QCore.SetterHandoff.no_summary_with_a_setter_handoff
#print axioms QCore.SetterHandoff.refused_setter_never_yields_safe
#print axioms QCore.SetterHandoff.decision_vectors_hold
#print axioms QCore.SetterHandoff.decision_vectors_count
