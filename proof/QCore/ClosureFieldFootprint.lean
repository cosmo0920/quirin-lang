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

import QCore.BitfieldSourceConcurrency

/-!
# Closures on the field-footprint route (card `W48-QR-CLOSURE-ROUTES`)

Models lowering a closure at `spawn` on `source.bitfield-concurrency.v1`
(`crates/qcore-frontend/src/source_bitfield_concurrency.rs`,
`crates/qcore-verification/src/driver/source_routes.rs`):

```text
spawn SCOPE |write OBJECT.FIELD [as BINDER]| -> unit effects { mut } {
    write BINDER;
    return;
}
```

The parser lifts the closure into a hidden named worker `ENCLOSING#closureN`
whose single parameter is `BINDER` (with an inferred type, empty `type_source`
in Rust) and whose spawn carries the written `write OBJECT.FIELD` capture.
This module proves:

* **Twin-identity of derived footprints.** Lifting a valid field-writing
  closure produces the exact same `WorkerWrite` and derived `Footprint` as its
  hand-written named-worker twin, independent of worker name and `as BINDER`
  renaming (`lifted_closure_footprint_eq_named_twin`,
  `binder_renaming_preserves_footprint`).
* **Twin-identity of `DisjointFootprints` decisions.** For any pair of
  concurrently spawned workers (two closures, two named workers, or one of
  each), the route's `sourceDecision` on lifted closures is identical to its
  decision on the named-worker twin (`lifted_closure_pair_decision_eq_named_twin`),
  admitting disjoint addressable fields and distinct bit-field units
  (`closure_disjoint_fields_admitted`, `closure_distinct_units_admitted`) and
  refusing shared bit-field units identically (`closure_shared_unit_refused`).
* **Fail-closed refusal of unsupported closure shapes.** A closure whose
  capture mode is not `write`, whose arity is not 1, whose return type is not
  `unit`, whose effect row is not `{mut}`, whose body is not `write BINDER;
  return;` (including a nested `spawn`), or whose target field is undeclared is
  refused (`none`) before reaching the footprint checker
  (`non_write_capture_refused`, `non_unit_return_refused`,
  `wrong_effects_refused`, `nested_spawn_body_refused`, `unknown_field_refused`).

Premise (trust boundary 28): the Rust parser and `lower_source_bitfield_tasks`
implement this lifting and validation; agreement is exercised by
`compiler/tests/closure_field_footprint.rs`, not extracted from Lean.
-/

namespace QCore.ClosureFieldFootprint

open QCore.DisjointFootprint
open QCore.BitfieldSourceConcurrency

/-- Capture mode at a spawn site on the field-footprint route. -/
inductive CaptureMode where
  | write
  | other
  deriving DecidableEq, Repr

/-- Return type of a worker or closure header. -/
inductive ReturnTy where
  | unit
  | other
  deriving DecidableEq, Repr

/-- Effect row of a worker or closure header. -/
inductive EffectRow where
  | mutOnly
  | other
  deriving DecidableEq, Repr

/-- Body shape of a worker or closure. -/
inductive BodyShape where
  /-- Exactly `write PARAM; return;` where `PARAM` is the single parameter. -/
  | writeParam (param : String)
  /-- A body containing a nested `spawn`. -/
  | nestedSpawn
  /-- Any other body shape (missing write, extra statement, unlisted name). -/
  | other
  deriving DecidableEq, Repr

/-- One captured place `OBJECT.FIELD`. -/
structure FieldCapture where
  mode : CaptureMode
  object : String
  field : String
  deriving DecidableEq, Repr

/-- A closure written directly at `spawn`. -/
structure ClosureSpawn where
  spawn : Nat
  join : Nat
  captures : List FieldCapture
  binder : String
  ret : ReturnTy
  effects : EffectRow
  body : BodyShape
  deriving DecidableEq, Repr

/-- A hand-written named worker and its spawn site. -/
structure NamedWorkerSpawn where
  workerName : String
  spawn : Nat
  join : Nat
  captures : List FieldCapture
  param : String
  ret : ReturnTy
  effects : EffectRow
  body : BodyShape
  deriving DecidableEq, Repr

