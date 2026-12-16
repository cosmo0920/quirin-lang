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

import QCore.SubcommandCertificateRoute
import QCore.Vectors.SubcommandCertificateRouteVectors

/-! Audit of `QCore.SubcommandCertificateRoute`: `W45-SUBCOMMAND-CERTIFICATE-ROUTE`
and `W45-SUBCOMMAND-HOST-REPORT-TRUST`. -/

#print axioms QCore.SubcommandCertificateRoute.unbound_host_report_never_safe
#print axioms QCore.SubcommandCertificateRoute.tampered_host_report_never_safe
#print axioms QCore.SubcommandCertificateRoute.bound_host_report_preserves_verdict
#print axioms QCore.SubcommandCertificateRoute.contradiction_is_tampered
#print axioms QCore.SubcommandCertificateRoute.bound_requires_binding_record
#print axioms QCore.SubcommandCertificateRoute.safe_host_row_requires_binding
#print axioms QCore.SubcommandCertificateRoute.no_record_is_unbound
#print axioms QCore.SubcommandCertificateRoute.bindings_reachable
#print axioms QCore.SubcommandCertificateRoute.unbound_or_refuted_cert_is_unknown
#print axioms QCore.SubcommandCertificateRoute.uncertified_stays_pending
#print axioms QCore.SubcommandCertificateRoute.certified_safe_requires_accepted_full_cover
#print axioms QCore.SubcommandCertificateRoute.accepted_case_reachable
#print axioms QCore.Vectors.SubcommandCertificateRouteVectors.classify_host_trust_vectors_hold
#print axioms QCore.Vectors.SubcommandCertificateRouteVectors.classify_host_trust_vectors_count
