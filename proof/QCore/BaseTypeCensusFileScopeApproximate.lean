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
# Card `BASE-TYPE-CENSUS-FILE-SCOPE-APPROXIMATE`: one-sided conservative under-reporting of the file-scope name table

Formalizes the fail-closed soundness and one-sided census-split properties of
`TypedAccessModel`'s file-scope declaration reader (`file_scope_names` /
`read_file_scope_variables` in `crates/qcore-c-gateway/src/typed_field_access.rs`)
and its census classification (`UndeclaredKind::FileScopeDeclaration` vs
`UndeclaredKind::Unknown` in `crates/qcore-c-gateway/src/indirect_census.rs`).

## Background (from `BASE-TYPE-READER-CENSUS`, wave 37)

To separate `NotDeclared/FileScopeDeclaration` (161 leaves) from
`NotDeclared/Unknown` (69 leaves) without introducing a second type reader that
could silently disagree with the first, `TypedAccessModel::read` builds its
file-scope name table (`census_file_scope`) and file-scope object table
(`file_scope_variables`) using the **same** `is_declaration_candidate` /
`statement_end` / `read_declaration` reader that function bodies use.

The consequence is that any file-scope declaration that reader refuses to read
(e.g., inline aggregate definitions carrying `{`/`}`, parenthesized or
`_Atomic(...)` declarators carrying `(`/`)`, bitfields carrying `:`, or
attribute/macro-prefixed forms failing `is_declaration_candidate`) is absent
from the table.

Under hard invariant 1 (fail-closed) and §L21.2 (verdict lattice):

1. **One-sided under-reporting (no false positives).** Every name admitted into
   the reader's file-scope name table is a genuine file-scope object
   declaration (`inReaderFileScopeTable s = true → isTrueFileScopeObject s = true`).
   Function prototypes/definitions carry `(` and never enter the table.
2. **Directional census-split bound.** Any disagreement between the reader's
   `UndeclaredKind` split and a Clang-derived oracle shifts mass strictly from
   `FileScopeDeclaration` to `Unknown`:
   - `countFileScope reader ≤ countFileScope oracle` (lower bound),
   - `countUnknown oracle ≤ countUnknown reader` (upper bound),
   - `countFileScope + countUnknown` is invariant.
3. **Fail-closed base-type resolution (never fabricates a base type).**
   Under-reporting a file-scope declaration leaves `file_scope_declared_type`
   as `None`, which resolves to `RootUndeclared` (never a fabricated `Record`
   or `RecordPointer`). Unions and conflicting redeclarations collapse to
   `Opaque` (`RootUntyped`), incomplete structs resolve to `IncompleteRecord`,
   and an unreadable function never consults file-scope declarations at all.
4. **Analyzer verdict soundness and census independence.**
   - Every under-reported, union, conflicting, or incomplete file-scope root
     keeps the combined verdict non-`Safe` (`Unknown` when custody is clean,
     `Unsafe` when custody leaks).
   - `census_file_scope` is census-only and never enters the verdict decision,
     so census approximation cannot alter any `Safe` / `Unknown` / `Unsafe`
     verdict.
   - Recognized, complete, non-union file-scope struct declarations admit
     `Safe` when custody is clean and preserve `Unsafe` on leaks.

Paired with:
* `crates/qcore-c-gateway/src/typed_field_access.rs`
  (`read_file_scope_variables`, `file_scope_names`, `read_declaration`,
  `unreadable_declarator_token`, `record_variable`)
* `crates/qcore-c-gateway/src/indirect_census.rs`
  (`base_cause`, `UndeclaredKind::FileScopeDeclaration`, `UndeclaredKind::Unknown`)
* `crates/qcore-c-gateway/src/indirect_chain_access.rs` (`resolve_root_type`)
* `crates/qcore-c-gateway/tests/base_type_census_file_scope_approximate.rs`
-/

