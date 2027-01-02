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

import QCore.RefcountFamilyNonCalleeBreakers

/-! Audited Lean companion to card `REFCOUNT-FAMILY-NON-CALLEE-BREAKERS`.

Proves fail-closed withdrawal of declared reference-family members (`new`,
`keep`, `drop`) when their locally defined body hits any non-callee breaker
(inline assembly, structured exceptions, cleanup attribute, label address,
undeclarable or declared non-local exit, indirect parenthesised/member call,
or `goto`), ensuring callers stay `Unknown` (never `Safe`), while clean
standing families certify balanced callers `Safe` and keep unbalanced callers
non-`Safe`.
-/

#print axioms QCore.RefcountFamilyNonCalleeBreakers.any_breaker_prevents_validation
#print axioms QCore.RefcountFamilyNonCalleeBreakers.any_breaker_withdraws_family_clause
#print axioms QCore.RefcountFamilyNonCalleeBreakers.inline_asm_withdraws_all_clauses
#print axioms QCore.RefcountFamilyNonCalleeBreakers.indirect_call_withdraws_all_clauses
#print axioms QCore.RefcountFamilyNonCalleeBreakers.non_local_exit_withdraws_all_clauses
#print axioms QCore.RefcountFamilyNonCalleeBreakers.withdrawn_keep_caller_always_unknown
#print axioms QCore.RefcountFamilyNonCalleeBreakers.withdrawn_drop_caller_always_unknown
#print axioms QCore.RefcountFamilyNonCalleeBreakers.withdrawn_new_caller_always_unknown
#print axioms QCore.RefcountFamilyNonCalleeBreakers.breaker_in_keep_body_never_certifies_caller_safe
#print axioms QCore.RefcountFamilyNonCalleeBreakers.breaker_in_drop_body_never_certifies_caller_safe
#print axioms QCore.RefcountFamilyNonCalleeBreakers.breaker_in_new_body_never_certifies_caller_safe
#print axioms QCore.RefcountFamilyNonCalleeBreakers.clean_validated_body_stands
#print axioms QCore.RefcountFamilyNonCalleeBreakers.clean_standing_family_certifies_balanced_callers_safe
#print axioms QCore.RefcountFamilyNonCalleeBreakers.clean_standing_family_rejects_unbalanced_callers
