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

import QCore.TypedSourceOperators

/-!
# Route T consumer admissions boundary (card CG01-T-CONSUMER-ADMISSIONS)

Formalizes the fail-closed conformance boundary on Route T
(`crates/qcore-c-gateway/src/typed_source.rs` and
`crates/qcore-c-gateway/src/typed_source_nodes.rs`, gateway rule 10r):

* **Legacy production import sites** pass `NodeAdmission::LEGACY` (`[]`) and
  admit only the pre-CG01 scalar/pointer/call grammar (`legacyScalarOp`,
  `legacyPointerOp`, `legacyCall`, `legacyIntLiteral`,
  `legacyStringPtrDecay`).
* **CG01 operator and literal nodes** (`binary -`, `<=`, `>=`, `^`, `<<`, `>>`,
  `unary +`, `~`, compound assignments `+=`..`|=`, `FloatingLiteral`,
  `CharacterLiteral`) are refused by name under `NodeAdmission::LEGACY` and
  admitted only when a consumer supplies a `valid` `NodeAdmission` that lists
  the node with a classification permitted by its intrinsic `Facts` (no
  fault-bearing or storing node may be `custodyNeutral`).
* **CG02 value forms** (comma, assignment value, compound assignment value,
  pre/post increment and decrement), **unmodeled expression forms**
  (`ConditionalOperator`), **extension literals** (`ImaginaryLiteral`), and
  **non-profile local declarations** (`double d = 1.5;`, `char s[] = "hi";`)
  are refused fail-closed by name under EVERY `NodeAdmission`.
* Every refusal maps to `Verdict.unknown` (never `Verdict.safe`), and any
  refused node anywhere in a function body refuses the entire body.

Every theorem is audited in `proof/AuditRouteTConsumerAdmissions.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.RouteTConsumerAdmissions

open QCore.TypedSourceOperators

/-! ## Route T consumer node classification -/

/-- Expression, literal, and statement forms encountered by Route T's
`Importer::expression` / `extended_expression` / `statement`. -/
inductive ConsumerNodeKind where
  /-- Legacy scalar binary/unary operator (`+`, `*`, `&`, `|`, `==`, `!`, etc.). -/
  | legacyScalarOp
  /-- Legacy pointer dereference / address-of / null comparison. -/
  | legacyPointerOp
  /-- Legacy direct call expression (`q_alloc()`, `q_free(p)`). -/
  | legacyCall
  /-- Legacy integer literal (`0`, `1`, ...). -/
  | legacyIntLiteral
  /-- Legacy string literal in admitted pointer-decay position (`q_log("ok")`). -/
  | legacyStringPtrDecay
  /-- CG01 binary operator (`-`, `<=`, `>=`, `^`, `<<`, `>>`). -/
  | cg01Binary (op : String)
  /-- CG01 unary operator (`+`, `~`). -/
  | cg01Unary (op : String)
  /-- CG01 compound assignment statement (`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `^=`, `|=`). -/
  | cg01CompoundStmt (op : String)
  /-- CG01 floating literal (`1.5`). -/
  | cg01FloatingLiteral
  /-- CG01 character literal (`'a'`). -/
  | cg01CharacterLiteral
  /-- CG02 comma operator (`(a, b)`). -/
  | cg02Comma
  /-- CG02 assignment in value position (`y = (x = 1)`). -/
  | cg02AssignValue
  /-- CG02 compound assignment in value position (`y = (x += 1)`). -/
  | cg02CompoundValue
  /-- CG02 pre/post increment or decrement in value position (`++x`, `x++`, `--x`, `x--`). -/
  | cg02IncDecValue (form : String)
  /-- Unmodeled conditional operator (`c ? a : b` / `c ?: b`). -/
  | conditionalOp
  /-- Extension complex imaginary literal (`1.0i`, refused by CG30). -/
  | imaginaryLiteral
  /-- String literal initializing a local char array (`char s[] = "hi";`). -/
  | stringLiteralArrayInit
  /-- Floating local declaration (`double d = 1.5;`). -/
  | floatingLocalDecl
  deriving DecidableEq, Repr

