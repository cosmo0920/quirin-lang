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

import QCore.QrlibLongSpelling

-- Card `W48-QRLIB-LONG-SPELLING`: LP64 vs LLP64/ILP32 width projection
-- soundness, fail-closed refusal without a recognized recorded target,
-- universal C11 compatibility of `c_long` with `long`, incompatibility of
-- fixed-width `int64_t` with `long` on macOS/Windows, and range separation.

#print axioms QCore.QrlibLongSpelling.lp64_long_bits
#print axioms QCore.QrlibLongSpelling.llp64_long_bits
#print axioms QCore.QrlibLongSpelling.ilp32_long_bits
#print axioms QCore.QrlibLongSpelling.no_target_refuses_c_long
#print axioms QCore.QrlibLongSpelling.unrecognized_target_refuses_c_long
#print axioms QCore.QrlibLongSpelling.c_long_matches_long_everywhere
#print axioms QCore.QrlibLongSpelling.int64_incompatible_with_long_on_macos_and_windows
#print axioms QCore.QrlibLongSpelling.c_long_distinct_from_long_long
#print axioms QCore.QrlibLongSpelling.lp64_vs_llp64_range_separation
