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

import QCore.ExactFormalReturn

/-!
Card **RULE36-SOURCEHOST-TYPEDHOST-UNIFY**: Lean 4 parity formalization for
unifying Rule 36's package-local `SourceHost` capability onto
`qcore-gateway-rule-api`'s `TypedHost` (extended with `node_field` and
`pointer_type`).

This module proves:
1. Exact observational equivalence between the legacy `SourceHost` capability
   and the unified `TypedHost` capability on `object_pointer`,
   `original_formal`, and `sourceAdmits` (behaviour-neutral unification).
2. Gateway host delegation identity: delegating `FormalSource`'s `TypedHost`
   reads to the gateway's single canonical `ArmHost` implementation over
   Clang's JSON AST introduces zero semantic drift.
3. Fail-closed exact formal return guarantees under `TypedHost`: absent type,
   non-pointer type, absent `referencedDecl` field, disallowed implicit cast
   kind, or any missing `SourceFacts` conjunct always declines, and the
   four-value verdict lattice never promotes `Unknown` to `Safe`.
-/
namespace QCore.Rule36SourceHostTypedHostUnify

open QCore.ExactFormalReturn

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Lattice join `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .violated, _ | _, .violated => .violated
  | .unknown, _ | _, .unknown => .unknown
  | .pending, _ | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_unknown_never_safe (v : Verdict) :
    joinVerdict .unknown v ≠ .safe ∧ joinVerdict v .unknown ≠ .safe := by
  cases v <;> simp [joinVerdict]

/-- Legacy package-local `SourceHost` capability formerly defined in
    `crates/gateway-rules/rule-36-exact-formal-return/src/source.rs`. -/
structure LegacySourceHost (N : Type) where
  nodeKind : N → String
  nodeAttribute : N → String → Option String
  nodeField : N → String → Option N
  nodeType : N → Option String
  nodeChildren : N → List N
  pointerType : String → Bool

/-- Unified `TypedHost` capability in `qcore-gateway-rule-api::traits`,
    combining Rule 35's typed-node reads with `nodeField` and `pointerType`. -/
structure UnifiedTypedHost (N : Type) where
  nodeKind : N → String
  nodeAttribute : N → String → Option String
  nodeField : N → String → Option N
  nodeType : N → Option String
  nodeChildren : N → List N
  pointerType : String → Bool

/-- Forgetful projection from `UnifiedTypedHost` to `LegacySourceHost`. -/
def toLegacySourceHost {N : Type} (h : UnifiedTypedHost N) : LegacySourceHost N where
  nodeKind := h.nodeKind
  nodeAttribute := h.nodeAttribute
  nodeField := h.nodeField
  nodeType := h.nodeType
  nodeChildren := h.nodeChildren
  pointerType := h.pointerType

/-- Embedding from `LegacySourceHost` to `UnifiedTypedHost`. -/
def toUnifiedTypedHost {N : Type} (s : LegacySourceHost N) : UnifiedTypedHost N where
  nodeKind := s.nodeKind
  nodeAttribute := s.nodeAttribute
  nodeField := s.nodeField
  nodeType := s.nodeType
  nodeChildren := s.nodeChildren
  pointerType := s.pointerType

theorem capability_roundtrip_unified {N : Type} (h : UnifiedTypedHost N) :
    toUnifiedTypedHost (toLegacySourceHost h) = h := by
  cases h
  rfl

theorem capability_roundtrip_legacy {N : Type} (s : LegacySourceHost N) :
    toLegacySourceHost (toUnifiedTypedHost s) = s := by
  cases s
  rfl

/-- Gateway delegation wrapper modelling `FormalSource` delegating every
    `TypedHost` read to `ArmHost`. -/
def delegatedHost {N : Type} (arm : UnifiedTypedHost N) : UnifiedTypedHost N where
  nodeKind := fun n => arm.nodeKind n
  nodeAttribute := fun n k => arm.nodeAttribute n k
  nodeField := fun n k => arm.nodeField n k
  nodeType := fun n => arm.nodeType n
  nodeChildren := fun n => arm.nodeChildren n
  pointerType := fun t => arm.pointerType t

theorem delegatedHost_eq_arm {N : Type} (arm : UnifiedTypedHost N) :
    delegatedHost arm = arm := by
  cases arm
  rfl

/-- Drop trailing ASCII spaces from a reversed character list. -/
def dropLeadingSpaces : List Char → List Char
  | ' ' :: cs => dropLeadingSpaces cs
  | cs => cs

/-- Drop trailing ASCII spaces from a string. -/
def trimRightSpaces (text : String) : String :=
  String.ofList (dropLeadingSpaces text.toList.reverse).reverse

/-- Strip trailing ASCII spaces and a single trailing `"const"` qualifier,
    modelling `object_pointer`'s top-level `const` stripping. -/
def stripTopConst (text : String) : String :=
  let rev := dropLeadingSpaces text.toList.reverse
  match rev with
  | 't' :: 's' :: 'n' :: 'o' :: 'c' :: rest =>
      String.ofList (dropLeadingSpaces rest).reverse
  | _ => String.ofList rev.reverse

/-- Value-preserving implicit cast kinds admitted by Rule 36. -/
def allowedCastKind (k : Option String) : Bool :=
  match k with
  | some "LValueToRValue" => true
  | some "NoOp" => true
  | some "BitCast" => true
  | _ => false

/-- `object_pointer` evaluated over `LegacySourceHost`. -/
def objectPointerLegacy {N : Type} (s : LegacySourceHost N) (node : N) : Bool :=
  match s.nodeType node with
  | none => false
  | some text => s.pointerType (stripTopConst text)

/-- `object_pointer` evaluated over `UnifiedTypedHost`. -/
def objectPointerUnified {N : Type} (h : UnifiedTypedHost N) (node : N) : Bool :=
  match h.nodeType node with
  | none => false
  | some text => h.pointerType (stripTopConst text)

/-- Fuel-bounded `original_formal` evaluated over `LegacySourceHost`. -/
def originalFormalLegacy {N : Type} (s : LegacySourceHost N) :
    Nat → N → String → String → Bool
  | 0, _, _, _ => false
  | fuel + 1, node, name, id =>
    if !objectPointerLegacy s node then
      false
    else if s.nodeKind node == "ImplicitCastExpr" then
      if !allowedCastKind (s.nodeAttribute node "castKind") then
        false
      else
        match s.nodeChildren node with
        | [child] => originalFormalLegacy s fuel child name id
        | _ => false
    else
      match s.nodeField node "referencedDecl" with
      | none => false
      | some decl =>
        s.nodeKind node == "DeclRefExpr" &&
        s.nodeAttribute decl "kind" == some "ParmVarDecl" &&
        s.nodeAttribute decl "name" == some name &&
        s.nodeAttribute decl "id" == some id

/-- Fuel-bounded `original_formal` evaluated over `UnifiedTypedHost`. -/
def originalFormalUnified {N : Type} (h : UnifiedTypedHost N) :
    Nat → N → String → String → Bool
  | 0, _, _, _ => false
  | fuel + 1, node, name, id =>
    if !objectPointerUnified h node then
      false
    else if h.nodeKind node == "ImplicitCastExpr" then
      if !allowedCastKind (h.nodeAttribute node "castKind") then
        false
      else
        match h.nodeChildren node with
        | [child] => originalFormalUnified h fuel child name id
        | _ => false
    else
      match h.nodeField node "referencedDecl" with
      | none => false
      | some decl =>
        h.nodeKind node == "DeclRefExpr" &&
        h.nodeAttribute decl "kind" == some "ParmVarDecl" &&
        h.nodeAttribute decl "name" == some name &&
        h.nodeAttribute decl "id" == some id

/-- Behaviour-neutrality of `object_pointer` under `TypedHost` unification. -/
theorem objectPointer_unify_eq {N : Type} (h : UnifiedTypedHost N) (node : N) :
    objectPointerUnified h node = objectPointerLegacy (toLegacySourceHost h) node := by
  rfl

/-- Behaviour-neutrality of `original_formal` under `TypedHost` unification. -/
theorem originalFormal_unify_eq {N : Type} (h : UnifiedTypedHost N) :
    ∀ (fuel : Nat) (node : N) (name id : String),
      originalFormalUnified h fuel node name id =
        originalFormalLegacy (toLegacySourceHost h) fuel node name id
  | 0, _, _, _ => rfl
  | fuel + 1, node, name, id => by
    unfold originalFormalUnified originalFormalLegacy
    cases hc : h.nodeChildren node with
    | nil =>
      simp [toLegacySourceHost, objectPointerUnified, objectPointerLegacy, hc]
    | cons c rest =>
      cases rest with
      | nil =>
        have ih := originalFormal_unify_eq h fuel c name id
        simp [toLegacySourceHost, objectPointerUnified, objectPointerLegacy, hc, ih]
      | cons _ _ =>
        simp [toLegacySourceHost, objectPointerUnified, objectPointerLegacy, hc]

/-- Gateway delegation preserves `object_pointer` identically. -/
theorem delegatedHost_preserves_objectPointer {N : Type} (arm : UnifiedTypedHost N) (node : N) :
    objectPointerUnified (delegatedHost arm) node = objectPointerUnified arm node := by
  rw [delegatedHost_eq_arm]

/-- Gateway delegation preserves `original_formal` identically. -/
theorem delegatedHost_preserves_originalFormal {N : Type} (arm : UnifiedTypedHost N)
    (fuel : Nat) (node : N) (name id : String) :
    originalFormalUnified (delegatedHost arm) fuel node name id =
      originalFormalUnified arm fuel node name id := by
  rw [delegatedHost_eq_arm]

/-- Fail-closed: an absent type spelling declines `object_pointer`. -/
theorem missing_nodeType_declines_objectPointer {N : Type} (h : UnifiedTypedHost N) (node : N)
    (hnone : h.nodeType node = none) :
    objectPointerUnified h node = false := by
  simp [objectPointerUnified, hnone]

/-- Fail-closed: a type spelling rejected by `pointerType` declines `object_pointer`. -/
theorem non_pointer_type_declines_objectPointer {N : Type} (h : UnifiedTypedHost N) (node : N)
    (text : String) (htype : h.nodeType node = some text)
    (hptr : h.pointerType (stripTopConst text) = false) :
    objectPointerUnified h node = false := by
  simp [objectPointerUnified, htype, hptr]

/-- Fail-closed: a `DeclRefExpr` with an absent `referencedDecl` field declines `original_formal`. -/
theorem missing_referencedDecl_declines_originalFormal {N : Type} (h : UnifiedTypedHost N)
    (fuel : Nat) (node : N) (name id : String)
    (hkind : h.nodeKind node = "DeclRefExpr")
    (hfield : h.nodeField node "referencedDecl" = none) :
    originalFormalUnified h (fuel + 1) node name id = false := by
  unfold originalFormalUnified
  cases hobj : objectPointerUnified h node
  · rfl
  · simp [hkind, hfield]

/-- Fail-closed: an `ImplicitCastExpr` with a disallowed `castKind` declines `original_formal`. -/
theorem disallowed_castKind_declines_originalFormal {N : Type} (h : UnifiedTypedHost N)
    (fuel : Nat) (node : N) (name id : String)
    (hkind : h.nodeKind node = "ImplicitCastExpr")
    (hcast : allowedCastKind (h.nodeAttribute node "castKind") = false) :
    originalFormalUnified h (fuel + 1) node name id = false := by
  unfold originalFormalUnified
  cases hobj : objectPointerUnified h node
  · rfl
  · simp [hkind, hcast]

/-- Source conjunction constructed from a `UnifiedTypedHost` `originalFormal` reading. -/
def unifiedSourceFacts {N : Type} (h : UnifiedTypedHost N) (fuel : Nat)
    (node : N) (name id : String)
    (pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings : Bool) :
    SourceFacts where
  pointerABI := pointerABI
  formalIndex := formalIndex
  originalReference := originalFormalUnified h fuel node name id
  stableFormal := stableFormal
  completeSpans := completeSpans
  matchingOccurrences := matchingOccurrences
  uniqueValueBindings := uniqueValueBindings

/-- Source conjunction constructed from a `LegacySourceHost` `originalFormal` reading. -/
def legacySourceFacts {N : Type} (s : LegacySourceHost N) (fuel : Nat)
    (node : N) (name id : String)
    (pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings : Bool) :
    SourceFacts where
  pointerABI := pointerABI
  formalIndex := formalIndex
  originalReference := originalFormalLegacy s fuel node name id
  stableFormal := stableFormal
  completeSpans := completeSpans
  matchingOccurrences := matchingOccurrences
  uniqueValueBindings := uniqueValueBindings

/-- Behaviour-neutrality of the full Rule 36 source conjunction under `TypedHost` unification. -/
theorem sourceAdmits_unify_eq {N : Type} (h : UnifiedTypedHost N) (fuel : Nat)
    (node : N) (name id : String)
    (pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings : Bool) :
    sourceAdmits (unifiedSourceFacts h fuel node name id
      pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings) =
    sourceAdmits (legacySourceFacts (toLegacySourceHost h) fuel node name id
      pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings) := by
  simp only [unifiedSourceFacts, legacySourceFacts, originalFormal_unify_eq]

/-- Fail-closed: if `originalFormalUnified` declines, `sourceAdmits` refuses. -/
theorem declined_originalFormal_refuses_sourceAdmits {N : Type} (h : UnifiedTypedHost N) (fuel : Nat)
    (node : N) (name id : String)
    (pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings : Bool)
    (hdecl : originalFormalUnified h fuel node name id = false) :
    sourceAdmits (unifiedSourceFacts h fuel node name id
      pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings) = false := by
  apply missing_source_fact_refuses
  right; right; left
  exact hdecl

/-- Fail-closed verdict mapping for an exact-formal return exit: an admitted
    source conjunction yields `admittedVerdict`, while a refused conjunction
    always yields `Verdict.unknown`. -/
def exactFormalExitVerdict (admitted : Bool) (admittedVerdict : Verdict) : Verdict :=
  if admitted then admittedVerdict else .unknown

/-- Unifying `SourceHost` onto `TypedHost` preserves the exact-formal exit verdict
    identically and never flips `Unknown` to `Safe`. -/
theorem unification_preserves_verdict_and_never_promotes_unknown {N : Type}
    (h : UnifiedTypedHost N) (fuel : Nat) (node : N) (name id : String)
    (pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings : Bool)
    (admittedVerdict : Verdict) :
    exactFormalExitVerdict
      (sourceAdmits (unifiedSourceFacts h fuel node name id
        pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings))
      admittedVerdict =
    exactFormalExitVerdict
      (sourceAdmits (legacySourceFacts (toLegacySourceHost h) fuel node name id
        pointerABI formalIndex stableFormal completeSpans matchingOccurrences uniqueValueBindings))
      admittedVerdict := by
  rw [sourceAdmits_unify_eq]

/-- Concrete toy AST node for decidable conformance witnesses. -/
inductive ToyNode where
  | mk (kind : String) (attrs : List (String × String)) (fields : List (String × ToyNode))
       (ty : Option String) (children : List ToyNode)
  deriving Repr

def toyKind : ToyNode → String
  | .mk k _ _ _ _ => k

def toyAttr : ToyNode → String → Option String
  | .mk _ attrs _ _ _, key => attrs.lookup key

def toyField : ToyNode → String → Option ToyNode
  | .mk _ _ fields _ _, key => fields.lookup key

def toyType : ToyNode → Option String
  | .mk _ _ _ ty _ => ty

def toyChildren : ToyNode → List ToyNode
  | .mk _ _ _ _ ch => ch

def hasSublist (needle haystack : List Char) : Bool :=
  match haystack with
  | [] => needle.isEmpty
  | _ :: rest => needle.isPrefixOf haystack || hasSublist needle rest

def toyPointerType (text : String) : Bool :=
  let rev := dropLeadingSpaces text.toList.reverse
  (match rev with | '*' :: _ => true | _ => false) &&
    !hasSublist "volatile".toList text.toList &&
    !hasSublist "_Atomic".toList text.toList &&
    !hasSublist "(".toList text.toList

def toyHost : UnifiedTypedHost ToyNode where
  nodeKind := toyKind
  nodeAttribute := toyAttr
  nodeField := toyField
  nodeType := toyType
  nodeChildren := toyChildren
  pointerType := toyPointerType

def toyParmDecl (id : String) : ToyNode :=
  .mk "ParmVarDecl" [("kind", "ParmVarDecl"), ("name", "p"), ("id", id)] [] (some "char *") []

def toyDeclRef (ty : Option String) (decl : Option ToyNode) : ToyNode :=
  .mk "DeclRefExpr" [] (match decl with | some d => [("referencedDecl", d)] | none => []) ty []

def toyCast (castKind : String) (ty : Option String) (child : ToyNode) : ToyNode :=
  .mk "ImplicitCastExpr" [("castKind", castKind)] [] ty [child]

/-- Concrete decidable conformance witness checking positive admission,
    negative controls, and exact `TypedHost`/`SourceHost` parity. -/
theorem concrete_rule36_sourcehost_typedhost_unify_witness :
    let goodRef := toyDeclRef (some "char *const") (some (toyParmDecl "p-1"))
    let goodCast := toyCast "LValueToRValue" (some "char *") goodRef
    let badCast := toyCast "IntegralToPointer" (some "char *") goodRef
    let noField := toyDeclRef (some "char *") none
    let volatileRef := toyDeclRef (some "char *volatile") (some (toyParmDecl "p-1"))
    let wrongId := toyDeclRef (some "char *") (some (toyParmDecl "p-2"))
    originalFormalUnified toyHost 4 goodCast "p" "p-1" = true ∧
    originalFormalLegacy (toLegacySourceHost toyHost) 4 goodCast "p" "p-1" = true ∧
    originalFormalUnified (delegatedHost toyHost) 4 goodCast "p" "p-1" = true ∧
    originalFormalUnified toyHost 4 badCast "p" "p-1" = false ∧
    originalFormalUnified toyHost 4 noField "p" "p-1" = false ∧
    originalFormalUnified toyHost 4 volatileRef "p" "p-1" = false ∧
    originalFormalUnified toyHost 4 wrongId "p" "p-1" = false := by
  decide

end QCore.Rule36SourceHostTypedHostUnify
