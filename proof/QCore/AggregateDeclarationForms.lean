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

import QCore.AggregateValue
import QCore.TypedDeclarationReading

/-!
# Aggregate and multi-declarator declaration forms (card CG14-DECLARATION-FORMS, gateway rules 11f / 38h)

Formalizes the fail-closed conformance boundary for declaration forms across
`crates/qcore-c-gateway/src/legacy_aggregate_value.rs` (`aggregate_declaration`),
`crates/qcore-c-gateway/src/aggregate_value.rs` (`automatic_object`,
`read_initializer`, `decide_copy`), `crates/qcore-c-gateway/src/legacy_classify.rs`
(the initialized multi-declarator call gate), and
`crates/qcore-c-gateway/src/typed_declaration.rs` (rule 38h for uninitialized
automatic declarations).

## Refused forms (fail-closed, never `Safe`)
1. **Initialized multi-declarator aggregates** (`struct S a = {0}, b = {0};`):
   `declaratorCount ≠ 1` → `DeclRefusal.severalDeclarators`.
2. **Non-automatic aggregate declarations in CG14** (`static`, `extern`,
   `register`, or `_Thread_local` / `tls = true`):
   `storageClass ≠ .none ∨ tls = true` → `DeclRefusal.notAutomatic`.
   (Block-scope `static` / `_Thread_local` constant declarations are handled
   separately by CG15 rule 11h as `NoOp` with no per-call binding; CG14
   itself never reads them as automatic zero-initializers.)
3. **Declarations without a single initializer** (`initCount ≠ 1`):
   `DeclRefusal.noSingleInitializer`.
4. **Non-record, non-array declarations in CG14** (scalar, pointer, or unread
   type when `isArray = false`): `DeclRefusal.notRecordOrArray`.
5. **Aggregate initializers containing an unadmitted leaf** (such as
   `Leaf.call` from an uncontracted or acquiring call, `Leaf.localPointer`,
   `Leaf.formalPointer`, `Leaf.address`, etc.): `DeclRefusal.unadmittedLeaf`.
6. **Initialized multi-declarator pointer declarations with custody calls**
   (`void *p = q_alloc(), *q = q_alloc();`, `vp_t p = 0, q = q_alloc();`,
   `vp_t p = q_alloc(), q = p;`): `decideMultiDeclaratorCall` refuses whenever
   `declarationLike = true ∧ hasAssignment = true ∧ hasTopLevelComma = true`,
   so no sibling declarator's acquisition or alias is ever silently dropped.

## Admitted positive controls
* **Single automatic aggregate zero-initialization** (`struct S s = {0};`):
  one automatic `VarDecl`, one `InitListExpr` whose every leaf is admitted
  (`Leaf.zero` / `Leaf.scalar` / `Leaf.null`), carrying no identity
  (`QCore.AggregateValue.zero_fill_has_no_identity`).
* **Uninitialized automatic multi-declarator scalar declarations**
  (`int a, b;`, or typedef-spelled via rule 38h): admitted as `NoOp` with no
  bindings changed (`QCore.TypedDeclarationReading.the_lowering_changes_no_binding`).
-/

namespace QCore.AggregateDeclarationForms

open QCore.AggregateValue (Cls Leaf Side decideCopy)
open QCore.TypedDeclarationReading (Facts refuses)

/-! ## Verdict and refusal model -/

/-- Four-value-compatible gateway verdict for a declaration statement. -/
inductive DeclVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join of verdicts (`Safe < Unknown < Unsafe`), sticky fail-closed. -/
def joinVerdict : DeclVerdict → DeclVerdict → DeclVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Storage class on a Clang `VarDecl` (`declaration["storageClass"]`). -/
inductive StorageClass where
  | none
  | static_
  | extern_
  | register_
  | other
  deriving DecidableEq, Repr

/-- Initializer shape of a single `VarDecl` in `aggregate_declaration`. -/
inductive InitShape where
  /-- Braced `InitListExpr` with its flattened leaf classes. -/
  | initList (leaves : List Leaf)
  /-- String literal initializing a character array (`char buf[] = "..."`). -/
  | stringCharArray
  /-- String literal initializing a non-character array. -/
  | stringNonCharArray
  /-- Record copy initializer (`struct R a = b;`) with its source side. -/
  | copyExpr (src : Side)
  deriving DecidableEq, Repr

