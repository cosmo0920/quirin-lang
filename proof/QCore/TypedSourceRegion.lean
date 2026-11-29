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
FB-MBL-APPEND-REGION-IMPORT (gateway rules 11l(7) and 92): route T's region
reading, and why its expansion is exactly the explicit enumeration.

Route T runs a function's top-level statements in order over a frontier of
paths. The region reading stores those paths factored at the statement
boundaries. The paths continuing at a boundary are grouped by a key of their
state, the key's representative runs the next statement once, and a whole
path is a chain of those continuations, each instantiated with the path's
own environment (the renaming of its symbols).

The model:

* `PStmt`: a statement read *parametrically*, from a key to its
  continuations, each the operations it adds and, if it continues, its exit
  key with the environment update.
* `step` / `runAll`: the explicit enumeration over those statements.
* `expand`: the region reading, depth first from one path.
* `Param`: route T's concrete executor on a concrete state is the key's
  continuations instantiated with the state's environment. Route T never
  inspects a symbol's index or a prefix operation, so its executor is
  parametric in exactly this sense; the Rust test `expand_is_explicit`
  (`region_expansion_is_the_explicit_enumeration`) checks it byte for byte
  on bodies small enough to enumerate.

The theorems:

* `expand_exact`: expanding every chain is `runAll`, in its order;
* `region_exact`: under `Param`, the concrete explicit run projects to the
  region expansion, operations equal;
* `count_exact`: the chain count computed over the graph is the number of
  paths, with nothing expanded;
* `region_ok_exact`, `region_exceeded`, `exceeded_never_safe`,
  `region_mono`: the node budget only decides whether the import succeeds;
  past it the import is `unknown`;
* the append's figures (`append_paths_past_explicit`,
  `append_widest_fits`, `append_longest_fits`);
* the lifts: `cast_vectors` and `integer_fits_double` (the conversion
  table), and for out-parameter reads `admitted_defined`,
  `undefined_may_stay`, `writer_defines`.
-/

namespace QCore.TypedSourceRegion

section Region

variable {K E O S : Type}

/-- One continuation of a parametric statement. -/
abbrev Cont (K E O : Type) := List O × Option (K × (E → E))

/-- A statement read parametrically: from a key, its continuations. -/
abbrev PStmt (K E O : Type) := K → List (Cont K E O)

/-- A path: its operations, and its key and environment while it continues. -/
abbrev Path (K E O : Type) := List O × Option (K × E)

/-- Route T's explicit step: an ended path passes through; a continuing one
takes each continuation of its key, instantiated with its environment. -/
def step (inst : E → O → O) (s : PStmt K E O) : Path K E O → List (Path K E O)
  | (os, none) => [(os, none)]
  | (os, some (k, e)) =>
    (s k).map fun c => (os ++ c.1.map (inst e), c.2.map fun x => (x.1, x.2 e))

/-- The explicit enumeration. -/
def runAll (inst : E → O → O) : List (PStmt K E O) → List (Path K E O) → List (Path K E O)
  | [], ps => ps
  | s :: ss, ps => runAll inst ss (ps.flatMap (step inst s))

/-- The region reading: every chain from one path, depth first. -/
def expand (inst : E → O → O) : List (PStmt K E O) → Path K E O → List (Path K E O)
  | [], p => [p]
  | s :: ss, p => (step inst s p).flatMap (expand inst ss)

theorem flatMap_singleton_id : ∀ (ps : List (Path K E O)), ps.flatMap (fun p => [p]) = ps
  | [] => rfl
  | p :: ps => by
    rw [List.flatMap_cons, flatMap_singleton_id ps]
    rfl

theorem flatMap_flatMap {α β γ : Type} (f : α → List β) (g : β → List γ) :
    ∀ (l : List α), (l.flatMap f).flatMap g = l.flatMap fun a => (f a).flatMap g
  | [] => rfl
  | a :: l => by
    rw [List.flatMap_cons, List.flatMap_append, flatMap_flatMap f g l, List.flatMap_cons]

