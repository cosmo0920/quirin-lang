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

import QCore.W48LibcurlTypecheckStubs

/-! Audited companion to card `W48-LIBCURL-TYPECHECK-STUBS`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.W48LibcurlTypecheckStubs.joinVerdict_unknown_never_safe
#print axioms QCore.W48LibcurlTypecheckStubs.joinVerdict_right_unknown_never_safe
#print axioms QCore.W48LibcurlTypecheckStubs.joinVerdict_unsafe_dominates_left
#print axioms QCore.W48LibcurlTypecheckStubs.joinVerdict_unsafe_dominates_right
#print axioms QCore.W48LibcurlTypecheckStubs.joinVerdict_safe_iff

-- W4 derivation and fail-closed warning stub semantics.
#print axioms QCore.W48LibcurlTypecheckStubs.curlWarning_empty_asm_derives_no_summary
#print axioms QCore.W48LibcurlTypecheckStubs.undeclared_stub_derives_no_summary
#print axioms QCore.W48LibcurlTypecheckStubs.other_inline_asm_derives_no_summary
#print axioms QCore.W48LibcurlTypecheckStubs.external_linkage_empty_body_derives_no_summary
#print axioms QCore.W48LibcurlTypecheckStubs.uncontracted_curlWarning_stub_stays_unknown
#print axioms QCore.W48LibcurlTypecheckStubs.uncontracted_undeclared_stub_stays_unknown

-- `typecheck-gcc.h` macro wrapper vs. direct call and custody leak preservation.
#print axioms QCore.W48LibcurlTypecheckStubs.typecheck_wrapper_admitted_pos_stays_unknown
#print axioms QCore.W48LibcurlTypecheckStubs.typecheck_wrapper_unadmitted_pos_stays_unknown
#print axioms QCore.W48LibcurlTypecheckStubs.typecheck_wrapper_caller_never_safe
#print axioms QCore.W48LibcurlTypecheckStubs.direct_contracted_call_certifies_safe
#print axioms QCore.W48LibcurlTypecheckStubs.direct_uncontracted_call_stays_unknown
#print axioms QCore.W48LibcurlTypecheckStubs.custody_leak_preserved
#print axioms QCore.W48LibcurlTypecheckStubs.safe_implies_direct_contracted_and_custody_ok
