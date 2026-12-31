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
# Record-typedef chain roots in `TypedAccessModel::classify_specifiers` (card W44-CHAIN-TYPEDEF-ROOT)

The abstract specifier classifier and chain-root resolution implemented in
`crates/qcore-c-gateway/src/typed_field_access.rs` (`read_typedefs`,
`classify_specifiers_noting`, `declared_type_noting`, and
`record_definition_is_complete`).

Previously, `classify_specifiers` resolved `typedef struct T T_t;` to
`Record(T)` but returned `Opaque` for a defining struct typedef
`typedef struct T { … } T_t;` and marked a forward+defining pair
(`typedef struct T T_t; typedef struct T { … } T_t;`) as disagreeing (`Opaque`),
causing member chains rooted at `T_t *p` to refuse with `root-untyped`.

This module models the updated classifier and proves:

* **Forward, defining, forward+defining, `const`, and chained struct typedefs**
  resolve `T_t *` to `DeclaredType.recordPointer T`, matching direct
  `struct T *`, when `struct T` has a single complete non-union definition
  (`forward_typedef_struct_pointer_matches_direct`,
  `defining_typedef_struct_pointer_matches_direct`,
  `forward_and_defining_typedef_agree`,
  `chained_typedef_struct_pointer_resolves`).
* **Fail-closed on every other typedef and record state**:
  - union typedefs (forward or defining) classify as `opaque`
    (`union_forward_typedef_fails_closed`, `union_defining_typedef_fails_closed`);
  - anonymous struct typedefs classify as `opaque`
    (`anon_struct_typedef_fails_closed`);
  - `volatile`/`_Atomic` qualifiers classify as `opaque`
    (`rejecting_qualifier_fails_closed`);
  - disagreeing typedef declarations collapse to `opaque`
    (`disagreeing_typedefs_fail_closed`);
  - unknown typedefs classify as `opaque` (`unknown_typedef_fails_closed`);
  - cyclic typedefs always terminate in `opaque` for every fuel bound
    (`cyclic_typedef_fails_closed`);
  - incomplete, union, or ambiguous (multi-definition) structs fail closed at
    chain-root resolution (`incomplete_struct_root_fails_closed`,
    `union_record_root_fails_closed`, `ambiguous_struct_root_fails_closed`).
-/

namespace QCore.TypedefChainRoot

/-- Specifier tokens relevant to `TypedAccessModel::classify_specifiers`. -/
inductive SpecToken where
  | structKw
  | unionKw
  | ident (name : String)
  | ignoredQual       -- e.g. `const`, `static`
  | rejectingQual     -- `volatile`, `_Atomic`
  deriving DecidableEq, Repr

/-- Declared C type committed by `TypedAccessModel`. -/
inductive DeclaredType where
  | scalar
  | record (tag : String)
  | recordPointer (tag : String)
  | opaqueTy
  deriving DecidableEq, Repr

/-- What one `typedef` declaration names, matching `TypedefTarget`. -/
inductive TypedefTarget where
  | specifiers (tokens : List SpecToken)
  | aggregateStruct (tag : String)
  | aggregateUnion
  | aggregateAnonStruct
  | aggregateEnum
  deriving DecidableEq, Repr

/-- Extract the struct tag when a typedef target names a tagged struct. -/
def structHead : Option TypedefTarget → Option String
  | some (.specifiers [.structKw, .ident tag]) => some tag
  | some (.aggregateStruct tag) => some tag
  | _ => none

/-- Merge two typedef readings of the same name, matching `read_typedefs`.
    Outer `none` = unseen; `some none` = disagreeing/refused (absorbing). -/
def mergeTypedef (existing : Option (Option TypedefTarget))
    (incoming : Option TypedefTarget) : Option (Option TypedefTarget) :=
  match existing with
  | none => some incoming
  | some prev =>
    if prev = incoming then
      some prev
    else
      match structHead prev, structHead incoming with
      | some l, some r =>
        if l = r then some (some (.aggregateStruct l)) else some none
      | _, _ => some none

/-- Record-definition metadata, matching `RecordInfo`. -/
structure RecordInfo where
  definitions : Nat
  unionTag : Bool
  complete : Bool
  deriving DecidableEq, Repr

/-- Whether `tag` has a single complete non-union definition. -/
def recordComplete (info : RecordInfo) : Bool :=
  info.complete && !info.unionTag && (info.definitions == 1)

