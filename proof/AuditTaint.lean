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

import QCore.Taint

#print axioms QCore.Taint.join_comm
#print axioms QCore.Taint.join_assoc
#print axioms QCore.Taint.join_idem
#print axioms QCore.Taint.join_empty_left
#print axioms QCore.Taint.tainted_join_left
#print axioms QCore.Taint.tainted_join_right
#print axioms QCore.Taint.no_lean_proof_forces_taint
