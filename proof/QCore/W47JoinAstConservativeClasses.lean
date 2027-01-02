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

import QCore.LexicalClosureNestedAssignment

/-!
Conformance model for `W47-JOIN-AST-CONSERVATIVE-CLASSES` (gateway rules 10o,
10l, 10n, 5l, 5i).

Rule 10o serves, at every typed P2/P3 position, the join of the extended
lexical closure and the rule-10l Clang AST closure. Several AST closure classes
are read more conservatively by the AST closure than by the lexical rules 5l
and 5i:

* **Rule 5l (`stmtExprContainerOf`)**: a statement-expression value such as
  `container_of`, which the lexical closure reads only up to its opening `(`
  but the AST closure marks opaque (`StmtExpr`).
* **Rule 5i (`subObjectStoreAdmitted`)**: an admitted scalar or never-bound
  sub-object store (`s.f = v`), which rule 5i treats as not rebinding `s` but
  the AST closure seeds via `object_root` (`sub-object-store`).
* **Static-duration initialiser (`staticArrayInit`)**: a static-duration or
  file-scope object (`DeclarationKind::Other`), which the AST reader does not
  answer as a unique automatic local (`unique = false`, `may_bind = true`).
* **Rule 10n (`addressOfNonPointerMember`)**: taking the address of a member
  (`&s.f`), which the AST closure seeds via `object_root` (`address`).

Beside these conservative classes stand the true-binding negative controls:
* `stmtExprCustodyCall`: a statement expression holding a custody call;
* `subObjectStoreTracked`: a sub-object store of a tracked value;

and the positive control:
* `untouchedAutomatic`: a unique automatic local or formal untouched by either
  closure and named by neither `may_bind`.

This module proves:
1. **Verdict lattice monotonicity**: `Safe < Pending < Unknown < Unsafe`
   (`joinStatus`) never promotes `Unknown` to `Safe`.
2. **AST closure soundness**: every conservative or bound AST class is bound
   in the `QCore.TypedRootDeclarations.Bound` model (or non-unique).
3. **Fail-closed conservativity of the typed-position join**: whenever the AST
   reader answers, every conservative AST closure class (even those the lexical
   rules 5l, 5i, and 10n read as unbound) yields `joinedNeverBound = false`,
   `joinedPointerRoot = false`, and `positionVerdict = .unknown` (never
   `.safe`).
4. **Negative controls fail closed unconditionally**: `stmtExprCustodyCall`,
   `subObjectStoreTracked`, and `staticArrayInit` yield `.unknown` regardless
   of whether the lexical or AST reader answers.
5. **P3 candidate preservation**: a P3 candidate with any conservative AST
   closure class root has `rootsUntracked = false` under `withJoinedRoots`.
6. **Positive control**: an `untouchedAutomatic` root with discharged
   obligations certifies `.safe`.
-/

namespace QCore.W47JoinAstConservativeClasses

open QCore.TypedAccessPathPositions
open QCore.TypedRootDeclarations
open QCore.LexicalClosureNestedAssignment

/-! ## Verdict lattice (§L21.2: Safe < Pending < Unknown < Unsafe) -/

inductive VerdictStatus where
  | safe
  | pending
  | unknown
  | unsafeStatus
  deriving DecidableEq, Repr

def verdictRank : VerdictStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafeStatus => 3

