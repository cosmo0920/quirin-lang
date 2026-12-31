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

import QCore.QrlibHeaderDeclarations

-- Card `W48-QRLIB-HEADER-DECLARATIONS`: signature-agreement soundness,
-- fail-closed refusals (unreadable header, missing declaration, unprototyped
-- declaration, variadic mismatch, arity mismatch, return-type mismatch,
-- parameter-type mismatch, refusal propagation), and completeness.

#print axioms QCore.QrlibHeaderDeclarations.checkOne_ok_iff
#print axioms QCore.QrlibHeaderDeclarations.signature_agreement_soundness
#print axioms QCore.QrlibHeaderDeclarations.unreadable_header_refused
#print axioms QCore.QrlibHeaderDeclarations.missing_declaration_refused
#print axioms QCore.QrlibHeaderDeclarations.unprototyped_declaration_refused
#print axioms QCore.QrlibHeaderDeclarations.variadic_mismatch_refused
#print axioms QCore.QrlibHeaderDeclarations.arity_mismatch_refused
#print axioms QCore.QrlibHeaderDeclarations.return_type_mismatch_refused
#print axioms QCore.QrlibHeaderDeclarations.parameter_type_mismatch_refused
#print axioms QCore.QrlibHeaderDeclarations.refusal_propagates
#print axioms QCore.QrlibHeaderDeclarations.matching_header_accepted
