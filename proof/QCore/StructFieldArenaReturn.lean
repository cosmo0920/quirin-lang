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
# Struct-field arena-conditional return custody (Card U11, contract specification §C04.24.2)

Formalizes `resource_return_arena_or_owned(builder.arena, nullable|nonnull)` over
the abstract base-pointer nullness domain `BasePtrState` and struct-field nullness
domain `FieldArenaState`, matching `crates/qcore-contract/src/struct_field_arena.rs`
(`BasePtrState`, `FieldArenaState`, `StructFieldArenaDecision`, `Verdict`,
`resolve_struct_field_arena`, `decide_destroy_action`, `decide_drop_without_destroy`).
The shared decision vectors are single-sourced in
`crates/qcore-c-gateway/tests/vectors/struct_field_arena.vectors.json` and
checked by `QCore.Vectors.StructFieldArenaReturnVectors`.

## Semantics

Constructors such as Fluent Bit OpenTelemetry's `json_cfl_kvlist_create`,
`otel_cfl_kvlist_create`, `otel_cfl_kvlist_create_compact`, and sibling
`json_cfl_*` / `otel_cfl_*` functions take a builder pointer
(`struct json_cfl_builder *builder` / `struct otel_cfl_builder *builder`) and
dispatch allocation on the struct field `builder->arena != NULL`:

* `builder` proved non-null + `builder->arena` proved `NULL`:
  allocates on the heap (`StructFieldArenaDecision.returnOwned nullable`).
  The caller owns the returned handle and must destroy it before exit;
  dropping without destroy is a leak (`Verdict.unsafe_`), double-destroy
  or use-after-destroy is `Verdict.unsafe_`, and destroying before exit is
  `Verdict.safe`.
* `builder` proved non-null + `builder->arena` proved non-null:
  carves memory from the live arena at `(builder, arena)`
  (`StructFieldArenaDecision.returnArenaBorrowed base field nullable`).
  Destroying the returned handle is `Verdict.unsafe_` (`ViolationKind.invalidRelease`),
  dropping without destroy is `Verdict.safe`, and using the handle after
  arena invalidation is `Verdict.unsafe_`.
* `builder` proved non-null + `builder->arena` unknown or mutated across an
  intervening call:
  refuses fail-closed (`StructFieldArenaDecision.refuseUnknown`, `Verdict.unknown`).
* `builder` proved `NULL` or unknown:
  refuses fail-closed (`StructFieldArenaDecision.refuseUnknown`, `Verdict.unknown`).
-/

namespace QCore.StructFieldArenaReturn

abbrev ParamId := Nat
abbrev FieldId := Nat
abbrev HandleId := Nat
abbrev ArenaSlot := ParamId × FieldId

/-- Abstract nullness of the base struct pointer parameter (`builder`). -/
inductive BasePtrState where
  | nonnull
  | null
  | unknown
  deriving DecidableEq, Repr

/-- Abstract nullness / freshness state of the struct field (`builder->arena`). -/
inductive FieldArenaState where
  | provedNull
  | provedNonNull
  | mutatedAcrossCall
  | unknown
  deriving DecidableEq, Repr

/-- Resolved return custody for `resource_return_arena_or_owned(base.field, nullable|nonnull)`. -/
inductive StructFieldArenaDecision where
  | returnOwned (nullable : Bool)
  | returnArenaBorrowed (base : ParamId) (field : FieldId) (nullable : Bool)
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Fail-closed decision table matching `struct_field_arena::resolve_struct_field_arena`. -/
def resolveStructFieldArena
    (base : ParamId)
    (field : FieldId)
    (baseState : BasePtrState)
    (fieldState : FieldArenaState)
    (nullable : Bool) : StructFieldArenaDecision :=
  match baseState, fieldState with
  | .nonnull, .provedNull => .returnOwned nullable
  | .nonnull, .provedNonNull => .returnArenaBorrowed base field nullable
  | .nonnull, .mutatedAcrossCall => .refuseUnknown
  | .nonnull, .unknown => .refuseUnknown
  | .null, _ => .refuseUnknown
  | .unknown, _ => .refuseUnknown

/-- Single-action verdict for destroying the handle produced by a decision. -/
def decideDestroyAction : StructFieldArenaDecision → Verdict
  | .returnOwned _ => .safe
  | .returnArenaBorrowed _ _ _ => .unsafe_
  | .refuseUnknown => .unknown

