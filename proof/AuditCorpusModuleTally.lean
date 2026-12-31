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

import QCore.CorpusModuleTally

-- Card `D02-BUCKETS-STALE` (sole remaining residual `D02-B00-LEDGER-SNAPSHOT`):
-- live per-directory contract-module tally and provider lockfile clause-pin
-- coverage check (`scripts/contract_corpus.py`,
-- `docs/reports/remaining-d02/build_matrix.py`).

-- Live per-directory counts sum strictly to `contract_modules` and always pass
-- the fail-closed sum validator.
#print axioms QCore.CorpusModuleTally.dirSum_bump
#print axioms QCore.CorpusModuleTally.tallyDirs_sum_eq_length
#print axioms QCore.CorpusModuleTally.live_tally_always_passes_check
#print axioms QCore.CorpusModuleTally.adding_module_increments_dirSum

-- Any stale per-directory snapshot (including B00's frozen 59-module ledger
-- against a larger live corpus) is refused fail-closed.
#print axioms QCore.CorpusModuleTally.stale_snapshot_refused
#print axioms QCore.CorpusModuleTally.strictly_smaller_snapshot_refused

-- Provider lockfile clause-pin coverage must equal the live module count.
#print axioms QCore.CorpusModuleTally.stale_lock_coverage_refused
#print axioms QCore.CorpusModuleTally.live_lock_coverage_accepted
#print axioms QCore.CorpusModuleTally.filesWithExtern_le_length

-- Non-vacuous concrete witnesses for B00's frozen 59-module snapshot vs live.
#print axioms QCore.CorpusModuleTally.b00_frozen_sum_is_59
#print axioms QCore.CorpusModuleTally.b00_frozen_refused_against_247
#print axioms QCore.CorpusModuleTally.b00_frozen_refused_against_621
#print axioms QCore.CorpusModuleTally.live_621_passes_check
