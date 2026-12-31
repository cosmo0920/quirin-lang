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

import QCore.SequentialEffectRow

/-! Audited companion to card W48-SEQUENTIAL-UNREAD-EFFECT-NAMES: the
sequential cleanup route validates every function's `effects { ... }` row
against the effects it models (`io`, `alloc`, `mut`, `unsafe`, `throws<E>`),
refusing any unknown/unmodeled or repeated effect name fail-closed at `Q020`. -/

#print axioms QCore.SequentialEffectRow.checkRow_admits_only_modeled
#print axioms QCore.SequentialEffectRow.checkRow_admits_nodup
#print axioms QCore.SequentialEffectRow.checkRow_iff
#print axioms QCore.SequentialEffectRow.unknown_effect_refused
#print axioms QCore.SequentialEffectRow.duplicate_effect_refused
#print axioms QCore.SequentialEffectRow.empty_row_admitted
#print axioms QCore.SequentialEffectRow.validateSequential_fail_closed
#print axioms QCore.SequentialEffectRow.validateSequential_refuses_invalid_row
#print axioms QCore.SequentialEffectRow.banana_banana_refused
#print axioms QCore.SequentialEffectRow.partial_eq_refused
#print axioms QCore.SequentialEffectRow.duplicate_io_refused
#print axioms QCore.SequentialEffectRow.modeled_row_admitted