/-- Whether any specifier token is a rejecting qualifier (`volatile`/`_Atomic`). -/
def hasRejectingQual (specs : List SpecToken) : Bool :=
  specs.any (· == .rejectingQual)

/-- Strip ignored specifiers (`const`, `static`, etc.). -/
def coreSpecifiers (specs : List SpecToken) : List SpecToken :=
  specs.filter (· != .ignoredQual)

/-- Typedef environment: `none` = unknown, `some none` = refused/disagreeing. -/
abbrev TypedefEnv := String → Option (Option TypedefTarget)

/-- Bounded-depth specifier classifier matching `classify_specifiers_noting`. -/
def classifySpecifiers (env : TypedefEnv) (specs : List SpecToken) : Nat → DeclaredType
  | 0 =>
    if hasRejectingQual specs then .opaqueTy
    else
      match coreSpecifiers specs with
      | [.structKw, .ident tag] => .record tag
      | _ => .opaqueTy
  | fuel + 1 =>
    if hasRejectingQual specs then .opaqueTy
    else
      match coreSpecifiers specs with
      | [.structKw, .ident tag] => .record tag
      | [.unionKw, _] => .opaqueTy
      | [.unionKw] => .opaqueTy
      | [.structKw] => .opaqueTy
      | [.ident name] =>
        match env name with
        | some (some (.specifiers target)) => classifySpecifiers env target fuel
        | some (some (.aggregateStruct tag)) => .record tag
        | some (some .aggregateUnion) => .opaqueTy
        | some (some .aggregateAnonStruct) => .opaqueTy
        | some (some .aggregateEnum) => .opaqueTy
        | some none => .opaqueTy
        | none => .opaqueTy
      | _ => .opaqueTy

/-- Declarator-level classification matching `declared_type_noting`. -/
def declaredType (env : TypedefEnv) (specs : List SpecToken) (stars : Nat)
    (isArray : Bool) (fuel : Nat) : DeclaredType :=
  if isArray then .opaqueTy
  else
    match classifySpecifiers env specs fuel, stars with
    | k, 0 => k
    | .record tag, 1 => .recordPointer tag
    | _, _ => .opaqueTy

/-- Chain-root resolution combining `declaredType` with `recordComplete`. -/
def resolveChainRoot (env : TypedefEnv) (records : String → Option RecordInfo)
    (specs : List SpecToken) (stars : Nat) (isArray : Bool) (fuel : Nat) : DeclaredType :=
  match declaredType env specs stars isArray fuel with
  | .recordPointer tag =>
    match records tag with
    | some info => if recordComplete info then .recordPointer tag else .opaqueTy
    | none => .opaqueTy
  | _ => .opaqueTy

/-! ## Soundness and parity theorems -/

/-- Forward `typedef struct T T_t;` + `T_t *` matches direct `struct T *`. -/
theorem forward_typedef_struct_pointer_matches_direct
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasName tag : String) (fuel : Nat)
    (henv : env aliasName = some (some (.specifiers [.structKw, .ident tag]))) :
    resolveChainRoot env records [.ident aliasName] 1 false (fuel + 1) =
      resolveChainRoot env records [.structKw, .ident tag] 1 false fuel := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, henv]

/-- `const T_t *` for a forward struct typedef matches direct `struct T *`. -/
theorem const_forward_typedef_struct_pointer_matches_direct
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasName tag : String) (fuel : Nat)
    (henv : env aliasName = some (some (.specifiers [.structKw, .ident tag]))) :
    resolveChainRoot env records [.ignoredQual, .ident aliasName] 1 false (fuel + 1) =
      resolveChainRoot env records [.structKw, .ident tag] 1 false fuel := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, henv]

/-- Defining `typedef struct T { … } T_t;` + `T_t *` matches direct `struct T *`. -/
theorem defining_typedef_struct_pointer_matches_direct
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasName tag : String) (fuel : Nat)
    (henv : env aliasName = some (some (.aggregateStruct tag))) :
    resolveChainRoot env records [.ident aliasName] 1 false (fuel + 1) =
      resolveChainRoot env records [.structKw, .ident tag] 1 false (fuel + 1) := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, henv]

