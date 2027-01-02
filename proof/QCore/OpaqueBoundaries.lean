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
# Opaque boundaries (card CG21-OPAQUE-BOUNDARIES)

Formalizes the fail-closed soundness boundary for gateway rule 11o
(`CG21-CALL-EXITS-AND-BOUNDARIES`): inline assembly (`__asm__`), `asm goto`,
Microsoft structured exception handling (`__try`/`__except`/`__finally`/
`__leave`), computed goto (`goto *p`), GNU label addresses (`&&lbl`), and
non-local jumps (`setjmp`/`longjmp`) are **explicit named refusals**
(`unknown`), never `safe`, regardless of surrounding allocations, cleanups,
or control flow (including dead `if (0)` and conditional `if (c)` branches).

By contrast, an ordinary `goto` to a named label (`goto cleanup;`) releasing
an owned allocation remains admissible and certifies `safe`.
-/

namespace QCore.OpaqueBoundaries

/-! ## Opaque boundary forms -/

/-- The six opaque boundary forms refused fail-closed by name under gateway
rule 11o (`CG21-OPAQUE-BOUNDARIES`). -/
inductive OpaqueBoundaryKind where
  /-- Inline assembly (`asm`, `__asm__`, `__asm`). -/
  | inlineAsm
  /-- Inline assembly with label edges (`asm goto`, `__asm__ goto`). -/
  | asmGoto
  /-- Microsoft structured exception handling (`__try`, `__except`,
  `__finally`, `__leave`). -/
  | seh
  /-- Computed goto (`goto *E;`) with an unmodelled target set. -/
  | computedGoto
  /-- GNU label address (`&&lbl`), operand of a computed goto. -/
  | labelAddress
  /-- Non-local jump or returns-twice call (`setjmp`/`longjmp` family). -/
  | setjmpLongjmp
  deriving DecidableEq, Repr

/-- Exhaustive enumeration of all six opaque boundary forms. -/
def allOpaqueBoundaries : List OpaqueBoundaryKind := [
  .inlineAsm,
  .asmGoto,
  .seh,
  .computedGoto,
  .labelAddress,
  .setjmpLongjmp
]

/-- Every `OpaqueBoundaryKind` appears in `allOpaqueBoundaries`. -/
theorem all_opaque_boundaries_complete (b : OpaqueBoundaryKind) :
    b ∈ allOpaqueBoundaries := by
  cases b <;> simp [allOpaqueBoundaries]

/-- Named refusal identifier carried by each opaque boundary. -/
def OpaqueBoundaryKind.refusalName : OpaqueBoundaryKind → String
  | .inlineAsm => "inline-assembly-opaque-boundary"
  | .asmGoto => "asm-goto-opaque-boundary"
  | .seh => "structured-exceptions-opaque-boundary"
  | .computedGoto => "computed-goto-opaque-boundary"
  | .labelAddress => "label-address-opaque-boundary"
  | .setjmpLongjmp => "setjmp-longjmp-opaque-boundary"

/-- Every opaque boundary carries a non-empty refusal name. -/
theorem all_opaque_boundaries_named (b : OpaqueBoundaryKind) :
    b.refusalName ≠ "" := by
  cases b <;> decide

/-! ## Control-flow forms and admission boundary -/

/-- A control-flow or boundary form classified by the gateway. -/
inductive ControlForm where
  /-- One of the six opaque boundary forms. -/
  | opaqueBoundary (kind : OpaqueBoundaryKind)
  /-- Ordinary `goto label;` to a statically named label. -/
  | namedGoto (label : String)
  /-- Named label definition `label:`. -/
  | namedLabel (label : String)
  deriving DecidableEq, Repr

/-- Gateway disposition for a `ControlForm`. -/
inductive FormDisposition where
  /-- Admitted into the custody CFG. -/
  | admitted
  /-- Refused fail-closed with the named opaque boundary. -/
  | refused (kind : OpaqueBoundaryKind)
  deriving DecidableEq, Repr

/-- Classification of `ControlForm` under gateway rule 11o. -/
def decideControlForm : ControlForm → FormDisposition
  | .opaqueBoundary kind => .refused kind
  | .namedGoto _ => .admitted
  | .namedLabel _ => .admitted

/-- Every opaque boundary form is refused by name. -/
theorem decide_opaque_always_refuses (b : OpaqueBoundaryKind) :
    decideControlForm (.opaqueBoundary b) = .refused b := rfl

/-- Ordinary `goto` to a named label is admitted. -/
theorem named_goto_is_admitted (label : String) :
    decideControlForm (.namedGoto label) = .admitted := rfl

/-- Named label definitions are admitted. -/
theorem named_label_is_admitted (label : String) :
    decideControlForm (.namedLabel label) = .admitted := rfl

/-- Every element of `allOpaqueBoundaries` refuses fail-closed. -/
theorem all_six_boundaries_refuse :
    allOpaqueBoundaries.all (fun b => decideControlForm (.opaqueBoundary b) == .refused b) = true := by
  decide