/-- Single-action verdict for dropping the handle without destroying it. -/
def decideDropWithoutDestroy : StructFieldArenaDecision → Verdict
  | .returnOwned _ => .unsafe_
  | .returnArenaBorrowed _ _ _ => .safe
  | .refuseUnknown => .unknown

/-- Custody kind of a tracked handle in the operational model. -/
inductive HandleKind where
  | owned
  | arenaBorrowed (base : ParamId) (field : FieldId)
  deriving DecidableEq, Repr

/-- Lifecycle status of a tracked handle. -/
inductive HandleStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- Recorded safety violation class. -/
inductive ViolationKind where
  | none
  | invalidRelease
  | useAfterRelease
  | useAfterArenaInvalidation
  | deadArenaBorrow
  deriving DecidableEq, Repr

/-- One tracked handle entry in the abstract resource state. -/
structure HandleEntry where
  id : HandleId
  kind : HandleKind
  nullable : Bool
  status : HandleStatus
  deriving DecidableEq, Repr

/-- Abstract checker state over field-backed arenas, handles, refusal, and violations. -/
structure State where
  nextId : HandleId
  liveFieldArenas : List ArenaSlot
  handles : List HandleEntry
  refused : Bool
  violated : Bool
  violation : ViolationKind
  deriving DecidableEq, Repr

/-- Trace events for struct-field arena-conditional constructors and handle lifecycles. -/
inductive Event where
  | activateFieldArena (base : ParamId) (field : FieldId)
  | callStructFieldArenaOrOwned
      (base : ParamId)
      (field : FieldId)
      (baseState : BasePtrState)
      (fieldState : FieldArenaState)
      (nullable : Bool)
  | useHandle (h : HandleId)
  | destroyHandle (h : HandleId)
  | invalidateFieldArena (base : ParamId) (field : FieldId)
  deriving DecidableEq, Repr

def emptyState : State :=
  { nextId := 0
  , liveFieldArenas := []
  , handles := []
  , refused := false
  , violated := false
  , violation := .none }

def isLiveFieldArena (s : State) (base : ParamId) (field : FieldId) : Bool :=
  s.liveFieldArenas.contains (base, field)

def findHandle (hs : List HandleEntry) (h : HandleId) : Option HandleEntry :=
  hs.find? (fun e => e.id == h)

def releaseHandleList (hs : List HandleEntry) (h : HandleId) : List HandleEntry :=
  hs.map (fun e => if e.id == h then { e with status := .released } else e)

def hasLiveOwned (s : State) : Bool :=
  s.handles.any (fun e => e.kind == .owned && e.status == .live)

/-- Small-step transition for struct-field arena-conditional return and handle operations. -/
def step (s : State) : Event → State
  | .activateFieldArena base field =>
      { s with liveFieldArenas := (base, field) :: s.liveFieldArenas }
  | .callStructFieldArenaOrOwned base field baseState fieldState nullable =>
      match resolveStructFieldArena base field baseState fieldState nullable with
      | .returnOwned n =>
          { s with
            nextId := s.nextId + 1
            handles :=
              { id := s.nextId, kind := .owned, nullable := n, status := .live } :: s.handles }
      | .returnArenaBorrowed b f n =>
          if isLiveFieldArena s b f then
            { s with
              nextId := s.nextId + 1
              handles :=
                { id := s.nextId
                , kind := .arenaBorrowed b f
                , nullable := n
                , status := .live } :: s.handles }
          else
            { s with violated := true, violation := .deadArenaBorrow }
      | .refuseUnknown =>
          { s with refused := true }
  | .useHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } => s
      | some { kind := .arenaBorrowed b f, status := .live, .. } =>
          if isLiveFieldArena s b f then
            s
          else
            { s with violated := true, violation := .useAfterArenaInvalidation }
      | _ =>
          { s with violated := true, violation := .useAfterRelease }
  | .destroyHandle h =>
      match findHandle s.handles h with
      | some { kind := .owned, status := .live, .. } =>
          { s with handles := releaseHandleList s.handles h }
      | some { kind := .arenaBorrowed _ _, .. } =>
          { s with violated := true, violation := .invalidRelease }
      | _ =>
          { s with violated := true, violation := .useAfterRelease }
  | .invalidateFieldArena base field =>
      { s with liveFieldArenas := s.liveFieldArenas.filter (fun x => x != (base, field)) }

