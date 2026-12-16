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

import QCore.IndirectCalls

/-! # A compatible-function-type `BitCast` in rule 11p's resolution (card FQ-58)

Follow-up CG22-CALLBACK-OPEN-ACTUALS. A K&R definition `static void f() {…}`
has no prototype, so passing `f` where `void (*)(void)` is expected makes
Clang insert an implicit `BitCast` from `void (*)()` above the decay. Rule
11p's resolution read every implicit cast but the decay and `NoOp` as an open
set. The cast changes the pointer's type, not the function it designates
(C11 6.3.2.3p8), and a call through it is defined only when the two function
types are compatible. The amended reading (`compatible_function_cast.rs`)
admits the cast as its designator only when Clang's AST shows that
compatibility (C11 6.7.6.3p15).

This module states 6.7.6.3p15's parameter clauses over numbered types and
proves:

* **an admitted cast is between compatible types**
  (`an_admitted_cast_is_between_compatible_types`): when the destination is a
  prototype with no parameters, the function is defined in the unit and every
  declaration of it is `R ()` or `R (void)` with the destination's return
  type, every declaration, the definition included, is compatible with the
  destination;
* **the admission is exactly that shape** (`admitted_only_from_unprototyped_to_void`),
  bound to the Rust by the single-source vectors
  `crates/qcore-c-gateway/tests/vectors/compatible_function_cast.vectors.json`
  (`QCore.Vectors.CompatibleFunctionCastVectors`);
* **the definition check is load-bearing**
  (`a_definition_with_a_parameter_is_incompatible`,
  `a_declaration_with_a_parameter_is_refused`): a K&R definition with an
  identifier is not compatible with `R (void)`, and the admission refuses it;
* **the cast adds no candidate** (`a_cast_adds_no_candidate`): an admitted
  cast resolves to its operand's set, so a singleton stays that designator;
* **fail-closed** (`a_refused_cast_stays_open`, `a_refused_cast_is_unknown`):
  every other cast is an open set, which rule 11p's join reads `Unknown`;
* **non-vacuity** on `mk_set_up_tls_keys`'s shape
  (`the_pthread_once_shape_resolves`).

Faithful extraction of Clang's type spellings and declarations, the default
argument promotions (`promote`) and the Rust-to-Lean correspondence remain
review premises (standing constraint 28).
-/

namespace QCore.CompatibleFunctionCast

/-- A function type's parameter part as C11 6.7.6.3 distinguishes it; types
are numbered. -/
inductive Params where
  /-- A parameter type list (`(void)` is the empty list), with or without an
  ellipsis. -/
  | proto (ps : List Nat) (variadic : Bool)
  /-- A function definition's (possibly empty) identifier list, with the
  identifiers' declared types. -/
  | identifierListDef (ids : List Nat)
  /-- A declarator that is not part of a definition, with an empty
  identifier list (`R f();`). -/
  | emptyIdentifierListDecl
  deriving DecidableEq, Repr

/-- A function type. -/
structure FnType where
  ret : Nat
  params : Params
  deriving DecidableEq, Repr

/-- C11 6.7.6.3p15's parameter clauses over a map `promote` (the default
argument promotions, 6.5.2.2p6); compatibility of numbered types is equality.
An ellipsis beside an identifier list is read as incompatible, which is never
weaker than the standard. Two types without a parameter type list are
constrained by their return types only. -/
def paramsCompatible (promote : Nat → Nat) : Params → Params → Bool
  | .proto ps v, .proto qs w => ps == qs && v == w
  | .proto ps v, .identifierListDef ids => !v && ps == ids.map promote
  | .identifierListDef ids, .proto ps v => !v && ps == ids.map promote
  | .proto ps v, .emptyIdentifierListDecl => !v && ps.all (fun p => promote p == p)
  | .emptyIdentifierListDecl, .proto ps v => !v && ps.all (fun p => promote p == p)
  | _, _ => true

/-- Compatible function types: compatible return types and parameters. -/
def compatible (promote : Nat → Nat) (a b : FnType) : Bool :=
  a.ret == b.ret && paramsCompatible promote a.params b.params

/-- The class of a type spelling the Rust reads (`CastType`). -/
inductive CastType where
  | zeroParamProto
  | protoWithParams
  | variadicProto
  | noProto
  | other
  deriving DecidableEq, Repr

/-- `admits`: the destination takes no parameters, the source is
unprototyped, the return types agree, the function is defined in the unit and
every declaration of it is `R ()` or `R (void)`. -/
def admitCast (destination source : CastType) (sameReturn defined everyDeclarationEmpty : Bool) :
    Bool :=
  destination == .zeroParamProto && source == .noProto && sameReturn && defined &&
    everyDeclarationEmpty

theorem admitted_only_from_unprototyped_to_void {d s : CastType} {r df e : Bool}
    (h : admitCast d s r df e = true) :
    d = .zeroParamProto ∧ s = .noProto ∧ r = true ∧ df = true ∧ e = true := by
  unfold admitCast at h
  simp only [Bool.and_eq_true, beq_iff_eq] at h
  exact ⟨h.1.1.1.1, h.1.1.1.2, h.1.1.2, h.1.2, h.2⟩

