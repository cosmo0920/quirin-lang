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

import QCore.Ct50AddressReuse

-- Card `PR-NATIVE`: CT50 numeric address-reuse custody non-confusion theorem
-- and `REUSED_ADDRESS` transcript binding (`CT50-PROOF-ADDRESS-REUSE-UNPROVED`).
-- Bound to CT50's pinned native transcript in
-- `compiler/tests/ct50_proof_leg.rs::ct50_artifact_is_the_lean_proved_lifetime_identity_shape`.

#print axioms QCore.Ct50AddressReuse.authorizes
#print axioms QCore.Ct50AddressReuse.transcriptWitnessesDisjointReuse
#print axioms QCore.Ct50AddressReuse.transcriptFingerprint
#print axioms QCore.Ct50AddressReuse.distinct_generations_never_confuse_custody_at_same_address
#print axioms QCore.Ct50AddressReuse.same_address_does_not_authorize_new_generation
#print axioms QCore.Ct50AddressReuse.same_generation_and_address_authorizes
#print axioms QCore.Ct50AddressReuse.disjoint_lifetimes_with_reused_address_forbid_stale_access
#print axioms QCore.Ct50AddressReuse.ct50_admitted_renderings_preserve_custody_under_address_reuse
#print axioms QCore.Ct50AddressReuse.ct50_transcript_witnesses_disjoint_reuse
#print axioms QCore.Ct50AddressReuse.transcript_implies_disjoint_address_reuse
#print axioms QCore.Ct50AddressReuse.ct50_address_reuse_fingerprint
#print axioms QCore.Ct50AddressReuse.transcript_without_reused_address_is_refused
#print axioms QCore.Ct50AddressReuse.transcript_with_overlapping_maps_is_refused
#print axioms QCore.Ct50AddressReuse.transcript_with_wrong_clean_count_is_refused
