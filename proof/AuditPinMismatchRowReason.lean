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

import QCore.PinMismatchRowReason

/-! Card **W47-PIN-MISMATCH-ROW-REASON**: every published function row holding
a contract-pin-mismatch call (`contract-pin-mismatch`, `Pending`) names each
withheld declaration and its concrete mismatch reason (`no-lock`,
`not-in-lock`, `contract-changed`, `source-changed`, etc.) in `pin_holds`; the
annotation is additive (empty/omitted when none, never changes a verdict),
fail-closed on a hold the pin evaluation cannot name, keeps a published
`Pending` row `Pending`, and survives composition.

The Rust boundary is pinned by `crates/qcore-audit/src/pin_hold_reasons.rs`
and `crates/qcore-audit/tests/pin_mismatch_row_reason.rs`. -/

#print axioms QCore.PinMismatchRowReason.PinMismatchReason.asStr_injective
#print axioms QCore.PinMismatchRowReason.pinHoldsOf_nil
#print axioms QCore.PinMismatchRowReason.pinHoldsOf_names_every_mismatch
#print axioms QCore.PinMismatchRowReason.pinHoldsOf_invents_nothing
#print axioms QCore.PinMismatchRowReason.pinHoldsOf_refuses_an_unnamed_hold
#print axioms QCore.PinMismatchRowReason.pinHoldsOf_nonempty
#print axioms QCore.PinMismatchRowReason.annotate_holds
#print axioms QCore.PinMismatchRowReason.annotate_empty_callees_has_no_holds
#print axioms QCore.PinMismatchRowReason.annotation_keeps_the_verdict
#print axioms QCore.PinMismatchRowReason.adding_pin_holds_never_changes_the_verdict
#print axioms QCore.PinMismatchRowReason.the_reason_never_changes_the_verdict
#print axioms QCore.PinMismatchRowReason.every_pin_hold_names_its_concrete_reason
#print axioms QCore.PinMismatchRowReason.two_pin_holds_on_one_row_list_both
#print axioms QCore.PinMismatchRowReason.an_unnamed_pin_hold_is_not_published
#print axioms QCore.PinMismatchRowReason.every_published_pin_hold_came_from_env
#print axioms QCore.PinMismatchRowReason.a_pending_row_stays_pending_and_names_every_pin_hold
#print axioms QCore.PinMismatchRowReason.compose_value
#print axioms QCore.PinMismatchRowReason.compose_append
#print axioms QCore.PinMismatchRowReason.composition_never_loses_a_pin_hold
#print axioms QCore.PinMismatchRowReason.a_merge_keeps_both_reports_pin_holds
