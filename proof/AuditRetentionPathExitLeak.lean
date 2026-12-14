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

import QCore.RetentionPathExitLeak

/-! Card **CB-4-VTABLE-EXIT-RELEASE** (gateway rule 12t, amended in place): a
tracked identity a path holder retains at an exit (an inline setter's store
into the caller's context, rule 70) is refused there, not accused of a leak.

A withheld leak always stands beside the record's refusal, so the exit is
never `Safe`; withholding moves only `Unsafe` to `Unknown`; every identity a
path holder does not retain (or holds only through a frame or tracked holder,
or as an interior) keeps its leak. The Rust boundary is pinned by
`retained_by.rs`'s `EXIT_LEAK_VECTORS` and
`crates/qcore-c-gateway/tests/retention_path_exit_leak.rs`. -/

#print axioms QCore.RetentionPathExitLeak.withholdsRec_outlives
#print axioms QCore.RetentionPathExitLeak.a_withheld_leak_is_refused
#print axioms QCore.RetentionPathExitLeak.withholding_never_yields_safe
#print axioms QCore.RetentionPathExitLeak.withholding_only_lowers_unsafe_to_unknown
#print axioms QCore.RetentionPathExitLeak.an_unheld_live_identity_still_leaks
#print axioms QCore.RetentionPathExitLeak.a_frame_holder_keeps_the_leak
#print axioms QCore.RetentionPathExitLeak.a_tracked_holder_keeps_the_leak
#print axioms QCore.RetentionPathExitLeak.an_interior_record_keeps_the_leak
#print axioms QCore.RetentionPathExitLeak.the_setter_shape_is_unknown
#print axioms QCore.RetentionPathExitLeak.exit_leak_vectors_hold
