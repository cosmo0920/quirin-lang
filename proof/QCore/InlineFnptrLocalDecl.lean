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

/-!
# Inline function-pointer local declaration (card CG22-INLINE-FNPTR-LOCAL-DECLARATION)

Models the statement classification rule in
`crates/qcore-c-gateway/src/inline_fnptr_local_decl.rs` and
`crates/qcore-c-gateway/src/legacy_classify.rs`, ensuring that a local declared
with an inline function-pointer declarator (`void (*f)(void *) = 0;`,
`int (*cb)(int);`, `void (*f)(void *) = g;`) is not misclassified as a call to
its leading type keyword (`void`/`int`/etc.) while preserving every fail-closed
boundary.

Key properties proved:

1. **Custody-neutral admission**: uninitialized, null-constant, declared-function,
   and function-pointer-formal initializers admit as `admitNoOp` when the
   declarator is a clean, non-`volatile`, non-`_Atomic`, non-shadowing inline
   function-pointer declaration confirmed by Clang AST (or keyword-headed when
   AST is absent).
2. **Fail-closed on unmodeled initializers**: any call (`ext_get_cb()`), tracked
   local/owned pointer, cast, or member initializer refuses as
   `refuseUnmodeledInit` (`Unknown`, never `Safe`).
3. **Call-expression separation**: a call expression `foo(*p)(x)` (bare
   non-keyword, non-typedef identifier or `CallExpr` AST node) is never admitted
   as a declaration.
4. **Custody preservation**: lowering an admitted declaration to `NoOp` does not
   drop or fabricate resource custody, so leaking an owned allocation alongside
   `void (*f)(void *) = 0;` still yields `Unsafe`, and unguarded calls or stores
   into tracked records remain non-`Safe`.
-/

namespace QCore.InlineFnptrLocalDecl

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

def isSafe : Verdict → Bool
  | .safe => true
  | _ => false

def joinVerdict : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

/-- Leading specifier class before `(*NAME)(PARAMS)`. -/
inductive SpecKind where
  /-- Contains a C declaration specifier keyword (`void`, `int`, `struct`, ...). -/
  | keyword
  /-- No keyword, but starts with a known typedef name in the unit. -/
  | knownTypedef
  /-- Bare identifier that is neither a keyword nor a known typedef (e.g. `foo`). -/
  | bareIdent
  deriving DecidableEq, Repr

/-- Clang AST node reading for the statement, when available. -/
inductive AstNodeKind where
  /-- Matched `DeclStmt` with a single function-pointer `VarDecl`. -/
  | declStmtSingleFnPtr
  /-- Matched `CallExpr` (e.g. `foo(*p)(x)`). -/
  | callExpr
  /-- Matched another AST node or multi-declarator / non-fnptr `VarDecl`. -/
  | otherOrMulti
  /-- No Clang AST node matched (e.g. token-only mode). -/
  | absent
  deriving DecidableEq, Repr

/-- Syntactic + AST shape of a candidate statement's LHS. -/
inductive DeclaratorShape where
  | inlineFnPtr
      (spec : SpecKind)
      (qualSafe : Bool)
      (shadowsFormal : Bool)
      (ast : AstNodeKind)
  | callExpr
  | other
  deriving DecidableEq, Repr

/-- Initializer classification, matching `inline_fnptr_local_decl::InitKind`. -/
inductive InitKind where
  | uninitialized
  | nullConstant
  | declaredFunction
  | functionPointerFormal
  | unmodeled
  deriving DecidableEq, Repr

/-- Rule decision, matching `inline_fnptr_local_decl::Decision` plus fallthrough. -/
inductive Decision where
  | admitNoOp
  | refuseUnmodeledInit
  | fallthrough
  deriving DecidableEq, Repr

/-- Pure initializer decision (`inline_fnptr_local_decl::decide`). -/
def decide : InitKind → Decision
  | .uninitialized => .admitNoOp
  | .nullConstant => .admitNoOp
  | .declaredFunction => .admitNoOp
  | .functionPointerFormal => .admitNoOp
  | .unmodeled => .refuseUnmodeledInit

/-- Full statement classification for `CG22-INLINE-FNPTR-LOCAL-DECLARATION`. -/
def classifyInlineFnptrDecl (shape : DeclaratorShape) (init : InitKind) : Decision :=
  match shape with
  | .inlineFnPtr spec qualSafe shadowsFormal ast =>
      if !qualSafe || shadowsFormal then
        .fallthrough
      else
        match spec, ast with
        | .bareIdent, _ => .fallthrough
        | _, .callExpr => .fallthrough
        | _, .otherOrMulti => .fallthrough
        | .knownTypedef, .absent => .fallthrough
        | .keyword, .declStmtSingleFnPtr => decide init
        | .keyword, .absent => decide init
        | .knownTypedef, .declStmtSingleFnPtr => decide init
  | .callExpr => .fallthrough
  | .other => .fallthrough

