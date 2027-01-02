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

import QCore.Ct50ProofAddressReuse

/-! Audited companion to card `CT50-PROOF-ADDRESS-REUSE-UNPROVED`. -/

#print axioms QCore.Ct50ProofAddressReuse.joinVerdict_safe_iff
#print axioms QCore.Ct50ProofAddressReuse.joinVerdict_non_safe_left
#print axioms QCore.Ct50ProofAddressReuse.joinVerdict_non_safe_right
#print axioms QCore.Ct50ProofAddressReuse.step_preserves_non_safe
#print axioms QCore.Ct50ProofAddressReuse.run_preserves_non_safe
#print axioms QCore.Ct50ProofAddressReuse.finalize_preserves_non_safe
#print axioms QCore.Ct50ProofAddressReuse.compareEq_never_resurrects_stale
#print axioms QCore.Ct50ProofAddressReuse.alloc_at_same_address_preserves_stale_binding
#print axioms QCore.Ct50ProofAddressReuse.stale_use_after_reused_alloc_is_unsafe
#print axioms QCore.Ct50ProofAddressReuse.stale_use_under_addr_eq_guard_is_unsafe
#print axioms QCore.Ct50ProofAddressReuse.stale_free_after_reused_alloc_is_unsafe
#print axioms QCore.Ct50ProofAddressReuse.stale_free_under_addr_eq_guard_is_unsafe
#print axioms QCore.Ct50ProofAddressReuse.untracked_use_stays_unknown
#print axioms QCore.Ct50ProofAddressReuse.untracked_free_stays_unknown
#print axioms QCore.Ct50ProofAddressReuse.fresh_use_and_free_after_reused_alloc_is_safe
#print axioms QCore.Ct50ProofAddressReuse.rebound_variable_fresh_alloc_is_safe
#print axioms QCore.Ct50ProofAddressReuse.ct50_admitted_rendering_and_heap_reuse_forbid_stale_access
