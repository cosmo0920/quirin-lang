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

import QCore.ForgetMarkedUse

/-! Card **FORGET-MARK-BORROWED-USE**: a borrowed use of an identity rule
43's forget withdrew at an `ElementsReleased` clause refuses with an
`Unknown` reason (gateway rule 43 (4), amended).

Four directions are audited.

**Never `Safe`, never an accusation.** A forget-marked borrowed use makes
the function non-`Safe` whatever its other leaves; the base accepted it; the
refusal makes it `Unsafe` only when another leaf does.

**The mark.** The forget marks every may-published identity, the join keeps
a mark (a loop's back edge carries it), and the refusal is monotone in it.

**A fresh generation.** A generation shift leaves the current site unmarked
and moves the mark to the earlier generation; an unpublished identity is
never marked.

**The table.** `vectors`, one row per fixture shape.

The correspondence with the Rust is trust boundary 28's, pinned by
`crates/qcore-c-gateway/tests/unit/legacy_forget_marked_use.rs` and
`crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_marked_use.rs`. -/

-- Never `Safe`, never an accusation.
#print axioms QCore.ForgetMarkedUse.a_forget_marked_use_is_never_safe
#print axioms QCore.ForgetMarkedUse.the_base_accepted_the_use
#print axioms QCore.ForgetMarkedUse.the_refusal_never_accuses
#print axioms QCore.ForgetMarkedUse.fold_mem_rank

-- The mark.
#print axioms QCore.ForgetMarkedUse.the_forget_marks_every_may_published_identity
#print axioms QCore.ForgetMarkedUse.the_join_keeps_the_mark
#print axioms QCore.ForgetMarkedUse.the_refusal_is_monotone

-- A fresh generation.
#print axioms QCore.ForgetMarkedUse.a_fresh_generation_clears_the_mark
#print axioms QCore.ForgetMarkedUse.the_shift_moves_the_mark
#print axioms QCore.ForgetMarkedUse.an_unpublished_identity_is_unmarked

-- The table.
#print axioms QCore.ForgetMarkedUse.vectors_hold