/-- Abstract custody state for a single tracked heap allocation plus flow status. -/
structure CustodyState where
  liveOwned : Bool
  refused : Bool
  violated : Bool
  deriving DecidableEq, Repr

/-- Abstract statement in a function body exercising inline fnptr locals. -/
inductive Stmt where
  | allocOwned
  | freeOwned
  | inlineFnptrDecl (shape : DeclaratorShape) (init : InitKind)
  | unguardedIndirectCall
  | storeFnptrIntoTrackedRecord
  deriving DecidableEq, Repr

def stepCustody (st : CustodyState) : Stmt → CustodyState
  | .allocOwned =>
      { st with liveOwned := true }
  | .freeOwned =>
      if st.liveOwned then
        { st with liveOwned := false }
      else
        { st with violated := true }
  | .inlineFnptrDecl shape init =>
      match classifyInlineFnptrDecl shape init with
      | .admitNoOp => st
      | .refuseUnmodeledInit => { st with refused := true }
      | .fallthrough => { st with refused := true }
  | .unguardedIndirectCall =>
      { st with refused := true }
  | .storeFnptrIntoTrackedRecord =>
      { st with refused := true }

def runProgram (stmts : List Stmt) : CustodyState :=
  stmts.foldl stepCustody { liveOwned := false, refused := false, violated := false }

def exitVerdict (st : CustodyState) : Verdict :=
  if st.violated || st.liveOwned then
    .unsafeVerdict
  else if st.refused then
    .unknown
  else
    .safe

def programVerdict (stmts : List Stmt) : Verdict :=
  exitVerdict (runProgram stmts)

-- ---------------------------------------------------------------------------
-- Core soundness and fail-closed theorems
-- ---------------------------------------------------------------------------

theorem decide_admit_iff (init : InitKind) :
    decide init = .admitNoOp ↔
      init = .uninitialized ∨ init = .nullConstant ∨
      init = .declaredFunction ∨ init = .functionPointerFormal := by
  cases init <;> simp [decide]

theorem unmodeled_init_never_admitted (shape : DeclaratorShape) :
    classifyInlineFnptrDecl shape .unmodeled ≠ .admitNoOp := by
  cases shape with
  | inlineFnPtr spec qualSafe shadowsFormal ast =>
      cases spec <;> cases qualSafe <;> cases shadowsFormal <;> cases ast <;>
        simp [classifyInlineFnptrDecl, decide]
  | callExpr => simp [classifyInlineFnptrDecl]
  | other => simp [classifyInlineFnptrDecl]

theorem call_expr_never_admitted_as_decl (init : InitKind) :
    classifyInlineFnptrDecl .callExpr init = .fallthrough := by
  rfl

theorem ast_call_expr_never_admitted
    (spec : SpecKind) (qualSafe shadowsFormal : Bool) (init : InitKind) :
    classifyInlineFnptrDecl (.inlineFnPtr spec qualSafe shadowsFormal .callExpr) init = .fallthrough := by
  cases spec <;> cases qualSafe <;> cases shadowsFormal <;>
    simp [classifyInlineFnptrDecl]

theorem volatile_or_atomic_never_admitted
    (spec : SpecKind) (shadowsFormal : Bool) (ast : AstNodeKind) (init : InitKind) :
    classifyInlineFnptrDecl (.inlineFnPtr spec false shadowsFormal ast) init = .fallthrough := by
  simp [classifyInlineFnptrDecl]

theorem shadowed_formal_never_admitted
    (spec : SpecKind) (qualSafe : Bool) (ast : AstNodeKind) (init : InitKind) :
    classifyInlineFnptrDecl (.inlineFnPtr spec qualSafe true ast) init = .fallthrough := by
  cases qualSafe <;> simp [classifyInlineFnptrDecl]

theorem bare_ident_spec_never_admitted
    (qualSafe shadowsFormal : Bool) (ast : AstNodeKind) (init : InitKind) :
    classifyInlineFnptrDecl (.inlineFnPtr .bareIdent qualSafe shadowsFormal ast) init = .fallthrough := by
  cases qualSafe <;> cases shadowsFormal <;> cases ast <;>
    simp [classifyInlineFnptrDecl]

theorem typedef_spec_requires_ast_decl
    (qualSafe shadowsFormal : Bool) (init : InitKind) :
    classifyInlineFnptrDecl (.inlineFnPtr .knownTypedef qualSafe shadowsFormal .absent) init = .fallthrough := by
  cases qualSafe <;> cases shadowsFormal <;> simp [classifyInlineFnptrDecl]

