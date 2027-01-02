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

import QCore.Sr5DeclaredReleaseShallow

/-! Card **W45-SR5-DECLARED-RELEASE-DOES-NOT-CASCADE**: audits every theorem in
`QCore.Sr5DeclaredReleaseShallow` formalizing the shallow-release premise
(`P-B08-SHALLOW`) for bodiless declarations vs full cascade inspection for
in-unit definitions (direct cascade, conditional cascade, helper-mediated
cascade, opaque body refusal, non-cascading shallow release). -/

#print axioms QCore.Sr5DeclaredReleaseShallow.bodyEffect_wellFormed
#print axioms QCore.Sr5DeclaredReleaseShallow.bodyEffect_sound
#print axioms QCore.Sr5DeclaredReleaseShallow.admitted_no_double_release_under_shallow_premise
#print axioms QCore.Sr5DeclaredReleaseShallow.declaration_does_not_hide_local_body
#print axioms QCore.Sr5DeclaredReleaseShallow.local_cascade_never_admitted
#print axioms QCore.Sr5DeclaredReleaseShallow.opaque_body_refused
#print axioms QCore.Sr5DeclaredReleaseShallow.bodiless_declared_admitted
#print axioms QCore.Sr5DeclaredReleaseShallow.local_shallow_admitted
#print axioms QCore.Sr5DeclaredReleaseShallow.direct_cascade_refused
#print axioms QCore.Sr5DeclaredReleaseShallow.direct_cascade_reported
#print axioms QCore.Sr5DeclaredReleaseShallow.conditional_cascade_refused
#print axioms QCore.Sr5DeclaredReleaseShallow.conditional_cascade_reported
#print axioms QCore.Sr5DeclaredReleaseShallow.helper_cascade_refused
#print axioms QCore.Sr5DeclaredReleaseShallow.helper_cascade_reported
#print axioms QCore.Sr5DeclaredReleaseShallow.other_member_destructor_admitted