/-- Named refusals mirroring `legacy_aggregate_value.rs::aggregate_declaration`. -/
inductive DeclRefusal where
  | severalDeclarators
  | notAutomatic
  | noSingleInitializer
  | notRecordOrArray
  | stringNonCharArray
  | unadmittedLeaf (leaf : Leaf)
  | arrayExprInitializer
  | copyRefused (reason : String)
  deriving DecidableEq, Repr

/-- Outcome of `aggregate_declaration`: admitted (with whether pointer-guard is
required) or a named refusal. -/
inductive DeclOutcome where
  | admit (guarded : Bool)
  | refuse (reason : DeclRefusal)
  deriving DecidableEq, Repr

/-- Abstract AST facts for one `DeclStmt` consulted by `aggregate_declaration`. -/
structure AggregateDeclInput where
  /-- Number of non-`RecordDecl` declarators in the `DeclStmt`. -/
  declaratorCount : Nat
  /-- Whether the sole declarator is a `VarDecl`. -/
  isVarDecl : Bool
  /-- `declaration["storageClass"]`. -/
  storageClass : StorageClass
  /-- Whether `declaration["tls"]` is present (`_Thread_local` / `__thread`). -/
  tls : Bool
  /-- Number of children (initializers) on the `VarDecl`. -/
  initCount : Nat
  /-- Whether the declared type is an array. -/
  isArray : Bool
  /-- `facts.class_of(declaration)` (or inline unnamed record class). -/
  typeClass : Cls
  /-- Shape of the sole initializer (meaningful when `initCount = 1`). -/
  initShape : InitShape
  deriving DecidableEq, Repr

/-- Whether a `Cls` can hold a pointer identity (`TypeClass::may_hold_identity`). -/
def mayHoldIdentity : Cls → Bool
  | .scalar | .custodyFree => false
  | .pointer | .pointerBearing | .unread => true

/-- Whether an `InitListExpr`'s leaves are all admitted; returns the first
unadmitted leaf if any. -/
def firstUnadmittedLeaf : List Leaf → Option Leaf
  | [] => none
  | l :: ls => if l.admitted then firstUnadmittedLeaf ls else some l

/-- Pure decision function matching `legacy_aggregate_value.rs::aggregate_declaration`. -/
def decideAggregateDeclaration (d : AggregateDeclInput) : DeclOutcome :=
  if d.declaratorCount ≠ 1 then
    .refuse .severalDeclarators
  else if !d.isVarDecl || d.storageClass != .none || d.tls then
    .refuse .notAutomatic
  else if d.initCount ≠ 1 then
    .refuse .noSingleInitializer
  else if !d.isArray && !(d.typeClass == .custodyFree || d.typeClass == .pointerBearing) then
    .refuse .notRecordOrArray
  else
    let guarded := mayHoldIdentity d.typeClass
    match d.initShape with
    | .stringCharArray => .admit false
    | .stringNonCharArray => .refuse .stringNonCharArray
    | .initList leaves =>
      match firstUnadmittedLeaf leaves with
      | none => .admit guarded
      | some bad => .refuse (.unadmittedLeaf bad)
    | .copyExpr src =>
      if d.isArray then
        .refuse .arrayExprInitializer
      else
        let r := decideCopy d.typeClass .frame src
        if r == "admit" then .admit false else .refuse (.copyRefused r)

/-- Map a `DeclOutcome` to its gateway verdict. -/
def outcomeVerdict : DeclOutcome → DeclVerdict
  | .admit _ => .safe
  | .refuse _ => .unknown

/-! ## Refusal theorems for `decideAggregateDeclaration` -/

/-- Multi-declarator aggregate declarations (`struct S a = {0}, b = {0};`) always
refuse with `severalDeclarators`. -/
theorem multi_declarator_aggregate_refused (d : AggregateDeclInput)
    (h : d.declaratorCount ≠ 1) :
    decideAggregateDeclaration d = .refuse .severalDeclarators := by
  simp [decideAggregateDeclaration, h]