/-- Multi-step execution over a finite sequence of events. -/
def run (s : State) (es : List Event) : State :=
  es.foldl step s

/-- Exit verdict following join order `safe < unknown < unsafe_`:
any violation is `unsafe_`, any fail-closed refusal is `unknown`,
any unreleased heap-owned handle is `unsafe_` (leak), otherwise `safe`. -/
def exitVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else if hasLiveOwned s then .unsafe_
  else .safe

/-! ## Decision-table soundness and exact characterizations -/

theorem resolve_nonnull_proved_null_returns_owned
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    resolveStructFieldArena base field .nonnull .provedNull nullable = .returnOwned nullable :=
  rfl

theorem resolve_nonnull_proved_nonnull_returns_arena_borrowed
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    resolveStructFieldArena base field .nonnull .provedNonNull nullable =
      .returnArenaBorrowed base field nullable :=
  rfl

theorem resolve_nonnull_mutated_refuses_fail_closed
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    resolveStructFieldArena base field .nonnull .mutatedAcrossCall nullable = .refuseUnknown :=
  rfl

theorem resolve_nonnull_unknown_field_refuses_fail_closed
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    resolveStructFieldArena base field .nonnull .unknown nullable = .refuseUnknown :=
  rfl

theorem resolve_null_base_refuses_fail_closed
    (base : ParamId) (field : FieldId) (fs : FieldArenaState) (nullable : Bool) :
    resolveStructFieldArena base field .null fs nullable = .refuseUnknown := by
  cases fs <;> rfl

theorem resolve_unknown_base_refuses_fail_closed
    (base : ParamId) (field : FieldId) (fs : FieldArenaState) (nullable : Bool) :
    resolveStructFieldArena base field .unknown fs nullable = .refuseUnknown := by
  cases fs <;> rfl

theorem resolve_return_owned_iff
    (base : ParamId) (field : FieldId)
    (bs : BasePtrState) (fs : FieldArenaState) (nullable n : Bool) :
    resolveStructFieldArena base field bs fs nullable = .returnOwned n ↔
      (bs = .nonnull ∧ fs = .provedNull ∧ nullable = n) := by
  cases bs <;> cases fs <;> simp [resolveStructFieldArena]

theorem resolve_return_arena_borrowed_iff
    (base base' : ParamId) (field field' : FieldId)
    (bs : BasePtrState) (fs : FieldArenaState) (nullable n : Bool) :
    resolveStructFieldArena base field bs fs nullable = .returnArenaBorrowed base' field' n ↔
      (bs = .nonnull ∧ fs = .provedNonNull ∧ base = base' ∧ field = field' ∧ nullable = n) := by
  cases bs <;> cases fs <;> simp [resolveStructFieldArena]

theorem resolve_refuse_unknown_iff
    (base : ParamId) (field : FieldId)
    (bs : BasePtrState) (fs : FieldArenaState) (nullable : Bool) :
    resolveStructFieldArena base field bs fs nullable = .refuseUnknown ↔
      (bs = .null ∨ bs = .unknown ∨ fs = .mutatedAcrossCall ∨ fs = .unknown) := by
  cases bs <;> cases fs <;> simp [resolveStructFieldArena]

theorem destroy_arena_borrowed_is_unsafe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    decideDestroyAction (.returnArenaBorrowed base field nullable) = .unsafe_ :=
  rfl

theorem drop_arena_borrowed_is_safe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    decideDropWithoutDestroy (.returnArenaBorrowed base field nullable) = .safe :=
  rfl

theorem destroy_owned_is_safe (nullable : Bool) :
    decideDestroyAction (.returnOwned nullable) = .safe :=
  rfl

theorem drop_owned_is_unsafe (nullable : Bool) :
    decideDropWithoutDestroy (.returnOwned nullable) = .unsafe_ :=
  rfl

theorem destroy_and_drop_unknown_are_unknown :
    decideDestroyAction .refuseUnknown = .unknown ∧
      decideDropWithoutDestroy .refuseUnknown = .unknown :=
  ⟨rfl, rfl⟩

/-! ## Monotonicity of fail-closed refusal and safety violation -/

