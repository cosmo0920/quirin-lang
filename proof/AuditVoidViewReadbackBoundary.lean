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

import QCore.VoidViewReadbackBoundary

/-! Audited Lean companion to card **CG12-READBACK-NO-STORE-BASE** (gateway rule 11j,
`crates/qcore-c-gateway/src/void_view.rs`, `legacy_void_view.rs`, `legacy_c.rs`,
`legacy_transfer.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

-- Non-admitted and escaped owners stay target-free borrowed aliases.
#print axioms QCore.VoidViewReadbackBoundary.formal_owner_stays_borrowed_target_free
#print axioms QCore.VoidViewReadbackBoundary.caller_object_owner_stays_borrowed_target_free
#print axioms QCore.VoidViewReadbackBoundary.array_element_owner_stays_borrowed_target_free
#print axioms QCore.VoidViewReadbackBoundary.escaped_owner_stays_borrowed_target_free
#print axioms QCore.VoidViewReadbackBoundary.non_admitted_owner_never_fabricates_identity
#print axioms QCore.VoidViewReadbackBoundary.escaped_owner_never_fabricates_identity

-- Intervening uncontracted calls invalidate readback.
#print axioms QCore.VoidViewReadbackBoundary.intervening_callee_poison_stays_borrowed_target_free
#print axioms QCore.VoidViewReadbackBoundary.intervening_callee_never_fabricates_identity

-- Releasing a target-free borrowed alias refuses fail-closed.
#print axioms QCore.VoidViewReadbackBoundary.release_of_borrowed_target_free_refuses_fail_closed
#print axioms QCore.VoidViewReadbackBoundary.release_after_non_admitted_readback_refuses_fail_closed
#print axioms QCore.VoidViewReadbackBoundary.release_after_escaped_owner_readback_refuses_fail_closed
#print axioms QCore.VoidViewReadbackBoundary.release_after_intervening_callee_refuses_fail_closed

-- Positive controls: read-only borrow and sound admitted readback.
#print axioms QCore.VoidViewReadbackBoundary.borrow_of_formal_readback_is_safe
#print axioms QCore.VoidViewReadbackBoundary.admitted_store_base_recovers_stored_identity
#print axioms QCore.VoidViewReadbackBoundary.admitted_store_base_readback_sound

-- Non-vacuity concrete witnesses.
#print axioms QCore.VoidViewReadbackBoundary.witness_formal_owner_release_unknown
#print axioms QCore.VoidViewReadbackBoundary.witness_formal_owner_borrow_safe
#print axioms QCore.VoidViewReadbackBoundary.witness_array_element_release_unknown
#print axioms QCore.VoidViewReadbackBoundary.witness_escaped_owner_release_unknown
#print axioms QCore.VoidViewReadbackBoundary.witness_intervening_poison_release_unknown
#print axioms QCore.VoidViewReadbackBoundary.witness_admitted_store_base_recovers_and_releases_safe
