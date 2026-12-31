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

import QCore.ExactReturnWitnessPrecision

/-! Card **W48-EXACT-RETURN-WITNESS-PRECISION**: audited Lean specification
and proofs for lazy unresolved nonnullable-derived witness transport
(`crates/qcore-c-gateway/src/null_deref/witness.rs`).

Audited directions:
1. Ignored derived calls preserve the base pointer's NULL witness feasibility
   and precision (allocation-failure, known-NULL, and non-null bases).
2. Used/bound derived results over unresolved bases (and interior derived
   results over NULL bases) fail closed as unresolved on dereference, nullness
   test, pointer comparison, and chained derived calls — never producing
   `"infeasible"` or false `Safe`.
3. Concrete witnesses for both the ignored-`memcpy` allocation-failure
   precision case and the used-`identity` external-base negative control.

What this is not: a proof of Clang AST extraction or the Rust interpreter loop
(trust boundary 28's correspondence premise). -/

-- Ignored derived calls preserve base witness precision.
#print axioms QCore.ExactReturnWitnessPrecision.ignored_derived_preserves_base_ptr
#print axioms QCore.ExactReturnWitnessPrecision.ignored_derived_preserves_allocation_witness
#print axioms QCore.ExactReturnWitnessPrecision.ignored_derived_preserves_known_null_witness
#print axioms QCore.ExactReturnWitnessPrecision.ignored_derived_preserves_nonnull_base

-- Used derived results over unresolved bases stay fail-closed (never infeasible).
#print axioms QCore.ExactReturnWitnessPrecision.unresolved_base_yields_unresolved_derived
#print axioms QCore.ExactReturnWitnessPrecision.used_unresolved_base_never_infeasible
#print axioms QCore.ExactReturnWitnessPrecision.used_interior_null_base_never_infeasible
#print axioms QCore.ExactReturnWitnessPrecision.used_exact_null_base_preserves_null_witness
#print axioms QCore.ExactReturnWitnessPrecision.used_nonnull_base_preserves_nonnull
#print axioms QCore.ExactReturnWitnessPrecision.used_unresolved_derived_test_cuts
#print axioms QCore.ExactReturnWitnessPrecision.used_unresolved_derived_compare_left_cuts
#print axioms QCore.ExactReturnWitnessPrecision.used_unresolved_derived_compare_right_cuts
#print axioms QCore.ExactReturnWitnessPrecision.chained_derived_preserves_unresolved

-- Concrete witnesses.
#print axioms QCore.ExactReturnWitnessPrecision.concrete_ignored_memcpy_allocation_witness
#print axioms QCore.ExactReturnWitnessPrecision.concrete_used_external_exact_alias_negative_control
