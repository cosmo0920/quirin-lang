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

import QCore.FloatRenderRoundtrip

-- Card W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF: shortest round-trip decimal rendering
-- for IEEE 754 binary formats, proved against `QCore.Ieee754.roundMag` / `round`.

#print axioms QCore.FloatRenderRoundtrip.roundMag_eq_some_iff
#print axioms QCore.FloatRenderRoundtrip.inInterval_dec_iff
#print axioms QCore.FloatRenderRoundtrip.hasCand_antitone
#print axioms QCore.FloatRenderRoundtrip.hasCand_lo
#print axioms QCore.FloatRenderRoundtrip.hasCand_hi
#print axioms QCore.FloatRenderRoundtrip.bestExp_spec
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_rounds_back
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_round_signed
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_pos
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_no_trailing_zero
#print axioms QCore.FloatRenderRoundtrip.no_shorter_dec_rounds_back
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_closest_and_tie_up
#print axioms QCore.FloatRenderRoundtrip.shortest_dec_unique
#print axioms QCore.FloatRenderRoundtrip.digitsOf_length
#print axioms QCore.FloatRenderRoundtrip.digitsOf_number
#print axioms QCore.FloatRenderRoundtrip.digitsOf_lt
#print axioms QCore.FloatRenderRoundtrip.decText_congr
#print axioms QCore.FloatRenderRoundtrip.shortestDec_examples
#print axioms QCore.FloatRenderRoundtrip.decText_examples