theorem step_preserves_refused (s : State) (e : Event) (h : s.refused = true) :
    (step s e).refused = true := by
  cases e with
  | activateFieldArena base field => simpa [step] using h
  | callStructFieldArenaOrOwned base field bs fs nullable =>
      cases bs <;> cases fs
      · simpa [step, resolveStructFieldArena] using h
      · dsimp only [step, resolveStructFieldArena]
        split <;> exact h
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
      · rfl
  | useHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind _ status =>
              cases kind with
              | owned => cases status <;> exact h
              | arenaBorrowed b f =>
                  cases status with
                  | live =>
                      dsimp only []
                      split <;> exact h
                  | released => exact h
  | destroyHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => exact h
      | some entry =>
          cases entry with
          | mk _ kind _ status =>
              cases kind <;> cases status <;> exact h
  | invalidateFieldArena base field => simpa [step] using h

theorem run_preserves_refused (s : State) (es : List Event) (h : s.refused = true) :
    (run s es).refused = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_refused s e h)

theorem step_preserves_violated (s : State) (e : Event) (h : s.violated = true) :
    (step s e).violated = true := by
  cases e with
  | activateFieldArena base field => simpa [step] using h
  | callStructFieldArenaOrOwned base field bs fs nullable =>
      cases bs <;> cases fs
      · simpa [step, resolveStructFieldArena] using h
      · dsimp only [step, resolveStructFieldArena]
        split
        · exact h
        · rfl
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
      · simpa [step, resolveStructFieldArena] using h
  | useHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind _ status =>
              cases kind with
              | owned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | arenaBorrowed b f =>
                  cases status with
                  | live =>
                      dsimp only []
                      split
                      · exact h
                      · rfl
                  | released => rfl
  | destroyHandle id =>
      dsimp only [step]
      cases hfind : findHandle s.handles id with
      | none => rfl
      | some entry =>
          cases entry with
          | mk _ kind _ status =>
              cases kind with
              | owned =>
                  cases status with
                  | live => exact h
                  | released => rfl
              | arenaBorrowed _ _ => cases status <;> rfl
  | invalidateFieldArena base field => simpa [step] using h

theorem run_preserves_violated (s : State) (es : List Event) (h : s.violated = true) :
    (run s es).violated = true := by
  induction es generalizing s with
  | nil => exact h
  | cons e rest ih => exact ih (step s e) (step_preserves_violated s e h)

theorem refused_never_safe (s : State) (h : s.refused = true) :
    exitVerdict s ≠ .safe := by
  unfold exitVerdict
  cases s.violated <;> simp [h]

theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    exitVerdict s = .unsafe_ := by
  simp [exitVerdict, h]

/-! ## Owned branch (`builder != NULL ∧ builder->arena == NULL`): leak detection & lifecycle -/

theorem owned_branch_mints_live_owned
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool) :
    hasLiveOwned (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNull nullable)) =
      true := by
  simp [step, resolveStructFieldArena, hasLiveOwned]

theorem owned_branch_leak_never_safe
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNull nullable)) ≠
      .safe := by
  have hown := owned_branch_mints_live_owned s base field nullable
  unfold exitVerdict
  cases (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNull nullable)).violated <;>
    cases (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNull nullable)).refused <;>
    simp [hown]

theorem owned_branch_leak_from_empty_is_unsafe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [.callStructFieldArenaOrOwned base field .nonnull .provedNull nullable]) = .unsafe_ := by
  cases nullable <;> rfl

theorem owned_branch_destroy_before_exit_is_safe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [ .callStructFieldArenaOrOwned base field .nonnull .provedNull nullable
      , .useHandle 0
      , .destroyHandle 0 ]) = .safe := by
  cases nullable <;> rfl

theorem owned_branch_double_destroy_is_unsafe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [ .callStructFieldArenaOrOwned base field .nonnull .provedNull nullable
      , .destroyHandle 0
      , .destroyHandle 0 ]) = .unsafe_ := by
  cases nullable <;> rfl

theorem owned_branch_use_after_destroy_is_unsafe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [ .callStructFieldArenaOrOwned base field .nonnull .provedNull nullable
      , .destroyHandle 0
      , .useHandle 0 ]) = .unsafe_ := by
  cases nullable <;> rfl

/-! ## Arena-borrowed branch (`builder != NULL ∧ builder->arena != NULL`) -/

theorem arena_borrowed_mints_no_owned_obligation
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool)
    (hlive : isLiveFieldArena s base field = true) (hno : hasLiveOwned s = false) :
    hasLiveOwned (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable)) =
      false := by
  simp [step, resolveStructFieldArena, hlive, hasLiveOwned] at hno ⊢
  exact hno

