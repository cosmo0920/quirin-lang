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

import QCore.IndirectChainAccess

/-!
# File-scope record roots for bounded member chains (card W44-CHAIN-UNDECLARED-ROOT)

The abstract rule implemented by `TypedAccessModel::read_file_scope_variables`
(`crates/qcore-c-gateway/src/typed_field_access.rs`) and `resolve_root_type` /
`resolve_root_record_array` (`crates/qcore-c-gateway/src/indirect_chain_access.rs`).

Card W44-INDIRECT-CHAIN-ACCESS (`QCore.IndirectChainAccess`) types a chain's
root strictly from the function's own formal/local declarations (`FunctionTypes`).
A bounded member chain whose root is a file-scope record object (`S.L1.F`,
`A[i].F`) or file-scope record pointer (`R->L1->F`, `(*R).L1->F`, `R[i].F`)
was therefore refused with `root-undeclared`.

This card extends root resolution to unshadowed translation-unit file-scope
declarations while preserving every fail-closed boundary and the CTWIN-PUBLISH
publication premise:

1. **Function-scope shadowing priority.** If the function declares the root
   name as a formal or local of any kind (even scalar, opaque, union, or
   different record), the function's declaration shadows file scope and is
   never bypassed.
2. **Readable function declarations.** If the function's own declaration reader
   refused (`!declarationsRead`), shadowing cannot be established, so file-scope
   fallback refuses fail-closed.
3. **Unambiguous, complete, non-union, unqualified file-scope record.** The
   file-scope declaration must be read unambiguously at brace depth 0 (conflicting
   redeclarations collapse to `opaque`), must name a complete, single-definition,
   non-union `struct` (never `union`, incomplete, ambiguous, `volatile`,
   `_Atomic`, `_Thread_local`, or scalar/opaque), and must match the root
   selector (`->` / `(*R).` requires a record pointer; `.` requires a record
   object; `[i].` requires a record pointer or record array).
4. **Publication premise preserved.** Storing a tracked custody identity (a
   tracked pointer or tracked integer descriptor) into a file-scope object or
   into a member of a file-scope object refuses fail-closed:
   - a pointer-valued final member is refused by `lastIsScalar`;
   - a tracked integer descriptor RHS is refused by the descriptor guard;
   - a direct store of a tracked identity into a file-scope object is refused
     by `CTWIN-PUBLISH` (`publicationRefused`);
   - an admitted scalar chain over an unshadowed file-scope root changes no
     custody, status, nullable, unresolved, or field-link state.
-/

namespace QCore.ChainUndeclaredRoot

open QCore.TypedFieldAccess (MemberType TagKind)
open QCore.IndirectScalarAccess (Binding Flags Diagnostic Access)

/-- What the declaration reader classifies a single variable declaration as. -/
inductive RootDeclKind where
  /-- `struct T` (record object). -/
  | record (tag : Nat)
  /-- `struct T *` (record pointer). -/
  | recordPointer (tag : Nat)
  /-- `struct T a[N]` (single-dimension unqualified record array). -/
  | recordArray (tag : Nat)
  /-- Scalar, `union`, `volatile`, `_Atomic`, `_Thread_local`, conflicting
      redeclaration, or any other non-record declaration. -/
  | nonRecord
  deriving DecidableEq, Repr

/-- The root selector syntax of a chain access. -/
inductive RootSelector where
  /-- `R->...` or `(*R). ...` (dereferenced record pointer). -/
  | arrow
  /-- `S. ...` (direct record object). -/
  | dot
  /-- `R[i]. ...` (subscripted record pointer or record array). -/
  | subscript
  deriving DecidableEq, Repr

/-- Syntactic facts of a file-scope record declaration's target struct. -/
structure RecordDef where
  complete : Bool
  singleDefinition : Bool
  nonUnion : Bool
  deriving DecidableEq, Repr

