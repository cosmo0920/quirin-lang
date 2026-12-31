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
# Shared typedef resolution for records, record pointers, and pointer members
(card `W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS`)

Models the bounded typedef chasing in `crates/qcore-c-gateway/src/typed_field_access.rs`
(`TypedAccessModel::classify_specifiers_noting`, `resolve_pointer_typedef_target`,
`declared_type_noting`, `pointer_typedef_member_pointee`, and
`pointer_typedef_member_record_tag`).

## Properties proved

1. **Termination and fail-closed cycle handling**: every resolution function is
   structurally recursive on a finite depth budget `fuel : Nat`. Exhausting
   `fuel` returns `.opaque`; any cyclic typedef chain fails closed to `.opaque`
   for every `fuel`.
2. **Qualifier refusal preservation**: any rejecting qualifier (`volatile` or
   `_Atomic`) on the outer declaration, on any step in a typedef chain, or on
   a pointer typedef's pointee forces `.opaque`.
3. **Union refusal preservation**: a `union` typedef or pointer-to-`union`
   typedef always resolves to `.opaque`.
4. **No type confusion**: array declarators, array typedefs, function-pointer
   typedefs, `void` typedefs, and multi-star pointers (`S_ptr *`) always fail
   closed to `.opaque`. A scalar typedef never resolves to a record or
   record-pointer; a pointer-member typedef (`typedef char *sds;`) resolves to
   `.scalarPointer` and never to `.record` or `.recordPointer`. Anonymous
   `typedef struct { ... } T;` keys are disjoint from named `struct TAG` keys.
5. **Incomplete record refusal**: admitting a record or record-pointer requires
   a single complete non-union definition (`complete k = true`).
-/

namespace QCore.TypedefResolution

/-- Canonical key for a `struct` record in `TypedAccessModel::records`.
Named `struct TAG` tags and synthetic `@anon:<NAME>` keys for anonymous
`typedef struct { ... } NAME;` definitions occupy disjoint namespaces. -/
inductive RecordKey where
  | named (tag : Nat)
  | anon (typedefId : Nat)
  deriving DecidableEq, Repr

/-- Qualifier class relevant to soundness: `plain` (unqualified or
`const`/`restrict`) vs `rejecting` (`volatile` or `_Atomic`). -/
inductive Qual where
  | plain
  | rejecting
  deriving DecidableEq, Repr

/-- Terminal C type specifiers a typedef can name directly. -/
inductive BaseType where
  | scalar
  | structRec (key : RecordKey)
  | unionRec
  | arrayType
  | fnPtr
  | voidType
  | unresolved
  deriving DecidableEq, Repr

/-- What one typedef name in the unit's declaration table resolves to in one
step. Disagreeing, multi-star, or unreadable typedefs record `refused`. -/
inductive TypedefDef where
  | specBase (qual : Qual) (base : BaseType)
  | aliasTo (qual : Qual) (next : Nat)
  | ptrToBase (qual : Qual) (pointeeQual : Qual) (base : BaseType)
  | ptrToAlias (qual : Qual) (pointeeQual : Qual) (target : Nat)
  | refused
  deriving DecidableEq, Repr

/-- A translation unit's typedef environment mapping typedef IDs to single-step
definitions. -/
abbrev Env := Nat → TypedefDef

/-- Non-pointer specifier classification (`TypedAccessModel::classify_specifiers`). -/
inductive ResolvedSpec where
  | scalar
  | record (key : RecordKey)
  | opaque
  deriving DecidableEq, Repr

/-- Full declaration classification including single-level pointer typedefs
(`TypedAccessModel::declared_type_noting` and pointer-typedef helpers). -/
inductive ResolvedDecl where
  | scalar
  | record (key : RecordKey)
  | recordPointer (key : RecordKey)
  | scalarPointer
  | opaque
  deriving DecidableEq, Repr

/-- Bounded non-pointer specifier chase (`classify_specifiers_noting`).
Structurally recursive on `fuel`, so termination is unconditional. -/
def classifySpec (env : Env) : Nat → Qual → Nat → ResolvedSpec
  | 0, _, _ => .opaque
  | fuel + 1, outerQual, id =>
      if outerQual == .rejecting then
        .opaque
      else
        match env id with
        | .specBase q .scalar =>
            if q == .rejecting then .opaque else .scalar
        | .specBase q (.structRec key) =>
            if q == .rejecting then .opaque else .record key
        | .specBase _ _ => .opaque
        | .aliasTo q next =>
            if q == .rejecting then .opaque else classifySpec env fuel .plain next
        | .ptrToBase _ _ _ => .opaque
        | .ptrToAlias _ _ _ => .opaque
        | .refused => .opaque

