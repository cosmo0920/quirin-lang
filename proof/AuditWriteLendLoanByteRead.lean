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

import QCore.WriteLendLoanByteRead

/-! Audited companion to card `WRITE-LEND-EXERCISE-LOAN-BYTE-READ`. -/

#print axioms QCore.WriteLendLoanByteRead.decideAccess
#print axioms QCore.WriteLendLoanByteRead.admitsAccess
#print axioms QCore.WriteLendLoanByteRead.loan_admits_whole_payload_read
#print axioms QCore.WriteLendLoanByteRead.loan_refuses_byte_read
#print axioms QCore.WriteLendLoanByteRead.loan_refuses_byte_write
#print axioms QCore.WriteLendLoanByteRead.loan_refuses_whole_payload_write
#print axioms QCore.WriteLendLoanByteRead.loan_admits_iff_whole_payload_read
#print axioms QCore.WriteLendLoanByteRead.loan_admits_no_byte_view
#print axioms QCore.WriteLendLoanByteRead.loan_admits_no_write
#print axioms QCore.WriteLendLoanByteRead.loan_byte_read_and_write_refusals_distinct
#print axioms QCore.WriteLendLoanByteRead.owner_admits_byte_read_in_extent
#print axioms QCore.WriteLendLoanByteRead.owner_refuses_byte_read_while_lease_out
#print axioms QCore.WriteLendLoanByteRead.owner_refuses_byte_read_past_extent
#print axioms QCore.WriteLendLoanByteRead.lease_admits_byte_read_iff_below_extent
#print axioms QCore.WriteLendLoanByteRead.lease_refuses_whole_payload_ops
#print axioms QCore.WriteLendLoanByteRead.concrete_vectors_hold
