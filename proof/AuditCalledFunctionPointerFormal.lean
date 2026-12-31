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


import QCore.CalledFunctionPointerFormal
import QCore.Vectors.CalledFunctionPointerFormalVectors

/-! Audited companion to CG10-CALLED-FUNCTION-POINTER-FORMALS. -/

#print axioms QCore.Vectors.CalledFunctionPointerFormalVectors.decide_vectors_hold
#print axioms QCore.CalledFunctionPointerFormal.summary_withheld_for_called_fp_formal
#print axioms QCore.CalledFunctionPointerFormal.admit_iff
#print axioms QCore.CalledFunctionPointerFormal.volatile_refuses
#print axioms QCore.CalledFunctionPointerFormal.rebound_refuses
#print axioms QCore.CalledFunctionPointerFormal.unmodeled_arg_refuses
#print axioms QCore.CalledFunctionPointerFormal.unguarded_null_refuses
#print axioms QCore.CalledFunctionPointerFormal.tracked_arg_refuses
#print axioms QCore.CalledFunctionPointerFormal.tracked_dest_refuses
#print axioms QCore.CalledFunctionPointerFormal.partial_guard_refuses
#print axioms QCore.CalledFunctionPointerFormal.admitted_callback_preserves_live_sites
#print axioms QCore.CalledFunctionPointerFormal.local_leak_still_detected
