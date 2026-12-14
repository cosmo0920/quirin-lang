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

import QCore.RetentionPath

/-!
# A file-scope object of static storage outlives every holder (card FQ-13)

Gateway rule 12t, amended in place by card FQ-13, which discharges the
follow-up RETENTION-FILE-SCOPE-OBJECT-ADDRESS; contract specification §C04.14.
The abstract rule beside `QCore.RetainedBy` and `QCore.RetentionPath` (the
retention table with path holders), implemented by
`crates/qcore-c-gateway/src/retained_by.rs` (`AddressDeclaration`,
`static_object_address`, `STATIC_OBJECT_DECISION_VECTORS`), the declaration
reader `retention_static_object.rs` and the route-G adapter
`legacy_retained_by.rs` (`static_object_spelling`).

A retained `&NAME` actual that the old reading left unread (`.other`) is now
classed by the declaration its name denotes in the calling function. Only an
unshadowed file-scope object of static storage duration is read as static
storage (`only_a_file_scope_static_object_is_read_static`); it outlives every
holder (`a_file_scope_static_object_outlives_every_holder`) and is never
recorded (`a_static_object_never_records`). A thread-local object, a local or
formal of the same name, a block-scope object, a non-object and an unresolved
reference are refused in every holder exactly as before
(`every_other_address_still_refuses`); every other actual is decided by
`QCore.RetentionPath.decide` unchanged
(`every_other_actual_is_decided_as_before`). The reading only removes
refusals (`the_reading_only_removes_refusals`), and on every path a static
retention is the identity on the records
(`a_static_retention_never_changes_a_replay`).

## What this is not

That the gateway's reading of a Clang declaration is faithful (a top-level
`VarDecl` with storage class none, `static` or `extern` and no `tls` has
static storage duration, C11 6.2.4p3; a `DeclRefExpr`'s `referencedDecl`
names the declaration it refers to) is trust boundary 28, pinned by
`retention_static_object.rs`'s unit tests and
`crates/qcore-c-gateway/tests/retention_static_object.rs`. The structural
spelling reading (`&NAME`, matched parentheses erased) is pinned by
`STATIC_OBJECT_SPELLING_VECTORS`. A block-scope `static` object also has
static storage duration but is not read here (refusing direction).
-/

namespace QCore.RetentionStaticObject

open QCore.RetentionPath

/-- The declaration a retained `&NAME`'s name denotes in the calling function
(`retained_by::AddressDeclaration`). -/
inductive Declaration where
  | fileScopeStatic
  | fileScopeThread
  | local
  | notAnObject
  | unresolved
  deriving DecidableEq, Repr

/-- `AddressDeclaration::retained`: only a file-scope static object is static
storage; everything else keeps the old reading of an unread actual. -/
def Declaration.retained : Declaration → Retained
  | .fileScopeStatic => .static
  | _ => .other

/-- A retained actual: an `&NAME` the old reading left unread, or what it
denotes as before. -/
inductive Actual where
  | address (d : Declaration)
  | denotes (r : Retained)
  deriving DecidableEq, Repr

/-- The old reading: an unread `&NAME` is `.other`. -/
def oldRetained : Actual → Retained
  | .address _ => .other
  | .denotes r => r

/-- The new reading. -/
def newRetained : Actual → Retained
  | .address d => d.retained
  | .denotes r => r

/-- Rule 12t's table with the static-object reading. -/
def decideActual (a : Actual) (h : Holder) : Decision :=
  QCore.RetentionPath.decide (newRetained a) h

/-- Rule 12t's table before the reading. -/
def decideOld (a : Actual) (h : Holder) : Decision :=
  QCore.RetentionPath.decide (oldRetained a) h

theorem only_a_file_scope_static_object_is_read_static (d : Declaration) :
    d.retained = .static ↔ d = .fileScopeStatic := by
  cases d <;> simp [Declaration.retained]

theorem a_file_scope_static_object_outlives_every_holder (h : Holder) :
    decideActual (.address .fileScopeStatic) h = .outlives := rfl

