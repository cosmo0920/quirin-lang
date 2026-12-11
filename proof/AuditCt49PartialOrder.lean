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

import QCore.Ct49PartialOrder

-- Card `CTP-2`: CT49 partial-order proof leg (`qcore.obs-reordering.v1`),
-- bound on route (b) from `compiler/tests/fixtures/ct/CT49/case.qr`'s declared
-- `AdmittedReordering` stderr stream to `QCore.ObsReordering`.

#print axioms QCore.Ct49PartialOrder.ct49_stream_digest
#print axioms QCore.Ct49PartialOrder.ct49_window_sizes
#print axioms QCore.Ct49PartialOrder.ct49_interleaved_is_admitted
#print axioms QCore.Ct49PartialOrder.ct49_interleaved_differs_from_reference
#print axioms QCore.Ct49PartialOrder.ct49_is_not_strict
#print axioms QCore.Ct49PartialOrder.ct49_reversed_worker_is_refused
#print axioms QCore.Ct49PartialOrder.ct49_barrier_crossing_is_refused
#print axioms QCore.Ct49PartialOrder.ct49_preserves_every_emitter_order
#print axioms QCore.Ct49PartialOrder.ct49_preserves_both_barriers
#print axioms QCore.Ct49PartialOrder.ct49_parent_only_control_is_strict
#print axioms QCore.Ct49PartialOrder.ct49_parent_only_control_is_byte_equality
