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

import QCore.Ct11SharedAliasWrite

-- Card `CTP-4`: CT11 case-bound proof leg (route (b), sequential whole-extent
-- shared-alias exclusion binding). Named runner:
-- `compiler/tests/ct11_proof_leg.rs::ct11_artifact_is_the_lean_proved_shared_alias_write_shape`.

#print axioms QCore.Ct11SharedAliasWrite.mixCt11
#print axioms QCore.Ct11SharedAliasWrite.ct11_alias_write_digest
#print axioms QCore.Ct11SharedAliasWrite.ct11_write_while_shared_alias_lives_is_refused
#print axioms QCore.Ct11SharedAliasWrite.ct11_agrees_with_shipped_whole_extent_rule
#print axioms QCore.Ct11SharedAliasWrite.ct11_write_before_alias_is_admitted
#print axioms QCore.Ct11SharedAliasWrite.ct11_write_after_alias_is_admitted
#print axioms QCore.Ct11SharedAliasWrite.ct11_write_other_buffer_is_admitted
