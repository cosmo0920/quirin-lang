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

import QCore.GenericSelection
import QCore.StatementExpressions

/-!
# `_Generic` token-rewrite vs. Clang AST matching boundary
(card CG07-GENERIC-TOKEN-AST-MATCH, gateway rule 11g)

Formalizes the fail-closed conformance boundary across:
* `crates/qcore-c-gateway/src/legacy_generic_selection.rs`
  (`resolve_in_body`, route 1 selection-invariant lowering and route 2 Clang
  `GenericSelectionExpr` lowering),
* `crates/qcore-c-gateway/src/generic_association.rs`
  (`associations`, `selected`),
* `crates/qcore-c-gateway/src/typed_access_path.rs`
  (`StatementIndex::statement_node`),
* `crates/qcore-c-gateway/src/legacy_elaboration.rs`
  (`Parser::elaboration_node`),
* `crates/qcore-c-gateway/src/legacy_value_connective.rs`
  (`locate`),
* `crates/qcore-c-gateway/src/legacy_statement_expression.rs`, and
* `crates/qcore-c-gateway/src/legacy_nested_call.rs`
  (`statement_node`, `locate`).

## The boundary

When route 1 (`legacy_generic_selection::resolve_in_body`, selection-invariant
lowering) or route 2 (Clang `GenericSelectionExpr` lowering) rewrites a
`_Generic(...)` selection in the token stream to its lowered expression, the
statement's token stream (`streamTokens`) no longer equals its Clang AST node's
source tokens (`origTokens`, which still spell `_Generic(...)`).

1. **Exact-token-match AST readers stay fail-closed**:
   `StatementIndex::statement_node` (typed access/store/place reader),
   `Parser::elaboration_node` (CG02 elaborator), `legacy_value_connective`
   (CG06 value connective), and `legacy_statement_expression` (CG07 statement
   expression) all require exact token equality (`found == wanted`) against
   Clang's original node tokens. Any `_Generic`-rewritten statement fails exact
   match and declines with `no unique Clang node` (`Unknown`, never `Safe`).
2. **Guarded `nested_call` fallback stays fail-closed**:
   `legacy_nested_call::statement_node` + `locate` admits a rewritten statement
   only when: (a) no residual `_Generic` token remains in the rewritten stream,
   (b) a unique `Shape::Call` AST node on that line holds `_Generic` with
   matching destination and outer callee, and (c) `locate` validates every
   callee, arity, and plain/bound/data actual against the rewritten tokens.
   Any failure of (a), (b), or (c) declines fail-closed (`Unknown`, never
   `Safe`).
3. **Ordinary token-classifier positive controls remain sound**:
   When a lowered `_Generic` statement is handled directly by the ordinary
   token classifier (e.g., a contracted direct call or scalar literal) without
   requiring a mismatched Clang AST node, route 1 and route 2 preserve C11
   §6.5.1.1 evaluation semantics (`QCore.GenericSelection.resolve_preserves_outcomes`
   and `QCore.StatementExpressions.select_events`) and certify `Safe` when all
   custody obligations discharge.
4. **Unevaluated controlling expression and selected custody errors**:
   Because C11 §6.5.1.1p3 never evaluates the controlling expression
   (`QCore.GenericSelection.the_control_is_unevaluated`,
   `QCore.StatementExpressions.control_no_event`), a release placed only in the
   controlling expression does not discharge an allocation's custody obligation
   (`Unsafe`, never `Safe`). Selecting a releasing callee on an already-freed
   pointer evaluates the selected release (`Unsafe`, never `Safe`).
5. **Function-level sticky fail-closed composition**:
   Joining statement verdicts with `Safe < Unknown < Unsafe` ensures that any
   refused or unsafe statement prevents the enclosing function from certifying
   `Safe`, and any `Unsafe` statement dominates to `Unsafe`.
-/

namespace QCore.GenericTokenAstMatch

open QCore.GenericSelection
open QCore.StatementExpressions

/-! ## Verdict lattice and sticky composition -/

/-- Gateway verdict for a `_Generic`-bearing or `_Generic`-rewritten statement. -/
inductive MatchVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky verdict join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : MatchVerdict → MatchVerdict → MatchVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Fold statement verdicts into a function-level verdict. -/
def functionVerdict (vs : List MatchVerdict) : MatchVerdict :=
  vs.foldl joinVerdict .safe

