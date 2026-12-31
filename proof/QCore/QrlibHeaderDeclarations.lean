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
# Header C-declaration verification for `.qrlib` generation

Card **W48-QRLIB-HEADER-DECLARATIONS**: models the `.qrlib` generator's
fail-closed verification of bound contract signatures against C `FunctionDecl`s
read from the manifest header by the recorded compiler's typed AST
(`crates/qcore-c-gateway/src/ffi_layout.rs`, `verify_header_declarations`;
`crates/qcore-c-gateway/src/linkage/generate.rs`).

## What is proved

* **Signature-agreement soundness** (`signature_agreement_soundness`):
  Whenever `checkHeaderDeclarations parsed decls contracts = .ok ()`, the
  header parsed (`parsed = true`), and every bound contract `c ∈ contracts` has
  an explicit prototyped non-variadic header declaration with identical
  parameter types and return type.
* **Fail-closed refusals**:
  * Unreadable / unparseable header (`unreadable_header_refused`).
  * Missing declaration in header (`missing_declaration_refused`).
  * Unprototyped K&R declaration (`unprototyped_declaration_refused`).
  * Variadic mismatch (`variadic_mismatch_refused`).
  * Parameter-count (arity) mismatch (`arity_mismatch_refused`).
  * Return-type mismatch (`return_type_mismatch_refused`).
  * Parameter-type mismatch (`parameter_type_mismatch_refused`).
  * Any per-contract refusal propagates to refuse the whole manifest
    (`refusal_propagates`).
* **Completeness for matching headers** (`matching_header_accepted`):
  A parsed header whose declarations match every bound contract is accepted.
-/

namespace QCore.QrlibHeaderDeclarations

/-- Canonical C ABI types in the `.qrlib` contract projection (§G02t + structs). -/
inductive CType where
  | void
  | bool
  | i8 | i16 | i32 | i64 | isize
  | u8 | u16 | u32 | u64 | usize
  | f32 | f64
  | ptrMutU8 | ptrConstU8 | ptrMutPtrMutU8
  | structVal (tag : String)
  | ptrConstStruct (tag : String)
  | ptrMutStruct (tag : String)
  deriving DecidableEq, Repr

/-- A C function signature extracted from a header's `FunctionDecl`. -/
structure HeaderSignature where
  params : List CType
  ret : CType
  variadic : Bool
  hasPrototype : Bool
  deriving DecidableEq, Repr

/-- One explicit external `FunctionDecl` in a manifest header. -/
structure HeaderDecl where
  name : String
  sig : HeaderSignature
  deriving DecidableEq, Repr

/-- One bound contract's expected C signature (always prototyped, non-variadic). -/
structure ContractSignature where
  symbol : String
  params : List CType
  ret : CType
  deriving DecidableEq, Repr

/-- Fail-closed refusal reasons for header declaration verification. -/
inductive HeaderDeclError where
  | unreadableHeader
  | missingDeclaration (symbol : String)
  | unprototypedDeclaration (symbol : String)
  | variadicMismatch (symbol : String)
  | parameterCountMismatch (symbol : String) (headerCount contractCount : Nat)
  | returnTypeMismatch (symbol : String) (headerType contractType : CType)
  | parameterTypeMismatch (symbol : String) (index : Nat) (headerType contractType : CType)
  deriving DecidableEq, Repr

/-- Look up the header declaration for `symbol`. -/
def lookupDecl (decls : List HeaderDecl) (symbol : String) : Option HeaderSignature :=
  match decls.find? (fun d => d.name == symbol) with
  | some d => some d.sig
  | none => none

/-- Compare parameter types pairwise from index `idx`, failing closed on the
    first disagreement. -/
def checkParamTypes (symbol : String) (idx : Nat) :
    List CType → List CType → Except HeaderDeclError Unit
  | [], [] => .ok ()
  | h :: hs, c :: cs =>
    if h == c then
      checkParamTypes symbol (idx + 1) hs cs
    else
      .error (.parameterTypeMismatch symbol idx h c)
  | hs, cs => .error (.parameterCountMismatch symbol (idx + hs.length) (idx + cs.length))

