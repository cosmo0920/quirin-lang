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

import QCore.OpensslClientCertEngine

#print axioms QCore.OpensslClientCertEngine.eval_builtin_engine
#print axioms QCore.OpensslClientCertEngine.eval_loaded_engine
#print axioms QCore.OpensslClientCertEngine.loaded_engine_functions_run_no_application_callback
#print axioms QCore.OpensslClientCertEngine.engine_premises_cover_the_unstated_functions
#print axioms QCore.OpensslClientCertEngine.appEngine_not_inert
#print axioms QCore.OpensslClientCertEngine.an_application_engine_function_is_not_covered
#print axioms QCore.OpensslClientCertEngine.teardown_premises_do_not_cover_a_handed_engine
#print axioms QCore.OpensslClientCertEngine.the_engine_formulas_are_well_formed
#print axioms QCore.OpensslClientCertEngine.an_init_names_both_engine_premises
#print axioms QCore.OpensslClientCertEngine.an_init_states_the_finish
#print axioms QCore.OpensslClientCertEngine.an_engine_premise_needs_an_init
#print axioms QCore.OpensslClientCertEngine.the_audit_cases