theorem expand_exact (inst : E → O → O) :
    ∀ (ss : List (PStmt K E O)) (ps : List (Path K E O)),
      ps.flatMap (expand inst ss) = runAll inst ss ps
  | [], ps => by
    show ps.flatMap (fun p => [p]) = ps
    exact flatMap_singleton_id ps
  | s :: ss, ps => by
    show ps.flatMap (fun p => (step inst s p).flatMap (expand inst ss)) =
      runAll inst ss (ps.flatMap (step inst s))
    rw [← flatMap_flatMap, expand_exact inst ss]

/-- A concrete path: operations and a concrete state while it continues. -/
abbrev CPath (O S : Type) := List O × Option S

/-- Route T's concrete step with its executor. -/
def stepC (exec : S → List (List O × Option S)) : CPath O S → List (CPath O S)
  | (os, none) => [(os, none)]
  | (os, some x) => (exec x).map fun c => (os ++ c.1, c.2)

def runC : List (S → List (List O × Option S)) → List (CPath O S) → List (CPath O S)
  | [], ps => ps
  | e :: es, ps => runC es (ps.flatMap (stepC e))

/-- A concrete path's projection: its key and environment. -/
def absPath (abs : S → K × E) (p : CPath O S) : Path K E O := (p.1, p.2.map abs)

/-- Route T's executor is parametric: on a concrete state it gives the key's
continuations, instantiated with the state's environment. -/
def Param (inst : E → O → O) (abs : S → K × E) (exec : S → List (List O × Option S))
    (s : PStmt K E O) : Prop :=
  ∀ x, (exec x).map (fun c => (c.1, c.2.map abs)) =
    (s (abs x).1).map fun c => (c.1.map (inst (abs x).2), c.2.map fun y => (y.1, y.2 (abs x).2))

theorem map_flatMap {α β γ : Type} (f : α → List β) (g : β → γ) :
    ∀ (l : List α), (l.flatMap f).map g = l.flatMap fun a => (f a).map g
  | [] => rfl
  | a :: l => by
    rw [List.flatMap_cons, List.map_append, map_flatMap f g l, List.flatMap_cons]

theorem flatMap_map {α β γ : Type} (h : α → β) (f : β → List γ) :
    ∀ (l : List α), (l.map h).flatMap f = l.flatMap (fun a => f (h a))
  | [] => rfl
  | a :: l => by
    rw [List.map_cons, List.flatMap_cons, flatMap_map h f l, List.flatMap_cons]

theorem step_param (inst : E → O → O) (abs : S → K × E)
    (exec : S → List (List O × Option S)) (s : PStmt K E O) (hp : Param inst abs exec s) :
    ∀ p : CPath O S, (stepC exec p).map (absPath abs) = step inst s (absPath abs p)
  | (os, none) => rfl
  | (os, some x) => by
    have h := hp x
    have lhs : (stepC exec (os, some x)).map (absPath abs) =
        ((exec x).map (fun c => (c.1, c.2.map abs))).map (fun c => (os ++ c.1, c.2)) := by
      simp [stepC, absPath, List.map_map, Function.comp_def]
    rw [lhs, h]
    simp [step, absPath, List.map_map, Function.comp_def]

/-- Statements paired with their concrete executors, each parametric. -/
def AllParam (inst : E → O → O) (abs : S → K × E) :
    List (PStmt K E O × (S → List (List O × Option S))) → Prop
  | [] => True
  | (s, e) :: rest => Param inst abs e s ∧ AllParam inst abs rest

theorem runC_param (inst : E → O → O) (abs : S → K × E) :
    ∀ (pairs : List (PStmt K E O × (S → List (List O × Option S)))) (ps : List (CPath O S)),
      AllParam inst abs pairs →
      (runC (pairs.map Prod.snd) ps).map (absPath abs) =
        runAll inst (pairs.map Prod.fst) (ps.map (absPath abs))
  | [], ps, _ => rfl
  | (s, e) :: rest, ps, h => by
    show (runC (rest.map Prod.snd) (ps.flatMap (stepC e))).map (absPath abs) =
      runAll inst (rest.map Prod.fst) ((ps.map (absPath abs)).flatMap (step inst s))
    rw [runC_param inst abs rest _ h.2, map_flatMap, flatMap_map]
    congr 1
    apply congrArg (fun f => List.flatMap f ps)
    funext p
    exact step_param inst abs e s h.1 p

