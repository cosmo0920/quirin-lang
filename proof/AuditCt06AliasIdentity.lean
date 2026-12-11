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

import QCore.Ct06AliasIdentity

-- Card `CTP-4`: CT06 case-bound proof leg (route (b), sequential loan-window
-- binding). Named runner:
-- `compiler/tests/ct06_proof_leg.rs::ct06_artifact_is_the_lean_proved_alias_identity_shape`.

#print axioms QCore.Ct06AliasIdentity.mixCt06
#print axioms QCore.Ct06AliasIdentity.ct06_loan_digest
#print axioms QCore.Ct06AliasIdentity.ct06_alias_alone_blocks_release
#print axioms QCore.Ct06AliasIdentity.ct06_alias_copy_blocks_release
#print axioms QCore.Ct06AliasIdentity.ct06_original_view_alone_is_already_ended
#print axioms QCore.Ct06AliasIdentity.ct06_release_after_alias_last_read_is_admitted
#print axioms QCore.Ct06AliasIdentity.ct06_other_buffer_release_is_admitted
