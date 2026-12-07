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

import QCore.ViewRefinement

#print axioms QCore.ViewRefinement.refines_refl
#print axioms QCore.ViewRefinement.refines_trans
#print axioms QCore.ViewRefinement.refinesAt_trans
#print axioms QCore.ViewRefinement.refinesAt_preorder
#print axioms QCore.ViewRefinement.refines_sound
#print axioms QCore.ViewRefinement.equal_categories_refine
#print axioms QCore.ViewRefinement.const_borrow_refines_mut_ptr
#print axioms QCore.ViewRefinement.mut_borrow_does_not_refine_const_ptr
#print axioms QCore.ViewRefinement.const_borrow_does_not_refine_mut_ptr_at_result
#print axioms QCore.ViewRefinement.borrow_const_reading
#print axioms QCore.ViewRefinement.borrow_const_implies_ptr_mut
#print axioms QCore.ViewRefinement.prelude_lawful
#print axioms QCore.ViewRefinement.derives_sound
#print axioms QCore.ViewRefinement.accepts_sound
#print axioms QCore.ViewRefinement.not_enabled_is_exact
#print axioms QCore.ViewRefinement.enabling_monotone
#print axioms QCore.ViewRefinement.enabling_flag_monotone
#print axioms QCore.ViewRefinement.derivations_are_propositional
#print axioms QCore.ViewRefinement.chain_trans
#print axioms QCore.ViewRefinement.chain_preorder
#print axioms QCore.ViewRefinement.chain_sound
#print axioms QCore.ViewRefinement.accepts_in_chain
#print axioms QCore.ViewRefinement.lookup_is_incomplete
#print axioms QCore.ViewRefinement.signature_sound
#print axioms QCore.ViewRefinement.overwritable_relation_item_refused
#print axioms QCore.ViewRefinement.sealed_relation_item_admitted
#print axioms QCore.ViewRefinement.unwitnessed_impl_refused
#print axioms QCore.ViewRefinement.cio_chunk_is_locked_view_accepted
#print axioms QCore.ViewRefinement.cio_chunk_is_locked_refused_without_enabling