/-- Layout environment mapping `(object, field)` to its declared `SourceStorage`. -/
abbrev LayoutEnv := String → String → Option SourceStorage

/-- Lift a closure spawn into its hidden named worker (`ENCLOSING#closureN`). -/
def liftClosure (hiddenName : String) (c : ClosureSpawn) : NamedWorkerSpawn where
  workerName := hiddenName
  spawn := c.spawn
  join := c.join
  captures := c.captures
  param := c.binder
  ret := c.ret
  effects := c.effects
  body := c.body

/-- Validate one named-worker spawn (or lifted closure) and extract its
`WorkerWrite` against `env`. Returns `none` (fail-closed refusal) on any
unsupported shape or undeclared object/field. -/
def lowerSpawn (env : LayoutEnv) (w : NamedWorkerSpawn) : Option WorkerWrite :=
  match w.captures with
  | [cap] =>
    if cap.mode == .write && w.ret == .unit && w.effects == .mutOnly &&
        w.body == .writeParam w.param then
      match env cap.object cap.field with
      | some storage => some ⟨w.spawn, w.join, storage⟩
      | none => none
    else
      none
  | _ => none

/-- Lower a closure spawn by lifting it to its hidden worker and running the
same `lowerSpawn` validation. -/
def lowerClosure (env : LayoutEnv) (hiddenName : String) (c : ClosureSpawn) : Option WorkerWrite :=
  lowerSpawn env (liftClosure hiddenName c)

/-- Route decision for a pair of spawns (named or lifted): fail-closed `none`
if either spawn fails validation or the pair is not simultaneous; otherwise the
`DisjointFootprints` decision on their derived footprints. -/
def routeDecision (env : LayoutEnv) (left right : NamedWorkerSpawn) : Option Decision :=
  match lowerSpawn env left, lowerSpawn env right with
  | some lw, some rw => sourceDecision lw rw
  | _, _ => none

/-- Route decision for a pair of closure spawns. -/
def closurePairDecision (env : LayoutEnv) (h1 h2 : String)
    (c1 c2 : ClosureSpawn) : Option Decision :=
  routeDecision env (liftClosure h1 c1) (liftClosure h2 c2)

/-- Hand-written named twin of a closure spawn: same spawn/join window,
captures, return type, effect row, and matching `write PARAM; return;` body
with parameter name `twinParam`. -/
def namedTwin (workerName twinParam : String) (c : ClosureSpawn) : NamedWorkerSpawn where
  workerName := workerName
  spawn := c.spawn
  join := c.join
  captures := c.captures
  param := twinParam
  ret := c.ret
  effects := c.effects
  body := match c.body with
    | .writeParam p => if p = c.binder then .writeParam twinParam else .other
    | b => b

/-! ## Twin-identity theorems -/

/-- `lowerSpawn` does not depend on the worker's name. -/
theorem lowerSpawn_workerName_irrelevant (env : LayoutEnv) (w : NamedWorkerSpawn)
    (name' : String) :
    lowerSpawn env { w with workerName := name' } = lowerSpawn env w := by
  rfl

/-- Renaming a closure's capture binder (`as BINDER`) and its matching body
reference leaves the lowered `WorkerWrite` unchanged. -/
theorem binder_renaming_preserves_lowered (env : LayoutEnv) (h1 h2 b1 b2 : String)
    (spawn join : Nat) (caps : List FieldCapture) (ret : ReturnTy) (eff : EffectRow) :
    lowerClosure env h1 ⟨spawn, join, caps, b1, ret, eff, .writeParam b1⟩ =
      lowerClosure env h2 ⟨spawn, join, caps, b2, ret, eff, .writeParam b2⟩ := by
  cases caps with
  | nil => rfl
  | cons cap rest =>
    cases rest with
    | nil => simp [lowerClosure, lowerSpawn, liftClosure]
    | cons _ _ => rfl

/-- **Twin-identity of lowered `WorkerWrite`.** Lifting a closure produces the
exact same `Option WorkerWrite` as its hand-written named-worker twin, for any
hidden name, twin worker name, and twin parameter name. -/
theorem lifted_closure_write_eq_named_twin (env : LayoutEnv)
    (hiddenName workerName twinParam : String) (c : ClosureSpawn) :
    lowerClosure env hiddenName c = lowerSpawn env (namedTwin workerName twinParam c) := by
  cases hcaps : c.captures with
  | nil => simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps]
  | cons cap rest =>
    cases rest with
    | cons _ _ => simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps]
    | nil =>
      cases hbody : c.body with
      | writeParam p =>
        by_cases hp : p = c.binder
        · subst hp
          simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps, hbody]
        · simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps, hbody, hp]
      | nestedSpawn =>
        simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps, hbody]
      | other =>
        simp [lowerClosure, lowerSpawn, liftClosure, namedTwin, hcaps, hbody]

