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

import QCore.RefutedContractWithdrawal

/-! Card **W45-REFUTED-CONTRACT-WITHDRAWAL**: a declared contract its own
analysed body refutes serves no caller (contract spec §C06.4,
`crates/qcore-c-gateway/src/legacy_refuted_contract.rs`,
`crates/qcore-audit/src/refuted_contracts.rs`).

Five directions are audited.

**The held value.** A held call is `Unknown`, never `Pending`; with a pin
mismatch (`Pending`) the join is `Unknown`.

**Never resting on a refuted specification.** A caller with a call to a
refuted callee is neither `Safe` nor `Pending`, and its verdict does not depend
on what the refuted declaration claims; an unrefuted or external declaration
is applied as declared.

**Monotone withdrawal.** Withdrawing more never moves a caller into `Safe` or
`Pending`.

**Settled publication** (card FQ-47). A completed published phase is
published only when every refutation its rows record is in the table it
applied; a refutation outside it refuses the run.

**Two phases compose.** The union of group tables is the whole table, a
grouped second phase equals the whole run, and the table is independent of
unit order under the membership premise.

That the gateway records exactly the refutations it finds and holds exactly
the table's call sites outside their own bodies are Rust boundaries pinned by
`crates/qcore-c-gateway/tests/refuted_contract_withdrawal.rs`. -/

-- The held value.
#print axioms QCore.RefutedContractWithdrawal.a_held_call_is_unknown
#print axioms QCore.RefutedContractWithdrawal.a_held_call_is_never_pending
#print axioms QCore.RefutedContractWithdrawal.pinned_pending_refuted_unknown_join_unknown

-- Never resting on a refuted specification.
#print axioms QCore.RefutedContractWithdrawal.never_rests_on_a_refuted_specification
#print axioms QCore.RefutedContractWithdrawal.the_verdict_ignores_what_a_refuted_contract_claims
#print axioms QCore.RefutedContractWithdrawal.an_unrefuted_contract_still_serves
#print axioms QCore.RefutedContractWithdrawal.an_external_contract_is_never_in_the_table

-- Monotone withdrawal.
#print axioms QCore.RefutedContractWithdrawal.item_value_under_more
#print axioms QCore.RefutedContractWithdrawal.withdrawal_never_certifies

-- Settled publication (card FQ-47).
#print axioms QCore.RefutedContractWithdrawal.publication_settled_iff
#print axioms QCore.RefutedContractWithdrawal.a_refutation_outside_the_table_refuses
#print axioms QCore.RefutedContractWithdrawal.a_settled_publication_holds_every_published_refutation
#print axioms QCore.RefutedContractWithdrawal.a_phase_refuting_less_is_settled

-- Two phases compose.
#print axioms QCore.RefutedContractWithdrawal.the_union_of_group_tables_is_the_whole_table
#print axioms QCore.RefutedContractWithdrawal.two_phases_over_groups_equal_the_whole_run
#print axioms QCore.RefutedContractWithdrawal.mem_table_iff
#print axioms QCore.RefutedContractWithdrawal.the_table_is_independent_of_unit_order

-- Non-vacuity.
#print axioms QCore.RefutedContractWithdrawal.a_refuted_caller_moves_from_safe_to_unknown
#print axioms QCore.RefutedContractWithdrawal.an_independent_violation_stays
#print axioms QCore.RefutedContractWithdrawal.an_unsettled_phase_would_have_certified_its_caller

-- Mode-refinement parity with the in-unit gate (card REFUTATION-MODE-REFINEMENT).
#print axioms QCore.RefutedContractWithdrawal.modeRefuted_iff_withdrawal
#print axioms QCore.RefutedContractWithdrawal.mode_refutation_refines_duty_refutation
#print axioms QCore.RefutedContractWithdrawal.every_mode_withdrawal_enters_the_refutation_table
#print axioms QCore.RefutedContractWithdrawal.a_non_nullability_refinement_is_mode_refuted
#print axioms QCore.RefutedContractWithdrawal.a_nullability_only_refinement_is_not_mode_refuted
#print axioms QCore.RefutedContractWithdrawal.an_unchecked_declaration_is_not_mode_refuted
#print axioms QCore.RefutedContractWithdrawal.a_borrowed_over_owned_refinement_is_refuted_cross_unit
#print axioms QCore.RefutedContractWithdrawal.a_nullability_only_refinement_stays_unrefuted_and_serves
#print axioms QCore.RefutedContractWithdrawal.a_derived_nullability_only_refinement_stays_unrefuted
