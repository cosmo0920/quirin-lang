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
# Cleanup attribute scope-exit boundary (card CG21-CLEANUP-SCOPE-EXITS)

Formalizes the fail-closed soundness boundary for GNU
`__attribute__((cleanup(f)))` / `__attribute__((__cleanup__(f)))` under
gateway rule 11o (`CG21-CALL-EXITS-AND-BOUNDARIES`):

A local declaration carrying a `cleanup` attribute causes the compiler to
invoke `f(&v)` on **every** exit of `v`'s enclosing scope — normal fallthrough,
early `return`, `break` out of a loop, `goto` leaving the scope, nested block
exit, or `for`-loop initializer scope exit. Because those implicit scope-exit
calls and the address-of `&v` alias they pass are not modelled by the resource
projection, any function containing a `cleanup`-attributed local declaration
is **refused fail-closed** (`unknown`), never certified `safe`.

By contrast, an equivalent function without a `cleanup` attribute that
releases its owned allocation explicitly (or carries only non-cleanup
attributes such as `unused`) discharges its obligation and remains `safe`.
-/

namespace QCore.CleanupScopeExitsBoundary

/-! ## Scope exits and attribute spellings -/

/-- Every way control can leave the scope of a local variable in C11/GNU C. -/
inductive ScopeExitKind where
  /-- Normal fallthrough to the closing `}` of the enclosing block. -/
  | fallthrough
  /-- Early `return` from the function. -/
  | earlyReturn
  /-- `break` leaving an enclosing loop or `switch`. -/
  | loopBreak
  /-- `goto` jumping out of the variable's block. -/
  | gotoJump
  /-- Reaching the closing `}` of a nested `{ ... }` compound block. -/
  | nestedBlockExit
  /-- Leaving a `for` loop whose init-clause declared the variable. -/
  | forInitExit
  deriving DecidableEq, Repr

/-- Supported GNU attribute spellings for `cleanup`. -/
inductive AttrSpelling where
  /-- `__attribute__((cleanup(f)))`. -/
  | cleanup
  /-- `__attribute__((__cleanup__(f)))`. -/
  | dunderCleanup
  deriving DecidableEq, Repr

/-- Declaration attribute classification relevant to rule 11o. -/
inductive DeclAttr where
  /-- No attribute on the declaration. -/
  | none
  /-- A non-cleanup attribute (e.g. `unused`, `aligned`). -/
  | otherNonCleanup
  /-- A GNU `cleanup` attribute with either spelling. -/
  | cleanup (spelling : AttrSpelling)
  deriving DecidableEq, Repr

/-- Whether `attr` is a GNU `cleanup` attribute. -/
def DeclAttr.isCleanup : DeclAttr → Bool
  | .none => false
  | .otherNonCleanup => false
  | .cleanup _ => true

/-- Whether a `cleanup` attribute synthesizes an implicit `f(&v)` call on
scope exit `exitKind`. In GNU C, it runs on every scope exit. -/
def runsImplicitCleanup (attr : DeclAttr) (_exitKind : ScopeExitKind) : Bool :=
  attr.isCleanup

theorem cleanup_runs_on_every_scope_exit
    (sp : AttrSpelling) (exitKind : ScopeExitKind) :
    runsImplicitCleanup (.cleanup sp) exitKind = true := by
  cases exitKind <;> rfl

theorem non_cleanup_runs_no_implicit_call
    (attr : DeclAttr) (exitKind : ScopeExitKind) (h : attr.isCleanup = false) :
    runsImplicitCleanup attr exitKind = false := by
  simpa [runsImplicitCleanup] using h

/-! ## Statement boundary decision -/

/-- Gateway disposition for a declaration's attribute list under rule 11o. -/
inductive Disposition where
  /-- No `cleanup` boundary; normal statement classification proceeds. -/
  | admitted
  /-- Refused fail-closed with named `Boundary::CleanupAttribute` and
  unbounded writes. -/
  | refusedCleanupBoundary
  deriving DecidableEq, Repr

/-- Rule 11o boundary check (`call_exits::statement_boundary`). -/
def decideDeclAttr : DeclAttr → Disposition
  | .cleanup _ => .refusedCleanupBoundary
  | .none => .admitted
  | .otherNonCleanup => .admitted

theorem decide_cleanup_always_refuses (sp : AttrSpelling) :
    decideDeclAttr (.cleanup sp) = .refusedCleanupBoundary := rfl

theorem decide_admitted_iff_not_cleanup (attr : DeclAttr) :
    decideDeclAttr attr = .admitted ↔ attr.isCleanup = false := by
  cases attr <;> simp [decideDeclAttr, DeclAttr.isCleanup]

