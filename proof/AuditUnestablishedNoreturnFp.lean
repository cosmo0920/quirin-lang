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

import QCore.UnestablishedNoreturnFp

/-! Audited companion to FP-PLUG-UNESTABLISHED-NORETURN-DOWNGRADE (C-19). -/
#print axioms QCore.UnestablishedNoreturnFp.postVerdict_never_safe
#print axioms QCore.UnestablishedNoreturnFp.postVerdict_never_pending
#print axioms QCore.UnestablishedNoreturnFp.leak_never_downgraded
#print axioms QCore.UnestablishedNoreturnFp.doubleRelease_after_noreturn_downgrades
#print axioms QCore.UnestablishedNoreturnFp.useAfterRelease_after_noreturn_downgrades
#print axioms QCore.UnestablishedNoreturnFp.releaseAfterEscape_after_noreturn_downgrades
#print axioms QCore.UnestablishedNoreturnFp.no_noreturn_preserves_target_unsafe
#print axioms QCore.UnestablishedNoreturnFp.preceding_or_equal_line_stays_unsafe
#print axioms QCore.UnestablishedNoreturnFp.zero_noreturn_line_never_triggers
#print axioms QCore.UnestablishedNoreturnFp.unsupported_leaves_preserved
#print axioms QCore.UnestablishedNoreturnFp.applyNoreturnDowngrade_never_promotes_unknown_to_safe
#print axioms QCore.UnestablishedNoreturnFp.applyNoreturnDowngrade_never_promotes_unsafe_to_safe
#print axioms QCore.UnestablishedNoreturnFp.applyNoreturnDowngrade_never_promotes_unsafe_to_pending
#print axioms QCore.UnestablishedNoreturnFp.applyNoreturnDowngrade_preserves_safe
#print axioms QCore.UnestablishedNoreturnFp.applyNoreturnDowngrade_preserves_pending