/-- Non-automatic declarations (`static`, `extern`, `register`) always refuse
in CG14 (`notAutomatic`). -/
theorem non_automatic_storage_class_refused (d : AggregateDeclInput)
    (h1 : d.declaratorCount = 1) (hs : d.storageClass ≠ .none) :
    decideAggregateDeclaration d = .refuse .notAutomatic := by
  have hne : (d.storageClass != .none) = true := bne_iff_ne.mpr hs
  simp [decideAggregateDeclaration, h1, hne]

/-- Thread-local declarations (`_Thread_local` / `__thread`, `tls = true`)
always refuse in CG14 (`notAutomatic`). -/
theorem thread_local_declaration_refused (d : AggregateDeclInput)
    (h1 : d.declaratorCount = 1) (ht : d.tls = true) :
    decideAggregateDeclaration d = .refuse .notAutomatic := by
  simp [decideAggregateDeclaration, h1, ht]

/-- Non-`VarDecl` declarations always refuse in CG14 (`notAutomatic`). -/
theorem non_vardecl_refused (d : AggregateDeclInput)
    (h1 : d.declaratorCount = 1) (hv : d.isVarDecl = false) :
    decideAggregateDeclaration d = .refuse .notAutomatic := by
  simp [decideAggregateDeclaration, h1, hv]

/-- Declarations without a single initializer always refuse in CG14
(`noSingleInitializer`). -/
theorem missing_or_multiple_init_refused (d : AggregateDeclInput)
    (h1 : d.declaratorCount = 1) (hv : d.isVarDecl = true)
    (hs : d.storageClass = .none) (ht : d.tls = false)
    (hi : d.initCount ≠ 1) :
    decideAggregateDeclaration d = .refuse .noSingleInitializer := by
  simp [decideAggregateDeclaration, h1, hv, hs, ht, hi]

/-- Non-record, non-array declarations refuse in CG14 (`notRecordOrArray`). -/
theorem non_record_non_array_refused (d : AggregateDeclInput)
    (h1 : d.declaratorCount = 1) (hv : d.isVarDecl = true)
    (hs : d.storageClass = .none) (ht : d.tls = false) (hi : d.initCount = 1)
    (ha : d.isArray = false)
    (hc : d.typeClass ≠ .custodyFree ∧ d.typeClass ≠ .pointerBearing) :
    decideAggregateDeclaration d = .refuse .notRecordOrArray := by
  have hc1 : (d.typeClass == .custodyFree) = false := beq_false_of_ne hc.1
  have hc2 : (d.typeClass == .pointerBearing) = false := beq_false_of_ne hc.2
  simp [decideAggregateDeclaration, h1, hv, hs, ht, hi, ha, hc1, hc2]

/-- Helper: if `leaves` contains an unadmitted leaf, `firstUnadmittedLeaf`
returns `some bad` with `bad.admitted = false`. -/
theorem firstUnadmittedLeaf_of_mem_unadmitted (leaves : List Leaf) (l : Leaf)
    (hmem : l ∈ leaves) (hbad : l.admitted = false) :
    ∃ bad, firstUnadmittedLeaf leaves = some bad ∧ bad.admitted = false := by
  induction leaves with
  | nil => cases hmem
  | cons x xs ih =>
    unfold firstUnadmittedLeaf
    cases hx : x.admitted with
    | false => exact ⟨x, rfl, hx⟩
    | true =>
      cases hmem with
      | head => simp [hx] at hbad
      | tail _ hmem' => exact ih hmem'

/-- Any braced initializer containing an unadmitted leaf (e.g. `Leaf.call` from
an uncontracted or acquiring call, `Leaf.localPointer`, `Leaf.address`) is
refused — never admitted. -/
theorem init_list_with_unadmitted_leaf_refused (d : AggregateDeclInput)
    (leaves : List Leaf) (l : Leaf)
    (hshape : d.initShape = .initList leaves)
    (hmem : l ∈ leaves) (hbad : l.admitted = false) :
    ∀ g, decideAggregateDeclaration d ≠ .admit g := by
  intro g hadmit
  obtain ⟨bad, hfirst, _⟩ := firstUnadmittedLeaf_of_mem_unadmitted leaves l hmem hbad
  unfold decideAggregateDeclaration at hadmit
  split at hadmit
  · cases hadmit
  · split at hadmit
    · cases hadmit
    · split at hadmit
      · cases hadmit
      · split at hadmit
        · cases hadmit
        · simp [hshape, hfirst] at hadmit