/-- The region reading's whole result: route T's concrete explicit run,
projected, is the expansion of every chain (operations equal). -/
theorem region_exact (inst : E → O → O) (abs : S → K × E)
    (pairs : List (PStmt K E O × (S → List (List O × Option S)))) (ps : List (CPath O S))
    (h : AllParam inst abs pairs) :
    (runC (pairs.map Prod.snd) ps).map (absPath abs) =
      (ps.map (absPath abs)).flatMap (expand inst (pairs.map Prod.fst)) := by
  rw [runC_param inst abs pairs ps h, expand_exact]

/-- The chain count over the graph, nothing expanded. -/
def count (inst : E → O → O) : List (PStmt K E O) → Path K E O → Nat
  | [], _ => 1
  | s :: ss, p => ((step inst s p).map (count inst ss)).sum

theorem length_flatMap {α β : Type} (f : α → List β) :
    ∀ (l : List α), (l.flatMap f).length = (l.map fun a => (f a).length).sum
  | [] => rfl
  | a :: l => by
    rw [List.flatMap_cons, List.length_append, length_flatMap f l, List.map_cons, List.sum_cons]

theorem count_exact (inst : E → O → O) :
    ∀ (ss : List (PStmt K E O)) (p : Path K E O), count inst ss p = (expand inst ss p).length
  | [], _ => rfl
  | s :: ss, p => by
    show ((step inst s p).map (count inst ss)).sum = ((step inst s p).flatMap (expand inst ss)).length
    rw [length_flatMap]
    congr 1
    apply congrArg (fun f => List.map f (step inst s p))
    funext q
    exact count_exact inst ss q

end Region

/-! ## The node budget. -/

/-- Route T's default path budget and the consumer ceiling (rule 11l(7),
`QCore.TypedSourcePathBudget`). -/
def maxConsumerPaths : Nat := 1024
def maxOperations : Nat := 512

/-- The region import's outcome: the expansion when every cut's node count
fits the budget, otherwise a refusal. -/
def regionRun {α : Type} (b : Nat) (widths : List Nat) (paths : α) : Option α :=
  if widths.all (· ≤ b) then some paths else none

theorem region_ok_exact {α : Type} (b : Nat) (widths : List Nat) (paths r : α)
    (h : regionRun b widths paths = some r) : r = paths := by
  unfold regionRun at h
  split at h
  · exact (Option.some.inj h).symm
  · contradiction

theorem region_exceeded {α : Type} (b : Nat) (widths : List Nat) (paths : α) (w : Nat)
    (hw : w ∈ widths) (hb : b < w) : regionRun b widths paths = none := by
  unfold regionRun
  have : widths.all (· ≤ b) = false := by
    rw [Bool.eq_false_iff]
    intro hall
    have := List.all_eq_true.mp hall w hw
    simp at this
    omega
  simp [this]

