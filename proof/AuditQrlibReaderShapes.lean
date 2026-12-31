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

import QCore.QrlibReaderShapes

-- Card `W48-QRLIB-READER-SHAPES`: artifact shapes refused or bounded by the
-- `.qrlib` symbol readers (specification §L14.8, limitation 9).

-- No refused shape is ever silently accepted or yields a partial symbol set.
#print axioms QCore.QrlibReaderShapes.refused_shape_never_admitted
#print axioms QCore.QrlibReaderShapes.refused_outcome_yields_no_symbols

-- Distinct refusal reasons for every refused shape and strict admission
-- criteria for `PT_DYNAMIC`-only ELF and bounded `ld` scripts.
#print axioms QCore.QrlibReaderShapes.elf_no_sections_admitted_iff_valid
#print axioms QCore.QrlibReaderShapes.ld_script_admitted_iff_acyclic_and_bounded
#print axioms QCore.QrlibReaderShapes.distinct_refusal_per_shape

-- Bounded nested `ld` script traversal terminates and refuses cycles/over-depth.
#print axioms QCore.QrlibReaderShapes.followScript_refuses_cycle
#print axioms QCore.QrlibReaderShapes.followScript_refuses_depth_exceeded
#print axioms QCore.QrlibReaderShapes.followScript_admits_leaf

-- Non-vacuity witnesses: 4-deep succeeds, 5-deep refuses depth, cycle refuses.
#print axioms QCore.QrlibReaderShapes.four_deep_script_succeeds
#print axioms QCore.QrlibReaderShapes.five_deep_script_refuses_depth
#print axioms QCore.QrlibReaderShapes.cyclic_script_refuses_cycle