/-- Named fail-closed refusal reasons emitted by Route T. -/
inductive ConsumerRefusal where
  /-- `"typed-source node `<spelling>` is not classified by the <consumer>"` -/
  | unclassifiedCG01 (spelling : String)
  /-- `"typed-source value form `<form>` is decided by no typed-source consumer (CG02)"` -/
  | cg02ValueForm (form : String)
  /-- `"unmodeled callback expression ConditionalOperator"` -/
  | unmodeledConditional
  /-- CG30 complex extension refusal for `ImaginaryLiteral`. -/
  | complexExtensionImaginary
  /-- `"local outside scalar/pointer callback profile"` -/
  | localOutsideScalarPointerProfile
  /-- Consumer supplied an invalid `NodeAdmission` (rejected by `validate`). -/
  | invalidAdmission
  deriving DecidableEq, Repr

/-- Route T import outcome for a node or function body. -/
inductive ConsumerOutcome where
  | admitted
  | refused (reason : ConsumerRefusal)
  deriving DecidableEq, Repr

/-- Consumer verdict derived from a Route T import outcome. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Canonical CG01 spelling for a CG01 node kind, if applicable. -/
def cg01Spelling : ConsumerNodeKind → Option String
  | .cg01Binary op => some ("binary " ++ op)
  | .cg01Unary op => some ("unary " ++ op)
  | .cg01CompoundStmt op => some ("compound " ++ op)
  | .cg01FloatingLiteral => some "literal floating"
  | .cg01CharacterLiteral => some "literal character"
  | _ => none

/-- Route T's fail-closed classification of one node under consumer `Admission`. -/
def classifyNode (a : Admission) (n : ConsumerNodeKind) : ConsumerOutcome :=
  if !valid a then
    .refused .invalidAdmission
  else
    match n with
    | .legacyScalarOp => .admitted
    | .legacyPointerOp => .admitted
    | .legacyCall => .admitted
    | .legacyIntLiteral => .admitted
    | .legacyStringPtrDecay => .admitted
    | .cg01Binary op =>
      let sp := "binary " ++ op
      match admit a sp with
      | some _ => .admitted
      | none => .refused (.unclassifiedCG01 sp)
    | .cg01Unary op =>
      let sp := "unary " ++ op
      match admit a sp with
      | some _ => .admitted
      | none => .refused (.unclassifiedCG01 sp)
    | .cg01CompoundStmt op =>
      let sp := "compound " ++ op
      match admit a sp with
      | some _ => .admitted
      | none => .refused (.unclassifiedCG01 sp)
    | .cg01FloatingLiteral =>
      match admit a "literal floating" with
      | some _ => .admitted
      | none => .refused (.unclassifiedCG01 "literal floating")
    | .cg01CharacterLiteral =>
      match admit a "literal character" with
      | some _ => .admitted
      | none => .refused (.unclassifiedCG01 "literal character")
    | .cg02Comma => .refused (.cg02ValueForm "comma")
    | .cg02AssignValue => .refused (.cg02ValueForm "assignment value")
    | .cg02CompoundValue => .refused (.cg02ValueForm "compound assignment value")
    | .cg02IncDecValue form => .refused (.cg02ValueForm form)
    | .conditionalOp => .refused .unmodeledConditional
    | .imaginaryLiteral => .refused .complexExtensionImaginary
    | .stringLiteralArrayInit => .refused .localOutsideScalarPointerProfile
    | .floatingLocalDecl => .refused .localOutsideScalarPointerProfile

/-- Route T parses every node in a function body before path execution; the
first refused node refuses the entire function fail-closed. -/
def checkBody (a : Admission) : List ConsumerNodeKind → ConsumerOutcome
  | [] => if valid a then .admitted else .refused .invalidAdmission
  | n :: rest =>
    match classifyNode a n with
    | .admitted => checkBody a rest
    | .refused r => .refused r

/-- Fail-closed verdict projection: only an admitted import can discharge
obligations; every refusal stays `unknown`. -/
def consumerVerdict : ConsumerOutcome → Verdict
  | .admitted => .safe
  | .refused _ => .unknown

