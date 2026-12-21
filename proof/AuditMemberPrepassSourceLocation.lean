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

import QCore.MemberPrepassSourceLocation
import QCore.Vectors.MemberPrepassSourceLocationVectors

/-! Audited companion to card CONF-16 (`MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`, gateway rule 12n amended in place, rule 31's record graph): the member pre-pass and the outer selection's record graph fall back to a unit's own `-E -P` text only when it names no deferred source-location builtin. The fallback reads only what the gateway's admission would admit as an anonymous text and never what it refuses; a refused unit is unread, so it keeps every member open and its loader reaches every record. The route is bound to Rust by `crates/qcore-audit/tests/vectors/member_prepass_source_location.vectors.json`. -/

#print axioms QCore.MemberPrepassSourceLocation.own_text_route_iff
#print axioms QCore.MemberPrepassSourceLocation.a_named_builtin_is_refused
#print axioms QCore.MemberPrepassSourceLocation.own_text_is_admitted_by_the_gateway
#print axioms QCore.MemberPrepassSourceLocation.fallback_never_reads_what_the_gateway_refuses
#print axioms QCore.MemberPrepassSourceLocation.an_anonymous_occurrence_is_refused_on_both
#print axioms QCore.MemberPrepassSourceLocation.a_refused_fallback_keeps_the_member_open
#print axioms QCore.MemberPrepassSourceLocation.a_refused_fallback_reaches_every_record
#print axioms QCore.MemberPrepassSourceLocation.the_gateway_route_is_unchanged
#print axioms QCore.Vectors.MemberPrepassSourceLocationVectors.route_vectors_hold
