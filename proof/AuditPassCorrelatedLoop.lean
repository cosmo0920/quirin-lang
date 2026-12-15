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

import QCore.PassCorrelatedLoop
import QCore.Vectors.PassCorrelatedLoopVectors

/-! Audited companion to FQ-28 (a counted loop's first-pass acquisition, gateway rule 11aa). -/

#print axioms QCore.PassCorrelatedLoop.guarded_iff_every_premise
#print axioms QCore.PassCorrelatedLoop.first_pass_runs_eq
#print axioms QCore.PassCorrelatedLoop.the_first_pass_test_runs_at_most_once
#print axioms QCore.PassCorrelatedLoop.the_increment_never_wraps
#print axioms QCore.PassCorrelatedLoop.an_unguarded_site_is_rule_11a
#print axioms QCore.PassCorrelatedLoop.the_rule_only_adds_refusals
#print axioms QCore.PassCorrelatedLoop.a_fresh_acquisition_is_never_refused
#print axioms QCore.PassCorrelatedLoop.a_released_earlier_generation_is_not_refused
#print axioms QCore.PassCorrelatedLoop.a_guarded_live_reacquisition_is_refused
#print axioms QCore.PassCorrelatedLoop.refuses_iff
#print axioms QCore.PassCorrelatedLoop.the_refusal_is_monotone
#print axioms QCore.PassCorrelatedLoop.the_scram_shape_is_refused

#print axioms QCore.Vectors.PassCorrelatedLoopVectors.uncorrelated_vectors_hold
#print axioms QCore.Vectors.PassCorrelatedLoopVectors.refuses_vectors_hold
#print axioms QCore.Vectors.PassCorrelatedLoopVectors.guarded_vectors_hold
