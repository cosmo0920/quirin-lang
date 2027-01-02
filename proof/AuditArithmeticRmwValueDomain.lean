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

import QCore.ArithmeticRmwValueDomain

/-! Audited parity for card CG29-ARITHMETIC-RMW-VALUE-DOMAIN. -/

#print axioms QCore.ArithmeticRmwValueDomain.rmw_operation_refused
#print axioms QCore.ArithmeticRmwValueDomain.cas_and_fence_operations_refused
#print axioms QCore.ArithmeticRmwValueDomain.all_rmw_builtins_refused_in_publisher
#print axioms QCore.ArithmeticRmwValueDomain.all_rmw_builtins_refused_in_consumer
#print axioms QCore.ArithmeticRmwValueDomain.all_cas_builtins_refused
#print axioms QCore.ArithmeticRmwValueDomain.legacy_sync_builtins_refused
#print axioms QCore.ArithmeticRmwValueDomain.unlisted_builtin_refused
#print axioms QCore.ArithmeticRmwValueDomain.admitted_publication_uses_plain_store_and_load
#print axioms QCore.ArithmeticRmwValueDomain.rmw_or_cas_never_admitted
#print axioms QCore.ArithmeticRmwValueDomain.execution_coverage_reads_stay_in_literal_domain
#print axioms QCore.ArithmeticRmwValueDomain.concrete_rmw_controls_refused
#print axioms QCore.ArithmeticRmwValueDomain.canonical_release_acquire_admitted
