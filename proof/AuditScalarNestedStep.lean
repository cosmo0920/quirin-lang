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

import QCore.ScalarNestedStep
#print axioms QCore.ScalarNestedStep.decide_admit_sound
#print axioms QCore.ScalarNestedStep.unmodeled_enclosing_refuses
#print axioms QCore.ScalarNestedStep.conditional_step_refuses
#print axioms QCore.ScalarNestedStep.empty_steps_refuses
#print axioms QCore.ScalarNestedStep.pointer_step_refuses
#print axioms QCore.ScalarNestedStep.formal_step_refuses
#print axioms QCore.ScalarNestedStep.volatile_step_refuses
#print axioms QCore.ScalarNestedStep.custody_step_refuses
#print axioms QCore.ScalarNestedStep.address_taken_step_refuses
#print axioms QCore.ScalarNestedStep.double_modified_refuses
#print axioms QCore.ScalarNestedStep.unmodeled_enclosing_rule_refuses
#print axioms QCore.ScalarNestedStep.forgetScalar_preserves_custody
#print axioms QCore.ScalarNestedStep.forgetAll_preserves_custody
#print axioms QCore.ScalarNestedStep.forgetScalar_commutes
#print axioms QCore.ScalarNestedStep.forgetScalar_commutes_with_custody_step