def joinStatus (a b : VerdictStatus) : VerdictStatus :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinStatus_safe_iff (a b : VerdictStatus) :
    joinStatus a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem joinStatus_unknown_never_safe_left (b : VerdictStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_unknown_never_safe_right (a : VerdictStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_comm (a b : VerdictStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> decide

/-! ## AST closure classes (rules 5l, 5i, 10l, 10n, 10o) -/

/-- Classification of a root's binding class with respect to the lexical
closure (rules 5l, 5i, 10o) and the Clang AST closure (rule 10l). -/
inductive AstClosureClass where
  /-- Positive control: unique automatic local or formal untouched by both
  closures and named by neither `may_bind`. -/
  | untouchedAutomatic
  /-- Rule 5l conservative class: statement-expression value (`container_of`)
  read as unbound by the lexical closure, but marked opaque (`StmtExpr`) by
  the AST closure. -/
  | stmtExprContainerOf
  /-- Rule 5i conservative class: admitted scalar / never-bound sub-object
  store (`s.f = v`) read as unbound by rule 5i's lexical reader, but seeded as
  `sub-object-store` by the AST closure. -/
  | subObjectStoreAdmitted
  /-- Rule 10n conservative class: address of a non-pointer member (`&s.f`)
  that the AST closure seeds as `address`. -/
  | addressOfNonPointerMember
  /-- Static-duration or file-scope object (`DeclarationKind::Other`), which
  is not a unique automatic local and is conservatively refused. -/
  | staticArrayInit
  /-- Negative control (rule 5l): statement expression holding a custody call. -/
  | stmtExprCustodyCall
  /-- Negative control (rule 5i): sub-object store of a tracked value. -/
  | subObjectStoreTracked
  deriving DecidableEq, Repr

/-- Whether the lexical closure leaves the root unbound. -/
def lexicalLeavesUnbound : AstClosureClass → Bool
  | .untouchedAutomatic => true
  | .stmtExprContainerOf => true
  | .subObjectStoreAdmitted => true
  | .addressOfNonPointerMember => true
  | .staticArrayInit => false
  | .stmtExprCustodyCall => false
  | .subObjectStoreTracked => false

/-- Whether the AST closure binds the root (or refuses it as non-unique
static-duration storage). -/
def astBindsClass : AstClosureClass → Bool
  | .untouchedAutomatic => false
  | .stmtExprContainerOf => true
  | .subObjectStoreAdmitted => true
  | .addressOfNonPointerMember => true
  | .staticArrayInit => true
  | .stmtExprCustodyCall => true
  | .subObjectStoreTracked => true

/-- Whether the class is a unique automatic local or formal in the AST. -/
def astUniqueAutomatic : AstClosureClass → Bool
  | .staticArrayInit => false
  | _ => true

/-- Whether the lexical `may_bind` names the root. -/
def lexicalMayBindClass : AstClosureClass → Bool
  | .untouchedAutomatic => false
  | .stmtExprContainerOf => true
  | .subObjectStoreAdmitted => false
  | .addressOfNonPointerMember => true
  | .staticArrayInit => true
  | .stmtExprCustodyCall => true
  | .subObjectStoreTracked => true

/-- Whether the AST `may_bind` names the root. -/
def astMayBindClass : AstClosureClass → Bool
  | .untouchedAutomatic => false
  | _ => true

/-- The class is one of the conservative or bound AST closure classes
(everything except `untouchedAutomatic`). -/
def isConservativeOrBound (c : AstClosureClass) : Prop :=
  astBindsClass c = true

/-- The three classes where the lexical rules (5l, 5i, 10n) leave the root
unbound while the AST closure binds it. -/
def isLexicalUnboundAstConservative (c : AstClosureClass) : Prop :=
  lexicalLeavesUnbound c = true ∧ astBindsClass c = true

theorem conservative_classes_characterisation (c : AstClosureClass) :
    isLexicalUnboundAstConservative c ↔
      c = .stmtExprContainerOf ∨ c = .subObjectStoreAdmitted ∨ c = .addressOfNonPointerMember := by
  cases c <;> simp [isLexicalUnboundAstConservative, lexicalLeavesUnbound, astBindsClass]

/-! ## Bridge to `QCore.TypedRootDeclarations.Bound` -/

/-- The representative AST `BindingEvent` for each non-untouched class. -/
def classBindingEvent (c : AstClosureClass) (n : Nat) : Option BindingEvent :=
  match c with
  | .untouchedAutomatic => none
  | .stmtExprContainerOf => some (.assign n true [])
  | .subObjectStoreAdmitted => some (.subObjectStore n)
  | .addressOfNonPointerMember => some (.addressOf n)
  | .staticArrayInit => some (.custodyActual [n])
  | .stmtExprCustodyCall => some (.assign n true [])
  | .subObjectStoreTracked => some (.subObjectStore n)

/-- Every conservative or bound AST closure class produces an event that binds
`n` in the `QCore.TypedRootDeclarations.Bound` model. -/
theorem every_conservative_class_is_ast_bound (c : AstClosureClass) (n : Nat)
    (hc : isConservativeOrBound c) :
    ∃ e, classBindingEvent c n = some e ∧ Bound [e] n := by
  cases c with
  | untouchedAutomatic => simp [isConservativeOrBound, astBindsClass] at hc
  | stmtExprContainerOf =>
    exact ⟨.assign n true [], rfl, .opaqueAssign (names := []) (by simp)⟩
  | subObjectStoreAdmitted =>
    exact ⟨.subObjectStore n, rfl, .seed (e := .subObjectStore n) (by simp) (by simp [seeds])⟩
  | addressOfNonPointerMember =>
    exact ⟨.addressOf n, rfl, .seed (e := .addressOf n) (by simp) (by simp [seeds])⟩
  | staticArrayInit =>
    exact ⟨.custodyActual [n], rfl, .seed (e := .custodyActual [n]) (by simp) (by simp [seeds])⟩
  | stmtExprCustodyCall =>
    exact ⟨.assign n true [], rfl, .opaqueAssign (names := []) (by simp)⟩
  | subObjectStoreTracked =>
    exact ⟨.subObjectStore n, rfl, .seed (e := .subObjectStore n) (by simp) (by simp [seeds])⟩

/-- Every conservative or bound AST closure class is also in `mayBindNames`. -/
theorem every_conservative_class_is_ast_may_bind (c : AstClosureClass) (n : Nat)
    (hc : isConservativeOrBound c) :
    ∃ e, classBindingEvent c n = some e ∧ n ∈ mayBindNames e := by
  cases c with
  | untouchedAutomatic => simp [isConservativeOrBound, astBindsClass] at hc
  | stmtExprContainerOf => exact ⟨.assign n true [], rfl, by simp [mayBindNames]⟩
  | subObjectStoreAdmitted => exact ⟨.subObjectStore n, rfl, by simp [mayBindNames, seeds]⟩
  | addressOfNonPointerMember => exact ⟨.addressOf n, rfl, by simp [mayBindNames, seeds]⟩
  | staticArrayInit => exact ⟨.custodyActual [n], rfl, by simp [mayBindNames, seeds]⟩
  | stmtExprCustodyCall => exact ⟨.assign n true [], rfl, by simp [mayBindNames]⟩
  | subObjectStoreTracked => exact ⟨.subObjectStore n, rfl, by simp [mayBindNames, seeds]⟩

/-! ## Typed-position join over AST closure classes -/

/-- Build the rule-10o `Joined` answer for a root of class `c`, given whether
the lexical declaration reader read the function (`lexicalReadable`) and
whether the Clang AST reader answered the function (`astAnswers`). -/
def joinedOfClass (lexicalReadable astAnswers : Bool) (c : AstClosureClass) : Joined :=
  { base :=
      { lexicalReadable := lexicalReadable
        lexicalNeverBound := lexicalLeavesUnbound c
        lexicalClosureNeverBound := lexicalLeavesUnbound c
        ast := if astAnswers then some (!astBindsClass c) else none
        unique := astUniqueAutomatic c
        lexicalMayBind := lexicalMayBindClass c
        astMayBind := astMayBindClass c }
    astBinds := if astAnswers then some (astBindsClass c) else none
    astNamesMayBind := if astAnswers then some (astMayBindClass c) else none }

/-- The typed-position verdict for a single root of class `c`: `safe` only when
the joined never-bound premise holds and all downstream obligations discharge;
otherwise fail-closed `unknown`. -/
def positionVerdict (lexicalReadable astAnswers obligationsDischarged : Bool)
    (c : AstClosureClass) : VerdictStatus :=
  if joinedNeverBound (joinedOfClass lexicalReadable astAnswers c) && obligationsDischarged then
    .safe
  else
    .unknown

/-- The pointer-return / pointer-actual verdict for a root of class `c`: `safe`
only when `joinedPointerRoot` holds and all downstream obligations discharge;
otherwise fail-closed `unknown`. -/
def pointerPositionVerdict (lexicalReadable astAnswers obligationsDischarged : Bool)
    (c : AstClosureClass) : VerdictStatus :=
  if joinedPointerRoot (joinedOfClass lexicalReadable astAnswers c) && obligationsDischarged then
    .safe
  else
    .unknown

/-- **Core conservativity theorem.** Whenever the AST reader answers, every
conservative or bound AST closure class yields `joinedNeverBound = false` and
`joinedPointerRoot = false` — even when the lexical reader answers and rules
5l, 5i, or 10n leave the class unbound. -/
theorem conservative_class_never_admitted_when_ast_answers
    (lexicalReadable : Bool) (c : AstClosureClass) (hc : isConservativeOrBound c) :
    joinedNeverBound (joinedOfClass lexicalReadable true c) = false ∧
      joinedPointerRoot (joinedOfClass lexicalReadable true c) = false := by
  cases lexicalReadable <;> cases c <;>
    simp_all [isConservativeOrBound, astBindsClass, joinedOfClass, joinedNeverBound,
      joinedPointerRoot, servedNeverBound, servedPointerRoot, astServed,
      lexicalLeavesUnbound, astUniqueAutomatic, lexicalMayBindClass, astMayBindClass]

/-- **Fail-closed verdict theorem.** Whenever the AST reader answers, no
conservative AST closure class is ever promoted to `Safe`: `positionVerdict`
and `pointerPositionVerdict` are both `unknown`. -/
theorem conservative_class_fails_closed_to_unknown
    (lexicalReadable obligationsDischarged : Bool) (c : AstClosureClass)
    (hc : isConservativeOrBound c) :
    positionVerdict lexicalReadable true obligationsDischarged c = .unknown ∧
      pointerPositionVerdict lexicalReadable true obligationsDischarged c = .unknown := by
  have ⟨hnb, hpr⟩ := conservative_class_never_admitted_when_ast_answers lexicalReadable c hc
  simp [positionVerdict, pointerPositionVerdict, hnb, hpr]

/-- In particular, none of the three lexical-unbound / AST-conservative classes
(rule 5l `stmtExprContainerOf`, rule 5i `subObjectStoreAdmitted`, rule 10n
`addressOfNonPointerMember`) is ever promoted to `Safe` when the AST answers. -/
theorem lexical_unbound_ast_conservative_never_safe
    (lexicalReadable obligationsDischarged : Bool) (c : AstClosureClass)
    (hc : isLexicalUnboundAstConservative c) :
    positionVerdict lexicalReadable true obligationsDischarged c ≠ .safe ∧
      pointerPositionVerdict lexicalReadable true obligationsDischarged c ≠ .safe := by
  have ⟨hv, hpv⟩ :=
    conservative_class_fails_closed_to_unknown lexicalReadable obligationsDischarged c hc.2
  simp [hv, hpv]

/-- **Rule 5l (`container_of` statement expression)** fails closed to `unknown`
under the typed-position join when the AST answers. -/
theorem rule5l_stmt_expr_container_of_fails_closed
    (lexicalReadable obligationsDischarged : Bool) :
    positionVerdict lexicalReadable true obligationsDischarged .stmtExprContainerOf = .unknown :=
  (conservative_class_fails_closed_to_unknown lexicalReadable obligationsDischarged
    .stmtExprContainerOf rfl).1

/-- **Rule 5i (admitted sub-object store)** fails closed to `unknown` under the
typed-position join when the AST answers. -/
theorem rule5i_sub_object_store_admitted_fails_closed
    (lexicalReadable obligationsDischarged : Bool) :
    positionVerdict lexicalReadable true obligationsDischarged .subObjectStoreAdmitted = .unknown :=
  (conservative_class_fails_closed_to_unknown lexicalReadable obligationsDischarged
    .subObjectStoreAdmitted rfl).1

/-- **Rule 10n (address of a non-pointer member)** fails closed to `unknown`
under the typed-position join when the AST answers. -/
theorem rule10n_address_of_member_fails_closed
    (lexicalReadable obligationsDischarged : Bool) :
    positionVerdict lexicalReadable true obligationsDischarged .addressOfNonPointerMember = .unknown :=
  (conservative_class_fails_closed_to_unknown lexicalReadable obligationsDischarged
    .addressOfNonPointerMember rfl).1

/-- **Negative controls fail closed unconditionally** — regardless of whether
the lexical reader or the AST reader answers, a statement expression holding a
custody call, a sub-object store of a tracked value, or a static-duration
initialiser never certifies `Safe`. -/
theorem negative_controls_fail_closed_unconditionally
    (lexicalReadable astAnswers obligationsDischarged : Bool) (c : AstClosureClass)
    (hneg : c = .stmtExprCustodyCall ∨ c = .subObjectStoreTracked ∨ c = .staticArrayInit) :
    positionVerdict lexicalReadable astAnswers obligationsDischarged c = .unknown ∧
      pointerPositionVerdict lexicalReadable astAnswers obligationsDischarged c = .unknown := by
  rcases hneg with rfl | rfl | rfl <;>
    cases lexicalReadable <;> cases astAnswers <;> cases obligationsDischarged <;> decide

/-- **Unanswered function fails closed**: when neither the lexical reader nor
the AST reader answers, every class (even `untouchedAutomatic`) fails closed to
`unknown`. -/
theorem unanswered_function_fails_closed (obligationsDischarged : Bool) (c : AstClosureClass) :
    positionVerdict false false obligationsDischarged c = .unknown ∧
      pointerPositionVerdict false false obligationsDischarged c = .unknown := by
  cases c <;> cases obligationsDischarged <;> decide

/-- **Positive control**: an `untouchedAutomatic` root with discharged
obligations certifies `Safe` whenever either reader answers. -/
theorem untouched_automatic_certifies_safe (lexicalReadable astAnswers : Bool)
    (hanswer : lexicalReadable = true ∨ astAnswers = true) :
    positionVerdict lexicalReadable astAnswers true .untouchedAutomatic = .safe ∧
      pointerPositionVerdict lexicalReadable astAnswers true .untouchedAutomatic = .safe := by
  cases lexicalReadable <;> cases astAnswers <;> simp_all <;> decide

/-- **Monotonicity of the AST join (Hard Invariant 1)**: turning on the AST
reader (`astAnswers: false → true`) never flips an `unknown` verdict to `safe`. -/
theorem ast_join_never_flips_unknown_to_safe
    (lexicalReadable obligationsDischarged : Bool) (c : AstClosureClass)
    (hunk : positionVerdict lexicalReadable false obligationsDischarged c = .unknown)
    (hlex : lexicalReadable = true) :
    positionVerdict lexicalReadable true obligationsDischarged c = .unknown := by
  subst hlex
  cases c <;> cases obligationsDischarged <;>
    simp_all [positionVerdict, joinedOfClass, joinedNeverBound,
      lexicalLeavesUnbound, astBindsClass]

/-! ## Bridge to P3 candidates (`withJoinedRoots`) -/

/-- Any P3 candidate whose joined root list contains a conservative or bound
AST closure class (with the AST reader answering) has `rootsUntracked = false`,
so P3 refuses it. -/
theorem p3_candidate_refuses_conservative_class_root (cand : Candidate)
    (roots : List Joined) (lexicalReadable : Bool) (c : AstClosureClass)
    (hc : isConservativeOrBound c)
    (hmem : joinedOfClass lexicalReadable true c ∈ roots) :
    (withJoinedRoots cand roots).rootsUntracked = false := by
  simp only [withJoinedRoots, List.all_eq_false]
  exact ⟨joinedOfClass lexicalReadable true c, hmem, by
    simp [(conservative_class_never_admitted_when_ast_answers lexicalReadable c hc).2]⟩

/-- Composing a position verdict for a conservative AST closure class with any
other obligation verdict never produces `Safe`. -/
theorem composed_verdict_with_conservative_class_never_safe
    (lexicalReadable obligationsDischarged : Bool) (c : AstClosureClass)
    (other : VerdictStatus) (hc : isConservativeOrBound c) :
    joinStatus (positionVerdict lexicalReadable true obligationsDischarged c) other ≠ .safe := by
  have hv := (conservative_class_fails_closed_to_unknown lexicalReadable obligationsDischarged c hc).1
  rw [hv]
  exact joinStatus_unknown_never_safe_left other

/-! ## Concrete conformance witness -/

theorem concrete_w47_join_ast_conservative_classes_witness :
    -- Positive control certifies Safe when lexical and AST both answer.
    positionVerdict true true true .untouchedAutomatic = .safe ∧
    pointerPositionVerdict true true true .untouchedAutomatic = .safe ∧
    -- Rule 5l conservative class (container_of stmt expr) fails closed to Unknown.
    positionVerdict true true true .stmtExprContainerOf = .unknown ∧
    -- Rule 5i conservative class (admitted sub-object store) fails closed to Unknown.
    positionVerdict true true true .subObjectStoreAdmitted = .unknown ∧
    -- Rule 10n conservative class (address of non-pointer member) fails closed to Unknown.
    positionVerdict true true true .addressOfNonPointerMember = .unknown ∧
    -- Static-duration array initialiser fails closed to Unknown.
    positionVerdict true true true .staticArrayInit = .unknown ∧
    -- Negative controls (custody call in stmt expr, tracked sub-object store) fail closed.
    positionVerdict true true true .stmtExprCustodyCall = .unknown ∧
    positionVerdict true false true .stmtExprCustodyCall = .unknown ∧
    positionVerdict true true true .subObjectStoreTracked = .unknown ∧
    positionVerdict true false true .subObjectStoreTracked = .unknown ∧
    -- Unanswered function fails closed even for untouchedAutomatic.
    positionVerdict false false true .untouchedAutomatic = .unknown := by
  decide

end QCore.W47JoinAstConservativeClasses
