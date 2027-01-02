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

import QCore.CallExits

/-! Conformance card **CG21-NORETURN-OPERAND-POSITIONS** (amending gateway
rule 11o, alongside rule 15y):

* **Statement-position no-return calls** (`abort();`, `exit(1);`,
  `__assert_fail(...);`) take rule 11o's `PathEnd` only when the callee is
  contracted, declares `resource_no_return()`, and resolves to `noreturn` in
  the Clang AST (`stmt_path_end_requires_established`). The call's own
  preconditions over live resources are still checked before halting
  (`stmt_path_end_checks_pre`), after which process termination discharges
  remaining live obligations (`stmt_path_end_discharges_live_on_halt`) and
  nothing after the call is checked (`stmt_path_end_ignores_dead_tail`).
* **Operand-position no-return calls** (`?:` arm, `&&`/`||` operand, comma
  operand, condition expression, return operand) either keep their
  continuation (`OperandPolicy.keepContinuation`), settle to a path end or
  refusal per rule 15y (`OperandPolicy.settleOrRefuse`), or refuse an
  unmodeled operand expression fail-closed (`OperandPolicy.refuse`).
* **Sound over-approximation.** Keeping the continuation for an
  operand-position declared no-return call is strictly sound:
  - It never promotes any non-`Safe` concrete execution to `Safe`
    (`model_pos_sound`, `non_safe_never_promoted`).
  - It preserves every reachable concrete violation when no earlier refusal
    occurs (`keep_continuation_preserves_violations`).
  - Whenever continuation-keeping yields `Safe`, settling to a path end (rule
    15y) and concrete C execution also yield `Safe`
    (`keep_continuation_implies_settle_safe`).
  - There exists a concrete witness where C halts cleanly (`Safe`),
    statement-position / settled lowering yields `Safe`, and keeping the
    continuation flags the unreachable tail as `Unsafe`
    (`operand_continuation_is_strict_overapprox`). -/
namespace QCore.NoreturnOperandPositions

open QCore.CallExits

/-- Syntactic position of a call within a function body. -/
inductive CallPosition where
  /-- Whole statement position (`abort();`, `exit(1);`, `__assert_fail(...);`). -/
  | statement
  /-- Branch arm of a conditional expression (`c ? (abort(), 0) : 1`). -/
  | ternaryArm
  /-- Operand of a logical connective (`c && (abort(), 1)`, `c || (abort(), 1)`). -/
  | logicalOperand
  /-- Operand of a comma expression (`(abort(), 0)`). -/
  | commaOperand
  /-- Condition expression of a branch or loop (`if ((abort(), c))`). -/
  | conditionExpr
  /-- Operand of a `return` statement (`return (abort(), 0);`). -/
  | returnOperand
  deriving DecidableEq, Repr

/-- Whether `pos` is an operand position rather than a statement position. -/
def CallPosition.isOperand : CallPosition → Bool
  | .statement => false
  | .ternaryArm => true
  | .logicalOperand => true
  | .commaOperand => true
  | .conditionExpr => true
  | .returnOperand => true