theorem noop_preserves_custody_state
    (st : CustodyState) (shape : DeclaratorShape) (init : InitKind)
    (h : classifyInlineFnptrDecl shape init = .admitNoOp) :
    stepCustody st (.inlineFnptrDecl shape init) = st := by
  simp [stepCustody, h]

private theorem refused_monotone (stmts : List Stmt) (st : CustodyState) (h : st.refused = true) :
    (stmts.foldl stepCustody st).refused = true := by
  induction stmts generalizing st with
  | nil => exact h
  | cons s rest ih =>
      apply ih
      cases s with
      | allocOwned => simpa [stepCustody] using h
      | freeOwned =>
          by_cases hlive : st.liveOwned
          · simpa [stepCustody, hlive] using h
          · simpa [stepCustody, hlive] using h
      | inlineFnptrDecl shape init =>
          cases hdec : classifyInlineFnptrDecl shape init <;>
            simp [stepCustody, hdec, h]
      | unguardedIndirectCall => simp [stepCustody]
      | storeFnptrIntoTrackedRecord => simp [stepCustody]

theorem leak_alongside_inline_fnptr_decl_never_safe
    (shape : DeclaratorShape) (init : InitKind) :
    isSafe (programVerdict [.allocOwned, .inlineFnptrDecl shape init]) = false := by
  unfold programVerdict runProgram exitVerdict isSafe
  cases hdec : classifyInlineFnptrDecl shape init <;>
    simp [stepCustody, hdec]

private theorem refused_not_safe (st : CustodyState) (h : st.refused = true) :
    isSafe (exitVerdict st) = false := by
  cases st with
  | mk live refused violated =>
      cases live <;> cases violated <;> simp [exitVerdict, isSafe] at h ⊢ <;> simp [h]

theorem unguarded_call_after_inline_fnptr_decl_never_safe
    (pre post : List Stmt) (shape : DeclaratorShape) (init : InitKind) :
    isSafe (programVerdict (pre ++ [.inlineFnptrDecl shape init, .unguardedIndirectCall] ++ post)) = false := by
  apply refused_not_safe
  unfold runProgram
  simp only [List.foldl_append, List.foldl_cons, List.foldl_nil]
  apply refused_monotone
  simp [stepCustody]

theorem unmodeled_init_call_never_safe
    (pre post : List Stmt) (shape : DeclaratorShape) :
    isSafe (programVerdict (pre ++ [.inlineFnptrDecl shape .unmodeled] ++ post)) = false := by
  have hne := unmodeled_init_never_admitted shape
  apply refused_not_safe
  unfold runProgram
  simp only [List.foldl_append, List.foldl_cons, List.foldl_nil]
  apply refused_monotone
  cases hdec : classifyInlineFnptrDecl shape .unmodeled with
  | admitNoOp => exact absurd hdec hne
  | refuseUnmodeledInit => simp [stepCustody, hdec]
  | fallthrough => simp [stepCustody, hdec]

theorem store_into_tracked_record_never_safe
    (pre post : List Stmt) :
    isSafe (programVerdict (pre ++ [.storeFnptrIntoTrackedRecord] ++ post)) = false := by
  apply refused_not_safe
  unfold runProgram
  simp only [List.foldl_append, List.foldl_cons, List.foldl_nil]
  apply refused_monotone
  simp [stepCustody]

-- ---------------------------------------------------------------------------
-- Concrete witnesses
-- ---------------------------------------------------------------------------

def cleanKeywordDecl : DeclaratorShape :=
  .inlineFnPtr .keyword true false .declStmtSingleFnPtr

theorem witness_null_init_safe :
    programVerdict [.allocOwned, .inlineFnptrDecl cleanKeywordDecl .nullConstant, .freeOwned] = .safe := by
  decide

theorem witness_uninit_safe :
    programVerdict [.inlineFnptrDecl cleanKeywordDecl .uninitialized] = .safe := by
  decide

theorem witness_declared_fn_safe :
    programVerdict [.allocOwned, .inlineFnptrDecl cleanKeywordDecl .declaredFunction, .freeOwned] = .safe := by
  decide

theorem witness_fp_formal_safe :
    programVerdict [.allocOwned, .inlineFnptrDecl cleanKeywordDecl .functionPointerFormal, .freeOwned] = .safe := by
  decide

theorem witness_call_init_unknown :
    programVerdict [.inlineFnptrDecl cleanKeywordDecl .unmodeled] = .unknown := by
  decide

theorem witness_leak_alongside_decl_unsafe :
    programVerdict [.allocOwned, .inlineFnptrDecl cleanKeywordDecl .nullConstant] = .unsafeVerdict := by
  decide

theorem witness_unguarded_call_unknown :
    programVerdict [.inlineFnptrDecl cleanKeywordDecl .nullConstant, .unguardedIndirectCall] = .unknown := by
  decide

end QCore.InlineFnptrLocalDecl
