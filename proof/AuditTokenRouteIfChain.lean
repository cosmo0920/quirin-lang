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

import QCore.TokenRouteIfChain

/-! Audited companion to FQ-55 (rule 13za): the token route reads an `if` / `else if` chain in a loop that builds the recursion's tree and pushes its nodes in the recursion's order, and refuses by name, never as `Safe`, a chain beyond its bound. -/

#print axioms QCore.TokenRouteIfChain.wrap_append
#print axioms QCore.TokenRouteIfChain.loop_step
#print axioms QCore.TokenRouteIfChain.the_loop_builds_the_recursive_tree
#print axioms QCore.TokenRouteIfChain.the_loop_pushes_the_recursive_order
#print axioms QCore.TokenRouteIfChain.within_the_bound_the_chain_is_read
#print axioms QCore.TokenRouteIfChain.beyond_the_bound_the_chain_is_refused
#print axioms QCore.TokenRouteIfChain.a_refused_chain_is_never_safe
#print axioms QCore.TokenRouteIfChain.the_bound_keeps_every_recursive_release_reading