theorem region_mono {α : Type} (b b' : Nat) (hb : b ≤ b') (widths : List Nat) (paths r : α)
    (h : regionRun b widths paths = some r) : regionRun b' widths paths = some r := by
  unfold regionRun at h ⊢
  split at h
  · rename_i hall
    have : widths.all (· ≤ b') = true := by
      apply List.all_eq_true.mpr
      intro w hw
      have := List.all_eq_true.mp hall w hw
      simp at this ⊢
      omega
    simp [this, h]
  · contradiction

inductive Verdict where
  | safe | pending | unknown | violated
  deriving DecidableEq, Repr

/-- A refused import is `unknown`, never `safe`. -/
def importVerdict {α : Type} : Option α → Verdict
  | some _ => .pending
  | none => .unknown

theorem exceeded_never_safe {α : Type} (b : Nat) (widths : List Nat) (paths : α) (w : Nat)
    (hw : w ∈ widths) (hb : b < w) :
    importVerdict (regionRun b widths paths) = .unknown := by
  rw [region_exceeded b widths paths w hw hb]
  rfl

/-! ## The pinned append's figures (Rust: `the_whole_append_reads_...`). -/

def appendPaths : Nat := 1590868483
def appendWidest : Nat := 256
def appendLongest : Nat := 223

theorem append_paths_past_explicit : 2 ^ 20 < appendPaths ∧ maxConsumerPaths < appendPaths := by
  decide

theorem append_widest_fits : appendWidest ≤ maxConsumerPaths := by decide
theorem append_longest_fits : appendLongest ≤ maxOperations := by decide

/-! ## The lifts. -/

/-- A conversion's fault and the classification the region consumer gives
it: `CAST_TABLE` in `typed_source_region.rs`. -/
inductive Class where
  | valueNeutral | obligationBearing
  deriving DecidableEq, Repr

def castTable : List (String × Bool × Class) :=
  [("IntegralToFloating", false, .valueNeutral),
   ("FloatingToIntegral", true, .obligationBearing)]

/-- Only a conversion with no fault may be value-neutral. -/
def classifiedSoundly : String × Bool × Class → Bool
  | (_, fault, c) => !fault || c == .obligationBearing

theorem cast_vectors : castTable.all classifiedSoundly = true := by decide

set_option exponentiation.threshold 2048 in
/-- Every value of a promoted integer type (at most 64 bits) is below
`double`'s largest finite value (at least `2^1023`), so `IntegralToFloating`
from one has no out-of-range case. -/
theorem integer_fits_double : 2 ^ 64 < 2 ^ 1023 := by
  exact Nat.pow_lt_pow_right (by decide) (by decide)

/-- What can happen to an address-taken local's storage, step by step. -/
inductive Event where
  /-- The body writes the local. -/
  | write (v : Nat)
  /-- An opaque call, which may write any value through the address or none. -/
  | opaque
  /-- A call to a proved writer of this out-parameter. -/
  | writer (v : Nat)

/-- The storage contents a run of events may leave (`none`: indeterminate). -/
inductive Reach : Option Nat → List Event → Option Nat → Prop where
  | done (c) : Reach c [] c
  | write (c v es r) : Reach (some v) es r → Reach c (.write v :: es) r
  | keep (c es r) : Reach c es r → Reach c (.opaque :: es) r
  | clobber (c v es r) : Reach (some v) es r → Reach c (.opaque :: es) r
  | writer (c v es r) : Reach (some v) es r → Reach c (.writer v :: es) r

/-- The region reading's definedness: initialised, or written by the body or
a proved writer on the path. -/
def defined : Bool → List Event → Bool
  | b, [] => b
  | _, .write _ :: es => defined true es
  | b, .opaque :: es => defined b es
  | _, .writer _ :: es => defined true es

theorem defined_stays (es : List Event) :
    ∀ c r, Reach c es r → c.isSome → r.isSome := by
  induction es with
  | nil => intro c r h hc; cases h; exact hc
  | cons e es ih =>
    intro c r h hc
    cases h with
    | write _ v _ _ h => exact ih _ _ h rfl
    | keep _ _ _ h => exact ih _ _ h hc
    | clobber _ v _ _ h => exact ih _ _ h rfl
    | writer _ v _ _ h => exact ih _ _ h rfl

/-- An admitted memory read never sees indeterminate storage. -/
theorem admitted_defined (es : List Event) :
    ∀ b c r, Reach c es r → (b = true → c.isSome) → defined b es = true → r.isSome := by
  induction es with
  | nil => intro b c r h hb hd; cases h; exact hb hd
  | cons e es ih =>
    intro b c r h hb hd
    cases h with
    | write _ v _ _ h => exact defined_stays es _ _ h rfl
    | keep _ _ _ h => exact ih b c r h hb hd
    | clobber _ v _ _ h => exact defined_stays es _ _ h rfl
    | writer _ v _ _ h => exact defined_stays es _ _ h rfl

/-- The refused case (`c_data`/`c_size`): an uninitialised local passed to a
callee that may not write it can stay indeterminate. -/
theorem undefined_may_stay : Reach none [.opaque] none ∧ defined false [.opaque] = false :=
  ⟨.keep none [] none (.done none), rfl⟩

theorem writer_defines (v : Nat) : defined false [.writer v] = true := rfl

end QCore.TypedSourceRegion
