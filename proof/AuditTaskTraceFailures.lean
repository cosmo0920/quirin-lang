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

import QCore.TaskTraceFailures

-- Card `CTP-1`: conservative extension of the F02 trace alphabet to attribute
-- `creationFailed` to the root task (P3 flat scopes) and admit typed error
-- (`error`) and T06 owned-buffer error payload (`errorWithBuffer`) outcomes.

-- Conservativity over `QCore.TaskTraceWrites`:
#print axioms QCore.TaskTraceFailures.declare_agrees_on_creation_failure_free_embedded
#print axioms QCore.TaskTraceFailures.relate_agrees_on_creation_failure_free_embedded
#print axioms QCore.TaskTraceFailures.mixTrace_agrees_on_the_embedded_alphabet
#print axioms QCore.TaskTraceFailures.the_pinned_domain_one_verdicts_are_carried
#print axioms QCore.TaskTraceFailures.extension_free_traces_are_embedded
#print axioms QCore.TaskTraceFailures.extension_free_traces_relate_exactly_as_before

-- Non-vacuity in both directions for each of the three new rules:
#print axioms QCore.TaskTraceFailures.a_creation_failure_run_is_admitted
#print axioms QCore.TaskTraceFailures.reordering_a_creation_failure_against_parent_order_is_refused
#print axioms QCore.TaskTraceFailures.a_typed_error_run_is_admitted
#print axioms QCore.TaskTraceFailures.a_mismatched_error_tag_is_refused
#print axioms QCore.TaskTraceFailures.an_error_payload_run_is_admitted
#print axioms QCore.TaskTraceFailures.an_unreleased_error_payload_is_refused
#print axioms QCore.TaskTraceFailures.an_error_payload_after_release_is_refused

-- General closure & extraction helpers:
#print axioms QCore.TaskTraceFailures.unattributable_always_false
#print axioms QCore.TaskTraceFailures.single_actor_admitted_rendering_eq
