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

import QCore.MemberVoidSetterFormal

/-!
# A member closure's candidate names the definition its designator denotes

Card **MEMBER-CLOSURE-DEFINITION-IDENTITY** (gateway rule 12n, amended in
place). Card MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL opened a member whose
designator's name another unit also gives a static function
(`QCore.MemberVoidSetterFormal.another_units_static_opens`): candidates were
names, and a candidate's contract or in-unit summary is found by name.

C11 6.2.2: a designator in a unit denotes that unit's own static function when
the unit defines the name with internal linkage, and the external function
otherwise. So the closure can name the definition (`candidate`), and a
deciding unit reads a candidate by name only where the name denotes that same
definition there (`resolve`). What it shows:

* a designator whose name no other unit gives a static is the plain name, as
  before (`an_unshared_name_stays_plain`);
* a shared name stored in a unit with no identity opens the member
  (`an_unresolved_definition_opens`);
* a qualified candidate denotes exactly the definition its storing unit's
  designator denotes (`a_qualified_candidate_is_its_definition`);
* a deciding unit reads a qualified candidate by name only when the name
  denotes that definition there (`read_by_name_only_where_it_denotes_it`,
  and composed with the store, `decided_by_name_only_for_the_same_definition`);
  so another unit's static and an external function a static shadows are
  never read by name (`another_units_static_is_never_read_by_name`,
  `a_shadowed_external_is_never_read_by_name`);
* `vectors` and `resolveVectors` are the Rust `IDENTITY_VECTORS` and
  `RESOLVE_VECTORS` (`member_definition_identity::tests`).

What this is not: a model of the unit's identity. That two units with equal
SHA-256 of their preprocessed text define the same static function, that the
pre-pass and the analysis read the same text, and which definitions a unit's
facts record as static are the reading's own (a rule-28 extraction premise);
`tests/log_print_member_contracts.rs` is its control.
-/

namespace QCore.MemberDefinitionIdentity

/-- A definition: a unit's static function (by the unit's identity), or the
external function. -/
inductive Def where
  | unit (id : String)
  | external
  deriving DecidableEq, Repr

/-- A candidate: a name, qualified by its definition or plain. -/
structure Candidate where
  name : String
  definition : Option Def
  deriving DecidableEq, Repr

/-- C11 6.2.2: what a name denotes in a unit (`identity` its identity) that
does or does not define the name with internal linkage. `none` when the unit
defines it but has no identity. -/
def denotation (identity : Option String) (definesStatic : Bool) : Option Def :=
  if definesStatic then identity.map Def.unit else some .external

/-- The candidate a designator `name` stored in a unit contributes:
`ambiguous` when another unit defines a static of the name. `none` opens. -/
def candidate (ambiguous definesStatic : Bool) (identity : Option String)
    (name : String) : Option Candidate :=
  if ambiguous then
    match identity with
    | none => none
    | some id => some ⟨name, denotation (some id) definesStatic⟩
  else some ⟨name, none⟩

/-- How a deciding unit reads a candidate: `some name` by that name (its
contract or in-unit summary), `none` kept qualified (no contract). -/
def resolve (own : Option String) (definesStatic : Bool) (c : Candidate) :
    Option String :=
  match c.definition with
  | none => some c.name
  | some d => if denotation own definesStatic = some d then some c.name else none

/-- **A name no other unit gives a static stays the plain name.** -/
theorem an_unshared_name_stays_plain (s : Bool) (identity : Option String)
    (name : String) : candidate false s identity name = some ⟨name, none⟩ := rfl

/-- **A shared name stored in a unit with no identity opens the member.** -/
theorem an_unresolved_definition_opens (s : Bool) (name : String) :
    candidate true s none name = none := rfl

/-- **A qualified candidate is the definition its storing unit's designator
denotes.** -/
theorem a_qualified_candidate_is_its_definition {s : Bool} {identity : Option String}
    {name : String} {c : Candidate} (h : candidate true s identity name = some c) :
    c.name = name ∧ c.definition = denotation identity s := by
  cases identity with
  | none => simp [candidate] at h
  | some id =>
    have h' : some (⟨name, denotation (some id) s⟩ : Candidate) = some c := h
    cases h'
    exact ⟨rfl, rfl⟩

/-- **A deciding unit reads a qualified candidate by name only where the name
denotes that definition there.** -/
theorem read_by_name_only_where_it_denotes_it {own : Option String} {s : Bool}
    {c : Candidate} {d : Def} {n : String} (hd : c.definition = some d)
    (h : resolve own s c = some n) : n = c.name ∧ denotation own s = some d := by
  simp only [resolve, hd] at h
  split at h
  · rename_i he
    exact ⟨(Option.some.inj h).symm, he⟩
  · cases h

