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

import QCore.ScalarCallsFieldWrite
import QCore.Vectors.ScalarCallsFieldWriteVectors
#print axioms QCore.ScalarCallsFieldWrite.write_reads_back
#print axioms QCore.ScalarCallsFieldWrite.write_preserves_others
#print axioms QCore.ScalarCallsFieldWrite.write_preserves_length
#print axioms QCore.ScalarCallsFieldWrite.write_outside_is_identity
#print axioms QCore.ScalarCallsFieldWrite.write_other_slot
#print axioms QCore.ScalarCallsFieldWrite.explicit_row_without_mut_refuses_write
#print axioms QCore.ScalarCallsFieldWrite.absent_row_infers_mut
#print axioms QCore.ScalarCallsFieldWrite.declared_mut_admits
#print axioms QCore.ScalarCallsFieldWrite.no_write_needs_no_mut
#print axioms QCore.ScalarCallsFieldWrite.callee_write_refuses_caller_row
#print axioms QCore.Vectors.ScalarCallsFieldWriteVectors.mut_row_admitted_vectors_hold
#print axioms QCore.Vectors.ScalarCallsFieldWriteVectors.mut_row_admitted_vectors_count