theorem arena_borrowed_drop_without_destroy_is_safe
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [ .activateFieldArena base field
      , .callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable
      , .useHandle 0
      , .invalidateFieldArena base field ]) = .safe := by
  cases nullable <;> simp [run, emptyState, step, resolveStructFieldArena, isLiveFieldArena,
    findHandle, exitVerdict, hasLiveOwned]

theorem arena_borrowed_destroy_is_invalid_release
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool)
    (hlive : isLiveFieldArena s base field = true) :
    let s1 := step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable)
    let s2 := step s1 (.destroyHandle s.nextId)
    s2.violated = true ∧ s2.violation = .invalidRelease := by
  simp [step, resolveStructFieldArena, hlive, findHandle]

theorem arena_borrowed_destroy_stays_unsafe_under_continuation
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool)
    (hlive : isLiveFieldArena s base field = true) (es : List Event) :
    let s1 := step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable)
    let s2 := step s1 (.destroyHandle s.nextId)
    exitVerdict (run s2 es) = .unsafe_ := by
  have hviol := (arena_borrowed_destroy_is_invalid_release s base field nullable hlive).1
  exact violated_is_unsafe _ (run_preserves_violated _ es hviol)

theorem arena_borrowed_use_after_invalidation_is_unsafe
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool)
    (hlive : isLiveFieldArena s base field = true) (es : List Event) :
    let s1 := step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable)
    let s2 := step s1 (.invalidateFieldArena base field)
    let s3 := step s2 (.useHandle s.nextId)
    exitVerdict (run s3 es) = .unsafe_ := by
  have h1 : step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable) =
      { s with
        nextId := s.nextId + 1
        handles :=
          { id := s.nextId
          , kind := .arenaBorrowed base field
          , nullable := nullable
          , status := .live } :: s.handles } := by
    simp [step, resolveStructFieldArena, hlive]
  have hviol :
      (step (step (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable))
        (.invalidateFieldArena base field)) (.useHandle s.nextId)).violated = true := by
    rw [h1]
    simp [step, findHandle, isLiveFieldArena]
  exact violated_is_unsafe _ (run_preserves_violated _ es hviol)

theorem arena_borrowed_dead_arena_is_unsafe
    (s : State) (base : ParamId) (field : FieldId) (nullable : Bool)
    (hdead : isLiveFieldArena s base field = false) :
    exitVerdict (step s (.callStructFieldArenaOrOwned base field .nonnull .provedNonNull nullable)) =
      .unsafe_ := by
  simp [step, resolveStructFieldArena, hdead, exitVerdict]

/-! ## Fail-closed refusal (null/unknown builder, unknown/mutated field) -/

theorem fail_closed_sets_refused_and_preserves_owned
    (s : State) (base : ParamId) (field : FieldId)
    (bs : BasePtrState) (fs : FieldArenaState) (nullable : Bool)
    (href : resolveStructFieldArena base field bs fs nullable = .refuseUnknown) :
    (step s (.callStructFieldArenaOrOwned base field bs fs nullable)).refused = true ∧
      hasLiveOwned (step s (.callStructFieldArenaOrOwned base field bs fs nullable)) =
        hasLiveOwned s := by
  simp [step, href, hasLiveOwned]

theorem fail_closed_never_safe_under_continuation
    (s : State) (base : ParamId) (field : FieldId)
    (bs : BasePtrState) (fs : FieldArenaState) (nullable : Bool)
    (href : resolveStructFieldArena base field bs fs nullable = .refuseUnknown)
    (es : List Event) :
    exitVerdict (run (step s (.callStructFieldArenaOrOwned base field bs fs nullable)) es) ≠
      .safe := by
  have h1 : (step s (.callStructFieldArenaOrOwned base field bs fs nullable)).refused = true :=
    (fail_closed_sets_refused_and_preserves_owned s base field bs fs nullable href).1
  exact refused_never_safe _ (run_preserves_refused _ es h1)

theorem mutated_field_refuses_unknown_from_empty
    (base : ParamId) (field : FieldId) (nullable : Bool) :
    exitVerdict (run emptyState
      [.callStructFieldArenaOrOwned base field .nonnull .mutatedAcrossCall nullable]) =
      .unknown := by
  cases nullable <;> rfl

