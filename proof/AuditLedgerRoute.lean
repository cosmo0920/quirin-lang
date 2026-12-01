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

import QCore.LedgerRoute
#print axioms QCore.LedgerRoute.safe_iff_certified
#print axioms QCore.LedgerRoute.never_unsafe
#print axioms QCore.LedgerRoute.never_pending
#print axioms QCore.LedgerRoute.refused_unknown
#print axioms QCore.LedgerRoute.combine_nil
#print axioms QCore.LedgerRoute.combine_certified
#print axioms QCore.LedgerRoute.combine_refused_of_mem
#print axioms QCore.LedgerRoute.combine_disagree
#print axioms QCore.LedgerRoute.join_safe_iff
#print axioms QCore.LedgerRoute.joinAll_safe_iff
#print axioms QCore.LedgerRoute.joinAll_never_unsafe
#print axioms QCore.LedgerRoute.joinAll_unknown_of_refused
#print axioms QCore.LedgerRoute.verdict_vectors
