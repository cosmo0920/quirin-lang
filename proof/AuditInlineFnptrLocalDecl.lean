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

import QCore.InlineFnptrLocalDecl

/-! Audited Lean companion to card **CG22-INLINE-FNPTR-LOCAL-DECLARATION**
(`crates/qcore-c-gateway/src/inline_fnptr_local_decl.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`,
`crates/qcore-c-gateway/src/legacy_c.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

#print axioms QCore.InlineFnptrLocalDecl.decide_admit_iff
#print axioms QCore.InlineFnptrLocalDecl.unmodeled_init_never_admitted
#print axioms QCore.InlineFnptrLocalDecl.call_expr_never_admitted_as_decl
#print axioms QCore.InlineFnptrLocalDecl.ast_call_expr_never_admitted
#print axioms QCore.InlineFnptrLocalDecl.volatile_or_atomic_never_admitted
#print axioms QCore.InlineFnptrLocalDecl.shadowed_formal_never_admitted
#print axioms QCore.InlineFnptrLocalDecl.bare_ident_spec_never_admitted
#print axioms QCore.InlineFnptrLocalDecl.typedef_spec_requires_ast_decl
#print axioms QCore.InlineFnptrLocalDecl.noop_preserves_custody_state
#print axioms QCore.InlineFnptrLocalDecl.leak_alongside_inline_fnptr_decl_never_safe
#print axioms QCore.InlineFnptrLocalDecl.unguarded_call_after_inline_fnptr_decl_never_safe
#print axioms QCore.InlineFnptrLocalDecl.unmodeled_init_call_never_safe
#print axioms QCore.InlineFnptrLocalDecl.store_into_tracked_record_never_safe
#print axioms QCore.InlineFnptrLocalDecl.witness_null_init_safe
#print axioms QCore.InlineFnptrLocalDecl.witness_uninit_safe
#print axioms QCore.InlineFnptrLocalDecl.witness_declared_fn_safe
#print axioms QCore.InlineFnptrLocalDecl.witness_fp_formal_safe
#print axioms QCore.InlineFnptrLocalDecl.witness_call_init_unknown
#print axioms QCore.InlineFnptrLocalDecl.witness_leak_alongside_decl_unsafe
#print axioms QCore.InlineFnptrLocalDecl.witness_unguarded_call_unknown