/-! ## Structured statements, branches, and custody evaluation -/

/-- Analysis verdict for a function body. -/
inductive Verdict where
  /-- All obligations discharged with no opaque boundary or refusal. -/
  | safe
  /-- Live tracked resource left at exit without refusal. -/
  | leak
  /-- Fail-closed refusal (`Unknown`): never `Safe`. -/
  | unknown
  deriving DecidableEq, Repr

/-- Abstract custody state of a function frame. -/
structure FrameState where
  live : List Nat
  refused : Bool
  deriving DecidableEq, Repr

/-- Initial empty frame state at function entry. -/
def initFrame : FrameState :=
  { live := [], refused := false }

/-- Structured statement model covering allocations, releases, ordinary named
`goto`/labels, dead/conditional branches, sequencing, and opaque boundaries. -/
inductive Stmt where
  | nop
  | acquire (id : Nat)
  | release (id : Nat)
  | namedGoto (label : String)
  | namedLabel (label : String)
  | opaqueBoundary (kind : OpaqueBoundaryKind)
  | seq (first second : Stmt)
  /-- `branch deadThen thenArm elseArm`: models both conditional branches
  (`deadThen = false`, `if (c)`) and syntactically dead branches
  (`deadThen = true`, `if (0)`). -/
  | branch (deadThen : Bool) (thenArm elseArm : Stmt)
  deriving DecidableEq, Repr

/-- Whether any sub-statement of `s` contains an opaque boundary. -/
def hasOpaque : Stmt → Bool
  | .nop => false
  | .acquire _ => false
  | .release _ => false
  | .namedGoto _ => false
  | .namedLabel _ => false
  | .opaqueBoundary _ => true
  | .seq first second => hasOpaque first || hasOpaque second
  | .branch _ thenArm elseArm => hasOpaque thenArm || hasOpaque elseArm

/-- Join two branch arm states: refusal is fail-closed across both arms even
when `deadThen = true` (mirroring route G's CFG check that rejects any
`LegacyInstruction::Unknown` node in the function). Live obligations from a
live arm are preserved; a dead `then` arm does not contribute live obligations
to the join, only its fail-closed refusal flag. -/
def joinBranch (deadThen : Bool) (thenState elseState : FrameState) : FrameState :=
  { live := if deadThen then elseState.live else thenState.live ++ elseState.live,
    refused := thenState.refused || elseState.refused }

/-- Abstract custody transfer over `Stmt`. -/
def eval (f : FrameState) : Stmt → FrameState
  | .nop => f
  | .acquire id => { f with live := id :: f.live }
  | .release id =>
      if id ∈ f.live then
        { f with live := f.live.filter (· ≠ id) }
      else
        { f with refused := true }
  | .namedGoto _ => f
  | .namedLabel _ => f
  | .opaqueBoundary _ => { f with refused := true }
  | .seq first second => eval (eval f first) second
  | .branch deadThen thenArm elseArm =>
      joinBranch deadThen (eval f thenArm) (eval f elseArm)

/-- Final verdict of a frame state. -/
def verdict (f : FrameState) : Verdict :=
  if f.refused then .unknown
  else if f.live = [] then .safe
  else .leak

/-! ## Fail-closed soundness theorems -/

/-- Once `refused` is set, no subsequent statement or control flow can clear
it. -/
theorem refused_is_sticky (f : FrameState) (s : Stmt) (h : f.refused = true) :
    (eval f s).refused = true := by
  induction s generalizing f with
  | nop => simpa [eval] using h
  | acquire id => simpa [eval] using h
  | release id =>
      by_cases hm : id ∈ f.live <;> simp [eval, hm, h]
  | namedGoto label => simpa [eval] using h
  | namedLabel label => simpa [eval] using h
  | opaqueBoundary kind => simp [eval]
  | seq first second ih1 ih2 =>
      exact ih2 (eval f first) (ih1 f h)
  | branch deadThen thenArm elseArm ih1 ih2 =>
      simp [eval, joinBranch, ih1 f h, ih2 f h]

/-- Any statement containing an opaque boundary sets `refused = true`
regardless of the incoming frame state or surrounding control flow. -/
theorem hasOpaque_forces_refused (f : FrameState) (s : Stmt) (ho : hasOpaque s = true) :
    (eval f s).refused = true := by
  induction s generalizing f with
  | nop => simp [hasOpaque] at ho
  | acquire _ => simp [hasOpaque] at ho
  | release _ => simp [hasOpaque] at ho
  | namedGoto _ => simp [hasOpaque] at ho
  | namedLabel _ => simp [hasOpaque] at ho
  | opaqueBoundary _ => simp [eval]
  | seq first second ih1 ih2 =>
      simp only [hasOpaque, Bool.or_eq_true] at ho
      cases ho with
      | inl h1 =>
          exact refused_is_sticky (eval f first) second (ih1 f h1)
      | inr h2 =>
          exact ih2 (eval f first) h2
  | branch deadThen thenArm elseArm ih1 ih2 =>
      simp only [hasOpaque, Bool.or_eq_true] at ho
      cases ho with
      | inl h1 =>
          simp [eval, joinBranch, ih1 f h1]
      | inr h2 =>
          simp [eval, joinBranch, ih2 f h2]

