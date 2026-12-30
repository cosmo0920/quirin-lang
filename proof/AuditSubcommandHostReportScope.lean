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

import QCore.SubcommandHostReportScope
import QCore.Vectors.SubcommandHostReportScopeVectors

/-! Audit of `QCore.SubcommandHostReportScope`: `SUBCOMMAND-HOST-REPORT-SCOPE`. -/

#print axioms QCore.SubcommandHostReportScope.mismatch_always_fail_closed
#print axioms QCore.SubcommandHostReportScope.partial_unnamed_never_safe
#print axioms QCore.SubcommandHostReportScope.mismatched_aggregate_never_safe
#print axioms QCore.SubcommandHostReportScope.mismatched_host_row_never_safe
#print axioms QCore.SubcommandHostReportScope.safe_aggregate_requires_compatible_and_whole_or_named_partial
#print axioms QCore.SubcommandHostReportScope.whole_compatible_preserves_aggregate
#print axioms QCore.SubcommandHostReportScope.partial_named_preserves_and_names_scope
#print axioms QCore.SubcommandHostReportScope.scope_aggregate_monotonic
#print axioms QCore.SubcommandHostReportScope.scope_row_monotonic
#print axioms QCore.Vectors.SubcommandHostReportScopeVectors.classify_host_scope_vectors_hold
#print axioms QCore.Vectors.SubcommandHostReportScopeVectors.classify_host_scope_vectors_count
