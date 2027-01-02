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

import QCore.W44NoBuildHeaderProvenance

/-! Audited companion to `W44-NO-BUILD-HEADER-PROVENANCE`. -/

-- Verdict lattice properties.
#print axioms QCore.W44NoBuildHeaderProvenance.Verdict.join_assoc
#print axioms QCore.W44NoBuildHeaderProvenance.Verdict.safe_join
#print axioms QCore.W44NoBuildHeaderProvenance.Verdict.unknown_join_ne_safe

-- Certificate containment and fail-closed tampering rejection.
#print axioms QCore.W44NoBuildHeaderProvenance.selfConsistent_implies_safe
#print axioms QCore.W44NoBuildHeaderProvenance.non_safe_reanalysis_refused
#print axioms QCore.W44NoBuildHeaderProvenance.failed_recheck_is_unknown
#print axioms QCore.W44NoBuildHeaderProvenance.unknown_reanalysis_never_publishes_safe
#print axioms QCore.W44NoBuildHeaderProvenance.tampered_preprocessed_source_refused
#print axioms QCore.W44NoBuildHeaderProvenance.tampered_preprocessed_digest_refused
#print axioms QCore.W44NoBuildHeaderProvenance.tampered_request_digest_refused

-- Header-mutation invalidation across caller-context authentication.
#print axioms QCore.W44NoBuildHeaderProvenance.unchanged_header_rechecks_ok
#print axioms QCore.W44NoBuildHeaderProvenance.mutated_header_invalidates_certificate_for
#print axioms QCore.W44NoBuildHeaderProvenance.line_marked_header_change_invalidates_main_source_cert

-- No-build checkpoint fingerprint invalidation.
#print axioms QCore.W44NoBuildHeaderProvenance.corrupted_checkpoint_forces_recompute
#print axioms QCore.W44NoBuildHeaderProvenance.header_preprocessed_change_invalidates_checkpoint
#print axioms QCore.W44NoBuildHeaderProvenance.header_line_marked_change_invalidates_checkpoint
#print axioms QCore.W44NoBuildHeaderProvenance.unchanged_fingerprint_reuses_verdict

-- Concrete witnesses.
#print axioms QCore.W44NoBuildHeaderProvenance.concrete_unchanged_header_rechecks_ok
#print axioms QCore.W44NoBuildHeaderProvenance.concrete_mutated_header_rejected
#print axioms QCore.W44NoBuildHeaderProvenance.concrete_line_shifted_header_rejected
#print axioms QCore.W44NoBuildHeaderProvenance.concrete_tampered_preprocessed_source_rejected
#print axioms QCore.W44NoBuildHeaderProvenance.concrete_checkpoint_mutated_header_recomputes