theorem joinVerdict_non_safe_left (a b : MatchVerdict) (ha : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at ha ⊢

theorem joinVerdict_non_safe_right (a b : MatchVerdict) (hb : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at hb ⊢

theorem joinVerdict_unsafe_left (b : MatchVerdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

theorem joinVerdict_unsafe_right (a : MatchVerdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem foldl_joinVerdict_non_safe (acc : MatchVerdict) (vs : List MatchVerdict)
    (hacc : acc ≠ .safe) :
    vs.foldl joinVerdict acc ≠ .safe := by
  induction vs generalizing acc with
  | nil => exact hacc
  | cons v rest ih =>
    simp only [List.foldl]
    exact ih (joinVerdict acc v) (joinVerdict_non_safe_left acc v hacc)

theorem foldl_joinVerdict_unsafe (vs : List MatchVerdict) :
    vs.foldl joinVerdict .unsafe_ = .unsafe_ := by
  induction vs with
  | nil => rfl
  | cons v rest ih =>
    simp only [List.foldl, joinVerdict_unsafe_left]
    exact ih

theorem functionVerdict_refuses_on_any_non_safe (vs : List MatchVerdict)
    (v : MatchVerdict) (hmem : v ∈ vs) (hv : v ≠ .safe) :
    functionVerdict vs ≠ .safe := by
  unfold functionVerdict
  induction vs with
  | nil => cases hmem
  | cons x rest ih =>
    simp only [List.foldl]
    cases hmem with
    | head =>
      exact foldl_joinVerdict_non_safe (joinVerdict .safe v) rest
        (joinVerdict_non_safe_right .safe v hv)
    | tail _ htail =>
      cases x with
      | safe => exact ih htail
      | unknown =>
        exact foldl_joinVerdict_non_safe .unknown rest (by decide)
      | unsafe_ =>
        exact foldl_joinVerdict_non_safe .unsafe_ rest (by decide)

theorem functionVerdict_unsafe_on_any_unsafe (vs : List MatchVerdict)
    (hmem : .unsafe_ ∈ vs) :
    functionVerdict vs = .unsafe_ := by
  unfold functionVerdict
  induction vs with
  | nil => cases hmem
  | cons x rest ih =>
    simp only [List.foldl]
    cases hmem with
    | head =>
      simp only [joinVerdict_unsafe_right]
      exact foldl_joinVerdict_unsafe rest
    | tail _ htail =>
      cases x with
      | safe => exact ih htail
      | unknown =>
        clear ih
        induction rest with
        | nil => cases htail
        | cons y ys ihy =>
          simp only [List.foldl]
          cases htail with
          | head =>
            simp only [joinVerdict_unsafe_right]
            exact foldl_joinVerdict_unsafe ys
          | tail _ hys =>
            cases y with
            | safe => exact ihy hys
            | unknown => exact ihy hys
            | unsafe_ =>
              simp only [joinVerdict_unsafe_right]
              exact foldl_joinVerdict_unsafe ys
      | unsafe_ =>
        simp only [joinVerdict_unsafe_right]
        exact foldl_joinVerdict_unsafe rest

/-! ## Token-to-AST match model -/

/-- The downstream AST-driven readers consulted after `_Generic` lowering. -/
inductive AstReader where
  /-- `StatementIndex::statement_node` (typed access/store/place reader). -/
  | typedAccessPath
  /-- `Parser::elaboration_node` (CG02 elaborator). -/
  | elaborator
  /-- `legacy_value_connective` (CG06 value connective). -/
  | valueConnective
  /-- `legacy_statement_expression` (CG07 statement expression). -/
  | statementExpression
  /-- `legacy_nested_call` (`statement_node` + `locate`). -/
  | nestedCall
  deriving DecidableEq, Repr

/-- How `legacy_generic_selection::resolve_in_body` treated a `_Generic` site. -/
inductive LoweringRoute where
  /-- Route 1: selection-invariant lowering (W44). -/
  | route1Invariant
  /-- Route 2: Clang `GenericSelectionExpr` selected association (CG07 rule 11g). -/
  | route2ClangSelected
  /-- Left untouched (malformed, two defaults, no Clang AST match, etc.). -/
  | refusedUntouched
  deriving DecidableEq, Repr

/-- Abstract token stream comparison between lowered statement tokens and
Clang's original AST node tokens. -/
structure StatementTokens where
  /-- Tokens of Clang's original AST node (still spelling `_Generic(...)`). -/
  origTokens : List String
  /-- Tokens of the statement in the stream after `resolve_in_body`. -/
  streamTokens : List String
  deriving DecidableEq, Repr

/-- Exact token equality check used by `StatementIndex::statement_node`,
`Parser::elaboration_node`, `legacy_value_connective`, and
`legacy_statement_expression`. -/
def exactTokenMatch (st : StatementTokens) : Bool :=
  st.streamTokens == st.origTokens

/-- Guarded fallback conditions checked by `legacy_nested_call::statement_node`
and `legacy_nested_call::locate`. -/
structure NestedCallGuard where
  /-- The rewritten stream contains no residual `_Generic` keyword. -/
  noResidualGeneric : Bool
  /-- Exactly one `Shape::Call` AST node on the line holds `_Generic` and
  matches the statement's destination and outer callee. -/
  uniqueGenericCallMatch : Bool
  /-- `locate` verified every callee, arity, and plain/bound/data actual
  against the rewritten tokens. -/
  locateVerified : Bool
  deriving DecidableEq, Repr

/-- Whether a downstream AST reader accepts a statement node match. -/
def readerMatches (reader : AstReader) (st : StatementTokens)
    (nc : NestedCallGuard) : Bool :=
  if exactTokenMatch st then
    true
  else
    match reader with
    | .nestedCall =>
      nc.noResidualGeneric && nc.uniqueGenericCallMatch && nc.locateVerified
    | .typedAccessPath | .elaborator | .valueConnective | .statementExpression =>
      false

/-- Verdict produced by an AST-driven downstream reader when a match fails:
fail-closed `Unknown` (`no unique Clang node`). -/
def readerVerdict (reader : AstReader) (st : StatementTokens)
    (nc : NestedCallGuard) (matchedVerdict : MatchVerdict) : MatchVerdict :=
  if readerMatches reader st nc then matchedVerdict else .unknown

/-- A statement rewritten by route 1 or route 2 strictly changes its token
stream relative to Clang's original `_Generic(...)` AST tokens. -/
theorem rewritten_never_exact_matches (st : StatementTokens)
    (hrewritten : st.streamTokens ≠ st.origTokens) :
    exactTokenMatch st = false := by
  simp [exactTokenMatch, hrewritten]

/-- Every exact-token-match reader (`typedAccessPath`, `elaborator`,
`valueConnective`, `statementExpression`) declines any `_Generic`-rewritten
statement. -/
theorem exact_match_readers_decline_rewritten
    (reader : AstReader) (hreader : reader ≠ .nestedCall)
    (st : StatementTokens) (hrewritten : st.streamTokens ≠ st.origTokens)
    (nc : NestedCallGuard) :
    readerMatches reader st nc = false := by
  have hex : exactTokenMatch st = false := rewritten_never_exact_matches st hrewritten
  cases reader with
  | nestedCall => exact absurd rfl hreader
  | typedAccessPath => simp [readerMatches, hex]
  | elaborator => simp [readerMatches, hex]
  | valueConnective => simp [readerMatches, hex]
  | statementExpression => simp [readerMatches, hex]

/-- Every exact-token-match reader produces `Unknown` (never `Safe`) on a
`_Generic`-rewritten statement, regardless of what the matched verdict would
have been. -/
theorem exact_match_readers_fail_closed
    (reader : AstReader) (hreader : reader ≠ .nestedCall)
    (st : StatementTokens) (hrewritten : st.streamTokens ≠ st.origTokens)
    (nc : NestedCallGuard) (mv : MatchVerdict) :
    readerVerdict reader st nc mv = .unknown ∧
      readerVerdict reader st nc mv ≠ .safe := by
  have hdec := exact_match_readers_decline_rewritten reader hreader st hrewritten nc
  simp [readerVerdict, hdec]

/-- The guarded `nestedCall` fallback refuses whenever a residual `_Generic`
token remains, uniqueness fails, or `locate` detects any callee/arity/actual
mismatch. -/
theorem nested_call_fallback_fails_closed
    (st : StatementTokens) (hrewritten : st.streamTokens ≠ st.origTokens)
    (nc : NestedCallGuard)
    (hfail : nc.noResidualGeneric = false ∨
             nc.uniqueGenericCallMatch = false ∨
             nc.locateVerified = false)
    (mv : MatchVerdict) :
    readerVerdict .nestedCall st nc mv = .unknown ∧
      readerVerdict .nestedCall st nc mv ≠ .safe := by
  have hex : exactTokenMatch st = false := rewritten_never_exact_matches st hrewritten
  rcases hfail with h | h | h <;> simp [readerVerdict, readerMatches, hex, h]

/-! ## Complete statement classification for `_Generic` conformance cases -/

/-- Outcome of the ordinary token-level custody classifier on a lowered
`_Generic` expression (when no mismatched Clang AST reader is needed). -/
inductive CustodyOutcome where
  /-- All custody obligations discharge (clean borrow/scalar or balanced release). -/
  | discharged
  /-- Uncontracted / unmodeled arm or refused `_Generic` left untouched. -/
  | unmodeledArm
  /-- Allocation leaked because its only "release" sat in the unevaluated
  controlling expression (or in an unselected association). -/
  | leakFromUnevaluatedControl
  /-- Selected association releases an already-freed pointer (double release). -/
  | doubleReleaseInSelectedArm
  deriving DecidableEq, Repr

/-- Conformance classification of a `_Generic` statement. -/
inductive GenericStatementCase where
  /-- Positive control: route 1 or route 2 lowered `_Generic`, handled directly
  by the ordinary token classifier with all custody obligations discharged. -/
  | loweredDirectDischarged (route : LoweringRoute)
      (hroute : route = .route1Invariant ∨ route = .route2ClangSelected)
  /-- Negative control 1: `_Generic` rewritten by route 1 or route 2 combined
  with a downstream exact-match Clang AST reader (typed store/access,
  elaborator, value connective, statement expression). -/
  | rewrittenAstMismatch (reader : AstReader) (hreader : reader ≠ .nestedCall)
  /-- Negative control 2: `_Generic` left untouched (refused) or lowered to an
  unmodeled/uncontracted arm. -/
  | unmodeledOrRefusedArm
  /-- Negative control 3: controlling expression holds a release/side effect
  that C11 §6.5.1.1p3 never evaluates, leaving an allocation leaked. -/
  | unevaluatedControlLeak
  /-- Negative control 4: selected association calls a releasing callee on an
  already-freed pointer. -/
  | selectedReleaseOnFreedPointer
  deriving DecidableEq

/-- Verdict assigned to each conformance case. -/
def decideGenericCase : GenericStatementCase → MatchVerdict
  | .loweredDirectDischarged _ _ => .safe
  | .rewrittenAstMismatch _ _ => .unknown
  | .unmodeledOrRefusedArm => .unknown
  | .unevaluatedControlLeak => .unsafe_
  | .selectedReleaseOnFreedPointer => .unsafe_

/-- Positive control: a clean lowered `_Generic` handled by the ordinary token
classifier certifies `Safe`. -/
theorem positive_control_is_safe (route : LoweringRoute)
    (hroute : route = .route1Invariant ∨ route = .route2ClangSelected) :
    decideGenericCase (.loweredDirectDischarged route hroute) = .safe := by
  rfl

/-- Negative control 1: any AST-token mismatch on an exact-match downstream
reader is `Unknown` and never `Safe`. -/
theorem ast_mismatch_is_unknown (reader : AstReader) (hreader : reader ≠ .nestedCall) :
    decideGenericCase (.rewrittenAstMismatch reader hreader) = .unknown ∧
      decideGenericCase (.rewrittenAstMismatch reader hreader) ≠ .safe := by
  simp [decideGenericCase]

/-- Negative control 2: an unmodeled or refused `_Generic` arm is `Unknown`
and never `Safe`. -/
theorem unmodeled_arm_is_unknown :
    decideGenericCase .unmodeledOrRefusedArm = .unknown ∧
      decideGenericCase .unmodeledOrRefusedArm ≠ .safe := by
  decide

/-- Negative control 3: a release in the unevaluated controlling expression
never discharges custody, yielding `Unsafe` (never `Safe`). -/
theorem unevaluated_control_leak_is_unsafe :
    decideGenericCase .unevaluatedControlLeak = .unsafe_ ∧
      decideGenericCase .unevaluatedControlLeak ≠ .safe := by
  decide

/-- Negative control 4: selecting a releasing callee on an already-freed
pointer is `Unsafe` and never `Safe`. -/
theorem selected_release_on_freed_is_unsafe :
    decideGenericCase .selectedReleaseOnFreedPointer = .unsafe_ ∧
      decideGenericCase .selectedReleaseOnFreedPointer ≠ .safe := by
  decide

/-- Unified fail-closed theorem: every negative control is never `Safe`. -/
theorem all_negative_controls_never_safe (c : GenericStatementCase)
    (hneg : ∀ route hroute, c ≠ .loweredDirectDischarged route hroute) :
    decideGenericCase c ≠ .safe := by
  cases c with
  | loweredDirectDischarged route hroute =>
    exact absurd rfl (hneg route hroute)
  | rewrittenAstMismatch reader hreader =>
    simp [decideGenericCase]
  | unmodeledOrRefusedArm => decide
  | unevaluatedControlLeak => decide
  | selectedReleaseOnFreedPointer => decide

/-! ## Connection to C11 §6.5.1.1 evaluation semantics -/

/-- Route 1 lowering preserves every defined C evaluation outcome (re-exported
from `QCore.GenericSelection.resolve_preserves_outcomes`). -/
theorem route1_lowering_preserves_c_semantics
    (s : GenericSelection.Sem) (pt : Nat → Bool) (pr : GenericSelection.Expr → Bool)
    (hv : GenericSelection.ValuePreserving s pt)
    (hp : GenericSelection.PointerResults s pr)
    (e : GenericSelection.Expr) (o : GenericSelection.Outcome)
    (heval : GenericSelection.eval s e = some o) :
    GenericSelection.eval s (GenericSelection.resolve pt pr e) = some o :=
  GenericSelection.resolve_preserves_outcomes s pt pr hv hp e o heval

/-- Route 2 selection evaluates only the chosen association and never the
controlling expression (re-exported from `QCore.StatementExpressions`). -/
theorem route2_control_contributes_no_event
    (c c' : List ElaborationCore.CEv)
    (assocs : List StatementExpressions.Assoc) (sel : Nat) :
    StatementExpressions.selectEvents c assocs sel =
      StatementExpressions.selectEvents c' assocs sel :=
  StatementExpressions.control_no_event c c' assocs sel

/-- Concrete non-vacuity witness: a typed-path store statement rewritten by
route 1 (`b->val = _Generic((x), int: 1, default: 1)` lowered to
`b->val = ( 1 )`) fails `exactTokenMatch` and forces `typedAccessPath` and
`elaborator` to return `Unknown`. -/
def concreteTypedStoreWitness : StatementTokens :=
  { origTokens := ["b", "->", "val", "=", "_Generic", "(", "(", "x", ")", ",",
                   "int", ":", "1", ",", "default", ":", "1", ")"]
    streamTokens := ["b", "->", "val", "=", "(", "1", ")"] }

theorem concrete_typed_store_witness_declines_fail_closed (nc : NestedCallGuard) :
    exactTokenMatch concreteTypedStoreWitness = false ∧
      readerVerdict .typedAccessPath concreteTypedStoreWitness nc .safe = .unknown ∧
      readerVerdict .elaborator concreteTypedStoreWitness nc .safe = .unknown := by
  simp [readerVerdict, readerMatches, exactTokenMatch, concreteTypedStoreWitness]

/-- Concrete non-vacuity witness: the corpus `rd_kafka_conf_validate_single`
value-connective shape (`return !strchr(...) && !strchr(...)` after route 1
lowers glibc's `_Generic`) fails `exactTokenMatch` and forces
`valueConnective` to return `Unknown`. -/
def concreteValueConnectiveWitness : StatementTokens :=
  { origTokens := ["return", "!", "_Generic", "(", "x", ",", "int", ":",
                   "r_borrow_code", "(", "p", ")", ",", "default", ":",
                   "r_borrow_code", "(", "p", ")", ")", "&&", "!", "r_borrow_code", "(", "p", ")"]
    streamTokens := ["return", "!", "r_borrow_code", "(", "p", ")", "&&", "!",
                     "r_borrow_code", "(", "p", ")"] }

theorem concrete_value_connective_witness_declines_fail_closed (nc : NestedCallGuard) :
    exactTokenMatch concreteValueConnectiveWitness = false ∧
      readerVerdict .valueConnective concreteValueConnectiveWitness nc .safe = .unknown := by
  simp [readerVerdict, readerMatches, exactTokenMatch, concreteValueConnectiveWitness]

end QCore.GenericTokenAstMatch
