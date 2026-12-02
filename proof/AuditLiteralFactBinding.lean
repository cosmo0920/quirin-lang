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

import QCore.LiteralFactBinding

/-! Audited companion to RUST-SIDE-CONTRACT-MIGRATION phase 3 (gateway rules 14e and 38c as amended). -/

#print axioms QCore.LiteralFactBinding.bindFrom_ok
#print axioms QCore.LiteralFactBinding.bindFrom_other
#print axioms QCore.LiteralFactBinding.bind_ok
#print axioms QCore.LiteralFactBinding.bind_empty
#print axioms QCore.LiteralFactBinding.another_value_refuses
#print axioms QCore.LiteralFactBinding.admitted_is_declared
#print axioms QCore.LiteralFactBinding.binding_vectors_hold
#print axioms QCore.LiteralFactBinding.the_vectors_are_counted
