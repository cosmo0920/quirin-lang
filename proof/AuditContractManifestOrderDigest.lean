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

import QCore.ContractManifestOrderDigest

/-! Audited Lean companion to card `W44-CONTRACT-MANIFEST-ORDER-DIGEST`.

Proves order-sensitivity of the resource-contract manifest digest,
order-invariance of canonicalized disjoint `source_assumptions`, fail-closed
duplicate-module rejection, and fail-closed certificate re-derivation on any
manifest digest, sources digest, source-assumption, or reanalysis mismatch,
alongside the positive control for a consistent manifest order.
-/

#print axioms QCore.ContractManifestOrderDigest.joinStatus_safe_left
#print axioms QCore.ContractManifestOrderDigest.joinStatus_safe_right
#print axioms QCore.ContractManifestOrderDigest.joinStatus_unknown_never_safe
#print axioms QCore.ContractManifestOrderDigest.joinStatus_unknown_left_never_safe
#print axioms QCore.ContractManifestOrderDigest.loadManifest_rejects_empty
#print axioms QCore.ContractManifestOrderDigest.loadManifest_rejects_duplicate_pair
#print axioms QCore.ContractManifestOrderDigest.manifestDigest_same_order_eq
#print axioms QCore.ContractManifestOrderDigest.manifestDigest_order_sensitive
#print axioms QCore.ContractManifestOrderDigest.manifestDigest_swap_differs
#print axioms QCore.ContractManifestOrderDigest.canonicalize_swap_eq
#print axioms QCore.ContractManifestOrderDigest.sourcesDigest_swap_eq
#print axioms QCore.ContractManifestOrderDigest.loadManifest_swap_eq
#print axioms QCore.ContractManifestOrderDigest.sourcesDigest_content_sensitive
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_manifest_digest_mismatch
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_reordered_manifest_digest
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_sources_digest_mismatch
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_invalid_source_assumptions
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_reanalysis_mismatch
#print axioms QCore.ContractManifestOrderDigest.recheck_rejects_non_safe
#print axioms QCore.ContractManifestOrderDigest.verifiedVerdict_unique_bundle_identity
#print axioms QCore.ContractManifestOrderDigest.recheckCertificate_ok_iff
#print axioms QCore.ContractManifestOrderDigest.positive_consistent_manifest_order_safe
#print axioms QCore.ContractManifestOrderDigest.rejected_recheck_composition_never_safe