/-- Whether a record definition is complete, unambiguous, and non-union. -/
def recordComplete (r : RecordDef) : Bool :=
  r.complete && r.singleDefinition && r.nonUnion

/-- Outcome of resolving a chain root (`resolve_root_type` /
`resolve_root_record_array`). -/
inductive RootResolution where
  /-- Resolved to a valid struct tag, with whether the root is dereferenced. -/
  | resolved (tag : Nat) (dereferenced : Bool) (fromFileScope : Bool)
  | rootUndeclared
  | rootUntyped
  | incompleteRecord
  deriving DecidableEq, Repr

/-- Match a local/formal declaration against the root selector. -/
def matchLocalDecl (decl : RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) : RootResolution :=
  match decl, sel with
  | .recordPointer tag, .arrow => .resolved tag true false
  | .recordPointer tag, .subscript => .resolved tag true false
  | .record tag, .dot => .resolved tag false false
  | .recordArray tag, .subscript => .resolved tag isFormalArray false
  | _, _ => .rootUntyped

/-- Match a file-scope declaration against the root selector, verifying
completeness, uniqueness, and non-union status of its struct definition. -/
def matchFileScopeDecl (decl : RootDeclKind) (sel : RootSelector)
    (defOf : Nat → RecordDef) : RootResolution :=
  match decl, sel with
  | .recordPointer tag, .arrow =>
    if recordComplete (defOf tag) then .resolved tag true true else .incompleteRecord
  | .recordPointer tag, .subscript =>
    if recordComplete (defOf tag) then .resolved tag true true else .incompleteRecord
  | .record tag, .dot =>
    if recordComplete (defOf tag) then .resolved tag false true else .incompleteRecord
  | .recordArray tag, .subscript =>
    if recordComplete (defOf tag) then .resolved tag false true else .incompleteRecord
  | .record tag, _ =>
    if recordComplete (defOf tag) then .rootUntyped else .incompleteRecord
  | .recordPointer tag, _ =>
    if recordComplete (defOf tag) then .rootUntyped else .incompleteRecord
  | .recordArray tag, _ =>
    if recordComplete (defOf tag) then .rootUntyped else .incompleteRecord
  | .nonRecord, _ => .rootUntyped

/-- Full root resolution combining local/formal declarations (with shadowing
priority) and file-scope fallback. -/
def resolveRoot (declarationsRead : Bool) (localDecl : Option RootDeclKind)
    (fileScopeDecl : Option RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) (defOf : Nat → RecordDef) : RootResolution :=
  if !declarationsRead then
    .rootUndeclared
  else
    match localDecl with
    | some d => matchLocalDecl d sel isFormalArray
    | none =>
      match fileScopeDecl with
      | some fd => matchFileScopeDecl fd sel defOf
      | none => .rootUndeclared

/-- Whether root resolution succeeded. -/
def RootResolution.isResolved : RootResolution → Bool
  | .resolved _ _ _ => true
  | _ => false

/-- Custody/publication classification of a statement involving a file-scope
root. -/
inductive StatementCustody where
  /-- Pure custody-free scalar read, condition, or scalar store. -/
  | custodyFreeScalar
  /-- Direct or indirect store of a tracked pointer identity into a file-scope
      object (`CTWIN-PUBLISH`). -/
  | publishesTrackedPointer
  /-- Store of a tracked integer descriptor (`W43-DESCRIPTOR-RESOURCE-TRACKING`). -/
  | storesTrackedDescriptor
  /-- Pointer-valued final member store (outside scalar chain). -/
  | pointerValuedMember
  deriving DecidableEq, Repr