/-- The legacy production admission (`NodeAdmission::LEGACY`). -/
def legacyAdmission : Admission := []

/-! ## 1. Legacy admission validity and positive controls -/

theorem legacy_admission_valid : valid legacyAdmission = true := by decide

theorem legacy_admits_scalar_op :
    classifyNode legacyAdmission .legacyScalarOp = .admitted := by decide

theorem legacy_admits_pointer_op :
    classifyNode legacyAdmission .legacyPointerOp = .admitted := by decide

theorem legacy_admits_call :
    classifyNode legacyAdmission .legacyCall = .admitted := by decide

theorem legacy_admits_int_literal :
    classifyNode legacyAdmission .legacyIntLiteral = .admitted := by decide

theorem legacy_admits_string_ptr_decay :
    classifyNode legacyAdmission .legacyStringPtrDecay = .admitted := by decide

/-- Straight-line acquire/release (`void *p = q_alloc(); q_free(p);`) is
accepted under `NodeAdmission::LEGACY`. -/
theorem legacy_admits_acquire_release_body :
    checkBody legacyAdmission [.legacyCall, .legacyPointerOp, .legacyCall] = .admitted := by
  decide

/-! ## 2. Legacy production sites refuse every CG01 node by name -/

theorem legacy_refuses_floating_literal :
    classifyNode legacyAdmission .cg01FloatingLiteral =
      .refused (.unclassifiedCG01 "literal floating") := by decide

theorem legacy_refuses_character_literal :
    classifyNode legacyAdmission .cg01CharacterLiteral =
      .refused (.unclassifiedCG01 "literal character") := by decide

theorem legacy_refuses_compound_add :
    classifyNode legacyAdmission (.cg01CompoundStmt "+=") =
      .refused (.unclassifiedCG01 "compound +=") := by decide

theorem legacy_refuses_bitwise_xor :
    classifyNode legacyAdmission (.cg01Binary "^") =
      .refused (.unclassifiedCG01 "binary ^") := by decide

theorem legacy_refuses_shift_left :
    classifyNode legacyAdmission (.cg01Binary "<<") =
      .refused (.unclassifiedCG01 "binary <<") := by decide

theorem legacy_refuses_shift_right :
    classifyNode legacyAdmission (.cg01Binary ">>") =
      .refused (.unclassifiedCG01 "binary >>") := by decide

theorem legacy_refuses_unary_bitnot :
    classifyNode legacyAdmission (.cg01Unary "~") =
      .refused (.unclassifiedCG01 "unary ~") := by decide

theorem legacy_refuses_unary_plus :
    classifyNode legacyAdmission (.cg01Unary "+") =
      .refused (.unclassifiedCG01 "unary +") := by decide

/-- Every row of `nodeTable` is refused under `NodeAdmission::LEGACY`. -/
theorem legacy_refuses_all_cg01_table_nodes (f : Facts) (_hf : f ∈ nodeTable) :
    admit legacyAdmission f.spelling = none :=
  legacy_admits_nothing f.spelling

/-- Any CG01 node kind is refused under `NodeAdmission::LEGACY`. -/
theorem legacy_refuses_any_cg01_node (n : ConsumerNodeKind) (sp : String)
    (hsp : cg01Spelling n = some sp) :
    classifyNode legacyAdmission n = .refused (.unclassifiedCG01 sp) := by
  cases n <;> simp [cg01Spelling] at hsp
  · subst hsp; simp [classifyNode, legacyAdmission, legacy_admits_nothing, valid]
  · subst hsp; simp [classifyNode, legacyAdmission, legacy_admits_nothing, valid]
  · subst hsp; simp [classifyNode, legacyAdmission, legacy_admits_nothing, valid]
  · subst hsp; decide
  · subst hsp; decide

/-! ## 3. Unmodeled forms are refused under EVERY admission -/

