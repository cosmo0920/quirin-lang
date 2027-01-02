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

import QCore.QrClosureValuesBoundary

/-! Audited Lean companion to card `W48-QR-CLOSURE-VALUES`.

Proves fail-closed refusal of `.qr` closures in value positions (`let` binding,
named-worker call argument, ordinary function call argument, `return` value,
direct invocation, and parenthesized `spawn` target) and admission of direct
`spawn SCOPE` target closures delegated to `QCore.Closures`.
-/

#print axioms QCore.QrClosureValuesBoundary.isClosureHead_iff_spawnTarget
#print axioms QCore.QrClosureValuesBoundary.admit_iff_spawnTarget
#print axioms QCore.QrClosureValuesBoundary.isValuePosition_iff_not_closureHead
#print axioms QCore.QrClosureValuesBoundary.value_position_always_refused
#print axioms QCore.QrClosureValuesBoundary.let_binding_refused_Q038
#print axioms QCore.QrClosureValuesBoundary.worker_call_arg_refused_Q000
#print axioms QCore.QrClosureValuesBoundary.function_call_arg_refused_Q038
#print axioms QCore.QrClosureValuesBoundary.return_value_refused_Q038
#print axioms QCore.QrClosureValuesBoundary.direct_call_refused_Q038
#print axioms QCore.QrClosureValuesBoundary.parenthesized_spawn_target_refused_Q000
#print axioms QCore.QrClosureValuesBoundary.non_spawn_never_lowered
#print axioms QCore.QrClosureValuesBoundary.spawn_target_delegates_to_transfer_judgment
#print axioms QCore.QrClosureValuesBoundary.spawn_target_copy_scalar_admitted
#print axioms QCore.QrClosureValuesBoundary.spawn_target_move_owned_buffer_admitted
#print axioms QCore.QrClosureValuesBoundary.spawn_target_empty_captures_admitted
#print axioms QCore.QrClosureValuesBoundary.spawn_vs_value_contrast
