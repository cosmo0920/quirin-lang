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

import QCore.ForgetPublishedJoin

/-! Card **FORGET-PUBLISHED-STALE-MARK**: rule 43's forget at an
`ElementsReleased` clause marks every may-published identity, so it is
monotone and the settled state does not read the schedule; rule 84's replay
cuts every path that may-published the identity (gateway rule 43 (4),
amended).

Four directions are audited.

**Monotone.** The new forget is monotone; the base forget was not.

**Schedule independence.** The work list's accumulated drain output is the
forget of the join in either order; the base read the order.

**Sound and only stronger.** Every may-published identity is marked, every
base mark is kept, a single path is unchanged, and the invariant holds.

**The replay cut and the table.** Over the paths the cut keeps the forget
adds no mark; the cut only removes paths; the `JOINED` open arm is unmarked
in both orders; `vectors`.

The correspondence with the Rust is trust boundary 28's, pinned by
`crates/qcore-c-gateway/tests/unit/legacy_forget_published.rs` and
`crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_published.rs`. -/

-- Monotone.
#print axioms QCore.ForgetPublishedJoin.forget_is_monotone
#print axioms QCore.ForgetPublishedJoin.the_base_forget_is_not_monotone

-- Schedule independence.
#print axioms QCore.ForgetPublishedJoin.settle_is_the_forget_of_the_join
#print axioms QCore.ForgetPublishedJoin.settle_is_order_independent
#print axioms QCore.ForgetPublishedJoin.the_base_read_the_schedule

-- Sound and only stronger.
#print axioms QCore.ForgetPublishedJoin.every_may_published_identity_is_marked
#print axioms QCore.ForgetPublishedJoin.the_base_marks_are_kept
#print axioms QCore.ForgetPublishedJoin.a_single_path_is_unchanged
#print axioms QCore.ForgetPublishedJoin.inv_path
#print axioms QCore.ForgetPublishedJoin.inv_join
#print axioms QCore.ForgetPublishedJoin.inv_forget

-- The replay cut and the table.
#print axioms QCore.ForgetPublishedJoin.the_cut_replay_adds_no_mark
#print axioms QCore.ForgetPublishedJoin.the_cut_only_removes_paths
#print axioms QCore.ForgetPublishedJoin.joined_open_arm_is_unmarked_in_both_orders
#print axioms QCore.ForgetPublishedJoin.vectors_hold