/-- Verify one bound contract against the header's declarations. -/
def checkOne (decls : List HeaderDecl) (c : ContractSignature) : Except HeaderDeclError Unit :=
  match lookupDecl decls c.symbol with
  | none => .error (.missingDeclaration c.symbol)
  | some hsig =>
    if !hsig.hasPrototype then
      .error (.unprototypedDeclaration c.symbol)
    else if hsig.variadic then
      .error (.variadicMismatch c.symbol)
    else if hsig.params.length != c.params.length then
      .error (.parameterCountMismatch c.symbol hsig.params.length c.params.length)
    else if hsig.ret != c.ret then
      .error (.returnTypeMismatch c.symbol hsig.ret c.ret)
    else
      checkParamTypes c.symbol 0 hsig.params c.params

/-- Verify all bound contracts against the header's declarations. -/
def checkAll (decls : List HeaderDecl) : List ContractSignature → Except HeaderDeclError Unit
  | [] => .ok ()
  | c :: cs =>
    match checkOne decls c with
    | .error e => .error e
    | .ok () => checkAll decls cs

/-- Top-level fail-closed header declaration check during `.qrlib` generation. -/
def checkHeaderDeclarations (headerParsed : Bool) (decls : List HeaderDecl)
    (contracts : List ContractSignature) : Except HeaderDeclError Unit :=
  if !headerParsed then
    .error .unreadableHeader
  else
    checkAll decls contracts

private theorem checkParamTypes_ok_iff (symbol : String) :
    ∀ (idx : Nat) (hs cs : List CType),
      checkParamTypes symbol idx hs cs = .ok () ↔ hs = cs := by
  intro idx hs
  induction hs generalizing idx with
  | nil =>
    intro cs
    cases cs with
    | nil => simp [checkParamTypes]
    | cons c cs => simp [checkParamTypes]
  | cons h hs ih =>
    intro cs
    cases cs with
    | nil => simp [checkParamTypes]
    | cons c cs =>
      simp only [checkParamTypes]
      by_cases heq : h = c
      · subst heq
        simp [ih (idx + 1) cs]
      · have hbeq : (h == c) = false := beq_false_of_ne heq
        simp [hbeq, heq]

private theorem checkParamTypes_error_of_ne_same_len (symbol : String) :
    ∀ (idx : Nat) (hs cs : List CType),
      hs.length = cs.length →
      hs ≠ cs →
      ∃ k ht ct, ht ≠ ct ∧ checkParamTypes symbol idx hs cs = .error (.parameterTypeMismatch symbol k ht ct) := by
  intro idx hs
  induction hs generalizing idx with
  | nil =>
    intro cs hlen hne
    cases cs with
    | nil => exact absurd rfl hne
    | cons _ _ => simp at hlen
  | cons h hs ih =>
    intro cs hlen hne
    cases cs with
    | nil => simp at hlen
    | cons c cs =>
      simp only [checkParamTypes]
      by_cases heq : h = c
      · subst heq
        simp only [beq_self_eq_true, ↓reduceIte]
        have hlen' : hs.length = cs.length := by simpa using hlen
        have hne' : hs ≠ cs := fun hsub => hne (by rw [hsub])
        exact ih (idx + 1) cs hlen' hne'
      · have hbeq : (h == c) = false := beq_false_of_ne heq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        exact ⟨idx, h, c, heq, rfl⟩

/-- `checkOne` succeeds iff the header has a matching prototyped non-variadic
    declaration for `c`. -/