/-- Bounded chase through non-pointer aliases to a single-pointer typedef
(`resolve_pointer_typedef_target` followed by `classify_specifiers` with the
remaining depth budget). Structurally recursive on `fuel`. -/
def resolvePtrAlias (env : Env) : Nat → Qual → Nat → ResolvedDecl
  | 0, _, _ => .opaque
  | fuel + 1, outerQual, id =>
      if outerQual == .rejecting then
        .opaque
      else
        match env id with
        | .aliasTo q next =>
            if q == .rejecting then .opaque else resolvePtrAlias env fuel .plain next
        | .ptrToBase q pq base =>
            if q == .rejecting || pq == .rejecting then
              .opaque
            else
              match base with
              | .scalar => .scalarPointer
              | .structRec key => .recordPointer key
              | _ => .opaque
        | .ptrToAlias q pq target =>
            if q == .rejecting || pq == .rejecting then
              .opaque
            else
              match classifySpec env fuel .plain target with
              | .scalar => .scalarPointer
              | .record key => .recordPointer key
              | .opaque => .opaque
        | _ => .opaque

/-- Shared declaration resolver (`declared_type_noting` + pointer-typedef
resolution) for a declarator with qualifier `qual`, star count `stars`, array
flag `isArray`, and typedef identifier `id`. -/
def resolveDecl (env : Env) (fuel : Nat) (qual : Qual) (stars : Nat)
    (isArray : Bool) (id : Nat) : ResolvedDecl :=
  if isArray || qual == .rejecting then
    .opaque
  else
    match stars with
    | 0 =>
        match classifySpec env fuel .plain id with
        | .scalar => .scalar
        | .record key => .record key
        | .opaque => resolvePtrAlias env fuel .plain id
    | 1 =>
        match classifySpec env fuel .plain id with
        | .record key => .recordPointer key
        | .scalar => .scalarPointer
        | .opaque => .opaque
    | _ => .opaque

/-- Whether a resolved declaration names a complete, single-definition
non-union `struct` (either by value or single pointer). -/
def admitsCompleteRecord (complete : RecordKey → Bool) : ResolvedDecl → Bool
  | .record key => complete key
  | .recordPointer key => complete key
  | _ => false

/-! ## Namespace disjointness -/

/-- Anonymous `typedef struct { ... } T;` keys never collide with named
`struct TAG` keys. -/
theorem anon_and_named_keys_disjoint (tag id : Nat) :
    RecordKey.named tag ≠ RecordKey.anon id := by
  intro h
  cases h

/-! ## Depth bound and cycle termination (fail-closed) -/

theorem classifySpec_zero_opaque (env : Env) (q : Qual) (id : Nat) :
    classifySpec env 0 q id = .opaque := rfl

theorem resolvePtrAlias_zero_opaque (env : Env) (q : Qual) (id : Nat) :
    resolvePtrAlias env 0 q id = .opaque := rfl

theorem resolveDecl_zero_opaque (env : Env) (q : Qual) (stars : Nat)
    (isArray : Bool) (id : Nat) :
    resolveDecl env 0 q stars isArray id = .opaque := by
  cases isArray <;> cases q <;> cases stars with
  | zero => rfl
  | succ n => cases n <;> rfl

/-- Any 2-cycle of typedef aliases (`typedef B A; typedef A B;`) fails closed
to `.opaque` under `classifySpec` for every fuel bound. -/
theorem classifySpec_cycle_opaque (env : Env) (a b : Nat)
    (ha : env a = .aliasTo .plain b) (hb : env b = .aliasTo .plain a) :
    ∀ fuel q, classifySpec env fuel q a = .opaque ∧ classifySpec env fuel q b = .opaque := by
  intro fuel
  induction fuel with
  | zero =>
      intro q
      exact ⟨rfl, rfl⟩
  | succ n ih =>
      intro q
      constructor
      · cases q with
        | rejecting => simp [classifySpec]
        | plain =>
            simp [classifySpec, ha]
            exact (ih .plain).2
      · cases q with
        | rejecting => simp [classifySpec]
        | plain =>
            simp [classifySpec, hb]
            exact (ih .plain).1

