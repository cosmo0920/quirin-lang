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

import QCore.RouteTVariadicsBoundary

/-! Audited Lean companion to card **CG26-ROUTE-T-VARIADICS** (K08 and K09's
route-T half; `crates/qcore-c-gateway/src/typed_source.rs`,
`crates/qcore-c-gateway/tests/route_t_variadics_boundary.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

-- Route T refuses variadic signatures fail-closed.
#print axioms QCore.RouteTVariadicsBoundary.routeT_variadic_signature_refused
#print axioms QCore.RouteTVariadicsBoundary.routeT_variadic_signature_never_admitted

-- Route T refuses VAArgExpr fail-closed.
#print axioms QCore.RouteTVariadicsBoundary.routeT_checkBody_refuses_vaArg
#print axioms QCore.RouteTVariadicsBoundary.routeT_checkBody_names_vaArg
#print axioms QCore.RouteTVariadicsBoundary.routeT_vaArgExpr_never_admitted
#print axioms QCore.RouteTVariadicsBoundary.routeT_nonvariadic_vaArg_refused_by_name

-- Route G accepts valid va_start/va_arg/va_end and refuses unbalanced ones.
#print axioms QCore.RouteTVariadicsBoundary.routeG_balanced_protocol_is_safe
#print axioms QCore.RouteTVariadicsBoundary.routeG_balanced_protocol_exit_sound
#print axioms QCore.RouteTVariadicsBoundary.routeG_param_va_arg_is_safe
#print axioms QCore.RouteTVariadicsBoundary.unbalanced_missing_end_reaches_exit_active
#print axioms QCore.RouteTVariadicsBoundary.routeG_unbalanced_missing_end_refused
#print axioms QCore.RouteTVariadicsBoundary.routeG_skipping_early_return_refused

-- Route separation and joint refusal witnesses.
#print axioms QCore.RouteTVariadicsBoundary.route_separation_balanced_variadic
#print axioms QCore.RouteTVariadicsBoundary.route_separation_param_va_arg
#print axioms QCore.RouteTVariadicsBoundary.both_routes_refuse_unbalanced
