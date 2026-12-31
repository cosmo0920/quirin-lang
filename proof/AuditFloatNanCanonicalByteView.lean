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

import QCore.FloatNanCanonicalByteView

-- Card `W48-QR-FLOAT-NAN-BYTE-VIEW`: canonical NaN byte view for typed float
-- `Buffer<f32>`/`Buffer<f64>` allocations and writes.

#print axioms QCore.FloatNanCanonicalByteView.isNaNPattern_quietNaN
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_nan_eq
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_non_nan
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_idempotent
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_preserves_decode
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_lt
#print axioms QCore.FloatNanCanonicalByteView.canonicalize_nan_bytes_unique
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF32_idempotent
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF64_idempotent
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF32_nan
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF64_nan
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF32_non_nan
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF64_non_nan
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF32_nan_bytes
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF64_nan_bytes
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF32_witnesses
#print axioms QCore.FloatNanCanonicalByteView.canonicalizeF64_witnesses