/-! ## Abstract custody transition system -/

/-- Four-value-compatible single-function verdict subset for this boundary. -/
inductive Verdict where
  /-- All obligations discharged with no refusal. -/
  | safe
  /-- Live tracked identity remained at exit with no refusal. -/
  | leak
  /-- Fail-closed refusal (`Unknown`): never `Safe`. -/
  | unknown
  deriving DecidableEq, Repr

/-- Abstract custody state of a function frame.
`live` lists the frame's currently owed allocation identities;
`refused` records whether a fail-closed boundary refusal was reached. -/
structure FrameState where
  live : List Nat
  refused : Bool
  deriving DecidableEq, Repr

/-- Initial empty frame state at function entry. -/
def initFrame : FrameState :=
  { live := [], refused := false }

/-- Abstract actions in a function body. -/
inductive Action where
  /-- Acquire a fresh tracked/owned allocation `id`. -/
  | acquire (id : Nat)
  /-- Explicitly release allocation `id` (e.g. `q_free(p)`). -/
  | releaseExplicit (id : Nat)
  /-- Local declaration carrying attribute `attr` (optionally initialized with
  a newly acquired tracked allocation `id`). -/
  | declareLocal (attr : DeclAttr) (initId : Option Nat)
  /-- Exit the local variable's scope via `kind`. -/
  | exitScope (kind : ScopeExitKind)
  deriving DecidableEq, Repr

/-- One-step abstract transfer for `Action`.
Rule 11o asks `decideDeclAttr` **first**: any `cleanup` attribute immediately
refuses fail-closed (`refused := true`) with unbounded writes, regardless of
whether the variable holds a tracked resource or a scalar. -/
def step (s : FrameState) (a : Action) : FrameState :=
  match a with
  | .acquire id =>
      { s with live := id :: s.live }
  | .releaseExplicit id =>
      { s with live := s.live.filter (· != id) }
  | .declareLocal attr initId =>
      match decideDeclAttr attr with
      | .refusedCleanupBoundary =>
          { s with refused := true }
      | .admitted =>
          match initId with
          | some id => { s with live := id :: s.live }
          | none => s
  | .exitScope _ =>
      s

/-- Execute a list of actions sequentially. -/
def run (s : FrameState) (actions : List Action) : FrameState :=
  actions.foldl step s

/-- Final verdict of a function frame at exit. -/
def verdictOf (s : FrameState) : Verdict :=
  if s.refused then .unknown
  else if s.live.isEmpty then .safe
  else .leak

/-! ## Core soundness invariants -/

/-- Once `refused = true`, no single step can clear it. -/
theorem step_refused_sticky (s : FrameState) (a : Action)
    (h : s.refused = true) : (step s a).refused = true := by
  cases a with
  | acquire _ => simpa [step] using h
  | releaseExplicit _ => simpa [step] using h
  | declareLocal attr initId =>
      cases attr with
      | none =>
          cases initId <;> simpa [step, decideDeclAttr] using h
      | otherNonCleanup =>
          cases initId <;> simpa [step, decideDeclAttr] using h
      | cleanup _ =>
          simp [step, decideDeclAttr]
  | exitScope _ => simpa [step] using h

/-- Once `refused = true`, no sequence of actions (including any scope exits
or explicit releases) can clear it. -/
theorem run_refused_sticky (s : FrameState) (actions : List Action)
    (h : s.refused = true) : (run s actions).refused = true := by
  induction actions generalizing s with
  | nil => exact h
  | cons a rest ih =>
      exact ih (step s a) (step_refused_sticky s a h)

theorem run_append (s : FrameState) (xs ys : List Action) :
    run s (xs ++ ys) = run (run s xs) ys := by
  simp [run, List.foldl_append]

/-- Any trace containing a `cleanup`-attributed local declaration refuses
fail-closed (`unknown`) across all subsequent actions and scope exits. -/
theorem cleanup_decl_refuses_fail_closed
    (pre post : List Action) (sp : AttrSpelling) (initId : Option Nat) :
    verdictOf (run initFrame (pre ++ [.declareLocal (.cleanup sp) initId] ++ post)) =
      .unknown := by
  have hRef :
      (run initFrame (pre ++ [.declareLocal (.cleanup sp) initId] ++ post)).refused = true := by
    rw [run_append, run_append]
    apply run_refused_sticky
    simp [run, step, decideDeclAttr]
  unfold verdictOf
  rw [hRef]
  rfl

