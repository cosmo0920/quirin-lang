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

import QCore.LibcOutPointerAlias

/-! Audited companion to `W43-LIBC-OUT-POINTER-ALIAS`. -/

-- Verdict join helpers.
#print axioms QCore.LibcOutPointerAlias.joinVerdict_unknown_left
#print axioms QCore.LibcOutPointerAlias.joinVerdict_unknown_right
#print axioms QCore.LibcOutPointerAlias.joinVerdict_safe_safe
#print axioms QCore.LibcOutPointerAlias.joinVerdict_assoc

-- Monotonicity / fail-closed preservation.
#print axioms QCore.LibcOutPointerAlias.step_never_recovers_from_non_safe
#print axioms QCore.LibcOutPointerAlias.run_never_recovers_from_non_safe
#print axioms QCore.LibcOutPointerAlias.finalize_non_safe_of_verdict_non_safe

-- Negative fail-closed controls.
#print axioms QCore.LibcOutPointerAlias.uncontracted_call_never_safe
#print axioms QCore.LibcOutPointerAlias.uncontracted_strtol_with_endptr_stays_unknown
#print axioms QCore.LibcOutPointerAlias.outDerived_binds_non_owning_alias
#print axioms QCore.LibcOutPointerAlias.freeing_derived_out_alias_never_safe
#print axioms QCore.LibcOutPointerAlias.outDerived_then_free_end_stays_unknown
#print axioms QCore.LibcOutPointerAlias.uncontracted_out_on_live_ptr_before_free_stays_unknown
#print axioms QCore.LibcOutPointerAlias.outDerived_never_overwrites_tracked_live_slot
#print axioms QCore.LibcOutPointerAlias.outDerived_nonnull_refuses_null_slot
#print axioms QCore.LibcOutPointerAlias.use_derived_out_alias_after_base_free_stays_unknown

-- Positive controls.
#print axioms QCore.LibcOutPointerAlias.borrowed_null_endptr_then_free_certifies_safe
#print axioms QCore.LibcOutPointerAlias.outDerived_nullable_null_endptr_then_free_certifies_safe
#print axioms QCore.LibcOutPointerAlias.outDerived_endptr_safe_use_then_free_certifies_safe
#print axioms QCore.LibcOutPointerAlias.outDerived_endptr_no_free_then_free_buf_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.LibcOutPointerAlias.concrete_libc_out_pointer_alias_witness