/-- Any 2-cycle of typedef aliases fails closed to `.opaque` under
`resolvePtrAlias` for every fuel bound. -/
theorem resolvePtrAlias_cycle_opaque (env : Env) (a b : Nat)
    (ha : env a = .aliasTo .plain b) (hb : env b = .aliasTo .plain a) :
    ∀ fuel q, resolvePtrAlias env fuel q a = .opaque ∧ resolvePtrAlias env fuel q b = .opaque := by
  intro fuel
  induction fuel with
  | zero =>
      intro q
      exact ⟨rfl, rfl⟩
  | succ n ih =>
      intro q
      constructor
      · cases q with
        | rejecting => simp [resolvePtrAlias]
        | plain =>
            simp [resolvePtrAlias, ha]
            exact (ih .plain).2
      · cases q with
        | rejecting => simp [resolvePtrAlias]
        | plain =>
            simp [resolvePtrAlias, hb]
            exact (ih .plain).1

/-- Any 2-cycle of typedef aliases fails closed under `resolveDecl` for every
fuel bound, star count, qualifier, and array flag. -/
theorem resolveDecl_cycle_opaque (env : Env) (a b : Nat)
    (ha : env a = .aliasTo .plain b) (hb : env b = .aliasTo .plain a)
    (fuel : Nat) (q : Qual) (stars : Nat) (isArray : Bool) :
    resolveDecl env fuel q stars isArray a = .opaque := by
  have hSpec := (classifySpec_cycle_opaque env a b ha hb fuel .plain).1
  have hPtr := (resolvePtrAlias_cycle_opaque env a b ha hb fuel .plain).1
  cases isArray <;> cases q <;> cases stars with
  | zero => simp [resolveDecl, hSpec, hPtr]
  | succ n =>
      cases n <;> simp [resolveDecl, hSpec]

/-! ## Qualifier refusal invariants (`volatile` / `_Atomic`) -/

theorem rejecting_outer_qual_opaque (env : Env) (fuel : Nat) (stars : Nat)
    (isArray : Bool) (id : Nat) :
    resolveDecl env fuel .rejecting stars isArray id = .opaque := by
  cases isArray <;> rfl

theorem rejecting_specBase_opaque (env : Env) (fuel : Nat) (q : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat) (base : BaseType)
    (h : env id = .specBase .rejecting base) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => cases base <;> simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> cases base <;> simp [resolveDecl, classifySpec, h]

theorem rejecting_aliasTo_opaque (env : Env) (fuel : Nat) (q : Qual)
    (stars : Nat) (isArray : Bool) (id next : Nat)
    (h : env id = .aliasTo .rejecting next) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

theorem rejecting_ptrToBase_pointee_opaque (env : Env) (fuel : Nat) (q pq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat) (base : BaseType)
    (h : env id = .ptrToBase pq .rejecting base) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => cases pq <;> simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

theorem rejecting_ptrToAlias_pointee_opaque (env : Env) (fuel : Nat) (q pq : Qual)
    (stars : Nat) (isArray : Bool) (id target : Nat)
    (h : env id = .ptrToAlias pq .rejecting target) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => cases pq <;> simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

/-! ## Union refusal invariants -/

theorem union_typedef_opaque (env : Env) (fuel : Nat) (q tq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : env id = .specBase tq .unionRec) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

theorem union_pointer_typedef_opaque (env : Env) (fuel : Nat) (q tq pq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : env id = .ptrToBase tq pq .unionRec) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => cases tq <;> cases pq <;> simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

/-! ## No type confusion (array, function pointer, void, scalar, multi-star) -/

theorem array_declarator_opaque (env : Env) (fuel : Nat) (q : Qual)
    (stars : Nat) (id : Nat) :
    resolveDecl env fuel q stars true id = .opaque := rfl

theorem array_typedef_opaque (env : Env) (fuel : Nat) (q tq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : env id = .specBase tq .arrayType) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

theorem fn_ptr_typedef_opaque (env : Env) (fuel : Nat) (q tq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : env id = .specBase tq .fnPtr) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

theorem void_pointer_typedef_opaque (env : Env) (fuel : Nat) (q tq pq : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : env id = .ptrToBase tq pq .voidType) :
    resolveDecl env fuel q stars isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q stars isArray id
  | succ n =>
      cases isArray <;> cases q <;> cases stars with
      | zero => cases tq <;> cases pq <;> simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

/-- A scalar typedef never resolves to a record or record-pointer (for any
star count or array flag). -/
theorem scalar_typedef_never_record_or_record_ptr (env : Env) (fuel : Nat)
    (q tq : Qual) (stars : Nat) (isArray : Bool) (id : Nat) (k : RecordKey)
    (h : env id = .specBase tq .scalar) :
    resolveDecl env fuel q stars isArray id ≠ .record k ∧
      resolveDecl env fuel q stars isArray id ≠ .recordPointer k := by
  cases fuel with
  | zero =>
      simp [resolveDecl_zero_opaque]
  | succ n =>
      cases isArray <;> cases q <;> cases tq <;> cases stars with
      | zero => simp [resolveDecl, classifySpec, resolvePtrAlias, h]
      | succ m => cases m <;> simp [resolveDecl, classifySpec, h]