/-- Complete admission gate for a bounded member chain with file-scope root
resolution. -/
def admitsFileScopeChain (declarationsRead : Bool)
    (localDecl : Option RootDeclKind) (fileScopeDecl : Option RootDeclKind)
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (custody : StatementCustody)
    (rootNeverBound : Bool) : Bool :=
  match resolveRoot declarationsRead localDecl fileScopeDecl sel isFormalArray defOf with
  | .resolved _ deref fromFileScope =>
    let baseChain : ChainedAccess.Chain := {
      chain with
      declarationsRead := declarationsRead
      baseMatches := true
    }
    let syntaxOk := IndirectChainAccess.admitsScalarChain baseChain
    let custodyOk := custody == .custodyFreeScalar
    -- A file-scope root must be never-bound in the body (any tracked store
    -- into it violates publication and marks it risky), and a record-object
    -- root (`!deref`) with pointer links is refused by RECORD-VALUE-NULL-MEMBER-DEREF.
    let rootOk := (!fromFileScope || rootNeverBound) && (deref || rootNeverBound)
    syntaxOk && custodyOk && rootOk
  | _ => false

/-! ## Soundness and fail-closed theorems -/

/-- Unreadable function declarations always refuse fail-closed: shadowing
cannot be determined, so file-scope fallback never fires. -/
theorem unreadable_declarations_refuse
    (localDecl fileScopeDecl : Option RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) (defOf : Nat → RecordDef) :
    resolveRoot false localDecl fileScopeDecl sel isFormalArray defOf = .rootUndeclared := by
  simp [resolveRoot]

/-- A local or parameter declaration of any kind shadows file scope: changing
the file-scope declaration has zero effect on resolution. -/
theorem local_shadows_file_scope
    (declarationsRead : Bool) (d : RootDeclKind)
    (fs1 fs2 : Option RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) (defOf : Nat → RecordDef) :
    resolveRoot declarationsRead (some d) fs1 sel isFormalArray defOf =
    resolveRoot declarationsRead (some d) fs2 sel isFormalArray defOf := by
  cases declarationsRead <;> rfl

/-- A local non-record declaration (e.g. `int g;` or `void *g;`) shadows a
file-scope record declaration and refuses fail-closed. -/
theorem local_non_record_shadows_file_scope_refuses
    (fileScopeDecl : Option RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) (defOf : Nat → RecordDef) :
    (resolveRoot true (some .nonRecord) fileScopeDecl sel isFormalArray defOf).isResolved =
      false := by
  cases sel <;> rfl

/-- An incomplete file-scope struct refuses fail-closed. -/
theorem incomplete_file_scope_struct_refuses
    (tag : Nat) (sel : RootSelector) (isFormalArray : Bool)
    (defOf : Nat → RecordDef) (h : (defOf tag).complete = false) :
    (resolveRoot true none (some (.recordPointer tag)) sel isFormalArray defOf).isResolved =
      false ∧
    (resolveRoot true none (some (.record tag)) sel isFormalArray defOf).isResolved =
      false ∧
    (resolveRoot true none (some (.recordArray tag)) sel isFormalArray defOf).isResolved =
      false := by
  refine ⟨?_, ?_, ?_⟩ <;> cases sel <;> simp [resolveRoot, matchFileScopeDecl, recordComplete, h, RootResolution.isResolved]

/-- An ambiguous (multiply defined) file-scope struct refuses fail-closed. -/
theorem ambiguous_file_scope_struct_refuses
    (tag : Nat) (sel : RootSelector) (isFormalArray : Bool)
    (defOf : Nat → RecordDef) (h : (defOf tag).singleDefinition = false) :
    (resolveRoot true none (some (.recordPointer tag)) sel isFormalArray defOf).isResolved =
      false ∧
    (resolveRoot true none (some (.record tag)) sel isFormalArray defOf).isResolved =
      false := by
  refine ⟨?_, ?_⟩ <;> cases sel <;> simp [resolveRoot, matchFileScopeDecl, recordComplete, h, RootResolution.isResolved]