/-- **Twin-identity of derived `Footprint`.** Whenever a closure lowers to a
footprint, its hand-written named twin lowers to the identical `Footprint`. -/
theorem lifted_closure_footprint_eq_named_twin (env : LayoutEnv)
    (hiddenName workerName twinParam : String) (c : ClosureSpawn) :
    (lowerClosure env hiddenName c).map (fun w => derive w.storage) =
      (lowerSpawn env (namedTwin workerName twinParam c)).map (fun w => derive w.storage) := by
  rw [lifted_closure_write_eq_named_twin]

/-- **Twin-identity of `DisjointFootprints` decision.** Two closures on
`source.bitfield-concurrency.v1` receive the exact same `Option Decision` as
their hand-written named-worker twins. -/
theorem lifted_closure_pair_decision_eq_named_twin (env : LayoutEnv)
    (h1 h2 w1 w2 p1 p2 : String) (c1 c2 : ClosureSpawn) :
    closurePairDecision env h1 h2 c1 c2 =
      routeDecision env (namedTwin w1 p1 c1) (namedTwin w2 p2 c2) := by
  unfold closurePairDecision routeDecision
  have e1 := lifted_closure_write_eq_named_twin env h1 w1 p1 c1
  have e2 := lifted_closure_write_eq_named_twin env h2 w2 p2 c2
  unfold lowerClosure at e1 e2
  rw [e1, e2]

/-- Disjoint addressable fields written by two closures are admitted
identically to the named-worker twin. -/
theorem closure_disjoint_fields_admitted (env : LayoutEnv)
    (obj f1 f2 b1 b2 : String) (leftSize gap rightSize : Nat)
    (hf1 : env obj f1 = some (.field 0 leftSize))
    (hf2 : env obj f2 = some (.field (leftSize + gap) rightSize)) :
    closurePairDecision env "main#closure1" "main#closure2"
      ⟨0, 3, [⟨.write, obj, f1⟩], b1, .unit, .mutOnly, .writeParam b1⟩
      ⟨1, 2, [⟨.write, obj, f2⟩], b2, .unit, .mutOnly, .writeParam b2⟩ =
      some .disjoint := by
  simp [closurePairDecision, routeDecision, lowerSpawn, liftClosure, hf1, hf2,
    ordinary_disjoint_fields_are_admitted]

/-- Distinct bit-field units with disjoint byte ranges written by two closures
are admitted identically to the named-worker twin. -/
theorem closure_distinct_units_admitted (env : LayoutEnv)
    (obj f1 f2 b1 b2 : String) (u1 u2 leftSize gap rightSize : Nat)
    (hdiff : u1 ≠ u2)
    (hf1 : env obj f1 = some (.bits u1 0 1 0 leftSize))
    (hf2 : env obj f2 = some (.bits u2 0 1 (leftSize + gap) rightSize)) :
    closurePairDecision env "main#closure1" "main#closure2"
      ⟨0, 3, [⟨.write, obj, f1⟩], b1, .unit, .mutOnly, .writeParam b1⟩
      ⟨1, 2, [⟨.write, obj, f2⟩], b2, .unit, .mutOnly, .writeParam b2⟩ =
      some .disjoint := by
  simp [closurePairDecision, routeDecision, lowerSpawn, liftClosure, hf1, hf2,
    distinct_units_with_disjoint_bytes_are_admitted u1 u2 leftSize gap rightSize hdiff]

