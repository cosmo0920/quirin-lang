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

import QCore.VerificationOracle

#print axioms QCore.VerificationOracle.absent_always_unknown
#print axioms QCore.VerificationOracle.timedOut_always_unknown
#print axioms QCore.VerificationOracle.error_always_unknown
#print axioms QCore.VerificationOracle.unvalidated_counterexample_is_unknown
#print axioms QCore.VerificationOracle.unvalidated_counterexample_never_unsafe
#print axioms QCore.VerificationOracle.counterexample_never_safe
#print axioms QCore.VerificationOracle.unverified_certificate_is_unknown
#print axioms QCore.VerificationOracle.unverified_certificate_never_safe
#print axioms QCore.VerificationOracle.certificate_never_unsafe
#print axioms QCore.VerificationOracle.safe_only_when_certificate_checks_out
#print axioms QCore.VerificationOracle.unsafe_only_when_counterexample_confirmed
#print axioms QCore.VerificationOracle.valid_certificate_implies_in_domain_and_required
#print axioms QCore.VerificationOracle.refine_never_weakens_unsafe