/-- A union file-scope record refuses fail-closed. -/
theorem union_file_scope_record_refuses
    (tag : Nat) (sel : RootSelector) (isFormalArray : Bool)
    (defOf : Nat → RecordDef) (h : (defOf tag).nonUnion = false) :
    (resolveRoot true none (some (.recordPointer tag)) sel isFormalArray defOf).isResolved =
      false ∧
    (resolveRoot true none (some (.record tag)) sel isFormalArray defOf).isResolved =
      false := by
  refine ⟨?_, ?_⟩ <;> cases sel <;> simp [resolveRoot, matchFileScopeDecl, recordComplete, h, RootResolution.isResolved]

/-- A non-record / untyped / conflicting / volatile / atomic file-scope
declaration refuses fail-closed. -/
theorem non_record_file_scope_refuses
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef) :
    resolveRoot true none (some .nonRecord) sel isFormalArray defOf = .rootUntyped := by
  cases sel <;> rfl

/-- Selector mismatch on a file-scope root refuses fail-closed (`S->f` on a
record object, `R.f` on a record pointer). -/
theorem selector_mismatch_refuses
    (tag : Nat) (isFormalArray : Bool) (defOf : Nat → RecordDef) :
    (resolveRoot true none (some (.record tag)) .arrow isFormalArray defOf).isResolved = false ∧
    (resolveRoot true none (some (.recordPointer tag)) .dot isFormalArray defOf).isResolved = false := by
  constructor <;> simp [resolveRoot, matchFileScopeDecl] <;>
    split <;> rfl

/-- Publication premise: storing a tracked pointer identity into a file-scope
object refuses fail-closed. -/
theorem publishes_tracked_pointer_refuses
    (declarationsRead : Bool) (localDecl fileScopeDecl : Option RootDeclKind)
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (rootNeverBound : Bool) :
    admitsFileScopeChain declarationsRead localDecl fileScopeDecl sel isFormalArray
      defOf chain .publishesTrackedPointer rootNeverBound = false := by
  unfold admitsFileScopeChain
  cases resolveRoot declarationsRead localDecl fileScopeDecl sel isFormalArray defOf <;> simp

/-- Publication premise: storing a tracked integer descriptor into a file-scope
chain member refuses fail-closed. -/
theorem stores_tracked_descriptor_refuses
    (declarationsRead : Bool) (localDecl fileScopeDecl : Option RootDeclKind)
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (rootNeverBound : Bool) :
    admitsFileScopeChain declarationsRead localDecl fileScopeDecl sel isFormalArray
      defOf chain .storesTrackedDescriptor rootNeverBound = false := by
  unfold admitsFileScopeChain
  cases resolveRoot declarationsRead localDecl fileScopeDecl sel isFormalArray defOf <;> simp

/-- Pointer-valued final member on a file-scope chain refuses fail-closed. -/
theorem pointer_valued_member_refuses
    (declarationsRead : Bool) (localDecl fileScopeDecl : Option RootDeclKind)
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (rootNeverBound : Bool) :
    admitsFileScopeChain declarationsRead localDecl fileScopeDecl sel isFormalArray
      defOf chain .pointerValuedMember rootNeverBound = false := by
  unfold admitsFileScopeChain
  cases resolveRoot declarationsRead localDecl fileScopeDecl sel isFormalArray defOf <;> simp

