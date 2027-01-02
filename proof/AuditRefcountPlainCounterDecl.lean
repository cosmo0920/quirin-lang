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

import QCore.RefcountPlainCounterDecl

/-! Audited companion to REFCOUNT-PLAIN-COUNTER-DECLARATION (§C04.17, rules 13b/13c). -/

-- Structural separation theorems.
#print axioms QCore.RefcountPlainCounterDecl.uncontracted_counter_sets_refused
#print axioms QCore.RefcountPlainCounterDecl.uncontracted_counter_never_safe
#print axioms QCore.RefcountPlainCounterDecl.borrowed_counter_preserves_families
#print axioms QCore.RefcountPlainCounterDecl.borrowed_counter_cannot_discharge_owing

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountPlainCounterDecl.uncontracted_primitive_refused
#print axioms QCore.RefcountPlainCounterDecl.uncontracted_beside_balanced_ref_refused
#print axioms QCore.RefcountPlainCounterDecl.plain_counter_cannot_discharge_keep
#print axioms QCore.RefcountPlainCounterDecl.plain_counter_cannot_discharge_acquire
#print axioms QCore.RefcountPlainCounterDecl.plain_counter_after_final_drop_refused

-- Positive control theorems.
#print axioms QCore.RefcountPlainCounterDecl.contracted_plain_counter_standalone_safe
#print axioms QCore.RefcountPlainCounterDecl.contracted_plain_counter_beside_keep_drop_safe
#print axioms QCore.RefcountPlainCounterDecl.contracted_plain_counter_beside_acquire_drop_safe

-- Master fail-closed soundness.
#print axioms QCore.RefcountPlainCounterDecl.soundness_fail_closed
#print axioms QCore.RefcountPlainCounterDecl.uncontracted_atomic_never_safe
#print axioms QCore.RefcountPlainCounterDecl.unbalanced_refcount_never_safe
#print axioms QCore.RefcountPlainCounterDecl.use_after_drop_never_safe
