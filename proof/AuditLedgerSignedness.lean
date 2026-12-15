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

import QCore.LedgerSignedness
import QCore.Vectors.LedgerSignednessVectors

/-! Audited companion to card FQ-45 (FB-LEDGER-SIGNEDNESS-SITES): the two
backlog signedness sites of Fluent Bit 046accf6. A chunk `cio_chunk_open`
returns is charged its exact size (the `-1` arm is unreachable for it), and
`sb_release_output_queue_space`'s converted comparison and remainder are exact
for the positive requirement its only caller establishes; a zero or negative
requirement would over-evict. The conversions are bound to Rust by the
single-source vectors (`ledger_signedness.vectors.json`). -/

#print axioms QCore.LedgerSignedness.toU_ofNat
#print axioms QCore.LedgerSignedness.roundtrip
#print axioms QCore.LedgerSignedness.toU_minus_one
#print axioms QCore.LedgerSignedness.toS_lt_half
#print axioms QCore.LedgerSignedness.negative_test_dead
#print axioms QCore.LedgerSignedness.unknown_type_charges_max
#print axioms QCore.LedgerSignedness.opened_type_known
#print axioms QCore.LedgerSignedness.opened_charge_exact
#print axioms QCore.LedgerSignedness.breaks_exact
#print axioms QCore.LedgerSignedness.remainder_exact
#print axioms QCore.LedgerSignedness.zero_required_evicts_one
#print axioms QCore.LedgerSignedness.negative_required_evicts_all
#print axioms QCore.LedgerSignedness.evict_covers_or_exhausts
#print axioms QCore.LedgerSignedness.caller_precondition
#print axioms QCore.LedgerSignedness.sb_call_exact
#print axioms QCore.Vectors.LedgerSignednessVectors.charge_vectors_hold
#print axioms QCore.Vectors.LedgerSignednessVectors.breaks_vectors_hold
#print axioms QCore.Vectors.LedgerSignednessVectors.remainder_vectors_hold
#print axioms QCore.Vectors.LedgerSignednessVectors.charge_vectors_count
#print axioms QCore.Vectors.LedgerSignednessVectors.breaks_vectors_count
#print axioms QCore.Vectors.LedgerSignednessVectors.remainder_vectors_count