/-- `const T_t *` for a defining struct typedef matches direct `struct T *`. -/
theorem const_defining_typedef_struct_pointer_matches_direct
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasName tag : String) (fuel : Nat)
    (henv : env aliasName = some (some (.aggregateStruct tag))) :
    resolveChainRoot env records [.ignoredQual, .ident aliasName] 1 false (fuel + 1) =
      resolveChainRoot env records [.structKw, .ident tag] 1 false (fuel + 1) := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, henv]

/-- A complete non-union single-definition struct yields `RecordPointer(tag)`. -/
theorem complete_struct_typedef_resolves_to_record_pointer
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasName tag : String) (info : RecordInfo) (fuel : Nat)
    (henv : env aliasName = some (some (.aggregateStruct tag)))
    (hrec : records tag = some info)
    (hcomp : info.complete = true) (hnonunion : info.unionTag = false)
    (huniq : info.definitions = 1) :
    resolveChainRoot env records [.ident aliasName] 1 false (fuel + 1) =
      .recordPointer tag := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, henv, hrec, recordComplete, hcomp, hnonunion, huniq]

/-- Forward `typedef struct T A;` and defining `typedef struct T { … } A;`
    agree in either order. -/
theorem forward_and_defining_typedef_agree (tag : String) :
    mergeTypedef (some (some (.specifiers [.structKw, .ident tag])))
      (some (.aggregateStruct tag)) = some (some (.aggregateStruct tag)) ∧
    mergeTypedef (some (some (.aggregateStruct tag)))
      (some (.specifiers [.structKw, .ident tag])) = some (some (.aggregateStruct tag)) := by
  constructor <;> simp [mergeTypedef, structHead]

/-- Disagreeing struct tags or struct-vs-union typedefs collapse to `some none`. -/
theorem disagreeing_typedefs_fail_closed (t1 t2 : String) (hne : t1 ≠ t2) :
    mergeTypedef (some (some (.specifiers [.structKw, .ident t1])))
      (some (.aggregateStruct t2)) = some none ∧
    mergeTypedef (some (some (.specifiers [.structKw, .ident t1])))
      (some .aggregateUnion) = some none := by
  constructor
  · simp [mergeTypedef, structHead, hne]
  · simp [mergeTypedef, structHead]

/-- Chained typedef `typedef A_t B_t;` resolves identically to `A_t *`. -/
theorem chained_typedef_struct_pointer_resolves
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (aliasA aliasB : String) (fuel : Nat)
    (hB : env aliasB = some (some (.specifiers [.ident aliasA]))) :
    resolveChainRoot env records [.ident aliasB] 1 false (fuel + 1) =
      resolveChainRoot env records [.ident aliasA] 1 false fuel := by
  simp [resolveChainRoot, declaredType, classifySpecifiers, hasRejectingQual,
        coreSpecifiers, hB]

/-! ## Fail-closed theorems -/

/-- Forward union typedef `typedef union U U_t;` fails closed (`opaqueTy`). -/
theorem union_forward_typedef_fails_closed
    (env : TypedefEnv) (aliasName tag : String) (fuel : Nat)
    (henv : env aliasName = some (some (.specifiers [.unionKw, .ident tag]))) :
    declaredType env [.ident aliasName] 1 false (fuel + 1) = .opaqueTy := by
  cases fuel <;>
    simp [declaredType, classifySpecifiers, hasRejectingQual, coreSpecifiers, henv]

/-- Defining union typedef `typedef union U { … } U_t;` fails closed (`opaqueTy`). -/
theorem union_defining_typedef_fails_closed
    (env : TypedefEnv) (aliasName : String) (fuel : Nat)
    (henv : env aliasName = some (some .aggregateUnion)) :
    declaredType env [.ident aliasName] 1 false (fuel + 1) = .opaqueTy := by
  simp [declaredType, classifySpecifiers, hasRejectingQual, coreSpecifiers, henv]

/-- Anonymous struct typedef `typedef struct { … } A_t;` fails closed (`opaqueTy`). -/
theorem anon_struct_typedef_fails_closed
    (env : TypedefEnv) (aliasName : String) (fuel : Nat)
    (henv : env aliasName = some (some .aggregateAnonStruct)) :
    declaredType env [.ident aliasName] 1 false (fuel + 1) = .opaqueTy := by
  simp [declaredType, classifySpecifiers, hasRejectingQual, coreSpecifiers, henv]