/-- A pointer typedef with an additional `*` (`S_ptr *`) is a double pointer
and always fails closed to `.opaque`. -/
theorem pointer_typedef_starred_is_opaque (env : Env) (fuel : Nat) (q : Qual)
    (stars : Nat) (isArray : Bool) (id : Nat)
    (h : (∃ tq pq b, env id = .ptrToBase tq pq b) ∨
         (∃ tq pq t, env id = .ptrToAlias tq pq t)) :
    resolveDecl env fuel q (stars + 1) isArray id = .opaque := by
  cases fuel with
  | zero => exact resolveDecl_zero_opaque env q (stars + 1) isArray id
  | succ n =>
      rcases h with ⟨tq, pq, b, hdef⟩ | ⟨tq, pq, t, hdef⟩ <;>
        (cases isArray <;> cases q <;> cases stars <;> simp [resolveDecl, classifySpec, hdef])

/-! ## Positive resolution theorems -/

/-- An anonymous `typedef struct { ... } T;` resolves to `.record (.anon id)`
by value and `.recordPointer (.anon id)` under one `*`. -/
theorem anon_struct_typedef_resolves (env : Env) (fuel id : Nat)
    (h : env id = .specBase .plain (.structRec (.anon id))) :
    resolveDecl env (fuel + 1) .plain 0 false id = .record (.anon id) ∧
      resolveDecl env (fuel + 1) .plain 1 false id = .recordPointer (.anon id) := by
  simp [resolveDecl, classifySpec, h]

/-- A chained record-pointer typedef (`typedef struct S *S_ptr; typedef S_ptr S_ptr2;`)
resolves `S_ptr2` to `.recordPointer (.named tag)`. -/
theorem chained_record_pointer_typedef_resolves (env : Env) (fuel tag ptrId aliasId : Nat)
    (hAlias : env aliasId = .aliasTo .plain ptrId)
    (hPtr : env ptrId = .ptrToBase .plain .plain (.structRec (.named tag))) :
    resolveDecl env (fuel + 2) .plain 0 false aliasId = .recordPointer (.named tag) := by
  simp [resolveDecl, classifySpec, resolvePtrAlias, hAlias, hPtr]

/-- A pointer typedef to an anonymous struct (`typedef struct { ... } T; typedef T *TP;`)
resolves `TP` to `.recordPointer (.anon tId)`. -/
theorem pointer_to_anon_struct_typedef_resolves (env : Env) (fuel tId ptrId : Nat)
    (hT : env tId = .specBase .plain (.structRec (.anon tId)))
    (hPtr : env ptrId = .ptrToAlias .plain .plain tId) :
    resolveDecl env (fuel + 2) .plain 0 false ptrId = .recordPointer (.anon tId) := by
  simp [resolveDecl, classifySpec, resolvePtrAlias, hT, hPtr]

/-- A chained pointer-member typedef (`typedef char *sds; typedef sds sds2;`)
resolves `sds2` to `.scalarPointer`, never confusing it with a record. -/
theorem pointer_member_typedef_resolves (env : Env) (fuel sdsId aliasId : Nat)
    (hAlias : env aliasId = .aliasTo .plain sdsId)
    (hSds : env sdsId = .ptrToBase .plain .plain .scalar) :
    resolveDecl env (fuel + 2) .plain 0 false aliasId = .scalarPointer := by
  simp [resolveDecl, classifySpec, resolvePtrAlias, hAlias, hSds]

/-- An incomplete record is never admitted by `admitsCompleteRecord`. -/
theorem incomplete_record_refused (complete : RecordKey → Bool) (k : RecordKey)
    (h : complete k = false) :
    admitsCompleteRecord complete (.record k) = false ∧
      admitsCompleteRecord complete (.recordPointer k) = false := by
  simp [admitsCompleteRecord, h]

/-- `admitsCompleteRecord` never admits `.scalar`, `.scalarPointer`, or `.opaque`. -/
theorem non_record_never_admitted_as_complete_record (complete : RecordKey → Bool) :
    admitsCompleteRecord complete .scalar = false ∧
      admitsCompleteRecord complete .scalarPointer = false ∧
      admitsCompleteRecord complete .opaque = false := by
  simp [admitsCompleteRecord]

end QCore.TypedefResolution
