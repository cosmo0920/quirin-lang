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

import QCore.AtomicPublicationShapeBoundary

/-! Audited parity for card CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD. -/

#print axioms QCore.AtomicPublicationShapeBoundary.admitted_yields_happens_before
#print axioms QCore.AtomicPublicationShapeBoundary.canonical_protocol_admitted
#print axioms QCore.AtomicPublicationShapeBoundary.flag_count_ne_one_refused
#print axioms QCore.AtomicPublicationShapeBoundary.two_flags_refused
#print axioms QCore.AtomicPublicationShapeBoundary.non_static_flag_refused
#print axioms QCore.AtomicPublicationShapeBoundary.non_atomic_flag_refused
#print axioms QCore.AtomicPublicationShapeBoundary.struct_payload_refused
#print axioms QCore.AtomicPublicationShapeBoundary.pointer_payload_refused
#print axioms QCore.AtomicPublicationShapeBoundary.preinitialized_payload_refused
#print axioms QCore.AtomicPublicationShapeBoundary.non_static_payload_refused
#print axioms QCore.AtomicPublicationShapeBoundary.extra_publisher_statement_refused
#print axioms QCore.AtomicPublicationShapeBoundary.extra_consumer_statement_refused
#print axioms QCore.AtomicPublicationShapeBoundary.relaxed_store_refused
#print axioms QCore.AtomicPublicationShapeBoundary.relaxed_load_refused
#print axioms QCore.AtomicPublicationShapeBoundary.hidden_access_refused
#print axioms QCore.AtomicPublicationShapeBoundary.extra_access_or_call_refused
#print axioms QCore.AtomicPublicationShapeBoundary.concrete_out_of_shape_fixtures_refused
