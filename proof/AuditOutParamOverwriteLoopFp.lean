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

import QCore.OutParamOverwriteLoopFp

/-! Audited companion to `FP-PLUG-OUT-PARAM-OVERWRITE-AND-LOOP-TURNOVER`:
verifies that downgrading unvalidated `DoubleRelease`/`UseAfterRelease` after an
overwritten uncontracted out-parameter store (C-08, C-10) and loop-back-edge `Leak` beside a
release-site `UnknownAlias` (C-09) maps `Unsafe -> Unknown` only (never `Safe`
or `Pending`), while preserving `Leak` (TP D-4), `ReleaseAfterEscape` (TP D-7),
genuine `DoubleRelease` without an uncontracted store, non-loop leaks without a
prior release alias, and closing-brace leaks as `Unsafe`. -/

#print axioms QCore.OutParamOverwriteLoopFp.outParamViolationPostVerdict_never_safe
#print axioms QCore.OutParamOverwriteLoopFp.outParamViolationPostVerdict_never_pending
#print axioms QCore.OutParamOverwriteLoopFp.doubleRelease_after_overwritten_store_downgrades_to_unknown
#print axioms QCore.OutParamOverwriteLoopFp.useAfterRelease_after_overwritten_store_downgrades_to_unknown
#print axioms QCore.OutParamOverwriteLoopFp.leak_after_uncontracted_store_stays_unsafe
#print axioms QCore.OutParamOverwriteLoopFp.releaseAfterEscape_after_uncontracted_store_stays_unsafe
#print axioms QCore.OutParamOverwriteLoopFp.genuine_violation_without_store_stays_unsafe
#print axioms QCore.OutParamOverwriteLoopFp.a_single_store_hides_no_violation
#print axioms QCore.OutParamOverwriteLoopFp.loopLeakPostVerdict_never_safe
#print axioms QCore.OutParamOverwriteLoopFp.loopLeakPostVerdict_never_pending
#print axioms QCore.OutParamOverwriteLoopFp.loop_back_edge_leak_with_release_alias_downgrades_to_unknown
#print axioms QCore.OutParamOverwriteLoopFp.non_loop_leak_without_prior_release_alias_stays_unsafe
#print axioms QCore.OutParamOverwriteLoopFp.loop_back_edge_leak_without_release_alias_stays_unsafe
#print axioms QCore.OutParamOverwriteLoopFp.closing_brace_loop_leak_stays_unsafe