/-- One file-scope declaration: its type and whether it has a body. Clang
spells `R ()` both for a definition with an empty identifier list and for a
declarator with none; the body tells them apart. -/
structure Decl where
  ty : FnType
  body : Bool
  deriving DecidableEq, Repr

/-- `R ()` or `R (void)`, with return type `r`. -/
def emptyOrVoid (r : Nat) (d : Decl) : Bool :=
  d.ty.ret == r &&
    (d.ty.params == .proto [] false ||
      d.ty.params == (if d.body then .identifierListDef [] else .emptyIdentifierListDecl))

def everyDeclarationEmpty (r : Nat) (ds : List Decl) : Bool := ds.all (emptyOrVoid r)

def defined (ds : List Decl) : Bool := ds.any (·.body)

/-- The destination `R (*)(void)`'s function type. -/
def toVoid (r : Nat) : FnType := ⟨r, .proto [] false⟩

theorem an_empty_declaration_is_compatible (promote : Nat → Nat) (r : Nat) (d : Decl)
    (h : emptyOrVoid r d = true) : compatible promote (toVoid r) d.ty = true := by
  obtain ⟨⟨ret, params⟩, body⟩ := d
  simp only [emptyOrVoid, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at h
  obtain ⟨hr, hp⟩ := h
  subst hr
  cases body
  · rcases hp with hp | hp
    · subst hp; simp [compatible, paramsCompatible, toVoid]
    · have hp' : params = .emptyIdentifierListDecl := by simpa using hp
      subst hp'; simp [compatible, paramsCompatible, toVoid]
  · rcases hp with hp | hp
    · subst hp; simp [compatible, paramsCompatible, toVoid]
    · have hp' : params = .identifierListDef [] := by simpa using hp
      subst hp'; simp [compatible, paramsCompatible, toVoid]

theorem an_admitted_cast_is_between_compatible_types (promote : Nat → Nat) (r : Nat)
    (ds : List Decl) {s : CastType} {sr : Bool}
    (h : admitCast .zeroParamProto s sr (defined ds) (everyDeclarationEmpty r ds) = true) :
    (∀ d ∈ ds, compatible promote (toVoid r) d.ty = true) ∧ ∃ d ∈ ds, d.body = true := by
  obtain ⟨-, -, -, hdef, hall⟩ := admitted_only_from_unprototyped_to_void h
  refine ⟨fun d hd => ?_, ?_⟩
  · exact an_empty_declaration_is_compatible promote r d
      ((List.all_eq_true.mp hall) d hd)
  · simpa [defined] using hdef

/-- `void f(a) int a; {…}`: a definition with one identifier. -/
def oneIdentifier : Decl := ⟨⟨0, .identifierListDef [1]⟩, true⟩

theorem a_definition_with_a_parameter_is_incompatible (promote : Nat → Nat) :
    compatible promote (toVoid 0) oneIdentifier.ty = false := by
  simp [compatible, paramsCompatible, toVoid, oneIdentifier]

theorem a_declaration_with_a_parameter_is_refused (s : CastType) (sr : Bool) :
    admitCast .zeroParamProto s sr (defined [oneIdentifier])
      (everyDeclarationEmpty 0 [oneIdentifier]) = false := by
  cases s <;> cases sr <;> decide

/-- A callee or callback actual, as the resolution reads it. -/
inductive Callee where
  | designator (f : Nat)
  /-- An implicit `BitCast` the admission did or did not admit. -/
  | bitCast (admitted : Bool) (inner : Callee)
  | opaque
  deriving DecidableEq, Repr

/-- The candidate set, `none` for an open set. -/
def resolve : Callee → Option (List Nat)
  | .designator f => some [f]
  | .bitCast true inner => resolve inner
  | .bitCast false _ => none
  | .opaque => none

theorem a_cast_adds_no_candidate {a : Bool} {inner : Callee} {S : List Nat}
    (h : resolve (.bitCast a inner) = some S) : resolve inner = some S := by
  cases a <;> simp_all [resolve]

theorem a_refused_cast_stays_open (inner : Callee) : resolve (.bitCast false inner) = none := rfl

theorem a_refused_cast_is_unknown (inner : Callee) (vs : List QCore.IndirectCalls.Verdict) :
    QCore.IndirectCalls.joinOver (resolve (.bitCast false inner)).isSome vs = .unknown :=
  QCore.IndirectCalls.an_open_set_is_unknown vs

/-- `pthread_once(&mk_server_tls_setup_once, mk_set_up_tls_keys)` over the
K&R definition `static void mk_set_up_tls_keys() {…}` (Monkey's
`mk_server/monkey.c:35`, `:161`): admitted, so the candidate is the function. -/
theorem the_pthread_once_shape_resolves :
    resolve (.bitCast (admitCast .zeroParamProto .noProto true
      (defined [⟨⟨0, .identifierListDef []⟩, true⟩])
      (everyDeclarationEmpty 0 [⟨⟨0, .identifierListDef []⟩, true⟩])) (.designator 7)) =
      some [7] := by
  decide

end QCore.CompatibleFunctionCast