theorem checkOne_ok_iff (decls : List HeaderDecl) (c : ContractSignature) :
    checkOne decls c = .ok () ↔
      ∃ hsig, lookupDecl decls c.symbol = some hsig ∧
        hsig.hasPrototype = true ∧
        hsig.variadic = false ∧
        hsig.params = c.params ∧
        hsig.ret = c.ret := by
  unfold checkOne
  cases hlook : lookupDecl decls c.symbol with
  | none =>
    simp
  | some hsig =>
    cases hproto : hsig.hasPrototype
    · simp [hproto]
    · cases hvar : hsig.variadic
      · by_cases hlen : hsig.params.length = c.params.length
        · by_cases hret : hsig.ret = c.ret
          · have hneq_len : (hsig.params.length != c.params.length) = false := by
              simp [bne, hlen]
            have hneq_ret : (hsig.ret != c.ret) = false := by
              simp [bne, hret]
            simp only [hproto, hvar, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hneq_len, hneq_ret]
            rw [checkParamTypes_ok_iff]
            constructor
            · intro hp
              exact ⟨hsig, rfl, hproto, hvar, hp, hret⟩
            · rintro ⟨_, hsome, _, _, hp, _⟩
              cases hsome
              exact hp
          · have hneq_len : (hsig.params.length != c.params.length) = false := by
              simp [bne, hlen]
            have hneq_ret : (hsig.ret != c.ret) = true := by
              simp [bne, beq_false_of_ne hret]
            simp [hproto, hvar, hneq_len, hneq_ret, hret]
        · have hneq_len : (hsig.params.length != c.params.length) = true := by
            simp [bne, beq_false_of_ne hlen]
          simp only [hproto, hvar, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hneq_len, reduceCtorEq, false_iff, not_exists]
          rintro _ ⟨hsome, _, _, hp, _⟩
          cases hsome
          exact hlen (congrArg List.length hp)
      · simp [hproto, hvar]

private theorem checkAll_ok_iff (decls : List HeaderDecl) (contracts : List ContractSignature) :
    checkAll decls contracts = .ok () ↔ ∀ c ∈ contracts, checkOne decls c = .ok () := by
  induction contracts with
  | nil => simp [checkAll]
  | cons c cs ih =>
    simp only [checkAll]
    cases h1 : checkOne decls c with
    | error e =>
      simp only [reduceCtorEq, false_iff]
      intro hall
      have := hall c (List.mem_cons_self ..)
      rw [h1] at this
      cases this
    | ok u =>
      cases u
      rw [ih]
      constructor
      · intro htail x hx
        simp only [List.mem_cons] at hx
        rcases hx with rfl | hxt
        · exact h1
        · exact htail x hxt
      · intro hall x hx
        exact hall x (List.mem_cons_of_mem c hx)

/-- **Signature-agreement soundness**: if `checkHeaderDeclarations` admits a
    manifest, the header parsed and every bound contract has an explicit
    prototyped non-variadic `FunctionDecl` in the header with identical
    parameter types and return type. -/
theorem signature_agreement_soundness (headerParsed : Bool) (decls : List HeaderDecl)
    (contracts : List ContractSignature)
    (hok : checkHeaderDeclarations headerParsed decls contracts = .ok ()) :
    headerParsed = true ∧
      ∀ c ∈ contracts,
        ∃ hsig, lookupDecl decls c.symbol = some hsig ∧
          hsig.hasPrototype = true ∧
          hsig.variadic = false ∧
          hsig.params = c.params ∧
          hsig.ret = c.ret := by
  unfold checkHeaderDeclarations at hok
  cases headerParsed with
  | false => simp at hok
  | true =>
    simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hok
    refine ⟨rfl, ?_⟩
    intro c hc
    exact (checkOne_ok_iff decls c).mp ((checkAll_ok_iff decls contracts).mp hok c hc)

/-- Unreadable or unparseable header is refused fail-closed. -/
theorem unreadable_header_refused (decls : List HeaderDecl)
    (contracts : List ContractSignature) :
    checkHeaderDeclarations false decls contracts = .error .unreadableHeader := by
  simp [checkHeaderDeclarations]

/-- Missing declaration in header is refused fail-closed. -/
theorem missing_declaration_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hmiss : lookupDecl decls c.symbol = none) :
    checkOne decls c = .error (.missingDeclaration c.symbol) := by
  simp [checkOne, hmiss]

/-- Unprototyped K&R declaration is refused fail-closed. -/
theorem unprototyped_declaration_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hsig : HeaderSignature)
    (hlook : lookupDecl decls c.symbol = some hsig)
    (hnoproto : hsig.hasPrototype = false) :
    checkOne decls c = .error (.unprototypedDeclaration c.symbol) := by
  simp [checkOne, hlook, hnoproto]

/-- Variadic header declaration is refused fail-closed. -/
theorem variadic_mismatch_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hsig : HeaderSignature)
    (hlook : lookupDecl decls c.symbol = some hsig)
    (hproto : hsig.hasPrototype = true)
    (hvar : hsig.variadic = true) :
    checkOne decls c = .error (.variadicMismatch c.symbol) := by
  simp [checkOne, hlook, hproto, hvar]

