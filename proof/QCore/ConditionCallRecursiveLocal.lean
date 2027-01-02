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
# Same-component recursive local callees in branch/loop conditions stay refused
(card `W44-CONDITION-CALL-RECURSIVE-LOCAL`)

Formalizes the fail-closed conformance boundary for
`W44-CONDITION-CALL-RECURSIVE-LOCAL`: a controlling expression (`if`, `while`,
`for`, `do-while`, `switch`) that calls a locally defined function belonging to
the enclosing function's own recursive component (direct self-recursion or
mutual recursion, with or without tracked resources, and even while a
provisional neutral summary `N(m)` is in force) must be refused fail-closed,
so the enclosing function can never certify `Safe` (`Unknown` for an otherwise
clean body), whereas an acyclic locally defined helper that has already
validated and published a resource-free summary is admitted and allows its
caller to certify `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
  (`Parser::recursive_local_callee`, `unit_definitions`,
  `Refusal::RecursiveLocalCallee`)
* `crates/qcore-c-gateway/src/legacy_call_instantiation.rs`
  (`Parser::call_standing`, `Parser::instantiate_call`)
* `crates/qcore-c-gateway/src/call_instantiation.rs`
  (`Standing::Recursive`, `Decline::RecursiveLocal`, `accept`)
* `crates/qcore-c-gateway/src/legacy_condition_routes.rs`
  (`Parser::condition_call_instruction` declining locally defined callees)
* `crates/qcore-c-gateway/tests/condition_call_recursive_local.rs`

Key invariants proved:
1. **Fail-closed recursive-component refusal:** whenever `standing = .recursive`,
   `decideConditionCall` returns `.refusedRecursiveLocal` regardless of
   condition position, contract availability, provisional neutral assumptions,
   result class, or residual neutrality.
2. **No false `Safe`:** any refused recursive-local condition forces the
   enclosing function's verdict to be non-`Safe` (`Unknown` for a clean body).
3. **Call-graph classification:**
   * An empty enclosing function name fails closed to `.recursive`.
   * Direct self-recursion (`callee = enclosing` with a local body) classifies
     as `.recursive`.
   * Mutual recursion (one-hop or multi-hop reachability from `callee` back to
     `enclosing` in the unit's direct-call graph) classifies as `.recursive`.
   * An acyclic locally defined helper that does not reach `enclosing`
     classifies as `.validated`.
4. **Positive admission boundary:** an acyclic `.validated` local helper with
   an available resource-free summary and neutral residual is admitted and
   certifies `Safe` on a clean caller body.
-/

namespace QCore.ConditionCallRecursiveLocal

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Unit call graph and recursive-local standing (`legacy_condition_desugar.rs`) -/

/-- Mirror of `call_instantiation::Standing`. -/
inductive CalleeStanding where
  | declared
  | validated
  | recursive
  deriving DecidableEq, Repr

/-- Direct-call graph of a translation unit: the set of locally defined
    function names (`unit_definitions`) and direct call edges (`direct_calls`). -/
structure UnitCallGraph where
  unitDefinitions : List String
  directCalls : String → List String

/-- Bounded-depth reachability in the unit's direct-call graph: whether `src`
    reaches `dst` in at least one and at most `fuel` direct-call steps. -/
def reaches (graph : UnitCallGraph) : Nat → String → String → Bool
  | 0, _, _ => false
  | fuel + 1, src, dst =>
      let nexts := graph.directCalls src
      nexts.contains dst || nexts.any (fun n => reaches graph fuel n dst)

/-- Mirror of `Parser::recursive_local_callee`:
    returns `true` (fail-closed) when `enclosing` is empty, or when `callee`
    has a body in this unit and either equals `enclosing` (direct recursion)
    or reaches `enclosing` through the unit's direct-call graph (mutual
    recursion). -/
def isRecursiveLocalCallee
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String) : Bool :=
  if enclosing == "" then
    true
  else if !graph.unitDefinitions.contains callee then
    false
  else if callee == enclosing then
    true
  else
    reaches graph fuel callee enclosing

/-- Mirror of `Parser::call_standing`. -/
def classifyStanding
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String) : CalleeStanding :=
  if isRecursiveLocalCallee graph fuel enclosing callee then
    .recursive
  else if graph.unitDefinitions.contains callee then
    .validated
  else
    .declared

theorem empty_enclosing_is_recursive_local
    (graph : UnitCallGraph) (fuel : Nat) (callee : String) :
    isRecursiveLocalCallee graph fuel "" callee = true := by
  simp [isRecursiveLocalCallee]

theorem empty_enclosing_classifies_recursive
    (graph : UnitCallGraph) (fuel : Nat) (callee : String) :
    classifyStanding graph fuel "" callee = .recursive := by
  simp [classifyStanding, isRecursiveLocalCallee]

theorem external_callee_not_recursive_local
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String)
    (hNonEmpty : enclosing ≠ "")
    (hNotDef : graph.unitDefinitions.contains callee = false) :
    isRecursiveLocalCallee graph fuel enclosing callee = false := by
  have hBeq : (enclosing == "") = false := beq_false_of_ne hNonEmpty
  unfold isRecursiveLocalCallee
  rw [hBeq, hNotDef]
  rfl

theorem external_callee_classifies_declared
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String)
    (hNonEmpty : enclosing ≠ "")
    (hNotDef : graph.unitDefinitions.contains callee = false) :
    classifyStanding graph fuel enclosing callee = .declared := by
  have hRec := external_callee_not_recursive_local graph fuel enclosing callee hNonEmpty hNotDef
  unfold classifyStanding
  rw [hRec, hNotDef]
  rfl

theorem direct_self_recursion_is_recursive_local
    (graph : UnitCallGraph) (fuel : Nat) (fnName : String)
    (hDef : graph.unitDefinitions.contains fnName = true) :
    isRecursiveLocalCallee graph fuel fnName fnName = true := by
  by_cases hEmpty : fnName = ""
  · subst hEmpty
    simp [isRecursiveLocalCallee]
  · have hBeq : (fnName == "") = false := beq_false_of_ne hEmpty
    unfold isRecursiveLocalCallee
    rw [hBeq, hDef]
    simp

theorem direct_self_recursion_classifies_recursive
    (graph : UnitCallGraph) (fuel : Nat) (fnName : String)
    (hDef : graph.unitDefinitions.contains fnName = true) :
    classifyStanding graph fuel fnName fnName = .recursive := by
  have hRec := direct_self_recursion_is_recursive_local graph fuel fnName hDef
  unfold classifyStanding
  rw [hRec]
  rfl

theorem mutual_recursion_one_hop_is_recursive_local
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String)
    (hDef : graph.unitDefinitions.contains callee = true)
    (hEdge : (graph.directCalls callee).contains enclosing = true) :
    isRecursiveLocalCallee graph (fuel + 1) enclosing callee = true := by
  by_cases hEmpty : enclosing = ""
  · subst hEmpty
    simp [isRecursiveLocalCallee]
  · have hBeq : (enclosing == "") = false := beq_false_of_ne hEmpty
    by_cases hEq : callee = enclosing
    · subst hEq
      unfold isRecursiveLocalCallee
      rw [hBeq, hDef]
      simp
    · have hNeq : (callee == enclosing) = false := beq_false_of_ne hEq
      unfold isRecursiveLocalCallee
      rw [hBeq, hDef, hNeq]
      dsimp only [reaches]
      rw [hEdge]
      rfl

theorem mutual_recursion_one_hop_classifies_recursive
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String)
    (hDef : graph.unitDefinitions.contains callee = true)
    (hEdge : (graph.directCalls callee).contains enclosing = true) :
    classifyStanding graph (fuel + 1) enclosing callee = .recursive := by
  have hRec := mutual_recursion_one_hop_is_recursive_local graph fuel enclosing callee hDef hEdge
  unfold classifyStanding
  rw [hRec]
  rfl

theorem acyclic_local_helper_classifies_validated
    (graph : UnitCallGraph) (fuel : Nat) (enclosing callee : String)
    (hNonEmpty : enclosing ≠ "")
    (hDef : graph.unitDefinitions.contains callee = true)
    (hNeq : callee ≠ enclosing)
    (hNoReach : reaches graph fuel callee enclosing = false) :
    classifyStanding graph fuel enclosing callee = .validated := by
  have hBeqEmpty : (enclosing == "") = false := beq_false_of_ne hNonEmpty
  have hBeqEq : (callee == enclosing) = false := beq_false_of_ne hNeq
  unfold classifyStanding isRecursiveLocalCallee
  rw [hBeqEmpty, hDef, hBeqEq, hNoReach]
  rfl

/-! ## 3. Condition-call desugaring decision and verdict impact -/

/-- Controlling-expression position (`legacy_condition_desugar::Position`). -/
inductive ConditionPosition where
  | branch
  | whileLoop
  | forLoop
  | doWhile
  | switchExpr
  deriving DecidableEq, Repr

/-- Result custody class (`call_instantiation::ResultClass`). -/
inductive ResultClass where
  | none_
  | derived
  | owned
  | reallocated
  | descriptor
  deriving DecidableEq, Repr

/-- Whether a call result owns no tracked resource. -/
def ResultClass.resourceFree : ResultClass → Bool
  | .none_ => true
  | .derived => true
  | .owned => false
  | .reallocated => false
  | .descriptor => false

/-- Outcome of the condition-call desugaring gate for one call operand. -/
inductive DesugarOutcome where
  | admitted
  | refusedRecursiveLocal
  | refusedOther
  deriving DecidableEq, Repr

/-- Facts inspected by the condition-call desugaring gate for a single call. -/
structure ConditionCallCandidate where
  position : ConditionPosition
  standing : CalleeStanding
  contractAvailable : Bool
  resultClass : ResultClass
  residualNeutral : Bool
  /-- Whether a provisional neutral contract `N(m)` is currently installed
      while validating the recursive component. -/
  provisionalNeutralAssumed : Bool
  deriving DecidableEq, Repr

/-- Fail-closed decision for one call in a controlling expression.
    `Standing::Recursive` is refused unconditionally before reading any
    contract (including provisional neutral contracts `N(m)`). -/
def decideConditionCall (c : ConditionCallCandidate) : DesugarOutcome :=
  match c.standing with
  | .recursive => .refusedRecursiveLocal
  | .declared | .validated =>
      if c.contractAvailable && c.resultClass.resourceFree && c.residualNeutral then
        .admitted
      else
        .refusedOther

/-- Verdict of a function whose remaining body has status `bodyStatus` and
    whose controlling expression produced `outcome`. -/
def functionStatus (bodyStatus : AnalysisStatus) (outcome : DesugarOutcome) : AnalysisStatus :=
  match outcome with
  | .admitted => bodyStatus
  | .refusedRecursiveLocal => joinStatus bodyStatus .unknown
  | .refusedOther => joinStatus bodyStatus .unknown

theorem recursive_local_always_refuses (c : ConditionCallCandidate)
    (hRec : c.standing = .recursive) :
    decideConditionCall c = .refusedRecursiveLocal := by
  cases c
  simp only at hRec
  subst hRec
  rfl

theorem provisional_neutral_never_admits_recursive_local
    (pos : ConditionPosition) (res : ResultClass) :
    decideConditionCall ⟨pos, .recursive, true, res, true, true⟩ = .refusedRecursiveLocal := by
  rfl

theorem recursive_local_condition_never_safe
    (bodyStatus : AnalysisStatus) (c : ConditionCallCandidate)
    (hRec : c.standing = .recursive) :
    functionStatus bodyStatus (decideConditionCall c) ≠ .safe := by
  rw [recursive_local_always_refuses c hRec]
  exact joinStatus_unknown_never_safe bodyStatus

theorem clean_body_with_recursive_local_condition_is_unknown
    (c : ConditionCallCandidate) (hRec : c.standing = .recursive) :
    functionStatus .safe (decideConditionCall c) = .unknown := by
  rw [recursive_local_always_refuses c hRec]
  rfl

theorem admitted_iff (c : ConditionCallCandidate) :
    decideConditionCall c = .admitted ↔
      c.standing ≠ .recursive ∧
      c.contractAvailable = true ∧
      c.resultClass.resourceFree = true ∧
      c.residualNeutral = true := by
  cases c with
  | mk pos standing avail res neutral prov =>
      cases standing <;> cases avail <;> cases res <;> cases neutral <;>
        simp [decideConditionCall, ResultClass.resourceFree]

theorem validated_local_helper_admitted_and_safe
    (pos : ConditionPosition) :
    decideConditionCall ⟨pos, .validated, true, .none_, true, false⟩ = .admitted ∧
    functionStatus .safe (decideConditionCall ⟨pos, .validated, true, .none_, true, false⟩) =
      .safe := by
  exact ⟨rfl, rfl⟩

/-! ## 4. Concrete negative and positive conformance controls -/

/-- Direct self-recursion unit graph: `self_rec` calls `self_rec`. -/
def selfRecGraph : UnitCallGraph where
  unitDefinitions := ["self_rec"]
  directCalls := fun fn => if fn == "self_rec" then ["self_rec"] else []

/-- Mutual recursion unit graph: `mut_a` calls `mut_b`, `mut_b` calls `mut_a`. -/
def mutualRecGraph : UnitCallGraph where
  unitDefinitions := ["mut_a", "mut_b"]
  directCalls := fun fn =>
    if fn == "mut_a" then ["mut_b"]
    else if fn == "mut_b" then ["mut_a"]
    else []

/-- Tracked-pointer recursive helper graph: `rec_ptr` calls `rec_ptr`,
    `subject` calls `rec_ptr`. -/
def trackedPtrRecGraph : UnitCallGraph where
  unitDefinitions := ["rec_ptr", "subject"]
  directCalls := fun fn =>
    if fn == "rec_ptr" then ["rec_ptr"]
    else if fn == "subject" then ["rec_ptr"]
    else []

/-- Acyclic local static helper graph: `subject` calls `clean_helper`,
    `clean_helper` calls external `r_borrow_code` only. -/
def acyclicHelperGraph : UnitCallGraph where
  unitDefinitions := ["clean_helper", "subject"]
  directCalls := fun fn =>
    if fn == "subject" then ["clean_helper"] else []

/-- Negative control 1: direct self-recursion in `if` condition refuses and
    keeps the function `Unknown`. -/
theorem direct_self_recursion_if_refuses :
    let standing := classifyStanding selfRecGraph 4 "self_rec" "self_rec"
    let candidate : ConditionCallCandidate := ⟨.branch, standing, true, .none_, true, true⟩
    standing = .recursive ∧
    decideConditionCall candidate = .refusedRecursiveLocal ∧
    functionStatus .safe (decideConditionCall candidate) = .unknown := by
  decide

/-- Negative control 2: direct self-recursion in `while` condition refuses and
    keeps the function `Unknown`. -/
theorem direct_self_recursion_while_refuses :
    let standing := classifyStanding selfRecGraph 4 "self_rec" "self_rec"
    let candidate : ConditionCallCandidate := ⟨.whileLoop, standing, true, .none_, true, true⟩
    standing = .recursive ∧
    decideConditionCall candidate = .refusedRecursiveLocal ∧
    functionStatus .safe (decideConditionCall candidate) = .unknown := by
  decide

/-- Negative control 3: mutual recursion (`mut_a` calling `mut_b` in `if`
    condition while `mut_b` calls `mut_a`) refuses and keeps `mut_a` `Unknown`. -/
theorem mutual_recursion_if_refuses :
    let standing := classifyStanding mutualRecGraph 4 "mut_a" "mut_b"
    let candidate : ConditionCallCandidate := ⟨.branch, standing, true, .none_, true, true⟩
    standing = .recursive ∧
    decideConditionCall candidate = .refusedRecursiveLocal ∧
    functionStatus .safe (decideConditionCall candidate) = .unknown := by
  decide

/-- Negative control 4: recursive helper passing a tracked pointer actual in
    `if` condition refuses and keeps `rec_ptr` `Unknown`. -/
theorem recursive_tracked_pointer_helper_refuses :
    let standing := classifyStanding trackedPtrRecGraph 4 "rec_ptr" "rec_ptr"
    let candidate : ConditionCallCandidate := ⟨.branch, standing, true, .none_, true, true⟩
    standing = .recursive ∧
    decideConditionCall candidate = .refusedRecursiveLocal ∧
    functionStatus .safe (decideConditionCall candidate) = .unknown := by
  decide

/-- Positive control: acyclic local static helper (`clean_helper`) called in
    `if` or `while` condition classifies as `.validated`, is admitted, and
    certifies `Safe`. -/
theorem acyclic_local_helper_admitted_if_and_while :
    let standing := classifyStanding acyclicHelperGraph 4 "subject" "clean_helper"
    let ifCand : ConditionCallCandidate := ⟨.branch, standing, true, .none_, true, false⟩
    let whileCand : ConditionCallCandidate := ⟨.whileLoop, standing, true, .none_, true, false⟩
    standing = .validated ∧
    decideConditionCall ifCand = .admitted ∧
    functionStatus .safe (decideConditionCall ifCand) = .safe ∧
    decideConditionCall whileCand = .admitted ∧
    functionStatus .safe (decideConditionCall whileCand) = .safe := by
  decide

/-- Combined conformance witness for card `W44-CONDITION-CALL-RECURSIVE-LOCAL`. -/
theorem concrete_condition_call_recursive_local_witness :
    classifyStanding selfRecGraph 4 "self_rec" "self_rec" = .recursive ∧
    classifyStanding mutualRecGraph 4 "mut_a" "mut_b" = .recursive ∧
    classifyStanding trackedPtrRecGraph 4 "rec_ptr" "rec_ptr" = .recursive ∧
    classifyStanding acyclicHelperGraph 4 "subject" "clean_helper" = .validated ∧
    functionStatus .safe
      (decideConditionCall ⟨.branch, .recursive, true, .none_, true, true⟩) = .unknown ∧
    functionStatus .safe
      (decideConditionCall ⟨.whileLoop, .recursive, true, .none_, true, true⟩) = .unknown ∧
    functionStatus .safe
      (decideConditionCall ⟨.branch, .validated, true, .none_, true, false⟩) = .safe ∧
    functionStatus .safe
      (decideConditionCall ⟨.whileLoop, .validated, true, .none_, true, false⟩) = .safe := by
  decide

end QCore.ConditionCallRecursiveLocal