/-- Any rejecting qualifier (`volatile`/`_Atomic`) fails closed (`opaqueTy`). -/
theorem rejecting_qualifier_fails_closed
    (env : TypedefEnv) (aliasName : String) (stars fuel : Nat) (isArray : Bool) :
    declaredType env [.rejectingQual, .ident aliasName] stars isArray fuel = .opaqueTy := by
  cases isArray <;> cases fuel <;> cases stars <;>
    simp [declaredType, classifySpecifiers, hasRejectingQual]

/-- Unknown typedef name fails closed (`opaqueTy`). -/
theorem unknown_typedef_fails_closed
    (env : TypedefEnv) (aliasName : String) (stars fuel : Nat) (isArray : Bool)
    (henv : env aliasName = none) :
    declaredType env [.ident aliasName] stars isArray fuel = .opaqueTy := by
  cases isArray <;> cases fuel <;> cases stars <;>
    simp [declaredType, classifySpecifiers, hasRejectingQual, coreSpecifiers, henv]

/-- Cyclic typedefs (`typedef B A; typedef A B;`) always terminate in `opaqueTy`
    for every fuel bound. -/
theorem cyclic_typedef_fails_closed
    (env : TypedefEnv) (a b : String)
    (ha : env a = some (some (.specifiers [.ident b])))
    (hb : env b = some (some (.specifiers [.ident a]))) :
    ∀ fuel, classifySpecifiers env [.ident a] fuel = .opaqueTy ∧
            classifySpecifiers env [.ident b] fuel = .opaqueTy := by
  intro fuel
  induction fuel with
  | zero =>
    constructor <;> simp [classifySpecifiers, hasRejectingQual, coreSpecifiers]
  | succ n ih =>
    constructor
    · simp [classifySpecifiers, hasRejectingQual, coreSpecifiers, ha, ih.2]
    · simp [classifySpecifiers, hasRejectingQual, coreSpecifiers, hb, ih.1]

/-- An incomplete struct (absent or `complete = false`) fails closed at
    chain-root resolution. -/
theorem incomplete_struct_root_fails_closed
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (specs : List SpecToken) (stars fuel : Nat) (isArray : Bool)
    (hinc : ∀ tag info, records tag = some info → info.complete = false) :
    resolveChainRoot env records specs stars isArray fuel = .opaqueTy := by
  unfold resolveChainRoot
  cases hdt : declaredType env specs stars isArray fuel with
  | scalar => rfl
  | record _ => rfl
  | opaqueTy => rfl
  | recordPointer tag =>
    cases hrec : records tag with
    | none => simp [hrec]
    | some info =>
      have hc := hinc tag info hrec
      simp [hrec, recordComplete, hc]

/-- A union record (`unionTag = true`) fails closed at chain-root resolution. -/
theorem union_record_root_fails_closed
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (specs : List SpecToken) (stars fuel : Nat) (isArray : Bool)
    (hu : ∀ tag info, records tag = some info → info.unionTag = true) :
    resolveChainRoot env records specs stars isArray fuel = .opaqueTy := by
  unfold resolveChainRoot
  cases hdt : declaredType env specs stars isArray fuel with
  | scalar => rfl
  | record _ => rfl
  | opaqueTy => rfl
  | recordPointer tag =>
    cases hrec : records tag with
    | none => simp [hrec]
    | some info =>
      have h := hu tag info hrec
      simp [hrec, recordComplete, h]

/-- An ambiguous struct (`definitions ≠ 1`) fails closed at chain-root resolution. -/
theorem ambiguous_struct_root_fails_closed
    (env : TypedefEnv) (records : String → Option RecordInfo)
    (specs : List SpecToken) (stars fuel : Nat) (isArray : Bool)
    (hamb : ∀ tag info, records tag = some info → info.definitions ≠ 1) :
    resolveChainRoot env records specs stars isArray fuel = .opaqueTy := by
  unfold resolveChainRoot
  cases hdt : declaredType env specs stars isArray fuel with
  | scalar => rfl
  | record _ => rfl
  | opaqueTy => rfl
  | recordPointer tag =>
    cases hrec : records tag with
    | none => simp [hrec]
    | some info =>
      have h := hamb tag info hrec
      simp [hrec, recordComplete, h]

end QCore.TypedefChainRoot