namespace QCore.BaseTypeCensusFileScopeApproximate

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value analysis verdict ordered `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank of a verdict. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join `a ⊔ b` under `safe < pending < unknown < unsafe_`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_never_safe (b : Verdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinVerdict_right_unknown_never_safe (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinVerdict_unsafe_dominates_left (b : Verdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

theorem joinVerdict_unsafe_dominates_right (a : Verdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

/-! ## 2. File-scope declaration forms and the single shared reader -/

/-- Representative file-scope declaration forms encountered at brace depth 0
    in a preprocessed C11 translation unit. -/
inductive FileScopeDeclShape where
  /-- `struct TAG g;` with completeness flag for `TAG`. -/
  | structObject (tag : String) (complete : Bool)
  /-- `struct TAG *g;` with completeness flag for `TAG`. -/
  | structPointerObject (tag : String) (complete : Bool)
  /-- `int g;` (builtin scalar object). -/
  | scalarObject
  /-- `union U g;` (union object: read as `Opaque`). -/
  | unionObject
  /-- Redeclared at file scope with disagreeing types (collapses to `Opaque`). -/
  | conflictingRedeclaration
  /-- `struct TAG { ... } g;` (carries `{`/`}`, refused by `unreadable_declarator_token`). -/
  | inlineTaggedStructObject
  /-- `struct { ... } g;` (carries `{`/`}`, refused by `unreadable_declarator_token`). -/
  | inlineAnonStructObject
  /-- `struct TAG (*g)[N];` or `_Atomic(struct TAG *) g;` (carries `(`/`)`). -/
  | parenthesizedDeclarator
  /-- Bitfield or macro/attribute-prefixed form failing `is_declaration_candidate` or carrying `:`. -/
  | unreadableCandidate
  /-- `struct TAG *f(void);` or function definition (carries `(`, not an object). -/
  | functionPrototypeOrDef
  deriving DecidableEq, Repr

/-- Declared type recorded by `TypedAccessModel`'s shared declaration reader. -/
inductive DeclaredType where
  | record (tag : String)
  | recordPointer (tag : String)
  | scalar
  | opaque_
  deriving DecidableEq, Repr

/-- Whether `s` is a true file-scope **object** declaration according to Clang.
    Only function prototypes/definitions are excluded. -/
def isTrueFileScopeObject : FileScopeDeclShape → Bool
  | .functionPrototypeOrDef => false
  | _ => true

/-- Result of running the shared `is_declaration_candidate` / `statement_end` /
    `read_declaration` reader on a file-scope declaration at brace depth 0.
    Unreadable declarators return `none` and enter neither
    `file_scope_variables` nor `census_file_scope`. -/
def readFileScopeDecl : FileScopeDeclShape → Option DeclaredType
  | .structObject tag _ => some (.record tag)
  | .structPointerObject tag _ => some (.recordPointer tag)
  | .scalarObject => some .scalar
  | .unionObject => some .opaque_
  | .conflictingRedeclaration => some .opaque_
  | .inlineTaggedStructObject => none
  | .inlineAnonStructObject => none
  | .parenthesizedDeclarator => none
  | .unreadableCandidate => none
  | .functionPrototypeOrDef => none

/-- Membership in `TypedAccessModel.census_file_scope` (`file_scope_names`),
    which records every name accepted by `read_declaration` at brace depth 0. -/
def inReaderFileScopeTable (s : FileScopeDeclShape) : Bool :=
  (readFileScopeDecl s).isSome

/-- **No false positives (subset property):** every name admitted into the
    reader's file-scope table is a genuine file-scope object declaration. -/
theorem reader_table_subset_true_objects (s : FileScopeDeclShape) :
    inReaderFileScopeTable s = true → isTrueFileScopeObject s = true := by
  cases s <;> simp [inReaderFileScopeTable, readFileScopeDecl, isTrueFileScopeObject]

/-- Function prototypes and definitions never enter the file-scope object table. -/
theorem function_prototype_excluded_from_file_scope_table :
    inReaderFileScopeTable .functionPrototypeOrDef = false := rfl

/-- Inline tagged struct declarators (`struct S { ... } g;`) are true
    file-scope objects that the reader under-reports. -/
theorem inline_tagged_struct_under_reported :
    isTrueFileScopeObject .inlineTaggedStructObject = true ∧
    inReaderFileScopeTable .inlineTaggedStructObject = false := ⟨rfl, rfl⟩

/-- Inline anonymous struct declarators (`struct { ... } g;`) are true
    file-scope objects that the reader under-reports. -/
theorem inline_anon_struct_under_reported :
    isTrueFileScopeObject .inlineAnonStructObject = true ∧
    inReaderFileScopeTable .inlineAnonStructObject = false := ⟨rfl, rfl⟩

/-- Parenthesized / `_Atomic(...)` declarators are true file-scope objects
    that the reader under-reports. -/
theorem parenthesized_declarator_under_reported :
    isTrueFileScopeObject .parenthesizedDeclarator = true ∧
    inReaderFileScopeTable .parenthesizedDeclarator = false := ⟨rfl, rfl⟩

/-- Unreadable declaration candidates are true file-scope objects that the
    reader under-reports. -/
theorem unreadable_candidate_under_reported :
    isTrueFileScopeObject .unreadableCandidate = true ∧
    inReaderFileScopeTable .unreadableCandidate = false := ⟨rfl, rfl⟩

/-! ## 3. One-sided census split (`FileScopeDeclaration` vs `Unknown`) -/

/-- Mirrors `indirect_census::UndeclaredKind`. -/
inductive UndeclaredKind where
  | enumConstant
  | fileScopeDeclaration
  | unknown
  deriving DecidableEq, Repr

/-- Mirrors the `None => BaseTypeCause::NotDeclared(...)` branch of
    `indirect_census::base_cause`. -/
def classifyUndeclared (isEnum : Bool) (inFileScope : Bool) : UndeclaredKind :=
  if isEnum then
    .enumConstant
  else if inFileScope then
    .fileScopeDeclaration
  else
    .unknown

/-- **No over-reporting of `FileScopeDeclaration`:** whenever the reader
    classifies a leaf as `FileScopeDeclaration`, a Clang-derived oracle also
    classifies it as `FileScopeDeclaration`. -/
theorem census_never_over_reports_file_scope
    (isEnum inReader inOracle : Bool)
    (hSub : inReader = true → inOracle = true)
    (hCls : classifyUndeclared isEnum inReader = .fileScopeDeclaration) :
    classifyUndeclared isEnum inOracle = .fileScopeDeclaration := by
  cases isEnum with
  | true => simp [classifyUndeclared] at hCls
  | false =>
    cases inReader with
    | false => simp [classifyUndeclared] at hCls
    | true =>
      have hOr : inOracle = true := hSub rfl
      simp [classifyUndeclared, hOr]

/-- **Every truly unknown leaf remains `Unknown`:** if the oracle classifies a
    leaf as `Unknown`, the reader also classifies it as `Unknown`. -/
theorem census_preserves_true_unknown
    (isEnum inReader inOracle : Bool)
    (hSub : inReader = true → inOracle = true)
    (hCls : classifyUndeclared isEnum inOracle = .unknown) :
    classifyUndeclared isEnum inReader = .unknown := by
  cases isEnum with
  | true => simp [classifyUndeclared] at hCls
  | false =>
    cases inOracle with
    | true => simp [classifyUndeclared] at hCls
    | false =>
      cases inReader with
      | false => rfl
      | true => exact absurd (hSub rfl) (by decide)

/-- **Strict one-sidedness of disagreement:** if the reader's `UndeclaredKind`
    differs from the oracle's, the reader necessarily reports `Unknown` where
    the oracle reports `FileScopeDeclaration`. -/
theorem census_disagreement_strictly_toward_unknown
    (isEnum inReader inOracle : Bool)
    (hSub : inReader = true → inOracle = true)
    (hNe : classifyUndeclared isEnum inReader ≠ classifyUndeclared isEnum inOracle) :
    classifyUndeclared isEnum inReader = .unknown ∧
    classifyUndeclared isEnum inOracle = .fileScopeDeclaration := by
  cases isEnum with
  | true => exact absurd rfl hNe
  | false =>
    cases inReader with
    | true =>
      have hOr : inOracle = true := hSub rfl
      rw [hOr] at hNe
      exact absurd rfl hNe
    | false =>
      cases inOracle with
      | false => exact absurd rfl hNe
      | true => exact ⟨rfl, rfl⟩

/-! ### List-level cardinality bounds over a census leaf population -/

/-- Count of non-enum undeclared leaves classified as `FileScopeDeclaration`
    under predicate `pred`. -/
def countFileScope (pred : FileScopeDeclShape → Bool) : List FileScopeDeclShape → Nat
  | [] => 0
  | s :: rest => (if pred s then 1 else 0) + countFileScope pred rest

/-- Count of non-enum undeclared leaves classified as `Unknown` under
    predicate `pred`. -/
def countUnknown (pred : FileScopeDeclShape → Bool) : List FileScopeDeclShape → Nat
  | [] => 0
  | s :: rest => (if pred s then 0 else 1) + countUnknown pred rest

/-- `FileScopeDeclaration` and `Unknown` partition the non-enum undeclared
    leaf population. -/
theorem census_counts_partition_total
    (pred : FileScopeDeclShape → Bool) (xs : List FileScopeDeclShape) :
    countFileScope pred xs + countUnknown pred xs = xs.length := by
  induction xs with
  | nil => rfl
  | cons s rest ih =>
    cases h : pred s <;> simp [countFileScope, countUnknown, h] <;> omega

/-- **Lower bound on `FileScopeDeclaration`:** the reader's file-scope count
    never exceeds the Clang-derived oracle's file-scope count. -/
theorem reader_file_scope_count_le_true (xs : List FileScopeDeclShape) :
    countFileScope inReaderFileScopeTable xs ≤ countFileScope isTrueFileScopeObject xs := by
  induction xs with
  | nil => exact Nat.le_refl 0
  | cons s rest ih =>
    simp only [countFileScope]
    have hSub := reader_table_subset_true_objects s
    cases hr : inReaderFileScopeTable s with
    | false =>
      cases ht : isTrueFileScopeObject s <;> simp <;> omega
    | true =>
      have ht : isTrueFileScopeObject s = true := hSub hr
      simp [ht]
      exact ih

/-- **Upper bound on `Unknown`:** the reader's `Unknown` count is always at
    least the Clang-derived oracle's `Unknown` count. -/
theorem reader_unknown_count_ge_true (xs : List FileScopeDeclShape) :
    countUnknown isTrueFileScopeObject xs ≤ countUnknown inReaderFileScopeTable xs := by
  have hPartR := census_counts_partition_total inReaderFileScopeTable xs
  have hPartT := census_counts_partition_total isTrueFileScopeObject xs
  have hLe := reader_file_scope_count_le_true xs
  omega

/-- **Total undeclared mass is invariant** across reader and oracle. -/
theorem census_total_invariant (xs : List FileScopeDeclShape) :
    countFileScope inReaderFileScopeTable xs + countUnknown inReaderFileScopeTable xs =
    countFileScope isTrueFileScopeObject xs + countUnknown isTrueFileScopeObject xs := by
  rw [census_counts_partition_total, census_counts_partition_total]

/-! ## 4. Fail-closed base-type resolution and analyzer verdict soundness -/

/-- Outcome of `indirect_chain_access::resolve_root_type`. -/
inductive RootResolution where
  | resolvedRecord (tag : String)
  | resolvedRecordPointer (tag : String)
  | rootUntyped
  | rootUndeclared
  | incompleteRecord
  deriving DecidableEq, Repr

/-- Whether a file-scope declaration shape carries a complete, non-union struct
    definition (`record_definition_is_chain_readable`). -/
def fileScopeRecordComplete : FileScopeDeclShape → Bool
  | .structObject _ complete => complete
  | .structPointerObject _ complete => complete
  | _ => false

/-- Mirrors `indirect_chain_access::resolve_root_type`:
    1. Local/formal declarations take precedence when present.
    2. If the function's own declarations are unreadable (`funcReadable = false`),
       file-scope declarations are never consulted (`rootUndeclared`).
    3. Otherwise, only an unambiguous, readable, complete, non-union file-scope
       record or record-pointer declaration resolves. Everything else refuses
       fail-closed (`rootUntyped`, `incompleteRecord`, or `rootUndeclared`). -/
def resolveFileScopeRoot
    (funcReadable : Bool)
    (localDecl : Option DeclaredType)
    (fileDecl : Option FileScopeDeclShape) : RootResolution :=
  match localDecl with
  | some (.record tag) => .resolvedRecord tag
  | some (.recordPointer tag) => .resolvedRecordPointer tag
  | some .scalar => .rootUntyped
  | some .opaque_ => .rootUntyped
  | none =>
    if !funcReadable then
      .rootUndeclared
    else
      match fileDecl with
      | none => .rootUndeclared
      | some shape =>
        match readFileScopeDecl shape with
        | some (.record tag) =>
          if fileScopeRecordComplete shape then .resolvedRecord tag else .incompleteRecord
        | some (.recordPointer tag) =>
          if fileScopeRecordComplete shape then .resolvedRecordPointer tag else .incompleteRecord
        | some .scalar => .rootUntyped
        | some .opaque_ => .rootUntyped
        | none => .rootUndeclared

/-- An unreadable function never consults the file-scope table. -/
theorem unreadable_function_never_consults_file_scope
    (fileDecl : Option FileScopeDeclShape) :
    resolveFileScopeRoot false none fileDecl = .rootUndeclared := rfl

/-- Any file-scope declaration refused by `readFileScopeDecl` resolves to
    `rootUndeclared` and never fabricates a `Record` or `RecordPointer`. -/
theorem unreadable_file_scope_resolves_undeclared
    (funcReadable : Bool) (shape : FileScopeDeclShape)
    (hNone : readFileScopeDecl shape = none) :
    resolveFileScopeRoot funcReadable none (some shape) = .rootUndeclared := by
  cases funcReadable with
  | false => rfl
  | true => simp [resolveFileScopeRoot, hNone]

/-- A file-scope union declaration never resolves to a record base type. -/
theorem union_file_scope_refused (funcReadable : Bool) :
    resolveFileScopeRoot funcReadable none (some .unionObject) =
      if funcReadable then .rootUntyped else .rootUndeclared := by
  cases funcReadable <;> rfl

/-- A conflicting file-scope redeclaration collapses to `Opaque` and never
    resolves to a record base type. -/
theorem conflicting_file_scope_refused (funcReadable : Bool) :
    resolveFileScopeRoot funcReadable none (some .conflictingRedeclaration) =
      if funcReadable then .rootUntyped else .rootUndeclared := by
  cases funcReadable <;> rfl

/-- An incomplete file-scope struct declaration refuses as `incompleteRecord`. -/
theorem incomplete_struct_file_scope_refused (tag : String) :
    resolveFileScopeRoot true none (some (.structObject tag false)) = .incompleteRecord := rfl

/-- A recognized, complete, non-union file-scope struct resolves to
    `resolvedRecord`. -/
theorem complete_struct_file_scope_resolves (tag : String) :
    resolveFileScopeRoot true none (some (.structObject tag true)) = .resolvedRecord tag := rfl

/-- A recognized, complete, non-union file-scope struct pointer resolves to
    `resolvedRecordPointer`. -/
theorem complete_struct_pointer_file_scope_resolves (tag : String) :
    resolveFileScopeRoot true none (some (.structPointerObject tag true)) =
      .resolvedRecordPointer tag := rfl

/-- Combined gateway verdict for an access through `res` in a function whose
    custody analysis yields `custody`. Refused root resolutions join with
    `Verdict.unknown`, so they can never certify `Safe` while still preserving
    any `Unsafe` custody violation. -/
def analyzeFileScopeAccess (res : RootResolution) (custody : Verdict) : Verdict :=
  match res with
  | .resolvedRecord _ | .resolvedRecordPointer _ => custody
  | .rootUntyped | .rootUndeclared | .incompleteRecord => joinVerdict .unknown custody

/-- **Fail-closed soundness of under-reporting:** an under-reported file-scope
    declaration (`readFileScopeDecl shape = none`) can NEVER produce `Safe`. -/
theorem under_reported_file_scope_never_safe
    (funcReadable : Bool) (shape : FileScopeDeclShape) (custody : Verdict)
    (hNone : readFileScopeDecl shape = none) :
    analyzeFileScopeAccess (resolveFileScopeRoot funcReadable none (some shape)) custody ≠ .safe := by
  rw [unreadable_file_scope_resolves_undeclared funcReadable shape hNone]
  exact joinVerdict_unknown_never_safe custody

/-- **Leak preservation under under-reporting:** a custody `Unsafe` violation
    remains `Unsafe` even when a file-scope declaration is under-reported. -/
theorem under_reported_file_scope_preserves_leak
    (funcReadable : Bool) (shape : FileScopeDeclShape)
    (hNone : readFileScopeDecl shape = none) :
    analyzeFileScopeAccess (resolveFileScopeRoot funcReadable none (some shape)) .unsafe_ =
      .unsafe_ := by
  rw [unreadable_file_scope_resolves_undeclared funcReadable shape hNone]
  exact joinVerdict_unsafe_dominates_right .unknown

/-- **Recognized positive control:** a complete, non-union file-scope struct
    declaration with clean custody certifies `Safe`. -/
theorem recognized_complete_file_scope_admits_safe (tag : String) :
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some (.structObject tag true))) .safe = .safe := rfl

/-- **Recognized leak preservation:** a complete, non-union file-scope struct
    declaration with a custody leak stays `Unsafe`. -/
theorem recognized_complete_file_scope_preserves_leak (tag : String) :
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some (.structObject tag true))) .unsafe_ = .unsafe_ := rfl

/-- **Census-only isolation:** `census_file_scope` is never consulted by
    verdict computation; flipping any census membership bit leaves the
    analyzer verdict identical. -/
def verdictIgnoringCensus (_inCensus : Bool) (res : RootResolution) (custody : Verdict) :
    Verdict :=
  analyzeFileScopeAccess res custody

theorem census_approximation_independent_of_verdict
    (inCensusA inCensusB : Bool) (res : RootResolution) (custody : Verdict) :
    verdictIgnoringCensus inCensusA res custody =
    verdictIgnoringCensus inCensusB res custody := rfl

/-! ## 5. Concrete control matrix -/

/-- Concrete matrix matching the wave-37 census and LLP64 integration tests:
    1. Inline anonymous struct file-scope object is under-reported and stays `Unknown`.
    2. Inline tagged struct file-scope object is under-reported and stays `Unknown`.
    3. Parenthesized / `_Atomic(...)` file-scope declarator is under-reported and stays `Unknown`.
    4. Union file-scope object is recorded `Opaque` and stays `Unknown`.
    5. Recognized complete file-scope struct certifies `Safe` with clean custody
       and `Unsafe` on a custody leak.
    6. On a mixed 5-leaf sample, reader `FileScopeDeclaration` count (2) ≤ oracle (5)
       and reader `Unknown` count (3) ≥ oracle (0), with identical total (5). -/
theorem control_base_type_census_file_scope_matrix :
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some .inlineAnonStructObject)) .safe = .unknown ∧
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some .inlineTaggedStructObject)) .safe = .unknown ∧
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some .parenthesizedDeclarator)) .safe = .unknown ∧
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some .unionObject)) .safe = .unknown ∧
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some (.structObject "box_s" true))) .safe = .safe ∧
    analyzeFileScopeAccess
      (resolveFileScopeRoot true none (some (.structObject "box_s" true))) .unsafe_ = .unsafe_ ∧
    let sample : List FileScopeDeclShape :=
      [ .structObject "box_s" true
      , .unionObject
      , .inlineAnonStructObject
      , .inlineTaggedStructObject
      , .parenthesizedDeclarator ]
    countFileScope inReaderFileScopeTable sample = 2 ∧
    countFileScope isTrueFileScopeObject sample = 5 ∧
    countUnknown inReaderFileScopeTable sample = 3 ∧
    countUnknown isTrueFileScopeObject sample = 0 := by
  decide

end QCore.BaseTypeCensusFileScopeApproximate