/-- Adjacent bit-fields in one storage unit written by two closures are refused
with `.sharedBitfieldUnit`, identically to the named-worker twin. -/
theorem closure_shared_unit_refused (env : LayoutEnv)
    (obj f1 f2 b1 b2 : String)
    (unit lb lw rb rw lby ls rby rs : Nat)
    (hf1 : env obj f1 = some (.bits unit lb lw lby ls))
    (hf2 : env obj f2 = some (.bits unit rb rw rby rs)) :
    closurePairDecision env "main#closure1" "main#closure2"
      ⟨0, 3, [⟨.write, obj, f1⟩], b1, .unit, .mutOnly, .writeParam b1⟩
      ⟨1, 2, [⟨.write, obj, f2⟩], b2, .unit, .mutOnly, .writeParam b2⟩ =
      some (.refused .sharedBitfieldUnit) := by
  simp [closurePairDecision, routeDecision, lowerSpawn, liftClosure, hf1, hf2,
    simultaneous_writes_to_one_unit_are_refused]

/-! ## Fail-closed refusal of unsupported closure shapes -/

/-- A non-`write` capture (e.g. `copy`) is refused fail-closed. -/
theorem non_write_capture_refused (env : LayoutEnv) (h obj f b : String)
    (spawn join : Nat) (ret : ReturnTy) (eff : EffectRow) (body : BodyShape) :
    lowerClosure env h ⟨spawn, join, [⟨.other, obj, f⟩], b, ret, eff, body⟩ = none := by
  simp [lowerClosure, lowerSpawn, liftClosure]

/-- A closure with a non-`unit` return type is refused fail-closed. -/
theorem non_unit_return_refused (env : LayoutEnv) (h b : String)
    (spawn join : Nat) (caps : List FieldCapture) (eff : EffectRow) (body : BodyShape) :
    lowerClosure env h ⟨spawn, join, caps, b, .other, eff, body⟩ = none := by
  cases caps with
  | nil => rfl
  | cons cap rest =>
    cases rest with
    | nil => simp [lowerClosure, lowerSpawn, liftClosure]
    | cons _ _ => rfl

/-- A closure whose effect row is not `effects { mut }` is refused fail-closed. -/
theorem wrong_effects_refused (env : LayoutEnv) (h b : String)
    (spawn join : Nat) (caps : List FieldCapture) (ret : ReturnTy) (body : BodyShape) :
    lowerClosure env h ⟨spawn, join, caps, b, ret, .other, body⟩ = none := by
  cases caps with
  | nil => rfl
  | cons cap rest =>
    cases rest with
    | nil => simp [lowerClosure, lowerSpawn, liftClosure]
    | cons _ _ => rfl

/-- A closure containing a nested `spawn` is refused fail-closed. -/
theorem nested_spawn_body_refused (env : LayoutEnv) (h b : String)
    (spawn join : Nat) (caps : List FieldCapture) (ret : ReturnTy) (eff : EffectRow) :
    lowerClosure env h ⟨spawn, join, caps, b, ret, eff, .nestedSpawn⟩ = none := by
  cases caps with
  | nil => rfl
  | cons cap rest =>
    cases rest with
    | nil => simp [lowerClosure, lowerSpawn, liftClosure]
    | cons _ _ => rfl

/-- A closure targeting an undeclared object or field is refused fail-closed. -/
theorem unknown_field_refused (env : LayoutEnv) (h obj f b : String)
    (spawn join : Nat) (ret : ReturnTy) (eff : EffectRow) (body : BodyShape)
    (hmissing : env obj f = none) :
    lowerClosure env h ⟨spawn, join, [⟨.write, obj, f⟩], b, ret, eff, body⟩ = none := by
  simp [lowerClosure, lowerSpawn, liftClosure, hmissing]

end QCore.ClosureFieldFootprint