theorem cg02_comma_always_refused (a : Admission) :
    classifyNode a .cg02Comma ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem cg02_assign_value_always_refused (a : Admission) :
    classifyNode a .cg02AssignValue ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem cg02_compound_value_always_refused (a : Admission) :
    classifyNode a .cg02CompoundValue ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem cg02_inc_dec_value_always_refused (a : Admission) (form : String) :
    classifyNode a (.cg02IncDecValue form) ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem conditional_always_refused (a : Admission) :
    classifyNode a .conditionalOp ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem imaginary_literal_always_refused (a : Admission) :
    classifyNode a .imaginaryLiteral ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem string_array_init_always_refused (a : Admission) :
    classifyNode a .stringLiteralArrayInit ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

theorem floating_local_decl_always_refused (a : Admission) :
    classifyNode a .floatingLocalDecl ≠ .admitted := by
  unfold classifyNode
  split <;> intro h <;> cases h

/-! ## 4. Invalid admissions and classification soundness -/

/-- An invalid `NodeAdmission` refuses every node (before body reading). -/
theorem invalid_admission_refuses_all (a : Admission) (n : ConsumerNodeKind)
    (hinv : valid a = false) :
    classifyNode a n = .refused .invalidAdmission := by
  simp [classifyNode, hinv]

/-- A storing node (any compound assignment) cannot be classified as
`custodyNeutral` or `numericallyEvaluated`. -/
theorem storing_node_only_obligation_bearing (f : Facts) (hstore : f.store = true) :
    allowed f .custodyNeutral = false ∧ allowed f .numericallyEvaluated = false := by
  simp [allowed, hstore]

/-- Any refusal maps to `Verdict.unknown` (never `Verdict.safe`). -/
theorem refused_never_safe (r : ConsumerRefusal) :
    consumerVerdict (.refused r) = .unknown := rfl

/-! ## 5. Whole-body fail-closed soundness -/

/-- A function body is admitted iff the admission is valid and every node in
the body is individually admitted. -/
theorem checkBody_admitted_iff (a : Admission) :
    ∀ nodes : List ConsumerNodeKind,
      checkBody a nodes = .admitted ↔
        valid a = true ∧ ∀ n ∈ nodes, classifyNode a n = .admitted
  | [] => by
    constructor
    · intro h
      unfold checkBody at h
      split at h
      · rename_i hv; exact ⟨hv, by intro n hn; cases hn⟩
      · cases h
    · intro ⟨hv, _⟩
      simp [checkBody, hv]
  | n :: rest => by
    constructor
    · intro h
      unfold checkBody at h
      cases hcls : classifyNode a n with
      | refused r => rw [hcls] at h; cases h
      | admitted =>
        rw [hcls] at h
        have ⟨hv, hrest⟩ := (checkBody_admitted_iff a rest).mp h
        refine ⟨hv, ?_⟩
        intro m hm
        simp only [List.mem_cons] at hm
        cases hm with
        | inl heq => subst heq; exact hcls
        | inr hmem => exact hrest m hmem
    · intro ⟨hv, hall⟩
      have hn : classifyNode a n = .admitted := hall n (List.mem_cons_self ..)
      have hrest : ∀ m ∈ rest, classifyNode a m = .admitted :=
        fun m hm => hall m (List.mem_cons_of_mem n hm)
      unfold checkBody
      rw [hn]
      exact (checkBody_admitted_iff a rest).mpr ⟨hv, hrest⟩

/-- If any node in a function body is refused under `a`, the whole function
stays non-`admitted` and its verdict is `Verdict.unknown`. -/
theorem any_refused_node_forces_unknown (a : Admission) (nodes : List ConsumerNodeKind)
    (n : ConsumerNodeKind) (hmem : n ∈ nodes) (href : classifyNode a n ≠ .admitted) :
    consumerVerdict (checkBody a nodes) = .unknown := by
  cases hbody : checkBody a nodes with
  | refused _ => rfl
  | admitted =>
    have ⟨_, hall⟩ := (checkBody_admitted_iff a nodes).mp hbody
    exact False.elim (href (hall n hmem))

end QCore.RouteTConsumerAdmissions
