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

import QCore.DesignatorActualElaboration

/-! Audited Lean companion to card **CG22-DESIGNATOR-ACTUAL-ELABORATION**
(`crates/qcore-c-gateway/src/elaboration.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

#print axioms QCore.DesignatorActualElaboration.direct_callee_admitted
#print axioms QCore.DesignatorActualElaboration.builtin_call_refused
#print axioms QCore.DesignatorActualElaboration.designator_actual_refused
#print axioms QCore.DesignatorActualElaboration.genuine_indirect_call_refused
#print axioms QCore.DesignatorActualElaboration.all_three_classes_strictly_refused
#print axioms QCore.DesignatorActualElaboration.only_direct_callee_admitted
#print axioms QCore.DesignatorActualElaboration.non_direct_never_safe
#print axioms QCore.DesignatorActualElaboration.refusal_set_preserved
#print axioms QCore.DesignatorActualElaboration.builtin_ne_designator_tag
#print axioms QCore.DesignatorActualElaboration.builtin_ne_indirect_tag
#print axioms QCore.DesignatorActualElaboration.designator_ne_indirect_tag
#print axioms QCore.DesignatorActualElaboration.refusal_tag_injective_on_refused
#print axioms QCore.DesignatorActualElaboration.refusal_label_injective
#print axioms QCore.DesignatorActualElaboration.witness_builtin_unknown
#print axioms QCore.DesignatorActualElaboration.witness_designator_actual_unknown
#print axioms QCore.DesignatorActualElaboration.witness_genuine_indirect_unknown
#print axioms QCore.DesignatorActualElaboration.witness_direct_safe
#print axioms QCore.DesignatorActualElaboration.witness_direct_undischarged_unsafe