/-- Four-value verdict lattice (§L21.2: `Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Mapping a path outcome to its custody verdict. -/
def outcomeVerdict : Outcome → Verdict
  | .exit s => if s.isEmpty then .safe else .unsafe
  | .halt => .safe
  | .abandon s => if s.isEmpty then .safe else .unsafe
  | .fault => .unsafe
  | .unknown => .unknown

theorem outcomeVerdict_safe_iff_leakFree (o : Outcome) :
    outcomeVerdict o = .safe ↔ leakFree o = true := by
  cases o with
  | exit s =>
    simp only [outcomeVerdict, leakFree]
    cases h : s.isEmpty <;> simp
  | halt => simp [outcomeVerdict, leakFree]
  | abandon s =>
    simp only [outcomeVerdict, leakFree]
    cases h : s.isEmpty <;> simp
  | fault => simp [outcomeVerdict, leakFree]
  | unknown => simp [outcomeVerdict, leakFree]

/-- Lowering policy applied to operand-position calls. -/
inductive OperandPolicy where
  /-- Rule 11o baseline: keep the continuation past an operand-position
  contracted call (sound over-approximation). -/
  | keepContinuation
  /-- Rule 15y settlement: take `PathEnd` when established, refuse otherwise. -/
  | settleOrRefuse
  /-- Unmodeled operand expression: refuse fail-closed (`Unknown`). -/
  | refuse
  deriving DecidableEq, Repr

/-- Position-aware call lowering decision.
Statement position always uses rule 11o (`CallExits.decide`).
Operand positions always refuse uncontracted calls and otherwise follow
`policy`. -/
def decidePos (policy : OperandPolicy) (pos : CallPosition)
    (contracted declared : Bool) (r : Resolution) : Decision :=
  match pos with
  | .statement => decide contracted declared r
  | _ =>
    if !contracted then .refused
    else match policy with
      | .keepContinuation => .continue
      | .settleOrRefuse => decide true declared r
      | .refuse => .refused

/-- One custody step annotated with call position. -/
inductive PosStep where
  | acquire (n : Nat)
  | release (n : Nat)
  | call (pos : CallPosition) (c : Call)

/-- Concrete C execution semantics: independent of syntactic position. -/
def runPos : List Nat → List PosStep → Outcome
  | s, [] => .exit s
  | s, .acquire n :: rest => runPos (n :: s) rest
  | s, .release n :: rest => runPos (s.erase n) rest
  | s, .call _ c :: rest =>
    if c.pre s then
      match c.kind with
      | .normal => runPos s rest
      | .terminates => .halt
      | .nonlocal => .abandon s
    else .fault

/-- Model semantics parameterized by the operand-position policy. -/
def modelPos (policy : OperandPolicy) : List Nat → List PosStep → Outcome
  | s, [] => .exit s
  | s, .acquire n :: rest => modelPos policy (n :: s) rest
  | s, .release n :: rest => modelPos policy (s.erase n) rest
  | s, .call pos c :: rest =>
    match decidePos policy pos c.contracted c.declared c.resolution with
    | .refused => .unknown
    | .pathEnd => if c.pre s then .halt else .fault
    | .continue => if c.pre s then modelPos policy s rest else .fault

/-! ## Statement-position properties (rule 11o) -/

/-- Statement-position calls take `PathEnd` if and only if rule 11o's three
premises hold: contracted, declared `resource_no_return()`, and Clang AST
resolution `noreturn`. -/
theorem stmt_path_end_requires_established (policy : OperandPolicy)
    (contracted declared : Bool) (r : Resolution) :
    decidePos policy .statement contracted declared r = .pathEnd ↔
      contracted = true ∧ declared = true ∧ r = .noReturn := by
  simpa [decidePos] using path_end_iff contracted declared r

/-- A statement-position `PathEnd` still checks its precondition over live
resources before halting; a failed precondition yields `.unsafe` (`.fault`). -/
theorem stmt_path_end_checks_pre (policy : OperandPolicy) (s : List Nat)
    (c : Call) (rest : List PosStep)
    (hd : decidePos policy .statement c.contracted c.declared c.resolution = .pathEnd)
    (hp : c.pre s = false) :
    outcomeVerdict (modelPos policy s (.call .statement c :: rest)) = .unsafe := by
  simp [modelPos, hd, hp, outcomeVerdict]

/-- Once preconditions pass, a statement-position `PathEnd` discharges live
obligations by process termination (`.halt` → `.safe`). -/
theorem stmt_path_end_discharges_live_on_halt (policy : OperandPolicy) (s : List Nat)
    (c : Call) (rest : List PosStep)
    (hd : decidePos policy .statement c.contracted c.declared c.resolution = .pathEnd)
    (hp : c.pre s = true) :
    outcomeVerdict (modelPos policy s (.call .statement c :: rest)) = .safe := by
  simp [modelPos, hd, hp, outcomeVerdict]

/-- Nothing after a statement-position `PathEnd` affects the model outcome. -/
theorem stmt_path_end_ignores_dead_tail (policy : OperandPolicy) (s : List Nat)
    (c : Call) (rest rest' : List PosStep)
    (hd : decidePos policy .statement c.contracted c.declared c.resolution = .pathEnd) :
    modelPos policy s (.call .statement c :: rest) =
      modelPos policy s (.call .statement c :: rest') := by
  simp [modelPos, hd]

/-- An unestablished statement-position declared no-return call (`r ≠ .noReturn`)
is refused (`Unknown`), never `Safe`. -/
theorem stmt_unestablished_refused (policy : OperandPolicy) (s : List Nat)
    (c : Call) (rest : List PosStep)
    (hc : c.contracted = true) (hd : c.declared = true) (hr : c.resolution ≠ .noReturn) :
    outcomeVerdict (modelPos policy s (.call .statement c :: rest)) = .unknown := by
  have hdec : decidePos policy .statement c.contracted c.declared c.resolution = .refused := by
    simp only [decidePos, hc, hd]
    exact declaration_alone_not_path_end c.resolution hr
  simp [modelPos, hdec, outcomeVerdict]

/-! ## Operand-position soundness and over-approximation -/

/-- Any operand-position call under `.refuse` yields `.unknown` (never `.safe`). -/
theorem unmodeled_operand_refusal_never_safe (pos : CallPosition) (hpos : pos.isOperand = true)
    (s : List Nat) (c : Call) (rest : List PosStep) :
    outcomeVerdict (modelPos .refuse s (.call pos c :: rest)) = .unknown := by
  cases pos <;> simp_all [CallPosition.isOperand, decidePos, modelPos, outcomeVerdict]

/-- Helper: if `decidePos` returns `.pathEnd`, the call is contracted and
declared `resource_no_return()`. -/
theorem decidePos_pathEnd_declared (policy : OperandPolicy) (pos : CallPosition)
    (contracted declared : Bool) (r : Resolution)
    (h : decidePos policy pos contracted declared r = .pathEnd) :
    contracted = true ∧ declared = true ∧ r = .noReturn := by
  cases pos with
  | statement => exact (path_end_iff contracted declared r).mp h
  | ternaryArm | logicalOperand | commaOperand | conditionExpr | returnOperand =>
    cases contracted with
    | false => simp [decidePos] at h
    | true =>
      cases policy with
      | keepContinuation => simp [decidePos] at h
      | refuse => simp [decidePos] at h
      | settleOrRefuse =>
        have h' := (path_end_iff true declared r).mp (by simpa [decidePos] using h)
        exact h'

/-- Helper: if `decidePos` returns `.continue`, the call is contracted. -/
theorem decidePos_continue_contracted (policy : OperandPolicy) (pos : CallPosition)
    (contracted declared : Bool) (r : Resolution)
    (h : decidePos policy pos contracted declared r = .continue) :
    contracted = true := by
  cases pos with
  | statement =>
    cases contracted <;> simp [decidePos, CallExits.decide] at h ⊢
  | ternaryArm | logicalOperand | commaOperand | conditionExpr | returnOperand =>
    cases contracted <;> simp [decidePos] at h ⊢

/-- **Main soundness theorem**: under any operand policy (including
`keepContinuation`, `settleOrRefuse`, and `refuse`), if the model yields
`Safe` on a path of well-formed calls, then concrete C execution is `Safe`. -/
theorem model_pos_sound (policy : OperandPolicy) (path : List PosStep) (s : List Nat)
    (hw : ∀ pos c, PosStep.call pos c ∈ path → c.WellFormed)
    (h : outcomeVerdict (modelPos policy s path) = .safe) :
    outcomeVerdict (runPos s path) = .safe := by
  induction path generalizing s with
  | nil => simpa [modelPos, runPos] using h
  | cons step rest ih =>
    have hrest : ∀ pos c, PosStep.call pos c ∈ rest → c.WellFormed :=
      fun pos c hc => hw pos c (List.mem_cons_of_mem _ hc)
    cases step with
    | acquire n =>
      exact ih (n :: s) hrest (by simpa [modelPos] using h)
    | release n =>
      exact ih (s.erase n) hrest (by simpa [modelPos] using h)
    | call pos c =>
      have ⟨hdecl, hnonlocal⟩ := hw pos c (List.mem_cons_self ..)
      cases hd : decidePos policy pos c.contracted c.declared c.resolution with
      | refused =>
        simp [modelPos, hd, outcomeVerdict] at h
      | pathEnd =>
        have ⟨_, hdeclared, _⟩ := decidePos_pathEnd_declared policy pos _ _ _ hd
        have hk := hdecl hdeclared
        cases hp : c.pre s <;> simp_all [modelPos, runPos, outcomeVerdict]
      | «continue» =>
        have hcontracted := decidePos_continue_contracted policy pos _ _ _ hd
        cases hp : c.pre s with
        | false =>
          simp [modelPos, hd, hp, outcomeVerdict] at h
        | true =>
          have hm : outcomeVerdict (modelPos policy s rest) = .safe := by
            simpa [modelPos, hd, hp] using h
          cases hk : c.kind with
          | normal =>
            simpa [runPos, hp, hk] using ih s hrest hm
          | terminates =>
            simp [runPos, hp, hk, outcomeVerdict]
          | nonlocal =>
            have := hnonlocal hk
            simp_all

/-- Contrapositive of `model_pos_sound`: no operand policy ever promotes a
non-`Safe` concrete execution (`Unsafe` or `Unknown`) to `Safe`. -/
theorem non_safe_never_promoted (policy : OperandPolicy) (path : List PosStep) (s : List Nat)
    (hw : ∀ pos c, PosStep.call pos c ∈ path → c.WellFormed)
    (hns : outcomeVerdict (runPos s path) ≠ .safe) :
    outcomeVerdict (modelPos policy s path) ≠ .safe :=
  fun hsafe => hns (model_pos_sound policy path s hw hsafe)

/-- **Reachable violation preservation under continuation-keeping**: when every
call on `path` is well-formed and not refused by `keepContinuation`, every
concrete `.unsafe` violation (leak or precondition fault) remains `.unsafe`
in the model (never dropped or masked as `.safe`). -/
theorem keep_continuation_preserves_violations (path : List PosStep) (s : List Nat)
    (hw : ∀ pos c, PosStep.call pos c ∈ path → c.WellFormed)
    (href : ∀ pos c, PosStep.call pos c ∈ path →
      decidePos .keepContinuation pos c.contracted c.declared c.resolution ≠ .refused)
    (hu : outcomeVerdict (runPos s path) = .unsafe) :
    outcomeVerdict (modelPos .keepContinuation s path) = .unsafe := by
  induction path generalizing s with
  | nil => simpa [modelPos, runPos] using hu
  | cons step rest ih =>
    have hrest_w : ∀ pos c, PosStep.call pos c ∈ rest → c.WellFormed :=
      fun pos c hc => hw pos c (List.mem_cons_of_mem _ hc)
    have hrest_r : ∀ pos c, PosStep.call pos c ∈ rest →
        decidePos .keepContinuation pos c.contracted c.declared c.resolution ≠ .refused :=
      fun pos c hc => href pos c (List.mem_cons_of_mem _ hc)
    cases step with
    | acquire n =>
      exact ih (n :: s) hrest_w hrest_r (by simpa [runPos] using hu)
    | release n =>
      exact ih (s.erase n) hrest_w hrest_r (by simpa [runPos] using hu)
    | call pos c =>
      have ⟨hdecl, hnonlocal⟩ := hw pos c (List.mem_cons_self ..)
      have hnr := href pos c (List.mem_cons_self ..)
      cases hd : decidePos .keepContinuation pos c.contracted c.declared c.resolution with
      | refused => exact absurd hd hnr
      | pathEnd =>
        have ⟨_, hdeclared, _⟩ := decidePos_pathEnd_declared .keepContinuation pos _ _ _ hd
        have hk := hdecl hdeclared
        cases hp : c.pre s with
        | false => simp [modelPos, hd, hp, outcomeVerdict]
        | true => simp [runPos, hp, hk, outcomeVerdict] at hu
      | «continue» =>
        have hcontracted := decidePos_continue_contracted .keepContinuation pos _ _ _ hd
        cases hp : c.pre s with
        | false => simp [modelPos, hd, hp, outcomeVerdict]
        | true =>
          cases hk : c.kind with
          | normal =>
            have hu' : outcomeVerdict (runPos s rest) = .unsafe := by
              simpa [runPos, hp, hk] using hu
            simpa [modelPos, hd, hp] using ih s hrest_w hrest_r hu'
          | terminates =>
            simp [runPos, hp, hk, outcomeVerdict] at hu
          | nonlocal =>
            have := hnonlocal hk
            simp_all

/-- **Monotonicity relative to rule 15y settlement**: whenever every
operand-position declared no-return call is established (`r = .noReturn`),
keeping the continuation is at least as conservative as settling to a path
end: if `keepContinuation` proves `Safe`, then `settleOrRefuse` also proves
`Safe`. -/
theorem keep_continuation_implies_settle_safe (path : List PosStep) (s : List Nat)
    (hest : ∀ pos c, PosStep.call pos c ∈ path →
      pos.isOperand = true → c.declared = true → c.resolution = .noReturn)
    (h : outcomeVerdict (modelPos .keepContinuation s path) = .safe) :
    outcomeVerdict (modelPos .settleOrRefuse s path) = .safe := by
  induction path generalizing s with
  | nil => simpa [modelPos] using h
  | cons step rest ih =>
    have hrest : ∀ pos c, PosStep.call pos c ∈ rest →
        pos.isOperand = true → c.declared = true → c.resolution = .noReturn :=
      fun pos c hc => hest pos c (List.mem_cons_of_mem _ hc)
    cases step with
    | acquire n =>
      exact ih (n :: s) hrest (by simpa [modelPos] using h)
    | release n =>
      exact ih (s.erase n) hrest (by simpa [modelPos] using h)
    | call pos c =>
      cases pos with
      | statement =>
        have hdec : decidePos .settleOrRefuse .statement c.contracted c.declared c.resolution =
            decidePos .keepContinuation .statement c.contracted c.declared c.resolution := rfl
        rw [modelPos, hdec]
        cases hd : decidePos .keepContinuation .statement c.contracted c.declared c.resolution with
        | refused => simp [modelPos, hd, outcomeVerdict] at h
        | pathEnd => simpa [modelPos, hd] using h
        | «continue» =>
          cases hp : c.pre s with
          | false => simp [modelPos, hd, hp, outcomeVerdict] at h
          | true =>
            have hm : outcomeVerdict (modelPos .keepContinuation s rest) = .safe := by
              simpa [modelPos, hd, hp] using h
            simpa [hp] using ih s hrest hm
      | ternaryArm | logicalOperand | commaOperand | conditionExpr | returnOperand =>
        cases hcc : c.contracted with
        | false =>
          simp [modelPos, decidePos, hcc, outcomeVerdict] at h
        | true =>
          cases hp : c.pre s with
          | false =>
            simp [modelPos, decidePos, hcc, hp, outcomeVerdict] at h
          | true =>
            cases hdecl : c.declared with
            | false =>
              have hm : outcomeVerdict (modelPos .keepContinuation s rest) = .safe := by
                simpa [modelPos, decidePos, hcc, hp] using h
              simpa [modelPos, decidePos, CallExits.decide, hcc, hdecl, hp] using ih s hrest hm
            | true =>
              have hr := hest _ c (List.mem_cons_self ..) rfl hdecl
              simp [modelPos, decidePos, CallExits.decide, hcc, hdecl, hr, hp, outcomeVerdict]

/-- **Strict over-approximation witness**: on a path that acquires resource `1`
and then executes an established `noreturn` call in a ternary-arm operand
position without releasing `1` afterwards:
* concrete C terminates cleanly (`.safe`),
* rule 15y settlement (`settleOrRefuse`) yields `.safe`,
* keeping the continuation (`keepContinuation`) flags the unreachable leak as
  `.unsafe`. -/
theorem operand_continuation_is_strict_overapprox :
    let c : Call := ⟨.terminates, true, true, .noReturn, fun _ => true⟩
    let path : List PosStep := [.acquire 1, .call .ternaryArm c]
    outcomeVerdict (runPos [] path) = .safe ∧
    outcomeVerdict (modelPos .settleOrRefuse [] path) = .safe ∧
    outcomeVerdict (modelPos .keepContinuation [] path) = .unsafe := by
  decide

end QCore.NoreturnOperandPositions
