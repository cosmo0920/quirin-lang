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

import QCore.LinkStandingNoProtoZeroParams

/-! Audited parity for card `LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS`. -/

#print axioms QCore.LinkStandingNoProtoZeroParams.callerUseAdmissible_iff
#print axioms QCore.LinkStandingNoProtoZeroParams.callerUsesAdmissible_iff
#print axioms QCore.LinkStandingNoProtoZeroParams.proto_agrees_iff
#print axioms QCore.LinkStandingNoProtoZeroParams.noProto_zero_param_agrees_iff
#print axioms QCore.LinkStandingNoProtoZeroParams.noProto_zero_param_sound
#print axioms QCore.LinkStandingNoProtoZeroParams.proto_noProto_mismatch_refuses_left
#print axioms QCore.LinkStandingNoProtoZeroParams.proto_noProto_mismatch_refuses_right
#print axioms QCore.LinkStandingNoProtoZeroParams.home_missing_definition_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.home_nonzero_params_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.caller_nonzero_arg_call_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.caller_address_taken_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.return_type_mismatch_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.attributes_mismatch_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.unavailable_caller_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.unavailable_home_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.record_layout_mismatch_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.ambiguous_record_layout_refuses
#print axioms QCore.LinkStandingNoProtoZeroParams.refusal_blocks_rule40_standing