/-- Specifically, an aggregate initialized with a call (`Leaf.call`, whether
uncontracted or acquiring) is always refused. -/
theorem aggregate_init_with_call_refused (d : AggregateDeclInput)
    (leaves : List Leaf) (hshape : d.initShape = .initList leaves)
    (hcall : Leaf.call ∈ leaves) :
    outcomeVerdict (decideAggregateDeclaration d) ≠ .safe := by
  have h := init_list_with_unadmitted_leaf_refused d leaves .call hshape hcall rfl
  cases hd : decideAggregateDeclaration d with
  | admit g => exact absurd hd (h g)
  | refuse _ => simp [outcomeVerdict]

/-- A copy-initialized aggregate whose source is a call (`Side.other`, e.g.
`struct S s = make_s();`) is always refused. -/
theorem aggregate_copy_from_call_refused (d : AggregateDeclInput)
    (hshape : d.initShape = .copyExpr .other) :
    outcomeVerdict (decideAggregateDeclaration d) ≠ .safe := by
  unfold decideAggregateDeclaration
  split
  · decide
  · split
    · decide
    · split
      · decide
      · split
        · decide
        · simp only [hshape]
          split
          · decide
          · have hneq : decideCopy d.typeClass .frame .other ≠ "admit" := by
              cases d.typeClass <;> decide
            have hbeq : (decideCopy d.typeClass .frame .other == "admit") = false :=
              beq_false_of_ne hneq
            simp [hbeq, outcomeVerdict]

/-! ## Multi-declarator initialized statement gate (`legacy_classify.rs`) -/

/-- Pure decision for the contracted-call multi-declarator gate in
`crates/qcore-c-gateway/src/legacy_classify.rs`. Any initialized
multi-declarator declaration (`declarationLike = true`, `hasAssignment = true`,
`hasTopLevelComma = true`) is refused fail-closed before lowering a contracted
call, so sibling declarators' acquisitions or aliases can never be dropped. -/
def decideMultiDeclaratorCall
    (declarationLike hasAssignment hasTopLevelComma : Bool) : DeclVerdict :=
  if declarationLike && hasAssignment && hasTopLevelComma then .unknown else .safe

/-- An initialized multi-declarator pointer declaration with a custody call
always refuses fail-closed (`≠ .safe`). -/
theorem initialized_multi_declarator_call_refused :
    decideMultiDeclaratorCall true true true = .unknown ∧
      decideMultiDeclaratorCall true true true ≠ .safe := by
  decide

/-- An uninitialized multi-declarator declaration (`hasAssignment = false`) is
not blocked by the initialized multi-declarator call gate. -/
theorem uninitialized_multi_declarator_not_blocked (dl comma : Bool) :
    decideMultiDeclaratorCall dl false comma = .safe := by
  cases dl <;> cases comma <;> rfl

/-- A single-declarator initialized declaration (`hasTopLevelComma = false`) is
not blocked by the multi-declarator call gate. -/
theorem single_declarator_init_not_blocked (dl assign : Bool) :
    decideMultiDeclaratorCall dl assign false = .safe := by
  cases dl <;> cases assign <;> rfl

/-! ## Positive controls -/

/-- Single automatic aggregate zero-initialization (`struct S s = {0};`):
admitted by `decideAggregateDeclaration` (guarded when pointer-bearing,
unguarded when custody-free), and its zero-filled leaves carry no identity. -/
def singleAutoAggregateZeroInit (cls : Cls) : AggregateDeclInput :=
  { declaratorCount := 1
    isVarDecl := true
    storageClass := .none
    tls := false
    initCount := 1
    isArray := false
    typeClass := cls
    initShape := .initList [.scalar, .zero] }

theorem single_auto_custody_free_zero_init_admitted :
    decideAggregateDeclaration (singleAutoAggregateZeroInit .custodyFree) = .admit false ∧
      outcomeVerdict (decideAggregateDeclaration (singleAutoAggregateZeroInit .custodyFree)) = .safe := by
  decide

