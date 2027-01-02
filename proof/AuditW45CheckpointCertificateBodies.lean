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

import QCore.W45CheckpointCertificateBodies

/-! Audited companion to `W45-CHECKPOINT-CERTIFICATE-BODIES`. -/

-- Closed binding-outcome derivation soundness.
#print axioms QCore.W45CheckpointCertificateBodies.safe_with_binding_refusal_refused
#print axioms QCore.W45CheckpointCertificateBodies.safe_without_cti_refused
#print axioms QCore.W45CheckpointCertificateBodies.publishedSafe_requires_safe_and_cti
#print axioms QCore.W45CheckpointCertificateBodies.bindingRefused_never_safe
#print axioms QCore.W45CheckpointCertificateBodies.notPublished_never_safe

-- Section-to-row validation and tamper detection.
#print axioms QCore.W45CheckpointCertificateBodies.validateCertificateOutcomes_length_eq
#print axioms QCore.W45CheckpointCertificateBodies.mismatched_length_refused
#print axioms QCore.W45CheckpointCertificateBodies.tampered_outcome_refused
#print axioms QCore.W45CheckpointCertificateBodies.tampered_cti_digest_refused

-- Fingerprint and environment mismatch invalidation on resume.
#print axioms QCore.W45CheckpointCertificateBodies.invalid_digest_forces_recompute
#print axioms QCore.W45CheckpointCertificateBodies.invalid_certificates_forces_recompute
#print axioms QCore.W45CheckpointCertificateBodies.environment_mismatch_forces_recompute
#print axioms QCore.W45CheckpointCertificateBodies.fingerprint_mismatch_forces_recompute
#print axioms QCore.W45CheckpointCertificateBodies.reuse_preserves_binding_outcome

-- Composition preservation and non-fabrication of certificate bodies / callee summaries.
#print axioms QCore.W45CheckpointCertificateBodies.compose_preserves_verdict_join
#print axioms QCore.W45CheckpointCertificateBodies.compose_never_fabricates_bodies_or_summaries
#print axioms QCore.W45CheckpointCertificateBodies.compose_refuses_tampered_certificates
#print axioms QCore.W45CheckpointCertificateBodies.compose_refuses_run_mismatch

-- Concrete witnesses.
#print axioms QCore.W45CheckpointCertificateBodies.concrete_derivation_witness