/-- No trace containing a `cleanup`-attributed local declaration can ever
certify `safe`. -/
theorem cleanup_decl_never_safe
    (pre post : List Action) (sp : AttrSpelling) (initId : Option Nat) :
    verdictOf (run initFrame (pre ++ [.declareLocal (.cleanup sp) initId] ++ post)) ≠
      .safe := by
  rw [cleanup_decl_refuses_fail_closed]
  decide

/-! ## Per-scope-exit refusal theorems -/

/-- Normal fallthrough with `__attribute__((cleanup(f)))` refuses fail-closed. -/
theorem cleanup_fallthrough_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .fallthrough]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .fallthrough] sp (some id)

/-- Early `return` with `__attribute__((cleanup(f)))` refuses fail-closed. -/
theorem cleanup_early_return_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .earlyReturn]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .earlyReturn] sp (some id)

/-- `break` out of a loop with `__attribute__((cleanup(f)))` refuses fail-closed. -/
theorem cleanup_loop_break_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .loopBreak]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .loopBreak] sp (some id)

/-- `goto` leaving the scope of a `cleanup` variable refuses fail-closed. -/
theorem cleanup_goto_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .gotoJump]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .gotoJump] sp (some id)

/-- Exiting a nested block containing a `cleanup` variable refuses fail-closed. -/
theorem cleanup_nested_block_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .nestedBlockExit]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .nestedBlockExit] sp (some id)

/-- A `for`-loop init declaration carrying `cleanup` refuses fail-closed. -/
theorem cleanup_for_init_refuses (sp : AttrSpelling) (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) (some id), .exitScope .forInitExit]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope .forInitExit] sp (some id)

/-- Even a scalar variable carrying `cleanup` refuses fail-closed (the callback
receives `&x` and may perform arbitrary unmodelled effects at scope exit). -/
theorem cleanup_scalar_refuses (sp : AttrSpelling) (exitKind : ScopeExitKind) :
    verdictOf (run initFrame
      [.declareLocal (.cleanup sp) none, .exitScope exitKind]) = .unknown := by
  simpa using cleanup_decl_refuses_fail_closed [] [.exitScope exitKind] sp none

/-! ## Positive controls: explicit manual release without `cleanup` -/

/-- Explicit release on normal fallthrough without `cleanup` certifies `safe`. -/
theorem explicit_release_fallthrough_is_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .releaseExplicit id, .exitScope .fallthrough]) = .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-- Explicit release before early `return` without `cleanup` certifies `safe`. -/
theorem explicit_release_early_return_is_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .releaseExplicit id, .exitScope .earlyReturn]) = .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-- Explicit release before loop `break` without `cleanup` certifies `safe`. -/
theorem explicit_release_loop_break_is_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .releaseExplicit id, .exitScope .loopBreak]) = .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-- Explicit release on `goto` cleanup label without `cleanup` attribute certifies `safe`. -/
theorem explicit_release_goto_is_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .exitScope .gotoJump, .releaseExplicit id]) = .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-- Explicit release inside a nested block without `cleanup` certifies `safe`. -/
theorem explicit_release_nested_block_is_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .releaseExplicit id, .exitScope .nestedBlockExit]) = .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-- Non-cleanup attributes (such as `unused`) with explicit release remain `safe`. -/
theorem non_cleanup_attr_explicit_release_is_safe (id : Nat) (exitKind : ScopeExitKind) :
    verdictOf (run initFrame
      [.declareLocal .otherNonCleanup (some id), .releaseExplicit id, .exitScope exitKind]) =
      .safe := by
  simp [run, step, decideDeclAttr, initFrame, verdictOf]

/-! ## Why ignoring `cleanup` would be unsound -/

/-- Counterexample showing why a naive projection that ignored `cleanup` would
be unsound: if `p` is freed explicitly *and* also carries `cleanup(free_ref)`,
the compiler invokes `free_ref(&p)` again at scope exit (double release),
whereas ignoring the attribute would see `live = []` and certify `safe`. -/
theorem naive_ignoring_cleanup_would_certify_double_release_safe (id : Nat) :
    verdictOf (run initFrame
      [.declareLocal .none (some id), .releaseExplicit id, .exitScope .fallthrough]) = .safe ∧
    verdictOf (run initFrame
      [.declareLocal (.cleanup .cleanup) (some id), .releaseExplicit id, .exitScope .fallthrough]) =
      .unknown := by
  constructor
  · exact explicit_release_fallthrough_is_safe id
  · simpa using cleanup_decl_refuses_fail_closed
      [] [.releaseExplicit id, .exitScope .fallthrough] .cleanup (some id)

end QCore.CleanupScopeExitsBoundary