theorem single_auto_pointer_bearing_zero_init_admitted_guarded :
    decideAggregateDeclaration (singleAutoAggregateZeroInit .pointerBearing) = .admit true ∧
      outcomeVerdict (decideAggregateDeclaration (singleAutoAggregateZeroInit .pointerBearing)) = .safe := by
  decide

/-- Uninitialized automatic multi-declarator scalar declaration (`int a, b;`,
or typedef-spelled `my_int a, b;`): admitted as `NoOp` under rule 38h
(`QCore.TypedDeclarationReading`), preserving every binding. -/
theorem uninitialized_auto_multi_declarator_admitted_noop :
    refuses true true (some ⟨true, true, true, true, true⟩) = false := by
  decide

/-- By contrast, any initialized multi-declarator declaration keeps the
refusal under rule 38h (`noneInitialized = false`). -/
theorem initialized_multi_declarator_refused_by_rule_38h (f : Facts)
    (hinit : f.noneInitialized = false) :
    refuses true true (some f) = true :=
  QCore.TypedDeclarationReading.an_initialized_declaration_keeps_the_refusal true true f hinit

/-! ## Concrete decision vectors (bound to conformance scenarios) -/

/-- Concrete scenario table covering every positive and negative control. -/
def declarationVectors : List (String × AggregateDeclInput × Bool) := [
  ("single-auto-custody-free-zero",
    singleAutoAggregateZeroInit .custodyFree, true),
  ("single-auto-pointer-bearing-zero",
    singleAutoAggregateZeroInit .pointerBearing, true),
  ("multi-declarator-aggregate",
    { singleAutoAggregateZeroInit .pointerBearing with declaratorCount := 2 }, false),
  ("static-aggregate",
    { singleAutoAggregateZeroInit .pointerBearing with storageClass := .static_ }, false),
  ("register-aggregate",
    { singleAutoAggregateZeroInit .pointerBearing with storageClass := .register_ }, false),
  ("thread-local-aggregate",
    { singleAutoAggregateZeroInit .pointerBearing with tls := true }, false),
  ("no-initializer-aggregate",
    { singleAutoAggregateZeroInit .pointerBearing with initCount := 0 }, false),
  ("aggregate-init-with-call",
    { singleAutoAggregateZeroInit .pointerBearing with initShape := .initList [.scalar, .call] }, false),
  ("aggregate-copy-from-call",
    { singleAutoAggregateZeroInit .custodyFree with initShape := .copyExpr .other }, false)
]

theorem declaration_vectors_hold :
    declarationVectors.all (fun (_, d, expectedSafe) =>
      (outcomeVerdict (decideAggregateDeclaration d) == .safe) == expectedSafe) = true := by
  decide

/-! ## Function-level sticky fail-closed composition -/

theorem joinVerdict_non_safe_left (a b : DeclVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : DeclVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : DeclVerdict) (vs : List DeclVerdict)
    (h : acc ≠ .safe) :
    vs.foldl joinVerdict acc ≠ .safe := by
  induction vs generalizing acc with
  | nil => exact h
  | cons v rest ih =>
    exact ih (joinVerdict acc v) (joinVerdict_non_safe_left acc v h)

/-- Function verdict over a sequence of declaration verdicts: starts `safe`
and joins each statement verdict. -/
def functionVerdict (vs : List DeclVerdict) : DeclVerdict :=
  vs.foldl joinVerdict .safe

/-- If any declaration statement in a function body refuses (`≠ .safe`), the
function's combined verdict is never `Safe`. -/
theorem functionVerdict_refuses_on_any_refusal (vs : List DeclVerdict) (v : DeclVerdict)
    (hmem : v ∈ vs) (href : v ≠ .safe) :
    functionVerdict vs ≠ .safe := by
  unfold functionVerdict
  induction vs with
  | nil => cases hmem
  | cons x xs ih =>
    cases hmem with
    | head =>
      exact foldl_joinVerdict_non_safe (joinVerdict .safe v) xs
        (joinVerdict_non_safe_right .safe v href)
    | tail _ hmem' =>
      cases hx : x with
      | safe => exact ih hmem'
      | unknown =>
        exact foldl_joinVerdict_non_safe .unknown xs (by decide)
      | unsafe_ =>
        exact foldl_joinVerdict_non_safe .unsafe_ xs (by decide)

end QCore.AggregateDeclarationForms
