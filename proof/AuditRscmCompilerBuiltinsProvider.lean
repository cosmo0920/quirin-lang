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

import QCore.RscmCompilerBuiltinsProvider

/-! Audited Lean companion to card `RSCM-COMPILER-BUILTINS-PROVIDER`.

Proves fail-closed refusal for unmodeled/non-provider compiler builtins
(`__builtin_alloca`, `__builtin_unreachable`, `__builtin_trap`,
`__builtin_return_address`, `__builtin_object_size`) versus explicitly modeled
pure builtins (`__builtin_expect` with a literal hint, `__builtin_bswap32`).
-/

-- Verdict lattice helpers.
#print axioms QCore.RscmCompilerBuiltinsProvider.joinStatus_safe_left
#print axioms QCore.RscmCompilerBuiltinsProvider.joinStatus_safe_right
#print axioms QCore.RscmCompilerBuiltinsProvider.joinStatus_unknown_never_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.joinStatus_non_safe_with_trailing_safe

-- Fail-closed boundary theorems (negative controls).
#print axioms QCore.RscmCompilerBuiltinsProvider.no_provider_builtin_is_unknown
#print axioms QCore.RscmCompilerBuiltinsProvider.refused_binding_builtin_is_unknown
#print axioms QCore.RscmCompilerBuiltinsProvider.unmodeled_builtin_never_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.alloca_passed_to_free_never_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.uncontracted_unreachable_with_live_resource_never_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.non_literal_expect_hint_never_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.frame_ptr_to_heap_free_never_safe

-- Positive controls and full characterization.
#print axioms QCore.RscmCompilerBuiltinsProvider.modeled_expect_balanced_certifies_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.modeled_bswap32_balanced_certifies_safe
#print axioms QCore.RscmCompilerBuiltinsProvider.modeled_pure_builtin_preserves_leak_as_unsafe
#print axioms QCore.RscmCompilerBuiltinsProvider.safe_iff_modeled_pure_and_balanced

-- Tie-in to ValueIdentityBinding and AtomicSourceRoute.
#print axioms QCore.RscmCompilerBuiltinsProvider.empty_value_identity_binding_refuses
#print axioms QCore.RscmCompilerBuiltinsProvider.legacy_sync_atomic_is_refused_class

-- Concrete conformance witness.
#print axioms QCore.RscmCompilerBuiltinsProvider.concrete_rscm_compiler_builtins_provider_witness
