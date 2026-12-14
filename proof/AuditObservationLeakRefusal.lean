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

import QCore.ObservationLeakRefusal
#print axioms QCore.ObservationLeakRefusal.no_store_no_disagreement
#print axioms QCore.ObservationLeakRefusal.disagreement_needs_a_store_of_K
#print axioms QCore.ObservationLeakRefusal.one_store_of_K_realises_the_path
#print axioms QCore.ObservationLeakRefusal.step_vectors_match
#print axioms QCore.ObservationLeakRefusal.a_contradiction_is_kept
#print axioms QCore.ObservationLeakRefusal.a_reference_opens_the_fact
#print axioms QCore.ObservationLeakRefusal.a_contradiction_needs_unequal_then_equal
#print axioms QCore.ObservationLeakRefusal.vectors_match
#print axioms QCore.ObservationLeakRefusal.refusal_needs_every_fact
#print axioms QCore.ObservationLeakRefusal.an_unreached_leak_is_kept
#print axioms QCore.ObservationLeakRefusal.a_leak_is_never_safe
#print axioms QCore.ObservationLeakRefusal.a_refused_leak_is_unknown
#print axioms QCore.ObservationLeakRefusal.an_unrefused_leak_stays_unsafe
#print axioms QCore.ObservationLeakRefusal.refusal_keeps_the_function_off_safe
