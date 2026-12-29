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

import QCore.ComposableSyntax

#print axioms QCore.ComposableSyntax.join_comm
#print axioms QCore.ComposableSyntax.join_assoc
#print axioms QCore.ComposableSyntax.join_idem
#print axioms QCore.ComposableSyntax.join_safe_left
#print axioms QCore.ComposableSyntax.join_unsafe_absorbing
#print axioms QCore.ComposableSyntax.join_unknown_never_safe
#print axioms QCore.ComposableSyntax.composeAll_nil
#print axioms QCore.ComposableSyntax.composeAll_cons
#print axioms QCore.ComposableSyntax.composeAll_unknown_never_safe
#print axioms QCore.ComposableSyntax.composeAll_unsafe_propagates
#print axioms QCore.ComposableSyntax.guarded_undecided_never_safe
#print axioms QCore.ComposableSyntax.depth_exceeded_never_safe
#print axioms QCore.ComposableSyntax.non_type_single_paren_is_always_value_group
#print axioms QCore.ComposableSyntax.uncontracted_cycle_never_safe
#print axioms QCore.ComposableSyntax.contracted_cycle_preserves_local_unsafe
#print axioms QCore.ComposableSyntax.unbalanced_delimiters_never_safe
#print axioms QCore.ComposableSyntax.depth_exceeded_delimiters_never_safe
#print axioms QCore.ComposableSyntax.pipeline_preserves_delimiter_refusal
