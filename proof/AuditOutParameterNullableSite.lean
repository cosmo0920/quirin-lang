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

import QCore.OutParameterNullableSite

/-! Audited Lean companion to card `OUT-PARAMETER-NULLABLE-SITE`.

Proves fail-closed refusal when an out-parameter slot holds a possibly-null
fresh site (no `Out(nonnull)` or `Out(nullable)` summary is published and the
caller stays `Unknown`), alongside positive admission for a non-null fresh site,
a null-checked fresh site paired with a determinate null-constant exit, and a
null-checked success class paired with an unwritten failure class.
-/

#print axioms QCore.OutParameterNullableSite.refusing_exit_forces_none
#print axioms QCore.OutParameterNullableSite.nullable_fresh_site_refuses_out_mode
#print axioms QCore.OutParameterNullableSite.nullable_fresh_site_never_publishes_nonnull
#print axioms QCore.OutParameterNullableSite.nullable_fresh_site_never_publishes_nullable
#print axioms QCore.OutParameterNullableSite.single_unchecked_nullable_store_refused
#print axioms QCore.OutParameterNullableSite.dead_or_nonheap_fresh_site_refused
#print axioms QCore.OutParameterNullableSite.unwritten_exit_refused
#print axioms QCore.OutParameterNullableSite.ambiguous_exit_refused
#print axioms QCore.OutParameterNullableSite.only_null_const_refused
#print axioms QCore.OutParameterNullableSite.nonnull_fresh_site_publishes_out_nonnull
#print axioms QCore.OutParameterNullableSite.null_checked_with_null_const_publishes_out_nullable
#print axioms QCore.OutParameterNullableSite.out_mode_from_sound
#print axioms QCore.OutParameterNullableSite.published_out_mode_implies_no_nullable_site
#print axioms QCore.OutParameterNullableSite.published_out_nonnull_implies_all_nonnull_fresh
#print axioms QCore.OutParameterNullableSite.published_out_nullable_requires_null_const
#print axioms QCore.OutParameterNullableSite.unchecked_nullable_caller_never_safe
#print axioms QCore.OutParameterNullableSite.nonnull_contract_rejects_nullable_site
#print axioms QCore.OutParameterNullableSite.relational_class_refuses_nullable_site
#print axioms QCore.OutParameterNullableSite.null_checked_relational_classes_certify
