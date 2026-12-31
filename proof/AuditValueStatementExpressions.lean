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

import QCore.ValueStatementExpressions

#print axioms QCore.ValueStatementExpressions.evalSteps_append
#print axioms QCore.ValueStatementExpressions.evalSteps_extends
#print axioms QCore.ValueStatementExpressions.elabExpr_preserves_eval
#print axioms QCore.ValueStatementExpressions.decideExpr_preserves_eval
#print axioms QCore.ValueStatementExpressions.elabExpr_var_type_mismatch_refuses
#print axioms QCore.ValueStatementExpressions.synth_binary_mixed_types_refuses
#print axioms QCore.ValueStatementExpressions.elabExpr_runtime_binary_without_permission_refuses
#print axioms QCore.ValueStatementExpressions.elabExpr_float_compare_without_permission_refuses
