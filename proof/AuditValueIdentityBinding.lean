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

import QCore.ValueIdentityBinding

/-! Audited companion to RSCM-VALUE-IDENTITY-BUILTINS. -/

#print axioms QCore.ValueIdentityBinding.bindFrom_ok
#print axioms QCore.ValueIdentityBinding.bindFrom_range
#print axioms QCore.ValueIdentityBinding.bind_ok
#print axioms QCore.ValueIdentityBinding.bind_empty
#print axioms QCore.ValueIdentityBinding.out_of_range_refuses
#print axioms QCore.ValueIdentityBinding.resultArg_is_declared
#print axioms QCore.ValueIdentityBinding.twoArgFirstResult_is_declared
#print axioms QCore.ValueIdentityBinding.refused_admits_nothing
#print axioms QCore.ValueIdentityBinding.binding_vectors_hold
#print axioms QCore.ValueIdentityBinding.the_vectors_are_counted
