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

import QCore.ScalarAccessorReturn
#print axioms QCore.ScalarAccessorReturn.vectors_match
#print axioms QCore.ScalarAccessorReturn.admission_needs_every_fact
#print axioms QCore.ScalarAccessorReturn.admission_is_the_condition_admission
#print axioms QCore.ScalarAccessorReturn.a_pointer_result_function_refuses
#print axioms QCore.ScalarAccessorReturn.an_unread_pointee_refuses
#print axioms QCore.ScalarAccessorReturn.a_custody_result_refuses
#print axioms QCore.ScalarAccessorReturn.a_local_body_refuses
#print axioms QCore.ScalarAccessorReturn.call_errors_and_state_survive
#print axioms QCore.ScalarAccessorReturn.the_exit_keeps_the_complete_post_call_state
#print axioms QCore.ScalarAccessorReturn.the_value_decides_nothing