theorem null_or_unknown_base_refuses_unknown_from_empty
    (base : ParamId) (field : FieldId) (bs : BasePtrState) (fs : FieldArenaState) (nullable : Bool)
    (hbs : bs = .null ∨ bs = .unknown) :
    exitVerdict (run emptyState
      [.callStructFieldArenaOrOwned base field bs fs nullable]) = .unknown := by
  rcases hbs with rfl | rfl <;> cases fs <;> cases nullable <;> rfl

/-! ## Exhaustive state-space coverage & decision-vector agreement -/

/-- Complete enumeration of all 24 `(BasePtrState, FieldArenaState, Bool)` combinations. -/
def allStateInputs : List (BasePtrState × FieldArenaState × Bool) :=
  [ (.nonnull, .provedNull, true)
  , (.nonnull, .provedNull, false)
  , (.nonnull, .provedNonNull, true)
  , (.nonnull, .provedNonNull, false)
  , (.nonnull, .mutatedAcrossCall, true)
  , (.nonnull, .mutatedAcrossCall, false)
  , (.nonnull, .unknown, true)
  , (.nonnull, .unknown, false)
  , (.null, .provedNull, true)
  , (.null, .provedNull, false)
  , (.null, .provedNonNull, true)
  , (.null, .provedNonNull, false)
  , (.null, .mutatedAcrossCall, true)
  , (.null, .mutatedAcrossCall, false)
  , (.null, .unknown, true)
  , (.null, .unknown, false)
  , (.unknown, .provedNull, true)
  , (.unknown, .provedNull, false)
  , (.unknown, .provedNonNull, true)
  , (.unknown, .provedNonNull, false)
  , (.unknown, .mutatedAcrossCall, true)
  , (.unknown, .mutatedAcrossCall, false)
  , (.unknown, .unknown, true)
  , (.unknown, .unknown, false)
  ]

theorem all_state_inputs_complete (bs : BasePtrState) (fs : FieldArenaState) (n : Bool) :
    (bs, fs, n) ∈ allStateInputs := by
  cases bs <;> cases fs <;> cases n <;> decide

/-- Exhaustive 24-entry decision table over `allStateInputs` at `(base = 0, field = 0)`. -/
def exhaustiveDecisionTable :
    List ((BasePtrState × FieldArenaState × Bool) × StructFieldArenaDecision) :=
  [ ((.nonnull, .provedNull, true), .returnOwned true)
  , ((.nonnull, .provedNull, false), .returnOwned false)
  , ((.nonnull, .provedNonNull, true), .returnArenaBorrowed 0 0 true)
  , ((.nonnull, .provedNonNull, false), .returnArenaBorrowed 0 0 false)
  , ((.nonnull, .mutatedAcrossCall, true), .refuseUnknown)
  , ((.nonnull, .mutatedAcrossCall, false), .refuseUnknown)
  , ((.nonnull, .unknown, true), .refuseUnknown)
  , ((.nonnull, .unknown, false), .refuseUnknown)
  , ((.null, .provedNull, true), .refuseUnknown)
  , ((.null, .provedNull, false), .refuseUnknown)
  , ((.null, .provedNonNull, true), .refuseUnknown)
  , ((.null, .provedNonNull, false), .refuseUnknown)
  , ((.null, .mutatedAcrossCall, true), .refuseUnknown)
  , ((.null, .mutatedAcrossCall, false), .refuseUnknown)
  , ((.null, .unknown, true), .refuseUnknown)
  , ((.null, .unknown, false), .refuseUnknown)
  , ((.unknown, .provedNull, true), .refuseUnknown)
  , ((.unknown, .provedNull, false), .refuseUnknown)
  , ((.unknown, .provedNonNull, true), .refuseUnknown)
  , ((.unknown, .provedNonNull, false), .refuseUnknown)
  , ((.unknown, .mutatedAcrossCall, true), .refuseUnknown)
  , ((.unknown, .mutatedAcrossCall, false), .refuseUnknown)
  , ((.unknown, .unknown, true), .refuseUnknown)
  , ((.unknown, .unknown, false), .refuseUnknown)
  ]

theorem exhaustive_table_covers_all_state_inputs :
    exhaustiveDecisionTable.map Prod.fst = allStateInputs := by
  decide

theorem exhaustive_decision_table_holds :
    exhaustiveDecisionTable.all (fun ((bs, fs, n), expected) =>
      resolveStructFieldArena 0 0 bs fs n == expected) = true := by
  decide

end QCore.StructFieldArenaReturn