/-- A file-scope root that is bound/assigned in the body (`rootNeverBound = false`)
refuses fail-closed. -/
theorem bound_file_scope_root_refuses
    (fileScopeDecl : Option RootDeclKind) (sel : RootSelector)
    (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (custody : StatementCustody) :
    admitsFileScopeChain true none fileScopeDecl sel isFormalArray
      defOf chain custody false = false := by
  unfold admitsFileScopeChain
  cases fileScopeDecl with
  | none => rfl
  | some fd =>
    cases fd <;> cases sel <;> simp only [resolveRoot, matchFileScopeDecl]
    all_goals first | rfl | (cases h : recordComplete (defOf _) <;> simp)

/-- Depth bound: a chain exceeding `ChainedAccess.limit` (4) refuses even on a
valid file-scope root. -/
theorem depth_beyond_limit_refuses
    (declarationsRead : Bool) (localDecl fileScopeDecl : Option RootDeclKind)
    (sel : RootSelector) (isFormalArray : Bool) (defOf : Nat → RecordDef)
    (chain : ChainedAccess.Chain) (custody : StatementCustody)
    (rootNeverBound : Bool)
    (hdepth : ChainedAccess.limit < chain.links.length) :
    admitsFileScopeChain declarationsRead localDecl fileScopeDecl sel isFormalArray
      defOf chain custody rootNeverBound = false := by
  unfold admitsFileScopeChain
  cases resolveRoot declarationsRead localDecl fileScopeDecl sel isFormalArray defOf with
  | resolved tag deref fromFS =>
    have hnot : ¬ (chain.links.length ≤ ChainedAccess.limit) := Nat.not_le.mpr hdepth
    simp [IndirectChainAccess.admitsScalarChain, hnot]
  | _ => rfl

/-- Frame preservation: an admitted file-scope scalar chain preserves every
resource status, nullable marker, unresolved marker, and field link on the
underlying `IndirectChainAccess` transfer. -/
theorem admitted_file_scope_chain_preserves_resources
    (st : IndirectChainAccess.State) (a : Access)
    (chains : List IndirectChainAccess.Obligation) :
    (IndirectChainAccess.transfer st a chains).1.base.status = st.base.status ∧
    (IndirectChainAccess.transfer st a chains).1.base.nullable = st.base.nullable ∧
    (IndirectChainAccess.transfer st a chains).1.base.unresolved = st.base.unresolved ∧
    (IndirectChainAccess.transfer st a chains).1.fieldLink = st.fieldLink := by
  simp [IndirectChainAccess.transfer, IndirectScalarAccess.transfer]

/-! ## Non-vacuity witnesses -/

private def sampleCompleteDef (_ : Nat) : RecordDef :=
  { complete := true, singleDefinition := true, nonUnion := true }

private def sampleCompleteRecord : QCore.TypedFieldAccess.RecordFacts :=
  { kind := .recordTag, unique := true, complete := true }

private def sampleScalarChain : ChainedAccess.Chain :=
  { declarationsRead := true
    baseMatches := true
    baseBound := false
    continuesAfterLast := false
    links :=
      [ { record := sampleCompleteRecord
          member := .pointer
          qualified := false
          continuable := true }
      , { record := sampleCompleteRecord
          member := .scalar
          qualified := false
          continuable := false } ] }

/-- Witness: an unshadowed file-scope record pointer chain (`g_ptr->b->k`) is
admitted. -/
theorem witness_file_scope_record_pointer_admitted :
    admitsFileScopeChain true none (some (.recordPointer 1)) .arrow false
      sampleCompleteDef sampleScalarChain .custodyFreeScalar true = true := by
  decide

/-- Witness: an unshadowed file-scope record object chain (`g_obj.inner.n`) is
admitted. -/
theorem witness_file_scope_record_object_admitted :
    admitsFileScopeChain true none (some (.record 1)) .dot false
      sampleCompleteDef sampleScalarChain .custodyFreeScalar true = true := by
  decide

/-- Witness: an unshadowed file-scope record array chain (`g_arr[i].k`) is
admitted. -/
theorem witness_file_scope_record_array_admitted :
    admitsFileScopeChain true none (some (.recordArray 1)) .subscript false
      sampleCompleteDef sampleScalarChain .custodyFreeScalar true = true := by
  decide

/-- Witness: a file-scope record pointer shadowed by a local scalar is refused. -/
theorem witness_shadowed_file_scope_refused :
    admitsFileScopeChain true (some .nonRecord) (some (.recordPointer 1)) .arrow false
      sampleCompleteDef sampleScalarChain .custodyFreeScalar true = false := by
  decide

end QCore.ChainUndeclaredRoot