/-- Parameter-count mismatch is refused fail-closed. -/
theorem arity_mismatch_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hsig : HeaderSignature)
    (hlook : lookupDecl decls c.symbol = some hsig)
    (hproto : hsig.hasPrototype = true)
    (hvar : hsig.variadic = false)
    (hlen : hsig.params.length ≠ c.params.length) :
    checkOne decls c = .error (.parameterCountMismatch c.symbol hsig.params.length c.params.length) := by
  have hneq : (hsig.params.length != c.params.length) = true := by
    simp [bne, beq_false_of_ne hlen]
  simp [checkOne, hlook, hproto, hvar, hneq]

/-- Return-type mismatch is refused fail-closed. -/
theorem return_type_mismatch_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hsig : HeaderSignature)
    (hlook : lookupDecl decls c.symbol = some hsig)
    (hproto : hsig.hasPrototype = true)
    (hvar : hsig.variadic = false)
    (hlen : hsig.params.length = c.params.length)
    (hret : hsig.ret ≠ c.ret) :
    checkOne decls c = .error (.returnTypeMismatch c.symbol hsig.ret c.ret) := by
  have hlen_f : (hsig.params.length != c.params.length) = false := by
    simp [bne, hlen]
  have hret_t : (hsig.ret != c.ret) = true := by
    simp [bne, beq_false_of_ne hret]
  simp [checkOne, hlook, hproto, hvar, hlen_f, hret_t]

/-- Parameter-type mismatch is refused fail-closed, pinpointing the first
    disagreeing parameter index. -/
theorem parameter_type_mismatch_refused (decls : List HeaderDecl) (c : ContractSignature)
    (hsig : HeaderSignature)
    (hlook : lookupDecl decls c.symbol = some hsig)
    (hproto : hsig.hasPrototype = true)
    (hvar : hsig.variadic = false)
    (hlen : hsig.params.length = c.params.length)
    (hret : hsig.ret = c.ret)
    (hne : hsig.params ≠ c.params) :
    ∃ idx ht ct, ht ≠ ct ∧
      checkOne decls c = .error (.parameterTypeMismatch c.symbol idx ht ct) := by
  have hlen_f : (hsig.params.length != c.params.length) = false := by
    simp [bne, hlen]
  have hret_f : (hsig.ret != c.ret) = false := by
    simp [bne, hret]
  simp only [checkOne, hlook, hproto, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
    hvar, hlen_f, hret_f]
  exact checkParamTypes_error_of_ne_same_len c.symbol 0 hsig.params c.params hlen hne

/-- Any refusal on a bound contract refuses the entire manifest generation. -/
theorem refusal_propagates (decls : List HeaderDecl) (contracts : List ContractSignature)
    (c : ContractSignature) (e : HeaderDeclError)
    (hmem : c ∈ contracts) (herr : checkOne decls c = .error e) :
    ∃ e', checkHeaderDeclarations true decls contracts = .error e' := by
  cases hres : checkHeaderDeclarations true decls contracts with
  | error e' => exact ⟨e', rfl⟩
  | ok u =>
    cases u
    exfalso
    have hok := (checkAll_ok_iff decls contracts).mp (by simpa [checkHeaderDeclarations] using hres) c hmem
    rw [herr] at hok
    cases hok

/-- Completeness: a parsed header whose declarations match every bound contract
    is accepted. -/
theorem matching_header_accepted (decls : List HeaderDecl) (contracts : List ContractSignature)
    (hmatch : ∀ c ∈ contracts,
      ∃ hsig, lookupDecl decls c.symbol = some hsig ∧
        hsig.hasPrototype = true ∧
        hsig.variadic = false ∧
        hsig.params = c.params ∧
        hsig.ret = c.ret) :
    checkHeaderDeclarations true decls contracts = .ok () := by
  simp only [checkHeaderDeclarations, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  rw [checkAll_ok_iff]
  intro c hc
  exact (checkOne_ok_iff decls c).mpr (hmatch c hc)

end QCore.QrlibHeaderDeclarations