/-- **Composed with the store: a candidate stored in one unit is decided by
name in another only when the name denotes the same definition in both.** -/
theorem decided_by_name_only_for_the_same_definition {sU sV : Bool}
    {idU : String} {ownV : Option String} {name n : String} {c : Candidate}
    (hc : candidate true sU (some idU) name = some c) (h : resolve ownV sV c = some n) :
    n = name ∧ denotation ownV sV = denotation (some idU) sU := by
  obtain ⟨hn, hd⟩ := a_qualified_candidate_is_its_definition hc
  have hsome : ∃ d, c.definition = some d := by
    rw [hd]
    cases sU <;> exact ⟨_, rfl⟩
  obtain ⟨d, hd'⟩ := hsome
  obtain ⟨hn', hden⟩ := read_by_name_only_where_it_denotes_it hd' h
  refine ⟨hn'.trans hn, ?_⟩
  rw [hden, ← hd', hd]

/-- **Another unit's static is never read by name.** -/
theorem another_units_static_is_never_read_by_name {own : Option String} {s : Bool}
    {name id : String} (hne : own ≠ some id) :
    resolve own s ⟨name, some (.unit id)⟩ = none := by
  have hd : denotation own s ≠ some (.unit id) := by
    cases s with
    | false => simp [denotation]
    | true =>
      cases own with
      | none => simp [denotation]
      | some o =>
        have : o ≠ id := fun h => hne (by rw [h])
        simp [denotation, this]
  simp [resolve, hd]

/-- **An external candidate is never read by name in a unit whose own static
shadows the name.** -/
theorem a_shadowed_external_is_never_read_by_name (own : Option String)
    (name : String) : resolve own true ⟨name, some .external⟩ = none := by
  cases own <;> simp [resolve, denotation]

/-- A candidate as the Rust vectors spell it. -/
def render (c : Candidate) : String :=
  match c.definition with
  | none => c.name
  | some (.unit id) => c.name ++ "@" ++ id
  | some .external => c.name ++ "@external"

/-- The Rust `IDENTITY_VECTORS`: units defining a static `f`, the storing
unit, its identity, and the rendered candidate (`none` open). -/
def vectors : List (List Nat × Nat × Option String × Option String) :=
  [ ([], 0, some "u0", some "f"),
    ([0], 0, some "u0", some "f"),
    ([0, 1], 0, some "u0", some "f@u0"),
    ([1], 0, some "u0", some "f@external"),
    ([0, 1], 0, none, none),
    ([1], 0, none, none) ]

/-- The candidate of a vector row. -/
def vectorCandidate (defining : List Nat) (unit : Nat) (identity : Option String) :
    Option String :=
  (candidate (QCore.MemberVoidSetterFormal.ambiguous defining unit)
    (defining.contains unit) identity "f").map render

/-- **The vectors hold.** -/
theorem vectors_hold :
    vectors.all (fun (d, u, i, expected) => vectorCandidate d u i == expected) = true := by
  decide

/-- A candidate parsed from the Rust spelling used in `resolveVectors`. -/
def parse : String → Candidate
  | "f" => ⟨"f", none⟩
  | "f@external" => ⟨"f", some .external⟩
  | "f@u0" => ⟨"f", some (.unit "u0")⟩
  | "f@u1" => ⟨"f", some (.unit "u1")⟩
  | other => ⟨other, none⟩

/-- How a deciding unit reads a candidate, spelled: the name, or the
candidate kept qualified. -/
def readAs (own : Option String) (s : Bool) (c : Candidate) : String :=
  (resolve own s c).getD (render c)

/-- The Rust `RESOLVE_VECTORS`: a candidate, the deciding unit's identity,
whether it defines `f` static, and what it reads. -/
def resolveVectors : List (String × Option String × Bool × String) :=
  [ ("f", some "u0", true, "f"),
    ("f", none, false, "f"),
    ("f@u0", some "u0", true, "f"),
    ("f@u1", some "u0", true, "f@u1"),
    ("f@u0", some "u0", false, "f@u0"),
    ("f@u0", none, true, "f@u0"),
    ("f@external", some "u0", false, "f"),
    ("f@external", some "u0", true, "f@external"),
    ("f@external", none, false, "f") ]

/-- **The resolve vectors hold.** -/
theorem resolve_vectors_hold :
    resolveVectors.all (fun (c, own, s, expected) => readAs own s (parse c) == expected)
      = true := by
  decide

/-!
## Prior-declaration internal linkage (C11 6.2.2p3–5)

Card **MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION** (gateway rule 12n,
amended in place): a function definition without `static` after a visible
`static` declaration in the same translation unit has internal linkage
(C11 6.2.2p4–5). `MemberFacts::internal` walks Clang's `previousDecl` chain
so such a definition is recorded as internal, rather than read as external.
-/

/-- Whether a `FunctionDecl` has internal linkage under C11 6.2.2p3–5:
either its own `storageClass` is `static` (`isStatic`), or its `previousDecl`
refers to an earlier internal declaration in `priorInternal`. -/
def declIsInternal (priorInternal : List String) (isStatic : Bool)
    (previousDecl : Option String) : Bool :=
  isStatic || match previousDecl with
    | some p => priorInternal.contains p
    | none => false

/-- One `FunctionDecl` in a translation unit's declaration sequence: its AST
node id, optional `previousDecl` id, and whether its own storage class is
`static`. -/
structure DeclNode where
  id : String
  previousDecl : Option String
  isStatic : Bool
  deriving DecidableEq, Repr

/-- Propagate internal linkage across a declaration sequence in source order
and return whether the final declaration has internal linkage. -/
def finalDeclInternal (decls : List DeclNode) : Bool :=
  (decls.foldl (fun (acc : List String × Bool) d =>
    let internal := declIsInternal acc.1 d.isStatic d.previousDecl
    let next := if internal then acc.1 ++ [d.id] else acc.1
    (next, internal)) ([], false)).2

/-- **A declaration with `static` storage class has internal linkage.** -/
theorem static_decl_is_internal (prior : List String) (prev : Option String) :
    declIsInternal prior true prev = true := rfl

/-- **A redeclaration whose `previousDecl` is internal has internal linkage
even without `static` (C11 6.2.2p4–5).** -/
theorem prior_static_makes_redecl_internal {prior : List String} {p : String}
    (isStatic : Bool) (h : prior.contains p = true) :
    declIsInternal prior isStatic (some p) = true := by
  simp only [declIsInternal, h, Bool.or_true]

/-- **A non-static declaration without a prior internal declaration is not
internal.** -/
theorem external_without_prior_static_is_not_internal {prior : List String}
    {prev : Option String} (h : ∀ p, prev = some p → prior.contains p = false) :
    declIsInternal prior false prev = false := by
  cases prev with
  | none => rfl
  | some p => simp only [declIsInternal, h p rfl, Bool.false_or]

/-- **A definition made internal by a prior `static` declaration is qualified
as its unit's static, never as `@external`, and is never read by name in
another unit.** -/
theorem prior_internal_never_read_by_name_in_other_unit {prior : List String}
    {p idU name : String} {ownV : Option String} {sV : Bool} {c : Candidate}
    (hp : prior.contains p = true)
    (hc : candidate true (declIsInternal prior false (some p)) (some idU) name = some c)
    (hne : ownV ≠ some idU) :
    resolve ownV sV c = none := by
  have hint : declIsInternal prior false (some p) = true :=
    prior_static_makes_redecl_internal false hp
  rw [hint] at hc
  have hdef : c = ⟨name, some (.unit idU)⟩ := by
    simp [candidate, denotation] at hc
    exact hc.symm
  rw [hdef]
  exact another_units_static_is_never_read_by_name hne

/-- The Rust `LINKAGE_VECTORS` (`callback_member_closure::LINKAGE_VECTORS`). -/
def linkageVectors : List (List DeclNode × Bool) :=
  [ ([⟨"0x1", none, true⟩], true),
    ([⟨"0x1", none, false⟩], false),
    ([⟨"0x1", none, true⟩, ⟨"0x2", some "0x1", false⟩], true),
    ([⟨"0x1", none, true⟩, ⟨"0x2", some "0x1", false⟩, ⟨"0x3", some "0x2", false⟩], true),
    ([⟨"0x1", none, false⟩, ⟨"0x2", some "0x1", false⟩], false),
    ([⟨"0x1", none, true⟩, ⟨"0x2", none, false⟩], false),
    ([⟨"0x2", some "0x99", false⟩], false) ]

/-- **The linkage vectors hold.** -/
theorem linkage_vectors_hold :
    linkageVectors.all (fun (decls, expected) => finalDeclInternal decls == expected)
      = true := by
  decide

end QCore.MemberDefinitionIdentity