/-- Any statement containing an opaque boundary refuses fail-closed
(`unknown`). -/
theorem hasOpaque_refuses_fail_closed (f : FrameState) (s : Stmt) (ho : hasOpaque s = true) :
    verdict (eval f s) = .unknown := by
  simp [verdict, hasOpaque_forces_refused f s ho]

/-- Any statement containing an opaque boundary can never certify `safe`. -/
theorem hasOpaque_never_safe (f : FrameState) (s : Stmt) (ho : hasOpaque s = true) :
    verdict (eval f s) ≠ .safe := by
  rw [hasOpaque_refuses_fail_closed f s ho]
  decide

/-- An opaque boundary inside a dead branch (`if (0)`) still refuses
fail-closed and never certifies `safe`, even beside clean allocations. -/
theorem opaque_in_dead_branch_never_safe (b : OpaqueBoundaryKind) (id : Nat) :
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.branch true (.opaqueBoundary b) .nop) (.release id)))) = .unknown ∧
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.branch true (.opaqueBoundary b) .nop) (.release id)))) ≠ .safe := by
  have ho : hasOpaque (.seq (.acquire id)
      (.seq (.branch true (.opaqueBoundary b) .nop) (.release id))) = true := by
    simp [hasOpaque]
  exact ⟨hasOpaque_refuses_fail_closed initFrame _ ho, hasOpaque_never_safe initFrame _ ho⟩

/-- An opaque boundary inside a conditional branch (`if (c)`) refuses
fail-closed and never certifies `safe`. -/
theorem opaque_in_conditional_branch_never_safe (b : OpaqueBoundaryKind) (id : Nat) :
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.branch false (.opaqueBoundary b) .nop) (.release id)))) = .unknown ∧
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.branch false (.opaqueBoundary b) .nop) (.release id)))) ≠ .safe := by
  have ho : hasOpaque (.seq (.acquire id)
      (.seq (.branch false (.opaqueBoundary b) .nop) (.release id))) = true := by
    simp [hasOpaque]
  exact ⟨hasOpaque_refuses_fail_closed initFrame _ ho, hasOpaque_never_safe initFrame _ ho⟩

/-- An opaque boundary placed beside a clean acquire/release pair refuses
fail-closed and never certifies `safe`. -/
theorem opaque_beside_clean_allocation_never_safe (b : OpaqueBoundaryKind) (id : Nat) :
    verdict (eval initFrame
      (.seq (.acquire id) (.seq (.opaqueBoundary b) (.release id)))) = .unknown ∧
    verdict (eval initFrame
      (.seq (.acquire id) (.seq (.opaqueBoundary b) (.release id)))) ≠ .safe := by
  have ho : hasOpaque (.seq (.acquire id) (.seq (.opaqueBoundary b) (.release id))) = true := by
    simp [hasOpaque]
  exact ⟨hasOpaque_refuses_fail_closed initFrame _ ho, hasOpaque_never_safe initFrame _ ho⟩

/-! ## Per-boundary refusal corollaries -/

theorem inlineAsm_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .inlineAsm) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .inlineAsm id).1

theorem asmGoto_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .asmGoto) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .asmGoto id).1

theorem seh_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .seh) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .seh id).1

theorem computedGoto_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .computedGoto) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .computedGoto id).1

theorem labelAddress_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .labelAddress) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .labelAddress id).1

theorem setjmpLongjmp_refuses (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.seq (.opaqueBoundary .setjmpLongjmp) (.release id)))) =
      .unknown :=
  (opaque_beside_clean_allocation_never_safe .setjmpLongjmp id).1

/-! ## Positive controls: ordinary `goto` to a named label remains admissible -/

/-- Acquiring an allocation and jumping via an ordinary named `goto cleanup;`
to release it certifies `safe`. -/
theorem named_goto_cleanup_is_safe (id : Nat) :
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.namedGoto "cleanup")
          (.seq (.namedLabel "cleanup") (.release id))))) = .safe := by
  simp [eval, initFrame, verdict]

/-- Conditional `if (c) goto cleanup;` releasing an owned allocation at the
named label certifies `safe`. -/
theorem conditional_named_goto_cleanup_is_safe (id : Nat) :
    verdict (eval initFrame
      (.seq (.acquire id)
        (.seq (.branch false (.namedGoto "cleanup") .nop)
          (.seq (.namedLabel "cleanup") (.release id))))) = .safe := by
  simp [eval, joinBranch, initFrame, verdict]

/-- Clean acquire and release without opaque boundaries certifies `safe`. -/
theorem clean_acquire_release_is_safe (id : Nat) :
    verdict (eval initFrame (.seq (.acquire id) (.release id))) = .safe := by
  simp [eval, initFrame, verdict]

end QCore.OpaqueBoundaries