theorem a_static_object_never_records (h : Holder) (o : HeldObject) (b : HeldBy) :
    decideActual (.address .fileScopeStatic) h ≠ .record o b := by
  simp [decideActual, newRetained, Declaration.retained, QCore.RetentionPath.decide]

theorem a_static_object_keys_no_removal (h : Holder) :
    (removalKey (newRetained (.address .fileScopeStatic)) h).1 = none := by
  simp [removalKey, newRetained, Declaration.retained, heldObject]

theorem every_other_address_still_refuses (d : Declaration) (hd : d ≠ .fileScopeStatic)
    (h : Holder) : decideActual (.address d) h = .undecided := by
  cases d <;> simp_all [decideActual, newRetained, Declaration.retained,
    QCore.RetentionPath.decide]

theorem a_thread_local_object_in_the_global_holder_still_refuses :
    decideActual (.address .fileScopeThread) .global = .undecided := rfl

theorem a_shadowing_local_in_the_global_holder_still_refuses :
    decideActual (.address .local) .global = .undecided := rfl

theorem every_other_actual_is_decided_as_before (r : Retained) (h : Holder) :
    decideActual (.denotes r) h = decideOld (.denotes r) h := rfl

/-- The reading changes a decision only where the old one refused. -/
theorem the_reading_only_removes_refusals (a : Actual) (h : Holder) :
    decideActual a h = decideOld a h ∨ decideOld a h = .undecided := by
  cases a with
  | address d => right; rfl
  | denotes r => left; rfl

theorem a_static_retention_is_the_identity_on_records (rs : Records) (h : Holder) :
    step rs (.retain (decideActual (.address .fileScopeStatic) h)) = some rs := rfl

/-- Wherever a static-object retention stands on a path, the replay is the
replay of the path without it. -/
theorem a_static_retention_never_changes_a_replay (pre post : List Event) (h : Holder) :
    replay (pre ++ .retain (decideActual (.address .fileScopeStatic) h) :: post) =
      replay (pre ++ post) := by
  unfold replay
  rw [run_append, run_append]
  cases run [] pre with
  | none => rfl
  | some rs => simp [run, step, decideActual, newRetained, Declaration.retained,
      QCore.RetentionPath.decide]

/-! ## The vectors shared with `retained_by.rs` -/

inductive DClass where
  | fileScopeStatic | fileScopeThread | local | notAnObject | unresolved
  deriving DecidableEq, Repr

def DClass.sample : DClass → Declaration
  | .fileScopeStatic => .fileScopeStatic
  | .fileScopeThread => .fileScopeThread
  | .local => .local
  | .notAnObject => .notAnObject
  | .unresolved => .unresolved

/-- `STATIC_OBJECT_DECISION_VECTORS`, row by row. -/
def staticObjectDecisionVectors : List (DClass × HClass × Label) := [
  (.fileScopeStatic, .frame, .outlives),
  (.fileScopeStatic, .tracked, .outlives),
  (.fileScopeStatic, .global, .outlives),
  (.fileScopeStatic, .foreign, .outlives),
  (.fileScopeStatic, .path, .outlives),
  (.fileScopeThread, .frame, .undecided),
  (.fileScopeThread, .tracked, .undecided),
  (.fileScopeThread, .global, .undecided),
  (.fileScopeThread, .foreign, .undecided),
  (.fileScopeThread, .path, .undecided),
  (.local, .frame, .undecided),
  (.local, .tracked, .undecided),
  (.local, .global, .undecided),
  (.local, .foreign, .undecided),
  (.local, .path, .undecided),
  (.notAnObject, .global, .undecided),
  (.notAnObject, .foreign, .undecided),
  (.unresolved, .global, .undecided),
  (.unresolved, .foreign, .undecided)
]

theorem static_object_decision_vectors_hold :
    staticObjectDecisionVectors.all
      (fun (d, h, l) => label (decideActual (.address d.sample) h.sample) == l) = true := by
  decide

/-- `PATH_DECISION_VECTORS` still hold through the reading's table. -/
theorem the_path_vectors_hold_through_the_reading :
    pathDecisionVectors.all
      (fun (r, h, l) => label (decideActual (.denotes r.sample) h.sample) == l) = true := by
  decide

end QCore.RetentionStaticObject
