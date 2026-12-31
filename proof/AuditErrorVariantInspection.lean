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

import QCore.ErrorVariantInspection
#print axioms QCore.ErrorVariantInspection.errorTag_roundtrip
#print axioms QCore.ErrorVariantInspection.errorTag_injective
#print axioms QCore.ErrorVariantInspection.evalMatchError_overflow
#print axioms QCore.ErrorVariantInspection.evalMatchError_divisionByZero
#print axioms QCore.ErrorVariantInspection.evalMatchError_outOfRange
#print axioms QCore.ErrorVariantInspection.c_dispatch_agrees_with_eval
#print axioms QCore.ErrorVariantInspection.c_dispatch_invalid_tag_fails_closed
#print axioms QCore.ErrorVariantInspection.checkErrorArms_unknown_refuses
#print axioms QCore.ErrorVariantInspection.checkErrorArms_nonexhaustive_refuses
#print axioms QCore.ErrorVariantInspection.checkErrorArms_length_must_be_three
#print axioms QCore.ErrorVariantInspection.checkErrorArms_duplicate_refuses
#print axioms QCore.ErrorVariantInspection.checkErrorArms_all_permutations_agree
