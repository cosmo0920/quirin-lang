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

import QCore.ClosureRefusalOrder

-- Card `W48-QR-CLOSURE-FIRST-REFUSAL-ORDER`: worker-first closure lowering
-- with resilient spawn-site parameter pre-scan matches the hand-written twin's
-- first-refusal order on doubly-refused modules while keeping admitted modules
-- identical and failing closed when a capture's type cannot be determined.

#print axioms QCore.ClosureRefusalOrder.prescanMatchesExactEnvOnAdmittedPrefix
#print axioms QCore.ClosureRefusalOrder.workerFirstMatchesTwinEveryOutcome
#print axioms QCore.ClosureRefusalOrder.workerFirstOutcomeCases
#print axioms QCore.ClosureRefusalOrder.doublyRefusedReportsWorkerFirst
#print axioms QCore.ClosureRefusalOrder.admittedModulesRemainIdentical
#print axioms QCore.ClosureRefusalOrder.undeterminableCaptureFailsClosed
#print axioms QCore.ClosureRefusalOrder.legacyVsWorkerFirstWitness
