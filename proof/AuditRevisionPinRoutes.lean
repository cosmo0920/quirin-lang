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

import QCore.RevisionPinRoutes

/-! Card **W45-REVISION-PIN-ROUTES**: across all verdict-publishing routes, a
pinned contract is admitted only when evaluated and matched against the audited
source (`quirin-audit` routes), and is refused fail-closed (`unknown`) on every
route that does not evaluate pins (`gatewayDirect`, `sourceExternCall`,
`sourceFfi`, `sourceQuantVariant`), while `flexible` contracts remain admitted
on every route. -/

#print axioms QCore.RevisionPinRoutes.pinned_admitted_iff_evaluated_and_matched
#print axioms QCore.RevisionPinRoutes.non_evaluating_route_refuses_pinned
#print axioms QCore.RevisionPinRoutes.gateway_direct_refuses_pinned
#print axioms QCore.RevisionPinRoutes.compiler_routes_refuse_pinned
#print axioms QCore.RevisionPinRoutes.audit_route_pinned_cases
#print axioms QCore.RevisionPinRoutes.flexible_admitted_on_every_route
#print axioms QCore.RevisionPinRoutes.unevaluated_pin_is_always_unknown
#print axioms QCore.RevisionPinRoutes.mismatched_pin_never_safe
