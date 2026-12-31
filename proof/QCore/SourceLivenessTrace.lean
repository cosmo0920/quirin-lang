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

import QCore.LivenessPhases

/-! Card LIVENESS-SOURCE-TRACE-FRAGMENT: the scoped-task source forms whose
generation events `qcore_core::generation_liveness` checks, and their lowering
to per-path event lists.

The fragment is the one the Rust route admits, less its Buffers moved into a
worker (`path_is_plain`): an entry without parameters that
creates `i32` Buffers from literals, reads, writes and drops them, copies
scalars, opens thread scopes, creates read-only leaf workers with at most one
read loan each, joins them in any of the three forms, and leaves by `return` or
`raise`. `lower` enumerates the paths in the Rust order, success before failure
at every allocation and creation.

`lower` keeps an ownership ledger beside the events: which Buffers are live,
which loans are out, which children are unjoined, which join Results are held.
The ledger decides acceptance; the event checker is never asked. The theorems
compare the two:

* `path_sound_iff_admitted`: a path satisfies the ledger's lifetime rules
  exactly when `GenerationLiveness.decideFacts` admits its events.
* `accepted_program_is_certified`: every path of an accepted program is admitted
  and its phase program passes `Concurrency.check`, hence `Lifetime.run`.
* `sound_iff_certified`: a program breaks no lifetime rule exactly when the check
  the Rust route runs, windows and phase program, passes on every path. So a
  program refused by a lifetime rule has a path the checker refuses.
* The plain converse is false. `acceptance_is_stricter` gives the four programs:
  every path passes the event checker and the program is refused, for a rule
  about shares or join Results that no event states.

Outside the lowering: literal values, effect rows (taken as declared in full),
the path and step budgets of the Rust route, and every form the route answers
with `NotClaimed`. That the Rust frontend and this lowering agree is a premise,
sampled by `compiler/tests/source_liveness_trace_vectors.rs` and not proved.
Nothing here is about the emitted C. -/

namespace QCore.SourceLivenessTrace

open QCore.Concurrency QCore.GenerationLiveness QCore.LivenessMonitor

/-! ## Source -/

/-- `fixed k` stands for the k-th other scalar type; two are equal by number. -/
inductive Ty where
  | unit | i32 | fixed (k : Nat)
  deriving DecidableEq, Repr

/-- A literal carries its type and not its value. -/
inductive Value where
  | lit (ty : Ty)
  | var (name : Nat)
  deriving DecidableEq, Repr

inductive Param where
  | scalar (ty : Ty)
  | loan
  deriving DecidableEq, Repr

inductive WorkerStep where
  | read (y p : Nat)
  | copy (y : Nat) (v : Value)
  deriving DecidableEq, Repr

structure Worker where
  params : List (Nat × Param)
  body : List WorkerStep
  result : Ty
  value : Option Value
  deriving DecidableEq, Repr

inductive Arg where
  | copy (name : Nat)
  | loan (name share : Nat)
  deriving DecidableEq, Repr

/-- `let y = join move h?;`, `let y = join move h;` and `join move h;`. -/
inductive JoinForm where
  | take (y : Nat)
  | hold (y : Nat)
  | discard
  deriving DecidableEq, Repr

/-- A block. `ret`, `raise` and `raiseNew` end it, so no statement can follow
them here; the frontend refuses a source that has one. -/
inductive Code where
  | done
  | ret (v : Option Value)
  | raise (e : Nat)
  | raiseNew
  | copy (x : Nat) (v : Value) (rest : Code)
  | read (y x : Nat) (rest : Code)
  | write (y x : Nat) (v : Value) (rest : Code)
  | drop (x : Nat) (rest : Code)
  | alloc (x : Nat) (rest : Code)
  | allocMatch (x e : Nat) (ok err rest : Code)
  | spawn (h s w : Nat) (args : List Arg) (rest : Code)
  | spawnMatch (h e s w : Nat) (args : List Arg) (ok err rest : Code)
  | join (form : JoinForm) (h : Nat) (rest : Code)
  | unwrap (y r : Nat) (rest : Code)
  | scope (s : Nat) (body rest : Code)
  deriving DecidableEq, Repr

structure Program where
  workers : List Worker
  result : Ty
  body : Code
  deriving DecidableEq, Repr

/-! ## Workers -/

structure Signature where
  params : List Param
  /-- How often the body reads a loan. -/
  reads : Nat
  result : Ty
  deriving DecidableEq, Repr

def find {α : Type} (vars : List (Nat × α)) (name : Nat) : Option α :=
  (vars.find? fun entry => decide (entry.1 = name)).map Prod.snd

def scalarOf (vars : List (Nat × Param)) : Value → Option Ty
  | .lit ty => if ty = .unit then none else some ty
  | .var name =>
      match find vars name with
      | some (.scalar ty) => some ty
      | _ => none

/-- The names of one block must differ; they may shadow the parameters. -/
def workerBody (vars : List (Nat × Param)) (block : List Nat) :
    List WorkerStep → Option (List (Nat × Param) × Nat)
  | [] => some (vars, 0)
  | .read y p :: rest =>
      if find vars p = some .loan ∧ y ∉ block then
        (workerBody ((y, .scalar .i32) :: vars) (y :: block) rest).map fun out =>
          (out.1, out.2 + 1)
      else none
  | .copy y v :: rest =>
      match scalarOf vars v with
      | none => none
      | some ty =>
          if y ∈ block then none else workerBody ((y, .scalar ty) :: vars) (y :: block) rest

/-- `return;` is for a unit result, `return v;` for a value of the result type. -/
def returns (scalar : Value → Option Ty) (result : Ty) : Option Value → Bool
  | none => decide (result = .unit)
  | some v => decide (scalar v = some result)

def Worker.signature (w : Worker) : Option Signature :=
  if (w.params.map Prod.fst).Nodup ∧ ∀ p ∈ w.params, p.2 ≠ .scalar .unit then
    match workerBody w.params [] w.body with
    | none => none
    | some (vars, reads) =>
        if returns (scalarOf vars) w.result w.value then
          some ⟨w.params.map Prod.snd, reads, w.result⟩
        else none
  else none

/-! ## The ledger of one path -/

inductive Choice where
  | allocation (succeeded : Bool)
  | creation (succeeded : Bool)
  deriving DecidableEq, Repr

structure World where
  facts : List Fact := []
  choices : List Choice := []
  /-- The next generation and the next child. -/
  gens : Nat := 1
  kids : Nat := 1
  live : List Nat := []
  /-- Generation, child, share. -/
  loans : List (Nat × Nat × Nat) := []
  open_ : List Nat := []
  held : List Nat := []
  /-- Every lifetime rule held so far. -/
  sound : Bool := true
  /-- Every share and join-Result rule held so far. -/
  within : Bool := true
  deriving DecidableEq, Repr

def fullShare : Nat := 1024

def World.choose (w : World) (c : Choice) : World := { w with choices := w.choices ++ [c] }

def World.create (w : World) : World :=
  { w with facts := w.facts ++ [.create w.gens], gens := w.gens + 1, live := w.gens :: w.live }

def World.read (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.access 0 g], sound := w.sound && decide (g ∈ w.live) }

/-- A live Buffer with no loan out. -/
def World.whole (w : World) (g : Nat) : Bool :=
  decide (g ∈ w.live) && w.loans.all fun l => decide (l.1 ≠ g)

def World.write (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.write g], sound := w.sound && w.whole g }

def World.drop (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.destroy 0 g], sound := w.sound && w.whole g
           live := w.live.filter fun g' => decide (g' ≠ g) }

/-- One more share of `g` fits: at most two readers of `g`, and at most the full
share of `g` together. Card **W48-QR-TASK-LEAF-SHARE-BOUNDS**: another Buffer's
loans do not count (`QCore.TaskLeafShareBounds`). -/
def World.fits (w : World) (g share : Nat) : Bool :=
  let own := w.loans.filter fun l => decide (l.1 = g)
  decide (own.length < 2) && decide ((own.map fun l => l.2.2).sum + share ≤ fullShare)

def World.spawn (w : World) : Option (Nat × Nat) → World
  | none =>
      { w with facts := w.facts ++ [.spawn w.kids], kids := w.kids + 1
               open_ := w.kids :: w.open_ }
  | some (g, share) =>
      { w with facts := w.facts ++ [.spawn w.kids, .lend w.kids g], kids := w.kids + 1
               open_ := w.kids :: w.open_
               loans := (g, w.kids, share) :: w.loans
               sound := w.sound && decide (g ∈ w.live)
               within := w.within && w.fits g share }

/-- The child's events and the join's. -/
def joinFacts (c : Nat) (loan : Option Nat) (reads : Nat) : List Fact :=
  match loan with
  | none => [.join c]
  | some g => List.replicate reads (.access c g) ++ [.join c, .giveBack c g]

def World.join (w : World) (c : Nat) (loan : Option Nat) (reads : Nat) : World :=
  { w with facts := w.facts ++ joinFacts c loan reads
           open_ := w.open_.filter fun c' => decide (c' ≠ c)
           loans := w.loans.filter fun l => decide (l.2.1 ≠ c)
           sound := w.sound && decide (c ∈ w.open_) }

def World.hold (w : World) (c : Nat) : World := { w with held := c :: w.held }

def World.settle (w : World) (c : Nat) : World :=
  { w with held := w.held.erase c, within := w.within && decide (c ∈ w.held) }

/-- Leave the entry: nothing live, nobody unjoined, no Result held. -/
def World.leave (w : World) : World :=
  { w with sound := w.sound && w.live.isEmpty && w.open_.isEmpty
           within := w.within && w.held.isEmpty }

/-! ## The lowering -/

inductive Binding where
  | scalar (ty : Ty)
  | buffer (g : Nat)
  | handle (child : Nat) (loan : Option Nat) (reads : Nat) (result : Ty)
  | result (child : Nat) (ty : Ty)
  | error
  | scope (depth : Nat)
  deriving DecidableEq, Repr

structure Env where
  vars : List (Nat × Binding) := []
  /-- The names the current block has bound. -/
  block : List Nat := []
  depth : Nat := 0
  deriving DecidableEq, Repr

def Env.scalar (env : Env) : Value → Option Ty
  | .lit ty => if ty = .unit then none else some ty
  | .var name =>
      match find env.vars name with
      | some (.scalar ty) => some ty
      | _ => none

def Env.bind (env : Env) (x : Nat) (b : Binding) : Env :=
  { env with vars := (x, b) :: env.vars, block := x :: env.block }

/-- A match arm: a new block that starts with its binder. -/
def Env.arm (env : Env) (x : Nat) (b : Binding) : Env :=
  { env with vars := (x, b) :: env.vars, block := [x] }

def Env.enter (env : Env) (s : Nat) : Env :=
  ⟨(s, .scope (env.depth + 1)) :: env.vars, [s], env.depth + 1⟩

/-- Match the arguments with the parameters; the loans, in order. A share is
positive and at most the full one. -/
def capture (env : Env) : List Param → List Arg → Option (List (Nat × Nat))
  | [], [] => some []
  | .scalar ty :: params, .copy name :: args =>
      if find env.vars name = some (.scalar ty) then capture env params args else none
  | .loan :: params, .loan name share :: args =>
      match find env.vars name with
      | some (.buffer g) =>
          if 0 < share ∧ share ≤ fullShare then
            (capture env params args).map fun rest => (g, share) :: rest
          else none
      | _ => none
  | _, _ => none

/-- A creation: in the innermost scope, of a known worker, with at most one
loan. Its loan and its handle, for the child `c`. -/
def create (sigs : List Signature) (env : Env) (s w : Nat) (args : List Arg) (c : Nat) :
    Option (Option (Nat × Nat) × Binding) :=
  if 0 < env.depth ∧ find env.vars s = some (.scope env.depth) then
    match sigs[w]? with
    | none => none
    | some sig =>
        match capture env sig.params args with
        | some [] => some (none, .handle c none sig.reads sig.result)
        | some [(g, share)] => some (some (g, share), .handle c (some g) sig.reads sig.result)
        | _ => none
  else none

inductive Stop where
  | fell | left | stuck
  deriving DecidableEq, Repr

abbrev Out := Stop × World

/-- Run `next` after every path that falls through. A statement that no path
reaches is refused. -/
def after (outs : List Out) (rest : Code) (next : World → List Out) : List Out :=
  if rest ≠ .done ∧ ∀ o ∈ outs, o.1 ≠ .fell then [(.stuck, {})]
  else outs.flatMap fun o => if o.1 = .fell then next o.2 else [o]

/-- Every path of a block. `stuck` marks a program the frontend refuses. -/
def exec (sigs : List Signature) (result : Ty) : Code → Env → World → List Out
  | .done, _, w => [(.fell, w)]
  | .ret v, env, w =>
      if returns env.scalar result v then [(.left, w.leave)] else [(.stuck, w)]
  | .raise e, env, w =>
      if find env.vars e = some .error then [(.left, w.leave)] else [(.stuck, w)]
  | .raiseNew, _, w => [(.left, w.leave)]
  | .copy x v rest, env, w =>
      match env.scalar v with
      | none => [(.stuck, w)]
      | some ty =>
          if x ∈ env.block then [(.stuck, w)]
          else exec sigs result rest (env.bind x (.scalar ty)) w
  | .read y x rest, env, w =>
      match find env.vars x with
      | some (.buffer g) =>
          if y ∈ env.block then [(.stuck, w)]
          else exec sigs result rest (env.bind y (.scalar .i32)) (w.read g)
      | _ => [(.stuck, w)]
  | .write y x v rest, env, w =>
      match find env.vars x with
      | some (.buffer g) =>
          if y ∈ env.block ∨ env.scalar v ≠ some .i32 then [(.stuck, w)]
          else exec sigs result rest (env.bind y (.scalar .unit)) (w.write g)
      | _ => [(.stuck, w)]
  | .drop x rest, env, w =>
      match find env.vars x with
      | some (.buffer g) => exec sigs result rest env (w.drop g)
      | _ => [(.stuck, w)]
  | .alloc x rest, env, w =>
      if x ∈ env.block then [(.stuck, w)]
      else
        exec sigs result rest (env.bind x (.buffer w.gens))
          (w.choose (.allocation true)).create ++
        [(.left, (w.choose (.allocation false)).leave)]
  | .allocMatch x e ok err rest, env, w =>
      after
        (exec sigs result ok (env.arm x (.buffer w.gens)) (w.choose (.allocation true)).create ++
          exec sigs result err (env.arm e .error) (w.choose (.allocation false)))
        rest (exec sigs result rest env)
  | .spawn h s worker args rest, env, w =>
      match create sigs env s worker args w.kids with
      | none => [(.stuck, w)]
      | some (loan, handle) =>
          if h ∈ env.block then [(.stuck, w)]
          else
            exec sigs result rest (env.bind h handle)
              ((w.choose (.creation true)).spawn loan) ++
            [(.left, (w.choose (.creation false)).leave)]
  | .spawnMatch h e s worker args ok err rest, env, w =>
      match create sigs env s worker args w.kids with
      | none => [(.stuck, w)]
      | some (loan, handle) =>
          after
            (exec sigs result ok (env.arm h handle) ((w.choose (.creation true)).spawn loan) ++
              exec sigs result err (env.arm e .error) (w.choose (.creation false)))
            rest (exec sigs result rest env)
  | .join form h rest, env, w =>
      match find env.vars h with
      | some (.handle c loan reads ty) =>
          match form with
          | .take y =>
              if y ∈ env.block then [(.stuck, w)]
              else exec sigs result rest (env.bind y (.scalar ty)) (w.join c loan reads)
          | .hold y =>
              if y ∈ env.block then [(.stuck, w)]
              else exec sigs result rest (env.bind y (.result c ty)) ((w.join c loan reads).hold c)
          | .discard =>
              if ty = .unit then exec sigs result rest env (w.join c loan reads)
              else [(.stuck, w)]
      | _ => [(.stuck, w)]
  | .unwrap y r rest, env, w =>
      match find env.vars r with
      | some (.result c ty) =>
          if y ∈ env.block then [(.stuck, w)]
          else exec sigs result rest (env.bind y (.scalar ty)) (w.settle c)
      | _ => [(.stuck, w)]
  | .scope s body rest, env, w =>
      after (exec sigs result body (env.enter s) w) rest (exec sigs result rest env)

/-- Whether a block creates a Buffer. Without one the route claims nothing. -/
def Code.allocates : Code → Bool
  | .done | .ret _ | .raise _ | .raiseNew => false
  | .alloc .. | .allocMatch .. => true
  | .copy _ _ rest | .read _ _ rest | .write _ _ _ rest | .drop _ rest | .join _ _ rest
  | .unwrap _ _ rest | .spawn _ _ _ _ rest => rest.allocates
  | .spawnMatch _ _ _ _ _ ok err rest => ok.allocates || err.allocates || rest.allocates
  | .scope _ body rest => body.allocates || rest.allocates

structure Lowered where
  claimed : Bool
  paths : List World
  deriving DecidableEq, Repr

def signatures : List Worker → Option (List Signature)
  | [] => some []
  | w :: rest =>
      match w.signature, signatures rest with
      | some sig, some sigs => some (sig :: sigs)
      | _, _ => none

/-- `none` is a program the frontend refuses. -/
def lower (p : Program) : Option Lowered :=
  match signatures p.workers with
  | none => none
  | some sigs =>
      if (p.result = .i32 ∨ p.result = .unit) ∧
          ∀ o ∈ exec sigs p.result p.body {} {}, o.1 = .left then
        some ⟨p.body.allocates, (exec sigs p.result p.body {} {}).map Prod.snd⟩
      else none

/-- One path of an `Outcome`. -/
structure Path where
  choices : List Choice
  facts : List Fact
  sound : Bool
  within : Bool
  deriving DecidableEq, Repr

/-- What the shared vectors compare. -/
structure Outcome where
  claimed : Bool
  paths : List Path
  deriving DecidableEq, Repr

/-- An event list on its own, for the vectors of the phase lowering. -/
structure Trace where
  facts : List Fact
  deriving DecidableEq, Repr

def phased (t : Trace) : LivenessPhases.Program := LivenessPhases.program t.facts

def outcome (p : Program) : Option Outcome :=
  (lower p).map fun l => ⟨l.claimed, l.paths.map fun w => ⟨w.choices, w.facts, w.sound, w.within⟩⟩

/-- No path breaks a lifetime rule. -/
def Lowered.sound (l : Lowered) : Bool := l.paths.all fun w => w.sound

/-- The task checker's answer: no path breaks any rule. -/
def Lowered.accepted (l : Lowered) : Bool := l.paths.all fun w => w.sound && w.within

/-! ## The ledger and the monitor -/

/-- The monitor's state after a sound path's events, read from the ledger. -/
structure Rel (w : World) (d : Mon) : Prop where
  made : ∀ g, g ∈ d.scan.created ↔ 1 ≤ g ∧ g < w.gens
  dead : ∀ g ∈ d.scan.created, g ∈ d.dead ↔ g ∉ w.live
  live : ∀ g ∈ w.live, g ∈ d.scan.created
  task : ∀ c, c ∈ d.scan.spawned ↔ 1 ≤ c ∧ c < w.kids
  joined : ∀ c ∈ d.scan.spawned, c ∈ d.scan.joined ↔ c ∉ w.open_
  openTask : ∀ c ∈ w.open_, c ∈ d.scan.spawned
  joinedTask : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  loan : ∀ g b, (∃ s, (g, b, s) ∈ w.loans) ↔ (g, b) ∈ d.scan.lent ∧ b ∉ d.scan.joined
  loanLive : ∀ g b s, (g, b, s) ∈ w.loans → g ∈ w.live
  lentTask : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  unordered : ∀ g b, (g, b) ∈ d.scan.unordered → b ∈ d.scan.spawned
  acted : ∀ t ∈ d.scan.acted, t = 0 ∨ t ∈ d.scan.spawned
  first : 1 ≤ w.gens ∧ 1 ≤ w.kids
  buried : ∀ g ∈ d.dead, g ∈ d.scan.created
  custody : ∀ g ∈ w.live, (g, 0) ∈ d.custody
  noReturning : d.returning = none

/-- The ledger's `sound` flag is the monitor's answer so far. This fragment moves
no generation into a worker, so its events are plain. -/
def Good (w : World) : Prop :=
  (w.sound = true → ∃ d, Mon.run {} w.facts = some d ∧ Rel w d) ∧
    (w.sound = false → Mon.run {} w.facts = none) ∧ Plain w.facts

/-- What a name may stand for, by the events so far. -/
def BindingOk (facts : List Fact) : Binding → Prop
  | .buffer g => .create g ∈ facts
  | .handle c loan _ _ => .spawn c ∈ facts ∧ ∀ g, loan = some g → .lend c g ∈ facts
  | _ => True

def EnvOk (env : Env) (facts : List Fact) : Prop := ∀ e ∈ env.vars, BindingOk facts e.2

private theorem bindingOk_mono {a b : List Fact} {x : Binding} (h : a <+: b)
    (ok : BindingOk a x) : BindingOk b x := by
  cases x <;> simp only [BindingOk] at ok ⊢
  · exact h.subset ok
  · exact ⟨h.subset ok.1, fun g eq => h.subset (ok.2 g eq)⟩

private theorem envOk_mono {a b : List Fact} {env : Env} (h : a <+: b) (ok : EnvOk env a) :
    EnvOk env b := fun e m => bindingOk_mono h (ok e m)

private theorem envOk_cons {facts : List Fact} {vars : List (Nat × Binding)} {x : Nat}
    {b : Binding} {block block' : List Nat} {depth depth' : Nat}
    (ok : EnvOk ⟨vars, block, depth⟩ facts) (new : BindingOk facts b) :
    EnvOk ⟨(x, b) :: vars, block', depth'⟩ facts := by
  intro e m
  rcases List.mem_cons.mp m with rfl | m
  · exact new
  · exact ok e m

private theorem found {env : Env} {facts : List Fact} {x : Nat} {b : Binding}
    (ok : EnvOk env facts) (h : find env.vars x = some b) : BindingOk facts b := by
  simp only [find, Option.map_eq_some_iff] at h
  obtain ⟨e, h, rfl⟩ := h
  exact ok e (List.mem_of_find?_eq_some h)

/-- One operation: its events either keep the relation or stop the monitor. -/
private theorem good_step {w w' : World} {fs : List Fact} {ok : Bool} (good : Good w)
    (facts : w'.facts = w.facts ++ fs) (sound : w'.sound = (w.sound && ok))
    (keep : ∀ d, Mon.run {} w.facts = some d → Rel w d →
      (ok = true → ∃ d', d.run fs = some d' ∧ Rel w' d') ∧ (ok = false → d.run fs = none))
    (plain : Plain fs := by simp [Plain]) :
    Good w' := by
  unfold Good at good ⊢
  rw [facts, sound, LivenessMonitor.run_append]
  have both : Plain (w.facts ++ fs) := fun f h =>
    (List.mem_append.mp h).elim (good.2.2 f) (plain f)
  rw [← and_assoc]
  refine ⟨?_, both⟩
  cases was : w.sound with
  | false => simp [good.2.1 was]
  | true =>
    obtain ⟨d, ran, rel⟩ := good.1 was
    simpa [ran] using keep d ran rel

private theorem created_of {facts : List Fact} {d : Mon} {g : Nat}
    (ran : Mon.run {} facts = some d) (h : .create g ∈ facts) : g ∈ d.scan.created :=
  scan_records_creation (run_scans ran) h

private theorem spawned_of {facts : List Fact} {d : Mon} {c : Nat}
    (ran : Mon.run {} facts = some d) (h : .spawn c ∈ facts) : c ∈ d.scan.spawned :=
  (LivenessPhases.scanned_tasks (run_scans ran)).1.mpr (.inr h)

private theorem lent_of {facts : List Fact} {d : Mon} {g c : Nat}
    (ran : Mon.run {} facts = some d) (h : .lend c g ∈ facts) : (g, c) ∈ d.scan.lent :=
  (scanned_lent (run_scans ran)).mpr (.inr h)

private theorem run_one (d : Mon) (f : Fact) : d.run [f] = d.step f := by
  simp only [Mon.run]; cases d.step f <;> rfl

private theorem run_cons (d : Mon) (f : Fact) (rest : List Fact) :
    d.run (f :: rest) = (d.step f).bind fun next => next.run rest := rfl

private theorem good_choose {w : World} (c : Choice) (good : Good w) : Good (w.choose c) :=
  ⟨fun s => by
    obtain ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩ := good.1 s
    exact ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩, good.2⟩

private theorem good_hold {w : World} (c : Nat) (good : Good w) : Good (w.hold c) :=
  ⟨fun s => by
    obtain ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩ := good.1 s
    exact ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩, good.2⟩

private theorem good_settle {w : World} (c : Nat) (good : Good w) : Good (w.settle c) :=
  ⟨fun s => by
    obtain ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩ := good.1 s
    exact ⟨d, ran, a, b, c, d', e, f, g, h, i, j, k, l, m, n, o, p⟩, good.2⟩

private theorem good_create {w : World} (good : Good w) : Good w.create := by
  refine good_step (ok := true) good (fs := [.create w.gens]) rfl (by simp [World.create]) ?_
  intro d ran rel
  refine ⟨fun _ => ?_, by simp⟩
  have fresh : w.gens ∉ d.scan.created := fun h => by have := (rel.made _).mp h; omega
  have notLive : w.gens ∉ w.live := fun h => fresh (rel.live _ h)
  have alive : w.gens ∉ d.dead := fun h => fresh (rel.buried _ h)
  have nr : d.returning = none := rel.noReturning
  refine ⟨_, by rw [run_one]; simp only [Mon.step, scanStep, fresh, ite_false, Mon.guard,
    nr, Bool.true_and, ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
  obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
    unordered, acted, first, buried, custody, noReturning⟩ := rel
  constructor <;> simp only [World.create] <;> first | assumption | grind

/-- Root operations on a generation some name stands for. -/
private theorem good_read {w : World} {g : Nat} (good : Good w) (named : .create g ∈ w.facts) :
    Good (w.read g) := by
  refine good_step (ok := decide (g ∈ w.live)) good (fs := [.access 0 g]) rfl rfl ?_
  intro d ran rel
  have made := created_of ran named
  have dead := rel.dead g made
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    have liveG : g ∈ w.live := by simpa using ok
    have alive : g ∉ d.dead := fun h => dead.mp h liveG
    have cust : (g, 0) ∈ d.custody := rel.custody g liveG
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, true_or, and_self, decide_true, Bool.true_and, ite_true,
      bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
      unordered, acted, first, buried, custody, noReturning⟩ := rel
    constructor <;> simp only [World.read] <;> first | assumption | grind
  · intro bad
    have gone : g ∈ d.dead := dead.mpr (by simpa using bad)
    simp [Mon.step, scanStep, made, Mon.guard, nr, gone]

private theorem whole_iff {w : World} {d : Mon} {g : Nat} (rel : Rel w d)
    (made : g ∈ d.scan.created) : w.whole g = true ↔ g ∉ d.dead ∧ d.back g = true := by
  have dead := rel.dead g made
  simp only [World.whole, Bool.and_eq_true, decide_eq_true_eq, back_iff, List.all_eq_true]
  constructor
  · rintro ⟨live, none'⟩
    refine ⟨fun h => dead.mp h live, fun b lent => ?_⟩
    by_cases done : b ∈ d.scan.joined
    · exact done
    · obtain ⟨s, out⟩ := (rel.loan g b).mpr ⟨lent, done⟩
      exact absurd rfl (none' _ out)
  · rintro ⟨alive, back⟩
    refine ⟨by grind, ?_⟩
    rintro ⟨g', b, s⟩ out rfl
    have := (rel.loan g' b).mp ⟨s, out⟩
    exact this.2 (back b this.1)

private theorem good_write {w : World} {g : Nat} (good : Good w) (named : .create g ∈ w.facts) :
    Good (w.write g) := by
  refine good_step (ok := w.whole g) good (fs := [.write g]) rfl rfl ?_
  intro d ran rel
  have made := created_of ran named
  have whole := whole_iff rel made
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    obtain ⟨alive, back⟩ := whole.mp ok
    have liveG : g ∈ w.live := Decidable.byContradiction fun h => alive ((rel.dead g made).mpr h)
    have cust : (g, 0) ∈ d.custody := rel.custody g liveG
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, and_self, decide_true, back, Bool.and_self,
      ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
      unordered, acted, first, buried, custody, noReturning⟩ := rel
    constructor <;> simp only [World.write] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.write g) = false := by
      cases h : d.guard (.write g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
        rw [whole.mpr ⟨h.1.1, h.2⟩] at bad; cases bad
    simp [Mon.step, scanStep, made, refused]

private theorem good_drop {w : World} {g : Nat} (good : Good w) (named : .create g ∈ w.facts) :
    Good (w.drop g) := by
  refine good_step (ok := w.whole g) good (fs := [.destroy 0 g]) rfl rfl ?_
  intro d ran rel
  have made := created_of ran named
  have whole := whole_iff rel made
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    obtain ⟨alive, back⟩ := whole.mp ok
    simp only [World.whole, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at ok
    have cust : (g, 0) ∈ d.custody := rel.custody g ok.1
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, true_or, and_self, decide_true, back, Bool.and_self,
      ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
      unordered, acted, first, buried, custody, noReturning⟩ := rel
    constructor <;> simp only [World.drop] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.destroy 0 g) = false := by
      cases h : d.guard (.destroy 0 g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
        rw [whole.mpr ⟨h.1.2.1, h.2⟩] at bad; cases bad
    simp [Mon.step, scanStep, made, refused]

private theorem good_spawn {w : World} {loan : Option (Nat × Nat)} (good : Good w)
    (named : ∀ g s, loan = some (g, s) → .create g ∈ w.facts) : Good (w.spawn loan) := by
  cases loan with
  | none =>
    refine good_step (ok := true) good (fs := [.spawn w.kids]) rfl (by simp [World.spawn]) ?_
    intro d ran rel
    refine ⟨fun _ => ?_, by simp⟩
    have fresh : w.kids ∉ d.scan.spawned := fun h => by have := (rel.task _).mp h; omega
    have pos : w.kids ≠ 0 := by have := rel.first.2; omega
    have nr : d.returning = none := rel.noReturning
    rw [run_one]
    refine ⟨_, by simp only [Mon.step, scanStep, Mon.guard, nr, fresh, pos, ne_eq,
      not_false_eq_true, and_self, decide_true, Bool.true_and, ite_true, bury, transfer,
      Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
      unordered, acted, first, buried, custody, noReturning⟩ := rel
    constructor <;> simp only [World.spawn] <;> first | assumption | grind
  | some entry =>
    obtain ⟨g, share⟩ := entry
    refine good_step (ok := decide (g ∈ w.live)) good (fs := [.spawn w.kids, .lend w.kids g])
      rfl rfl ?_
    intro d ran rel
    have made := created_of ran (named g share rfl)
    have dead := rel.dead g made
    have fresh : w.kids ∉ d.scan.spawned := fun h => by have := (rel.task _).mp h; omega
    have pos : w.kids ≠ 0 := by have := rel.first.2; omega
    have unjoined : w.kids ∉ d.scan.joined := fun h => fresh (rel.joinedTask _ h)
    have idle : w.kids ∉ d.scan.acted := fun h =>
      (rel.acted _ h).elim pos fresh
    have ordered : (g, w.kids) ∉ d.scan.unordered := fun h => fresh (rel.unordered _ _ h)
    have nr : d.returning = none := rel.noReturning
    have first : d.step (.spawn w.kids) =
        some { d with scan := { d.scan with spawned := w.kids :: d.scan.spawned }
                      creating := some w.kids } := by
      simp [Mon.step, scanStep, Mon.guard, nr, fresh, pos, bury, transfer, Mon.create, Fact.returns]
    rw [run_cons, first, Option.bind_some, run_one]
    constructor
    · intro ok
      have ok : g ∈ w.live := by simpa using ok
      have alive : g ∉ d.dead := fun h => dead.mp h ok
      have cust : (g, 0) ∈ d.custody := rel.custody g ok
      refine ⟨{ d with scan := { d.scan with spawned := w.kids :: d.scan.spawned
                                             lent := (g, w.kids) :: d.scan.lent }
                       creating := none }, by
        simp [Mon.step, scanStep, made, unjoined, idle, ordered, Mon.guard, nr, alive, cust,
          bury, transfer, Mon.create, Fact.returns], ?_⟩
      obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan, loanLive, lentTask,
        unordered, acted, first, buried, custody, noReturning⟩ := rel
      constructor <;> simp only [World.spawn]
      case loan =>
        intro g' b
        simp only [List.mem_cons, Prod.mk.injEq]
        constructor
        · rintro ⟨s, ⟨rfl, rfl, _⟩ | h⟩
          · exact ⟨.inl ⟨rfl, rfl⟩, unjoined⟩
          · exact ⟨.inr ((loan g' b).mp ⟨s, h⟩).1, ((loan g' b).mp ⟨s, h⟩).2⟩
        · rintro ⟨⟨rfl, rfl⟩ | h, h'⟩
          · exact ⟨share, .inl ⟨rfl, rfl, rfl⟩⟩
          · obtain ⟨s, h⟩ := (loan g' b).mpr ⟨h, h'⟩
            exact ⟨s, .inr h⟩
      all_goals first | assumption | grind
    · intro bad
      have gone : g ∈ d.dead := dead.mpr (by simpa using bad)
      simp only [Mon.step]
      split
      · rfl
      · simp [Mon.guard, nr, gone]

/-- The reads of a child that may still act change only the record of who acted. -/
private theorem run_reads {c g : Nat} (n : Nat) : ∀ {d : Mon}, g ∈ d.scan.created →
    g ∉ d.dead → c ∈ d.scan.spawned → c ∉ d.scan.joined → (g, c) ∈ d.scan.lent →
    d.returning = none →
    ∃ acted creating', d.run (List.replicate n (.access c g)) =
        some { d with scan := { d.scan with acted := acted }, creating := creating' } ∧
      ∀ t ∈ acted, t = c ∨ t ∈ d.scan.acted := by
  induction n with
  | zero => intro d _ _ _ _ _ _; exact ⟨d.scan.acted, d.creating, rfl, fun t h => .inr h⟩
  | succ n ih =>
    intro d made alive known unjoined lent nr
    have one : d.step (.access c g) =
        some { d with scan := { d.scan with acted := c :: d.scan.acted }, creating := none } := by
      simp [Mon.step, scanStep, made, Mon.guard, nr, alive, known, unjoined, lent, bury,
        transfer, Mon.create, Fact.returns]
    obtain ⟨acted, creating', ran, all⟩ :=
      ih (d := { d with scan := { d.scan with acted := c :: d.scan.acted }, creating := none })
        made alive known unjoined lent nr
    refine ⟨acted, creating', ?_, fun t h => ?_⟩
    · rw [List.replicate_succ, run_cons, one]; exact ran
    · rcases all t h with h | h
      · exact .inl h
      · exact (List.mem_cons.mp h).imp id id

private theorem good_join {w : World} {c : Nat} {loan : Option Nat} (reads : Nat)
    (good : Good w) (child : .spawn c ∈ w.facts)
    (named : ∀ g, loan = some g → .lend c g ∈ w.facts) : Good (w.join c loan reads) := by
  refine good_step (ok := decide (c ∈ w.open_)) good (fs := joinFacts c loan reads) rfl rfl ?_
    (by cases loan <;> simp [Plain, joinFacts] <;> grind)
  intro d ran rel
  have known := spawned_of ran child
  have ended := rel.joined c known
  have nr : d.returning = none := rel.noReturning
  constructor
  · intro ok
    have ok : c ∈ w.open_ := by simpa using ok
    have unjoined : c ∉ d.scan.joined := fun h => ended.mp h ok
    have rest : ∀ acted, (∀ t ∈ acted, t = c ∨ t ∈ d.scan.acted) → Rel (w.join c loan reads)
        { d with scan := { d.scan with acted := acted, joined := c :: d.scan.joined }
                 creating := none } := by
      intro acted' all
      obtain ⟨made, dead, live, task, joined, openTask, joinedTask, loan', loanLive, lentTask,
        unordered, acted, first, buried, custody, noReturning⟩ := rel
      constructor <;> simp only [World.join]
      case loan =>
        intro g b
        simp only [List.mem_filter, decide_eq_true_eq, List.mem_cons, not_or]
        have := loan' g b
        constructor
        · rintro ⟨s, h, ne⟩
          exact ⟨(this.mp ⟨s, h⟩).1, ne, (this.mp ⟨s, h⟩).2⟩
        · rintro ⟨h, ne, h'⟩
          obtain ⟨s, h⟩ := this.mpr ⟨h, h'⟩
          exact ⟨s, h, ne⟩
      all_goals first | assumption | grind
    cases loan with
    | none =>
      refine ⟨_, ?_, rest d.scan.acted fun t h => .inr h⟩
      simp [joinFacts, run_one, Mon.step, scanStep, Mon.guard, nr, known, unjoined, bury,
        transfer, Mon.create, Fact.returns]
    | some g =>
      have lent := lent_of ran (named g rfl)
      obtain ⟨s, out⟩ := (rel.loan g c).mpr ⟨lent, unjoined⟩
      have live := rel.loanLive _ _ _ out
      have made := rel.live g live
      have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h live
      have cust : (g, 0) ∈ d.custody := rel.custody g live
      obtain ⟨acted, creating', took, all⟩ := run_reads reads made alive known unjoined lent nr
      refine ⟨_, ?_, rest acted all⟩
      rw [joinFacts, LivenessMonitor.run_append, took]
      simp [Mon.run, Mon.step, scanStep, Mon.guard, nr, known, unjoined, bury, made, lent, alive,
        cust, transfer, Mon.create, Fact.returns]
  · intro bad
    have done : c ∈ d.scan.joined := ended.mpr (by simpa using bad)
    have refused : d.step (.join c) = none := by
      simp [Mon.step, scanStep, Mon.guard, nr, done]
    cases loan with
    | none => rw [joinFacts, run_one, refused]
    | some g =>
      cases reads with
      | zero => simp [joinFacts, Mon.run, refused]
      | succ n =>
        have zero : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
        have stop : d.step (.access c g) = none := by
          simp only [Mon.step]
          split
          · rfl
          · simp [Mon.guard, nr, done, zero]
        simp [joinFacts, List.replicate_succ, Mon.run, stop]

/-! ## Every path keeps the relation -/

def OutOk (facts : List Fact) : Out → Prop
  | (.fell, w) => facts <+: w.facts ∧ Good w
  | (.left, w) => ∃ w' : World, Good w' ∧ w = w'.leave
  | (.stuck, _) => True

private theorem outOk_mono {a b : List Fact} {o : Out} (h : a <+: b) (ok : OutOk b o) :
    OutOk a o := by
  obtain ⟨stop, w⟩ := o
  cases stop
  · exact ⟨h.trans ok.1, ok.2⟩
  · exact ok
  · trivial

private theorem after_ok {facts : List Fact} {outs : List Out} {rest : Code}
    {next : World → List Out} (first : ∀ o ∈ outs, OutOk facts o)
    (then_ : ∀ w, facts <+: w.facts → Good w → ∀ o ∈ next w, OutOk w.facts o) :
    ∀ o ∈ after outs rest next, OutOk facts o := by
  intro o h
  unfold after at h
  split at h
  · simp only [List.mem_singleton] at h; subst h; trivial
  · obtain ⟨⟨stop, w⟩, m, h⟩ := List.mem_flatMap.mp h
    have ok := first _ m
    cases stop
    · exact outOk_mono ok.1 (then_ w ok.1 ok.2 o h)
    all_goals
      simp only [reduceCtorEq, ite_false, List.mem_singleton] at h
      subst h; exact ok

private theorem capture_named {env : Env} {facts : List Fact} (ok : EnvOk env facts)
    (params : List Param) : ∀ {args : List Arg} {loans : List (Nat × Nat)},
      capture env params args = some loans → ∀ g s, (g, s) ∈ loans → .create g ∈ facts := by
  induction params with
  | nil =>
    intro args loans h g s m
    cases args <;> simp only [capture, reduceCtorEq, Option.some.injEq] at h
    subst h; cases m
  | cons p params ih =>
    intro args loans h g s m
    cases p <;> cases args <;> try simp [capture] at h
    all_goals rename_i a args
    all_goals cases a <;> simp only [capture, reduceCtorEq] at h
    · split at h
      · exact ih h g s m
      · cases h
    · split at h
      · rename_i g' is
        split at h
        rotate_left
        · cases h
        simp only [Option.map_eq_some_iff] at h
        obtain ⟨rest, h, rfl⟩ := h
        rcases List.mem_cons.mp m with eq | m
        · cases eq; exact found ok is
        · exact ih h g s m
      · cases h

private theorem create_ok {sigs : List Signature} {env : Env} {facts : List Fact} {s w c : Nat}
    {args : List Arg} {loan : Option (Nat × Nat)} {handle : Binding} (ok : EnvOk env facts)
    (h : create sigs env s w args c = some (loan, handle)) :
    (∀ g n, loan = some (g, n) → .create g ∈ facts) ∧
      ∃ reads ty, handle = .handle c (loan.map Prod.fst) reads ty := by
  unfold create at h
  split at h
  rotate_left
  · cases h
  split at h
  · cases h
  rename_i sig _
  split at h
  · cases h; exact ⟨by simp, _, _, rfl⟩
  · rename_i g n captured
    cases h
    refine ⟨?_, _, _, rfl⟩
    rintro g' n' eq
    cases eq
    exact capture_named ok sig.params captured g n (by simp)
  · cases h

private theorem spawn_facts (w : World) (loan : Option (Nat × Nat)) :
    w.facts <+: (w.spawn loan).facts ∧ .spawn w.kids ∈ (w.spawn loan).facts ∧
      ∀ g, loan.map Prod.fst = some g → .lend w.kids g ∈ (w.spawn loan).facts := by
  cases loan with
  | none => simp [World.spawn]
  | some entry => simp [World.spawn]

private theorem exec_ok (sigs : List Signature) (result : Ty) (code : Code) :
    ∀ {env : Env} {w : World}, Good w → EnvOk env w.facts →
      ∀ o ∈ exec sigs result code env w, OutOk w.facts o := by
  have stuck {facts : List Fact} {w : World} :
      ∀ o ∈ [((.stuck, w) : Out)], OutOk facts o := by
    intro o h; simp only [List.mem_singleton] at h; subst h; trivial
  have left {facts : List Fact} {w : World} (good : Good w) :
      ∀ o ∈ [((.left, w.leave) : Out)], OutOk facts o := by
    intro o h; simp only [List.mem_singleton] at h; subst h; exact ⟨w, good, rfl⟩
  induction code with
  | done =>
    intro env w good _ o h
    simp only [exec, List.mem_singleton] at h
    subst h; exact ⟨List.prefix_rfl, good⟩
  | ret v =>
    intro env w good _
    simp only [exec]; split
    · exact left good
    · exact stuck
  | raise e =>
    intro env w good _
    simp only [exec]; split
    · exact left good
    · exact stuck
  | raiseNew => intro env w good _; exact left good
  | copy x v rest ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · split
      · exact stuck
      · exact ih good (envOk_cons ok (by exact trivial))
  | read y x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      split
      · exact stuck
      · have grow : w.facts <+: (w.read g).facts := List.prefix_append _ _
        exact fun o h => outOk_mono grow (ih (good_read good (found ok is))
          (envOk_cons (envOk_mono grow ok) (by exact trivial)) o h)
    · exact stuck
  | write y x v rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      split
      · exact stuck
      · have grow : w.facts <+: (w.write g).facts := List.prefix_append _ _
        exact fun o h => outOk_mono grow (ih (good_write good (found ok is))
          (envOk_cons (envOk_mono grow ok) (by exact trivial)) o h)
    · exact stuck
  | drop x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      have grow : w.facts <+: (w.drop g).facts := List.prefix_append _ _
      exact fun o h => outOk_mono grow (ih (good_drop good (found ok is))
        (envOk_mono grow ok) o h)
    · exact stuck
  | alloc x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · have grow : w.facts <+: (w.choose (.allocation true)).create.facts :=
        List.prefix_append _ _
      intro o h
      rcases List.mem_append.mp h with h | h
      · exact outOk_mono grow (ih (good_create (good_choose _ good))
          (envOk_cons (envOk_mono grow ok) (by simp [BindingOk, World.create, World.choose])) o h)
      · exact left (good_choose _ good) o h
  | allocMatch x e yes no rest ihYes ihNo ih =>
    intro env w good ok
    have grow : w.facts <+: (w.choose (.allocation true)).create.facts := List.prefix_append _ _
    simp only [exec]
    refine after_ok ?_ fun w' grow' good' => ih good' (envOk_mono grow' ok)
    intro o h
    rcases List.mem_append.mp h with h | h
    · exact outOk_mono grow (ihYes (good_create (good_choose _ good))
        (envOk_cons (envOk_mono grow ok) (by simp [BindingOk, World.create, World.choose])) o h)
    · exact ihNo (good_choose _ good) (envOk_cons (facts := w.facts) ok (by exact trivial)) o h
  | spawn h s worker args rest ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · rename_i loan handle made
      obtain ⟨named, reads, ty, rfl⟩ := create_ok ok made
      obtain ⟨grow, born, lent⟩ := spawn_facts (w.choose (.creation true)) loan
      split
      · exact stuck
      · intro o h
        rcases List.mem_append.mp h with h | h
        · exact outOk_mono grow (ih (good_spawn (good_choose _ good) named)
            (envOk_cons (envOk_mono grow ok) (by exact ⟨born, lent⟩)) o h)
        · exact left (good_choose _ good) o h
  | spawnMatch h e s worker args yes no rest ihYes ihNo ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · rename_i loan handle made
      obtain ⟨named, reads, ty, rfl⟩ := create_ok ok made
      obtain ⟨grow, born, lent⟩ := spawn_facts (w.choose (.creation true)) loan
      refine after_ok ?_ fun w' grow' good' => ih good' (envOk_mono grow' ok)
      intro o h
      rcases List.mem_append.mp h with h | h
      · exact outOk_mono grow (ihYes (good_spawn (good_choose _ good) named)
          (envOk_cons (envOk_mono grow ok) (by exact ⟨born, lent⟩)) o h)
      · exact ihNo (good_choose _ good) (envOk_cons (facts := w.facts) ok (by exact trivial)) o h
  | join form h rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i c loan reads ty is
      obtain ⟨child, lent⟩ := found ok is
      have grow : w.facts <+: (w.join c loan reads).facts := List.prefix_append _ _
      have good' := good_join reads good child lent
      split <;> split
      · exact stuck
      · exact fun o h => outOk_mono grow (ih good' (envOk_cons (envOk_mono grow ok) (by exact trivial)) o h)
      · exact stuck
      · exact fun o h => outOk_mono grow
          (ih (good_hold c good') (envOk_cons (envOk_mono grow ok) (by exact trivial)) o h)
      · exact fun o h => outOk_mono grow (ih good' (envOk_mono grow ok) o h)
      · exact stuck
    · exact stuck
  | unwrap y r rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i c ty is
      split
      · exact stuck
      · exact ih (good_settle c good) (envOk_cons (facts := w.facts) ok (by exact trivial))
    · exact stuck
  | scope s body rest ihBody ih =>
    intro env w good ok
    simp only [exec]
    exact after_ok (ihBody good (envOk_cons (facts := w.facts) ok (by exact trivial)))
      fun w' grow' good' => ih good' (envOk_mono grow' ok)

private theorem good_start : Good {} :=
  ⟨fun _ => ⟨{}, rfl, by constructor <;> simp <;> omega⟩, by simp, by simp [Plain]⟩

/-- Leaving with everything returned is what the monitor calls closed. -/
private theorem leave_exact {w : World} (good : Good w) :
    w.leave.sound = true ↔ monitored w.leave.facts = true := by
  have facts : w.leave.facts = w.facts := rfl
  rw [facts]
  cases was : w.sound with
  | false => simp [World.leave, was, monitored, good.2.1 was]
  | true =>
    obtain ⟨d, ran, rel⟩ := good.1 was
    simp only [World.leave, was, Bool.true_and, monitored, ran, Mon.closed, Bool.and_eq_true,
      List.isEmpty_iff, List.all_eq_true, decide_eq_true_eq]
    constructor
    · rintro ⟨live, open'⟩
      exact ⟨fun c h => (rel.joined c h).mpr (by simp [open']),
        fun g h => (rel.dead g h).mpr (by simp [live])⟩
    · rintro ⟨joined, dead⟩
      refine ⟨List.eq_nil_iff_forall_not_mem.mpr fun g h => ?_,
        List.eq_nil_iff_forall_not_mem.mpr fun c h => ?_⟩
      · exact (rel.dead g (rel.live g h)).mp (dead g (rel.live g h)) h
      · exact (rel.joined c (rel.openTask c h)).mp (joined c (rel.openTask c h)) h

/-! ## The theorems -/

private theorem lowered_paths {p : Program} {l : Lowered} (h : lower p = some l) :
    ∀ w ∈ l.paths, ∃ w', Good w' ∧ w = w'.leave := by
  unfold lower at h
  split at h
  · cases h
  rename_i sigs _
  split at h
  rotate_left
  · cases h
  rename_i all
  cases h
  intro w m
  obtain ⟨⟨stop, w'⟩, here, rfl⟩ := List.mem_map.mp m
  have ok := exec_ok sigs p.result p.body good_start (env := {}) (by simp [EnvOk]) _ here
  have stop_ := all.2 _ here
  simp only at stop_
  subst stop_
  exact ok

/-- **A path satisfies the ledger's lifetime rules exactly when the event
checker admits its events.** Both directions, for every path of every program
the frontend takes, accepted or not. -/
theorem path_sound_iff_admitted {p : Program} {l : Lowered} (h : lower p = some l) {w : World}
    (path : w ∈ l.paths) : w.sound = true ↔ decideFacts w.facts = .admitted := by
  obtain ⟨w', good, rfl⟩ := lowered_paths h w path
  rw [leave_exact good, monitored_iff_admitted (facts := w'.leave.facts)]

/-- No path of the fragment moves a generation into a worker. -/
theorem path_is_plain {p : Program} {l : Lowered} (h : lower p = some l) {w : World}
    (path : w ∈ l.paths) : Plain w.facts := by
  obtain ⟨w', good, rfl⟩ := lowered_paths h w path
  exact good.2.2

theorem accepted_program_is_admitted {p : Program} {l : Lowered} (h : lower p = some l)
    (accepted : l.accepted = true) : ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  intro w path
  have := List.all_eq_true.mp accepted w path
  simp only [Bool.and_eq_true] at this
  exact (path_sound_iff_admitted h path).mp this.1

/-- **Every path of an accepted program passes the event checker**, on the
phase program the Rust route hands it. -/
theorem accepted_program_is_certified {p : Program} {l : Lowered} (h : lower p = some l)
    (accepted : l.accepted = true) : ∀ w ∈ l.paths,
      (Lifetime.run (LivenessPhases.program w.facts).initial
        (LivenessPhases.program w.facts).events).isSome = true ∧
      ∃ certificate, check (LivenessPhases.program w.facts).state = some certificate ∧
        certificate.premises = [.initialAuthorityAndUniqueLifetimeIds] := by
  intro w path
  have ok := accepted_program_is_admitted h accepted w path
  obtain ⟨c, checked, _, premises⟩ := LivenessPhases.admitted_program_is_certified ok
  exact ⟨LivenessPhases.admitted_program_replays ok, c, checked, premises⟩

/-- No path of an accepted program names a destroyed generation again. -/
theorem accepted_program_has_no_use_after_destroy {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    (before between after : List Fact) (t g : Nat) (f : Fact) (uses : f.uses = some g) :
    w.facts ≠ before ++ .destroy t g :: (between ++ f :: after) := by
  intro eq
  have ok := accepted_program_is_admitted h accepted w path
  rw [eq] at ok
  exact use_after_destroy_is_never_admitted before between after t g uses ok

/-- **A generation is destroyed only when quiescent**, and only by the entry:
every child it was ever lent to is joined before. -/
theorem accepted_program_destroys_quiescent {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    (before after : List Fact) (g b : Nat) (borrower : b ≠ 0)
    (split_ : w.facts = before ++ .destroy 0 g :: after) (lent : .lend b g ∈ w.facts) :
    .join b ∈ before := by
  have ok := accepted_program_is_admitted h accepted w path
  rw [split_] at ok lent
  exact destroy_waits_for_every_borrower before after g b borrower lent ok

/-- No path of an accepted program leaves a generation alive. -/
theorem accepted_program_destroys_every_generation {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    {g : Nat} (created : .create g ∈ w.facts) : ∃ t, .destroy t g ∈ w.facts :=
  admitted_generation_has_its_destroy
    (accepted_program_is_admitted h accepted w path) created

/-- **What a refusal by a lifetime rule means**: some path is one the event
checker refuses too. -/
theorem unsound_program_has_refused_path {p : Program} {l : Lowered} (h : lower p = some l)
    (unsound : l.sound = false) : ∃ w ∈ l.paths, decideFacts w.facts ≠ .admitted := by
  simp only [Lowered.sound, List.all_eq_false] at unsound
  obtain ⟨w, path, bad⟩ := unsound
  exact ⟨w, path, fun ok => bad ((path_sound_iff_admitted h path).mpr ok)⟩

/-- The same for the check the Rust route runs: a program is free of lifetime
violations exactly when every path is inside the windows, reads only what was
lent, and has a phase program `Concurrency.check` certifies. -/
theorem sound_iff_certified {p : Program} {l : Lowered} (h : lower p = some l) :
    l.sound = true ↔ ∀ w ∈ l.paths, (∃ s, scan {} w.facts = .ok s) ∧
      authorized w.facts = true ∧
      (check (LivenessPhases.program w.facts).state).isSome = true := by
  simp only [Lowered.sound, List.all_eq_true]
  exact forall_congr' fun w => ⟨fun ok path =>
      LivenessPhases.admitted_iff_certified.mp ((path_sound_iff_admitted h path).mp (ok path)),
    fun ok path =>
      (path_sound_iff_admitted h path).mpr (LivenessPhases.admitted_iff_certified.mpr
        (ok path))⟩

/-- What a refused program means in full: a path the event checker refuses, or
every path admitted and one that breaks a share or join-Result rule. -/
theorem refused_program {p : Program} {l : Lowered} (h : lower p = some l)
    (refused : l.accepted = false) :
    (∃ w ∈ l.paths, decideFacts w.facts ≠ .admitted) ∨
      ((∀ w ∈ l.paths, decideFacts w.facts = .admitted) ∧ ∃ w ∈ l.paths, w.within = false) := by
  cases sound : l.sound with
  | false => exact .inl (unsound_program_has_refused_path h sound)
  | true =>
    have all := List.all_eq_true.mp sound
    refine .inr ⟨fun w path => (path_sound_iff_admitted h path).mp (all w path), ?_⟩
    simp only [Lowered.accepted, List.all_eq_false, Bool.and_eq_true, not_and,
      Bool.not_eq_true] at refused
    obtain ⟨w, path, bad⟩ := refused
    exact ⟨w, path, bad (all w path)⟩

/-- Among programs that keep the share and Result rules, acceptance is exactly
admission of every path. -/
theorem accepted_iff_admitted {p : Program} {l : Lowered} (h : lower p = some l)
    (within : ∀ w ∈ l.paths, w.within = true) :
    l.accepted = true ↔ ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  refine ⟨accepted_program_is_admitted h, fun all => ?_⟩
  simp only [Lowered.accepted, List.all_eq_true, Bool.and_eq_true]
  exact fun w path => ⟨(path_sound_iff_admitted h path).mpr (all w path), within w path⟩

/-! ## The plain converse is false -/

/-- `fn w(p: borrow<Buffer>) -> i32 { let v = qcore_buffer_read(p); return v; }` -/
def reader : Worker := ⟨[(0, .loan)], [.read 1 0], .i32, some (.var 1)⟩

/-- `let x = new?; thread scope s { body } drop x; return 1;`: names 0 and 1. -/
def inScope (body : Code) : Program :=
  ⟨[reader], .i32, .alloc 0 (.scope 1 body (.drop 0 (.ret (some (.lit .i32)))))⟩

/-- Create a reader of `x` as `h`; on failure go on without it. -/
def reading (h x share : Nat) (then_ : Code) : Code :=
  .spawnMatch h 9 1 0 [.loan x share] then_ .done .done

/-- `let y = join move h?;` -/
def joining (y h : Nat) (rest : Code) : Code := .join (.take y) h rest

/-- Three readers of one Buffer at once: the task checker's limit is two. -/
def thirdReader : Program :=
  inScope (reading 2 0 1
    (.spawnMatch 3 9 1 0 [.loan 0 1]
      (.spawnMatch 4 9 1 0 [.loan 0 1] (joining 7 4 .done) .done (joining 6 3 .done))
      .done (joining 5 2 .done)))

/-- Two readers that together ask for one more than the full share. -/
def oversubscribed : Program :=
  inScope (reading 2 0 1024
    (.spawnMatch 3 9 1 0 [.loan 0 1] (joining 6 3 .done) .done (joining 5 2 .done)))

/-- Two different Buffers lent at once: shares are counted per Buffer. -/
def twoBuffersLent : Program :=
  ⟨[reader], .i32, .alloc 0 (.allocMatch 8 9
    (.scope 1 (reading 2 0 1
        (.spawnMatch 3 9 1 0 [.loan 8 1] (joining 6 3 .done) .done (joining 5 2 .done)))
      (.drop 8 .done))
    .done (.drop 0 (.ret (some (.lit .i32)))))⟩

/-- `let r = join move h;` and `r` never unwrapped. -/
def leakedResult : Program := inScope (reading 2 0 1 (.join (.hold 5) 2 .done))

/-- **The plain converse is false.** Each program is refused although every
path passes the event checker. The events carry no share and no Result, so no
event checker over them could refuse these three and take their neighbours. -/
theorem acceptance_is_stricter :
    ∀ p ∈ [thirdReader, oversubscribed, leakedResult],
      ∃ l, lower p = some l ∧ l.accepted = false ∧
        ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  have run : ∀ p ∈ [thirdReader, oversubscribed, leakedResult],
      (match lower p with
        | none => false
        | some l => !l.accepted && l.paths.all fun w => decide (decideFacts w.facts = .admitted))
        = true := by decide
  intro p m
  have h := run p m
  split at h
  · cases h
  · rename_i l lowered
    simp only [Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true, decide_eq_true_eq] at h
    exact ⟨l, lowered, h.1, h.2⟩

/-- Card **W48-QR-TASK-LEAF-SHARE-BOUNDS**: a loan of one Buffer takes nothing
from the share of another, so two Buffers lent at once are accepted. -/
theorem two_buffers_lent_accepted :
    ∃ l, lower twoBuffersLent = some l ∧ l.accepted = true :=
  ⟨_, rfl, by decide⟩

/-- The same shapes with one rule kept, so the theorems above are about
something: an accepted program with paths that lend, read and destroy. -/
theorem accepted_example :
    ∃ l, lower (inScope (reading 2 0 1 (joining 5 2 .done))) = some l ∧ l.accepted = true ∧
      l.paths.map (fun w => w.facts) =
        [[.create 1, .spawn 1, .lend 1 1, .access 1 1, .join 1, .giveBack 1 1, .destroy 0 1],
          [.create 1, .destroy 0 1], []] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> decide

/-! ## Card LIVENESS-SOURCE-TRACE-WIDER-SHAPES: moved Buffers and worker allocations

Extends the source-to-trace lowering and theorems to cover
`CONF-LIFETIME-SOURCE-SHAPES` slices 2 & 3 (now unblocked by
`LIVENESS-PHASES-CUSTODY-PROOF`, which proved `LivenessMonitor.monitored_iff_admitted`
and `LivenessPhases.admitted_iff_certified` for all fact lists):

1. Moved `i32` `Buffer` parameters (`Param.owned` / `Arg.move`), worker writes &
   drops (`WorkerStep.write`, `WorkerStep.drop`), `Buffer` return/move-back on
   `join`, and a `World` custody ledger tracking which task (`0` for root or
   child `c`) holds each live generation.
2. Worker-allocated `Buffer`s (`workerCreate`), worker branching allocations
   (`WorkerStep.alloc`, `WorkerStep.allocMatch`), and workers raising a unit
   error (`WorkerStep.raise`, `WorkerStep.raiseNew`, `Code.tryOutcome` join edge).
3. `Wider.path_sound_iff_admitted` and `Wider.accepted_program_is_certified`
   (plus custody corollaries) proved for every program of the extended grammar. -/

namespace Wider

/-- A worker returns either a scalar or an owned `i32` `Buffer`. -/
inductive ResultTy where
  | scalar (ty : Ty)
  | buffer
  deriving DecidableEq, Repr

/-- Worker parameter: a scalar, a shared read loan, or a moved owned `Buffer`. -/
inductive Param where
  | scalar (ty : Ty)
  | loan
  | owned
  deriving DecidableEq, Repr

/-- A worker block: supports reading loans/owned Buffers, writing/dropping owned
Buffers, copying scalars, allocating Buffers (sequential or matched), returning
a scalar or owned Buffer, and raising a unit error. -/
inductive WorkerStep where
  | done
  | ret (v : Option Value)
  | raise (e : Nat)
  | raiseNew
  | copy (y : Nat) (v : Value) (rest : WorkerStep)
  | read (y p : Nat) (rest : WorkerStep)
  | write (y p : Nat) (v : Value) (rest : WorkerStep)
  | drop (p : Nat) (rest : WorkerStep)
  | alloc (x : Nat) (rest : WorkerStep)
  | allocMatch (x e : Nat) (ok err rest : WorkerStep)
  deriving DecidableEq, Repr

structure Worker where
  params : List (Nat × Param)
  body : WorkerStep
  result : ResultTy
  deriving DecidableEq, Repr

inductive Arg where
  | copy (name : Nat)
  | loan (name share : Nat)
  | move (name : Nat)
  deriving DecidableEq, Repr

inductive JoinForm where
  | take (y : Nat)
  | hold (y : Nat)
  | discard
  deriving DecidableEq, Repr

/-- Extended entry block: adds `tryOutcome` for matching a held join `Result`
into its `Ok` (scalar or returned `Buffer`) and `Err` (worker raised) edges. -/
inductive Code where
  | done
  | ret (v : Option Value)
  | raise (e : Nat)
  | raiseNew
  | copy (x : Nat) (v : Value) (rest : Code)
  | read (y x : Nat) (rest : Code)
  | write (y x : Nat) (v : Value) (rest : Code)
  | drop (x : Nat) (rest : Code)
  | alloc (x : Nat) (rest : Code)
  | allocMatch (x e : Nat) (ok err rest : Code)
  | spawn (h s w : Nat) (args : List Arg) (rest : Code)
  | spawnMatch (h e s w : Nat) (args : List Arg) (ok err rest : Code)
  | join (form : JoinForm) (h : Nat) (rest : Code)
  | unwrap (y r : Nat) (rest : Code)
  | tryOutcome (y e r : Nat) (ok err rest : Code)
  | scope (s : Nat) (body rest : Code)
  deriving DecidableEq, Repr

structure Program where
  workers : List Worker
  result : Ty
  body : Code
  deriving DecidableEq, Repr

/-! ### Worker path lowering -/

/-- A Buffer reference inside a worker path: either parameter `idx` or the
`idx`-th Buffer allocated by the worker on this path. -/
inductive BufRef where
  | param (idx : Nat)
  | made (idx : Nat)
  deriving DecidableEq, Repr

inductive WorkerOp where
  | create (idx : Nat)
  | read (buf : BufRef)
  | write (buf : BufRef)
  | drop (buf : BufRef)
  deriving DecidableEq, Repr

inductive WorkerEnd (α : Type) where
  | value (buf : Option α)
  | error
  deriving DecidableEq, Repr

structure WorkerPath where
  allocs : List Bool := []
  made : Nat := 0
  ops : List WorkerOp := []
  end_ : WorkerEnd BufRef
  deriving DecidableEq, Repr

structure WorkerSig where
  params : List Param
  result : ResultTy
  paths : List WorkerPath
  deriving DecidableEq, Repr

inductive WBinding where
  | scalar (ty : Ty)
  | loan (buf : BufRef)
  | owned (buf : BufRef)
  | error
  deriving DecidableEq, Repr

structure WEnv where
  vars : List (Nat × WBinding) := []
  block : List Nat := []
  deriving DecidableEq, Repr

def WEnv.scalar (env : WEnv) : Value → Option Ty
  | .lit ty => if ty = .unit then none else some ty
  | .var name =>
      match find env.vars name with
      | some (.scalar ty) => some ty
      | _ => none

def WEnv.buf (env : WEnv) (name : Nat) : Option BufRef :=
  match find env.vars name with
  | some (.loan b) | some (.owned b) => some b
  | _ => none

def WEnv.bind (env : WEnv) (x : Nat) (b : WBinding) : WEnv :=
  { vars := (x, b) :: env.vars, block := x :: env.block }

def WEnv.arm (env : WEnv) (x : Nat) (b : WBinding) : WEnv :=
  { vars := (x, b) :: env.vars, block := [x] }

structure WState where
  allocs : List Bool := []
  made : Nat := 0
  ops : List WorkerOp := []
  deriving DecidableEq, Repr

def WState.choose (st : WState) (ok : Bool) : WState :=
  { st with allocs := st.allocs ++ [ok] }

def WState.create (st : WState) : WState :=
  { st with ops := st.ops ++ [.create st.made], made := st.made + 1 }

def WState.push (st : WState) (op : WorkerOp) : WState :=
  { st with ops := st.ops ++ [op] }

inductive WStop where
  | fell
  | done (end_ : WorkerEnd BufRef)
  | stuck
  deriving DecidableEq, Repr

abbrev WOut := WStop × WState

def wAfter (outs : List WOut) (rest : WorkerStep) (next : WState → List WOut) : List WOut :=
  if rest ≠ .done ∧ ∀ o ∈ outs, o.1 ≠ .fell then [(.stuck, {})]
  else outs.flatMap fun o => if o.1 = .fell then next o.2 else [o]

def execWorker (result : ResultTy) : WorkerStep → WEnv → WState → List WOut
  | .done, _, st => [(.fell, st)]
  | .ret v, env, st =>
      match result with
      | .scalar ty =>
          if returns env.scalar ty v then [(.done (.value none), st)] else [(.stuck, st)]
      | .buffer =>
          match v with
          | some (.var x) =>
              match env.buf x with
              | some b => [(.done (.value (some b)), st)]
              | none => [(.stuck, st)]
          | _ => [(.stuck, st)]
  | .raise e, env, st =>
      if find env.vars e = some .error then [(.done .error, st)] else [(.stuck, st)]
  | .raiseNew, _, st => [(.done .error, st)]
  | .copy y v rest, env, st =>
      match env.scalar v with
      | none => [(.stuck, st)]
      | some ty =>
          if y ∈ env.block then [(.stuck, st)]
          else execWorker result rest (env.bind y (.scalar ty)) st
  | .read y p rest, env, st =>
      match env.buf p with
      | none => [(.stuck, st)]
      | some b =>
          if y ∈ env.block then [(.stuck, st)]
          else execWorker result rest (env.bind y (.scalar .i32)) (st.push (.read b))
  | .write y p v rest, env, st =>
      match env.buf p with
      | none => [(.stuck, st)]
      | some b =>
          if y ∈ env.block ∨ env.scalar v ≠ some .i32 then [(.stuck, st)]
          else execWorker result rest (env.bind y (.scalar .unit)) (st.push (.write b))
  | .drop p rest, env, st =>
      match env.buf p with
      | none => [(.stuck, st)]
      | some b => execWorker result rest env (st.push (.drop b))
  | .alloc x rest, env, st =>
      if x ∈ env.block then [(.stuck, st)]
      else
        execWorker result rest (env.bind x (.owned (.made st.made)))
          (st.choose true).create ++
        [(.done .error, st.choose false)]
  | .allocMatch x e ok err rest, env, st =>
      wAfter
        (execWorker result ok (env.arm x (.owned (.made st.made))) (st.choose true).create ++
          execWorker result err (env.arm e .error) (st.choose false))
        rest (execWorker result rest env)

def initWVars (idx : Nat) : List (Nat × Param) → List (Nat × WBinding)
  | [] => []
  | (name, .scalar ty) :: rest => (name, .scalar ty) :: initWVars (idx + 1) rest
  | (name, .loan) :: rest => (name, .loan (.param idx)) :: initWVars (idx + 1) rest
  | (name, .owned) :: rest => (name, .owned (.param idx)) :: initWVars (idx + 1) rest

def Worker.signature (w : Worker) : Option WorkerSig :=
  if (w.params.map Prod.fst).Nodup ∧ ∀ p ∈ w.params, p.2 ≠ .scalar .unit then
    let outs := execWorker w.result w.body ⟨initWVars 0 w.params, []⟩ {}
    let paths := outs.filterMap fun
      | (.done end_, st) => some ⟨st.allocs, st.made, st.ops, end_⟩
      | _ => none
    if paths.length = outs.length then
      some ⟨w.params.map Prod.snd, w.result, paths⟩
    else none
  else none

def signatures : List Worker → Option (List WorkerSig)
  | [] => some []
  | w :: rest =>
      match w.signature, signatures rest with
      | some sig, some sigs => some (sig :: sigs)
      | _, _ => none

/-! ### The extended ledger of one path -/

inductive Choice where
  | allocation (succeeded : Bool)
  | creation (succeeded : Bool)
  | workerAllocation (task : Nat) (succeeded : Bool)
  deriving DecidableEq, Repr

structure World where
  facts : List Fact := []
  choices : List Choice := []
  /-- Next generation and next child task id. -/
  gens : Nat := 1
  kids : Nat := 1
  /-- Live generations and their current custodian (`0` = root, `c` = child `c`). -/
  custody : List (Nat × Nat) := []
  /-- Active read loans: `(generation, child, share)`. -/
  loans : List (Nat × Nat × Nat) := []
  /-- Unjoined children. -/
  open_ : List Nat := []
  /-- Unsettled join Results. -/
  held : List Nat := []
  /-- Every lifetime rule held so far. -/
  sound : Bool := true
  /-- Every share and join-Result rule held so far. -/
  within : Bool := true
  deriving DecidableEq, Repr

def World.choose (w : World) (c : Choice) : World :=
  { w with choices := w.choices ++ [c] }

def World.chooseMany (w : World) (cs : List Choice) : World :=
  { w with choices := w.choices ++ cs }

/-- A live Buffer held by the root with no active loan out. -/
def World.rootWhole (w : World) (g : Nat) : Bool :=
  decide ((g, 0) ∈ w.custody) && w.loans.all fun l => decide (l.1 ≠ g)

def World.create (w : World) : World :=
  { w with facts := w.facts ++ [.create w.gens]
           gens := w.gens + 1
           custody := (w.gens, 0) :: w.custody }

def World.read (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.access 0 g]
           sound := w.sound && decide ((g, 0) ∈ w.custody) }

def World.write (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.write g]
           sound := w.sound && w.rootWhole g }

def World.drop (w : World) (g : Nat) : World :=
  { w with facts := w.facts ++ [.destroy 0 g]
           sound := w.sound && w.rootWhole g
           custody := w.custody.filter fun e => decide (e.1 ≠ g) }

/-- One more share of `g` fits, decided per Buffer as in the first model. -/
def World.fits (w : World) (g share : Nat) : Bool :=
  let own := w.loans.filter fun l => decide (l.1 = g)
  decide (own.length < 2) && decide ((own.map fun l => l.2.2).sum + share ≤ fullShare)

def World.spawnStart (w : World) : World :=
  { w with facts := w.facts ++ [.spawn w.kids]
           kids := w.kids + 1
           open_ := w.kids :: w.open_ }

def World.moveOne (w : World) (c g : Nat) : World :=
  { w with facts := w.facts ++ [.move c g]
           custody := (g, c) :: w.custody.filter fun e => decide (e.1 ≠ g)
           sound := w.sound && w.rootWhole g }

def World.moveMany (w : World) (c : Nat) : List Nat → World
  | [] => w
  | g :: rest => (w.moveOne c g).moveMany c rest

def World.lendOne (w : World) (c g share : Nat) : World :=
  { w with facts := w.facts ++ [.lend c g]
           loans := (g, c, share) :: w.loans
           sound := w.sound && decide ((g, 0) ∈ w.custody)
           within := w.within && w.fits g share }

def World.spawn (w : World) (moved : List Nat) (loan : Option (Nat × Nat)) : World :=
  let c := w.kids
  let w1 := w.spawnStart.moveMany c moved
  match loan with
  | none => w1
  | some (g, share) => w1.lendOne c g share

def World.workerCreate (w : World) (c g : Nat) : World :=
  { w with facts := w.facts ++ [.workerCreate c g]
           gens := w.gens + 1
           custody := (g, c) :: w.custody
           sound := w.sound && decide (c ∈ w.open_) }

def World.workerRead (w : World) (c g : Nat) : World :=
  { w with facts := w.facts ++ [.access c g]
           sound := w.sound && decide (c ∈ w.open_) &&
             (decide ((g, c) ∈ w.custody) || w.loans.any fun l => decide (l.1 = g ∧ l.2.1 = c)) }

def World.workerWrite (w : World) (c g : Nat) : World :=
  { w with facts := w.facts ++ [.workerWrite c g]
           sound := w.sound && decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody) }

def World.workerDrop (w : World) (c g : Nat) : World :=
  { w with facts := w.facts ++ [.destroy c g]
           custody := w.custody.filter fun e => decide (e.1 ≠ g)
           sound := w.sound && decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody) }

def resolveBuf (base : Nat) (captured : List (Option Nat)) : BufRef → Nat
  | .param idx => (captured[idx]?.join).getD 0
  | .made idx => base + idx

def World.runWorkerOps (w : World) (c base : Nat) (captured : List (Option Nat)) :
    List WorkerOp → World
  | [] => w
  | .create idx :: rest => (w.workerCreate c (base + idx)).runWorkerOps c base captured rest
  | .read b :: rest =>
      (w.workerRead c (resolveBuf base captured b)).runWorkerOps c base captured rest
  | .write b :: rest =>
      (w.workerWrite c (resolveBuf base captured b)).runWorkerOps c base captured rest
  | .drop b :: rest =>
      (w.workerDrop c (resolveBuf base captured b)).runWorkerOps c base captured rest

def finishJoinFacts (c : Nat) (retBuf loan : Option Nat) : List Fact :=
  (match retBuf with | some g => [.moveBack c g] | none => []) ++
  [.join c] ++
  (match loan with | some lg => [.giveBack c lg] | none => [])

def World.finishJoin (w : World) (c : Nat) (retBuf loan : Option Nat) : World :=
  match retBuf with
  | none =>
      { w with facts := w.facts ++ finishJoinFacts c none loan
               open_ := w.open_.filter fun c' => decide (c' ≠ c)
               loans := w.loans.filter fun l => decide (l.2.1 ≠ c)
               sound := w.sound && decide (c ∈ w.open_) }
  | some g =>
      { w with facts := w.facts ++ finishJoinFacts c (some g) loan
               custody := (g, 0) :: w.custody.filter fun e => decide (e.1 ≠ g)
               open_ := w.open_.filter fun c' => decide (c' ≠ c)
               loans := w.loans.filter fun l => decide (l.2.1 ≠ c)
               sound := w.sound && decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody) }

def World.join (w : World) (c : Nat) (captured : List (Option Nat)) (ops : List WorkerOp)
    (end_ : WorkerEnd BufRef) (loan : Option Nat) : World × WorkerEnd Nat :=
  let base := w.gens
  let w1 := w.runWorkerOps c base captured ops
  let resolvedEnd : WorkerEnd Nat := match end_ with
    | .value none => .value none
    | .value (some b) => .value (some (resolveBuf base captured b))
    | .error => .error
  let retBuf : Option Nat := match resolvedEnd with
    | .value (some g) => some g
    | _ => none
  (w1.finishJoin c retBuf loan, resolvedEnd)

def World.hold (w : World) (c : Nat) : World := { w with held := c :: w.held }

def World.settle (w : World) (c : Nat) : World :=
  { w with held := w.held.erase c, within := w.within && decide (c ∈ w.held) }

def World.leave (w : World) : World :=
  { w with sound := w.sound && w.custody.isEmpty && w.open_.isEmpty
           within := w.within && w.held.isEmpty }

/-! ### Extended entry lowering -/

inductive Binding where
  | scalar (ty : Ty)
  | buffer (g : Nat)
  | handle (child : Nat) (loan : Option Nat) (captured : List (Option Nat))
      (path : WorkerPath) (result : ResultTy)
  | result (child : Nat) (result : ResultTy) (end_ : WorkerEnd Nat)
  | error
  | scope (depth : Nat)
  deriving DecidableEq, Repr

structure Env where
  vars : List (Nat × Binding) := []
  block : List Nat := []
  depth : Nat := 0
  deriving DecidableEq, Repr

def Env.scalar (env : Env) : Value → Option Ty
  | .lit ty => if ty = .unit then none else some ty
  | .var name =>
      match find env.vars name with
      | some (.scalar ty) => some ty
      | _ => none

def Env.bind (env : Env) (x : Nat) (b : Binding) : Env :=
  { env with vars := (x, b) :: env.vars, block := x :: env.block }

def Env.arm (env : Env) (x : Nat) (b : Binding) : Env :=
  { env with vars := (x, b) :: env.vars, block := [x] }

def Env.enter (env : Env) (s : Nat) : Env :=
  ⟨(s, .scope (env.depth + 1)) :: env.vars, [s], env.depth + 1⟩

/-- Match arguments against worker parameters, returning `(captured, moved, loans)`. -/
def capture (env : Env) :
    List Param → List Arg → Option (List (Option Nat) × List Nat × List (Nat × Nat))
  | [], [] => some ([], [], [])
  | .scalar ty :: params, .copy name :: args =>
      if find env.vars name = some (.scalar ty) then
        (capture env params args).map fun (cap, moved, loans) => (none :: cap, moved, loans)
      else none
  | .loan :: params, .loan name share :: args =>
      match find env.vars name with
      | some (.buffer g) =>
          if 0 < share ∧ share ≤ fullShare then
            (capture env params args).map fun (cap, moved, loans) =>
              (some g :: cap, moved, (g, share) :: loans)
          else none
      | _ => none
  | .owned :: params, .move name :: args =>
      match find env.vars name with
      | some (.buffer g) =>
          (capture env params args).map fun (cap, moved, loans) =>
            (some g :: cap, g :: moved, loans)
      | _ => none
  | _, _ => none

structure SpawnPlan where
  moved : List Nat
  loan : Option (Nat × Nat)
  captured : List (Option Nat)
  sig : WorkerSig
  deriving DecidableEq, Repr

def create (sigs : List WorkerSig) (env : Env) (s w : Nat) (args : List Arg) : Option SpawnPlan :=
  if 0 < env.depth ∧ find env.vars s = some (.scope env.depth) then
    match sigs[w]? with
    | none => none
    | some sig =>
        match capture env sig.params args with
        | some (cap, moved, []) => some ⟨moved, none, cap, sig⟩
        | some (cap, moved, [(g, share)]) => some ⟨moved, some (g, share), cap, sig⟩
        | _ => none
  else none

abbrev Out := Stop × World

def after (outs : List Out) (rest : Code) (next : World → List Out) : List Out :=
  if rest ≠ .done ∧ ∀ o ∈ outs, o.1 ≠ .fell then [(.stuck, {})]
  else outs.flatMap fun o => if o.1 = .fell then next o.2 else [o]

def resultBinding (res : ResultTy) (end_ : WorkerEnd Nat) : Option Binding :=
  match res, end_ with
  | .scalar ty, .value none => some (.scalar ty)
  | .buffer, .value (some g) => some (.buffer g)
  | _, _ => none

def exec (sigs : List WorkerSig) (result : Ty) : Code → Env → World → List Out
  | .done, _, w => [(.fell, w)]
  | .ret v, env, w =>
      if returns env.scalar result v then [(.left, w.leave)] else [(.stuck, w)]
  | .raise e, env, w =>
      if find env.vars e = some .error then [(.left, w.leave)] else [(.stuck, w)]
  | .raiseNew, _, w => [(.left, w.leave)]
  | .copy x v rest, env, w =>
      match env.scalar v with
      | none => [(.stuck, w)]
      | some ty =>
          if x ∈ env.block then [(.stuck, w)]
          else exec sigs result rest (env.bind x (.scalar ty)) w
  | .read y x rest, env, w =>
      match find env.vars x with
      | some (.buffer g) =>
          if y ∈ env.block then [(.stuck, w)]
          else exec sigs result rest (env.bind y (.scalar .i32)) (w.read g)
      | _ => [(.stuck, w)]
  | .write y x v rest, env, w =>
      match find env.vars x with
      | some (.buffer g) =>
          if y ∈ env.block ∨ env.scalar v ≠ some .i32 then [(.stuck, w)]
          else exec sigs result rest (env.bind y (.scalar .unit)) (w.write g)
      | _ => [(.stuck, w)]
  | .drop x rest, env, w =>
      match find env.vars x with
      | some (.buffer g) => exec sigs result rest env (w.drop g)
      | _ => [(.stuck, w)]
  | .alloc x rest, env, w =>
      if x ∈ env.block then [(.stuck, w)]
      else
        exec sigs result rest (env.bind x (.buffer w.gens))
          (w.choose (.allocation true)).create ++
        [(.left, (w.choose (.allocation false)).leave)]
  | .allocMatch x e ok err rest, env, w =>
      after
        (exec sigs result ok (env.arm x (.buffer w.gens)) (w.choose (.allocation true)).create ++
          exec sigs result err (env.arm e .error) (w.choose (.allocation false)))
        rest (exec sigs result rest env)
  | .spawn h s worker args rest, env, w =>
      match create sigs env s worker args with
      | none => [(.stuck, w)]
      | some plan =>
          if h ∈ env.block then [(.stuck, w)]
          else
            let c := w.kids
            let wSpawned := (w.choose (.creation true)).spawn plan.moved plan.loan
            let okPaths := plan.sig.paths.flatMap fun wp =>
              let wPath := wSpawned.chooseMany (wp.allocs.map (Choice.workerAllocation c))
              let handle := Binding.handle c (plan.loan.map Prod.fst) plan.captured wp plan.sig.result
              exec sigs result rest (env.bind h handle) wPath
            okPaths ++ [(.left, (w.choose (.creation false)).leave)]
  | .spawnMatch h e s worker args ok err rest, env, w =>
      match create sigs env s worker args with
      | none => [(.stuck, w)]
      | some plan =>
          let c := w.kids
          let wSpawned := (w.choose (.creation true)).spawn plan.moved plan.loan
          let okPaths := plan.sig.paths.flatMap fun wp =>
            let wPath := wSpawned.chooseMany (wp.allocs.map (Choice.workerAllocation c))
            let handle := Binding.handle c (plan.loan.map Prod.fst) plan.captured wp plan.sig.result
            exec sigs result ok (env.arm h handle) wPath
          let errPaths := exec sigs result err (env.arm e .error) (w.choose (.creation false))
          after (okPaths ++ errPaths) rest (exec sigs result rest env)
  | .join form h rest, env, w =>
      match find env.vars h with
      | some (.handle c loan captured wp res) =>
          let (w', end_) := w.join c captured wp.ops wp.end_ loan
          match form with
          | .take y =>
              if y ∈ env.block then [(.stuck, w)]
              else
                match end_ with
                | .error => [(.left, w'.leave)]
                | _ =>
                    match resultBinding res end_ with
                    | some b => exec sigs result rest (env.bind y b) w'
                    | none => [(.stuck, w)]
          | .hold y =>
              if y ∈ env.block then [(.stuck, w)]
              else exec sigs result rest (env.bind y (.result c res end_)) (w'.hold c)
          | .discard =>
              if res = .scalar .unit then exec sigs result rest env w'
              else [(.stuck, w)]
      | _ => [(.stuck, w)]
  | .unwrap y r rest, env, w =>
      match find env.vars r with
      | some (.result c res end_) =>
          if y ∈ env.block then [(.stuck, w)]
          else
            let w' := w.settle c
            match end_ with
            | .error => [(.left, w'.leave)]
            | _ =>
                match resultBinding res end_ with
                | some b => exec sigs result rest (env.bind y b) w'
                | none => [(.stuck, w)]
      | _ => [(.stuck, w)]
  | .tryOutcome y e r ok err rest, env, w =>
      match find env.vars r with
      | some (.result c res end_) =>
          let w' := w.settle c
          match end_ with
          | .error =>
              after (exec sigs result err (env.arm e .error) w') rest (exec sigs result rest env)
          | _ =>
              match resultBinding res end_ with
              | some b =>
                  after (exec sigs result ok (env.arm y b) w') rest (exec sigs result rest env)
              | none => [(.stuck, w)]
      | _ => [(.stuck, w)]
  | .scope s body rest, env, w =>
      after (exec sigs result body (env.enter s) w) rest (exec sigs result rest env)

structure Lowered where
  claimed : Bool
  paths : List World
  deriving DecidableEq, Repr

def hasCreation (facts : List Fact) : Bool :=
  facts.any fun
    | .create _ | .workerCreate _ _ => true
    | _ => false

def lower (p : Program) : Option Lowered :=
  match signatures p.workers with
  | none => none
  | some sigs =>
      let outs := exec sigs p.result p.body {} {}
      if (p.result = .i32 ∨ p.result = .unit) ∧ ∀ o ∈ outs, o.1 = .left then
        let paths := outs.map Prod.snd
        some ⟨paths.any fun w => hasCreation w.facts, paths⟩
      else none

structure Path where
  choices : List Choice
  facts : List Fact
  sound : Bool
  within : Bool
  deriving DecidableEq, Repr

structure Outcome where
  claimed : Bool
  paths : List Path
  deriving DecidableEq, Repr

def outcome (p : Program) : Option Outcome :=
  (lower p).map fun l =>
    ⟨l.claimed, l.paths.map fun w => ⟨w.choices, w.facts, w.sound, w.within⟩⟩

def Lowered.sound (l : Lowered) : Bool := l.paths.all fun w => w.sound

def Lowered.accepted (l : Lowered) : Bool := l.paths.all fun w => w.sound && w.within

/-! ### Worker path structural validity -/

def BufValid (params : List Param) (m : Nat) : BufRef → Prop
  | .param idx => params[idx]? = some .loan ∨ params[idx]? = some .owned
  | .made idx => idx < m

inductive OpsChain (params : List Param) : Nat → List WorkerOp → Nat → Prop where
  | nil (m : Nat) : OpsChain params m [] m
  | create {m m' : Nat} {rest : List WorkerOp} :
      OpsChain params (m + 1) rest m' → OpsChain params m (.create m :: rest) m'
  | read {m m' : Nat} {b : BufRef} {rest : List WorkerOp} :
      BufValid params m b → OpsChain params m rest m' → OpsChain params m (.read b :: rest) m'
  | write {m m' : Nat} {b : BufRef} {rest : List WorkerOp} :
      BufValid params m b → OpsChain params m rest m' → OpsChain params m (.write b :: rest) m'
  | drop {m m' : Nat} {b : BufRef} {rest : List WorkerOp} :
      BufValid params m b → OpsChain params m rest m' → OpsChain params m (.drop b :: rest) m'

private theorem bufValid_mono {params : List Param} {m m' : Nat} {b : BufRef}
    (h : m ≤ m') (v : BufValid params m b) : BufValid params m' b := by
  cases b with
  | param idx => exact v
  | made idx => exact Nat.lt_of_lt_of_le v h

private theorem opsChain_append {params : List Param} {m1 m2 m3 : Nat}
    {ops1 ops2 : List WorkerOp} (h1 : OpsChain params m1 ops1 m2)
    (h2 : OpsChain params m2 ops2 m3) : OpsChain params m1 (ops1 ++ ops2) m3 := by
  induction h1 with
  | nil _ => exact h2
  | create _ ih => exact .create (ih h2)
  | read v _ ih => exact .read v (ih h2)
  | write v _ ih => exact .write v (ih h2)
  | drop v _ ih => exact .drop v (ih h2)

private theorem opsChain_le {params : List Param} {m1 m2 : Nat} {ops : List WorkerOp}
    (h : OpsChain params m1 ops m2) : m1 ≤ m2 := by
  induction h with
  | nil _ => exact Nat.le_refl _
  | create _ ih => omega
  | read _ _ ih | write _ _ ih | drop _ _ ih => exact ih

def WBindingOk (params : List Param) (m : Nat) : WBinding → Prop
  | .loan b | .owned b => BufValid params m b
  | _ => True

def WEnvOk (params : List Param) (m : Nat) (env : WEnv) : Prop :=
  ∀ e ∈ env.vars, WBindingOk params m e.2

private theorem wEnvOk_mono {params : List Param} {m m' : Nat} {env : WEnv}
    (h : m ≤ m') (ok : WEnvOk params m env) : WEnvOk params m' env := by
  intro e mem
  have := ok e mem
  cases hb : e.2 with
  | scalar _ | error => trivial
  | loan b | owned b => rw [hb] at this; exact bufValid_mono h this

private theorem wEnvOk_cons {params : List Param} {m : Nat} {vars : List (Nat × WBinding)}
    {x : Nat} {b : WBinding} {blk blk' : List Nat}
    (ok : WEnvOk params m ⟨vars, blk⟩) (hb : WBindingOk params m b) :
    WEnvOk params m ⟨(x, b) :: vars, blk'⟩ := by
  intro e mem
  rcases List.mem_cons.mp mem with rfl | mem
  · exact hb
  · exact ok e mem

private theorem wEnv_buf_valid {params : List Param} {m : Nat} {env : WEnv} {x : Nat} {b : BufRef}
    (ok : WEnvOk params m env) (h : env.buf x = some b) : BufValid params m b := by
  unfold WEnv.buf at h
  cases hf : find env.vars x with
  | none => rw [hf] at h; cases h
  | some bd =>
    rw [hf] at h
    simp only [find, Option.map_eq_some_iff] at hf
    obtain ⟨e, he, rfl⟩ := hf
    have hok := ok e (List.mem_of_find?_eq_some he)
    cases hbd : e.2 with
    | scalar _ | error => rw [hbd] at h; cases h
    | loan b' | owned b' =>
      rw [hbd] at h hok
      cases h
      exact hok

def WOutOk (params : List Param) (minMade : Nat) : WOut → Prop
  | (.fell, st) => minMade ≤ st.made ∧ OpsChain params 0 st.ops st.made
  | (.done end_, st) =>
      OpsChain params 0 st.ops st.made ∧
        (∀ b, end_ = .value (some b) → BufValid params st.made b)
  | (.stuck, _) => True

private theorem wOutOk_mono {params : List Param} {m1 m2 : Nat} {o : WOut}
    (h : m1 ≤ m2) (ok : WOutOk params m2 o) : WOutOk params m1 o := by
  obtain ⟨stop, st⟩ := o
  cases stop with
  | fell => exact ⟨Nat.le_trans h ok.1, ok.2⟩
  | done _ | stuck => exact ok

private theorem wAfter_ok {params : List Param} {m0 : Nat} {outs : List WOut} {rest : WorkerStep}
    {next : WState → List WOut}
    (first : ∀ o ∈ outs, WOutOk params m0 o)
    (then_ : ∀ st, m0 ≤ st.made → OpsChain params 0 st.ops st.made →
      ∀ o ∈ next st, WOutOk params st.made o) :
    ∀ o ∈ wAfter outs rest next, WOutOk params m0 o := by
  intro o h
  unfold wAfter at h
  split at h
  · simp only [List.mem_singleton] at h; subst h; trivial
  · obtain ⟨⟨stop, st⟩, mem, h⟩ := List.mem_flatMap.mp h
    have ok := first _ mem
    cases stop with
    | fell =>
      simp only [ite_true] at h
      exact wOutOk_mono ok.1 (then_ st ok.1 ok.2 o h)
    | done _ | stuck =>
      simp only [reduceCtorEq, ite_false, List.mem_singleton] at h
      subst h; exact ok

private theorem execWorker_ok (params : List Param) (result : ResultTy) (step : WorkerStep) :
    ∀ {env : WEnv} {st : WState},
      OpsChain params 0 st.ops st.made → WEnvOk params st.made env →
      ∀ o ∈ execWorker result step env st, WOutOk params st.made o := by
  have stuck {m : Nat} {st : WState} : ∀ o ∈ [((.stuck, st) : WOut)], WOutOk params m o := by
    intro o h; simp only [List.mem_singleton] at h; subst h; trivial
  induction step with
  | done =>
    intro env st chain _ o h
    simp only [execWorker, List.mem_singleton] at h; subst h; exact ⟨Nat.le_refl _, chain⟩
  | ret v =>
    intro env st chain ok
    simp only [execWorker]
    cases result with
    | scalar ty =>
      simp only
      split
      · intro o h; simp only [List.mem_singleton] at h; subst h; exact ⟨chain, by simp⟩
      · exact stuck
    | buffer =>
      simp only
      cases v with
      | none => exact stuck
      | some val =>
        cases val with
        | lit _ => exact stuck
        | var x =>
          simp only
          cases hb : env.buf x with
          | none => exact stuck
          | some b =>
            intro o h; simp only [List.mem_singleton] at h; subst h
            refine ⟨chain, ?_⟩
            rintro b' eq; cases eq
            exact wEnv_buf_valid ok hb
  | raise e =>
    intro env st chain _
    simp only [execWorker]; split
    · intro o h; simp only [List.mem_singleton] at h; subst h; exact ⟨chain, by simp⟩
    · exact stuck
  | raiseNew =>
    intro env st chain _ o h
    simp only [execWorker, List.mem_singleton] at h; subst h; exact ⟨chain, by simp⟩
  | copy y v rest ih =>
    intro env st chain ok
    simp only [execWorker]; split
    · exact stuck
    · split
      · exact stuck
      · exact ih chain (wEnvOk_cons ok trivial)
  | read y p rest ih =>
    intro env st chain ok
    simp only [execWorker]
    cases hb : env.buf p with
    | none => exact stuck
    | some b =>
      simp only
      split
      · exact stuck
      · have chain' : OpsChain params 0 (st.push (.read b)).ops (st.push (.read b)).made :=
          opsChain_append chain (.read (wEnv_buf_valid ok hb) (.nil _))
        exact ih chain' (wEnvOk_cons (b := .scalar .i32) ok trivial)
  | write y p v rest ih =>
    intro env st chain ok
    simp only [execWorker]
    cases hb : env.buf p with
    | none => exact stuck
    | some b =>
      simp only
      split
      · exact stuck
      · have chain' : OpsChain params 0 (st.push (.write b)).ops (st.push (.write b)).made :=
          opsChain_append chain (.write (wEnv_buf_valid ok hb) (.nil _))
        exact ih chain' (wEnvOk_cons (b := .scalar .unit) ok trivial)
  | drop p rest ih =>
    intro env st chain ok
    simp only [execWorker]
    cases hb : env.buf p with
    | none => exact stuck
    | some b =>
      simp only
      have chain' : OpsChain params 0 (st.push (.drop b)).ops (st.push (.drop b)).made :=
        opsChain_append chain (.drop (wEnv_buf_valid ok hb) (.nil _))
      exact ih chain' ok
  | alloc x rest ih =>
    intro env st chain ok
    simp only [execWorker]; split
    · exact stuck
    · intro o h
      rcases List.mem_append.mp h with h | h
      · have chain' : OpsChain params 0 (st.choose true).create.ops (st.choose true).create.made :=
          opsChain_append chain (.create (.nil _))
        have ok' : WEnvOk params (st.made + 1) (env.bind x (.owned (.made st.made))) :=
          wEnvOk_cons (wEnvOk_mono (Nat.le_succ _) ok) (Nat.lt_succ_self _)
        exact wOutOk_mono (Nat.le_succ _) (ih chain' ok' o h)
      · simp only [List.mem_singleton] at h; subst h
        exact ⟨chain, by simp⟩
  | allocMatch x e yes no rest ihYes ihNo ih =>
    intro env st chain ok
    simp only [execWorker]
    refine wAfter_ok ?_ fun st' hle chain' => ih chain' (wEnvOk_mono hle ok)
    intro o h
    rcases List.mem_append.mp h with h | h
    · have chain' : OpsChain params 0 (st.choose true).create.ops (st.choose true).create.made :=
        opsChain_append chain (.create (.nil _))
      have ok' : WEnvOk params (st.made + 1) (env.arm x (.owned (.made st.made))) :=
        wEnvOk_cons (wEnvOk_mono (Nat.le_succ _) ok) (Nat.lt_succ_self _)
      exact wOutOk_mono (Nat.le_succ _) (ihYes chain' ok' o h)
    · exact ihNo (st := st.choose false) chain (wEnvOk_cons (b := .error) ok trivial) o h

private theorem initWVars_ok (ps : List (Nat × Param)) (prefix_ : List Param) :
    ∀ e ∈ initWVars prefix_.length ps,
      WBindingOk (prefix_ ++ ps.map Prod.snd) 0 e.2 := by
  induction ps generalizing prefix_ with
  | nil => intro e h; cases h
  | cons p rest ih =>
    obtain ⟨name, kind⟩ := p
    intro e h
    have assoc : prefix_ ++ (kind :: rest.map Prod.snd) =
        (prefix_ ++ [kind]) ++ rest.map Prod.snd := by simp
    have len : (prefix_ ++ [kind]).length = prefix_.length + 1 := by simp
    cases kind with
    | scalar ty =>
      rcases List.mem_cons.mp h with rfl | h
      · trivial
      · simp only [List.map_cons]; rw [assoc]; rw [← len] at h; exact ih (prefix_ ++ [.scalar ty]) e h
    | loan =>
      rcases List.mem_cons.mp h with rfl | h
      · simp [WBindingOk, BufValid]
      · simp only [List.map_cons]; rw [assoc]; rw [← len] at h; exact ih (prefix_ ++ [.loan]) e h
    | owned =>
      rcases List.mem_cons.mp h with rfl | h
      · simp [WBindingOk, BufValid]
      · simp only [List.map_cons]; rw [assoc]; rw [← len] at h; exact ih (prefix_ ++ [.owned]) e h

def WorkerSigOk (sig : WorkerSig) : Prop :=
  ∀ wp ∈ sig.paths,
    OpsChain sig.params 0 wp.ops wp.made ∧
      (∀ b, wp.end_ = .value (some b) → BufValid sig.params wp.made b)

private theorem worker_signature_ok {w : Worker} {sig : WorkerSig}
    (h : w.signature = some sig) : WorkerSigOk sig := by
  unfold Worker.signature at h
  split at h
  rotate_left
  · cases h
  simp only at h
  split at h
  rotate_left
  · cases h
  cases h
  intro wp mem
  simp only [List.mem_filterMap] at mem
  obtain ⟨o, ho, eq⟩ := mem
  have envOk : WEnvOk (w.params.map Prod.snd) 0 ⟨initWVars 0 w.params, []⟩ := by
    intro e he
    have := initWVars_ok w.params [] e he
    simpa using this
  have ok := execWorker_ok (w.params.map Prod.snd) w.result w.body (.nil 0) envOk o ho
  cases o with
  | mk stop st =>
    cases stop with
    | fell | stuck => cases eq
    | done end_ =>
      cases eq
      exact ok

private theorem signatures_ok {ws : List Worker} {sigs : List WorkerSig}
    (h : signatures ws = some sigs) : ∀ sig ∈ sigs, WorkerSigOk sig := by
  induction ws generalizing sigs with
  | nil => cases h; intro sig mem; cases mem
  | cons w rest ih =>
    unfold signatures at h
    cases hw : w.signature with
    | none => rw [hw] at h; cases h
    | some sig =>
      cases hr : signatures rest with
      | none => rw [hw, hr] at h; cases h
      | some restSigs =>
        rw [hw, hr] at h; cases h
        intro s mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact worker_signature_ok hw
        · exact ih hr s mem

/-! ### The extended ledger and the monitor -/

/-- The monitor's state after a sound path's events, read from the custody ledger. -/
structure Rel (w : World) (d : Mon) : Prop where
  made : ∀ g ∈ d.scan.created, 1 ≤ g ∧ g < w.gens
  dead : ∀ g ∈ d.scan.created, g ∈ d.dead ↔ ∀ t, (g, t) ∉ w.custody
  custody : ∀ g t, (g, t) ∈ w.custody ↔ (g, t) ∈ d.custody
  custodyCreated : ∀ g t, (g, t) ∈ w.custody → g ∈ d.scan.created
  custodySingle : ∀ g a b, (g, a) ∈ w.custody → (g, b) ∈ w.custody → a = b
  task : ∀ c, c ∈ d.scan.spawned ↔ 1 ≤ c ∧ c < w.kids
  joined : ∀ c ∈ d.scan.spawned, c ∈ d.scan.joined ↔ c ∉ w.open_
  openTask : ∀ c ∈ w.open_, c ∈ d.scan.spawned
  joinedTask : ∀ c ∈ d.scan.joined, c ∈ d.scan.spawned
  loan : ∀ g b, (∃ s, (g, b, s) ∈ w.loans) ↔ (g, b) ∈ d.scan.lent ∧ b ∉ d.scan.joined
  loanCustody : ∀ g b s, (g, b, s) ∈ w.loans → (g, 0) ∈ w.custody
  lentTask : ∀ g b, (g, b) ∈ d.scan.lent → b ∈ d.scan.spawned
  unordered : ∀ g b, (g, b) ∈ d.scan.unordered → b ∈ d.scan.spawned
  acted : ∀ t ∈ d.scan.acted, t = 0 ∨ t ∈ d.scan.spawned
  first : 1 ≤ w.gens ∧ 1 ≤ w.kids
  buried : ∀ g ∈ d.dead, g ∈ d.scan.created
  noReturning : d.returning = none

/-- The ledger's `sound` flag is the monitor's answer so far. Unlike the plain
fragment, paths here may move Buffers into workers and allocate in workers. -/
def Good (w : World) : Prop :=
  (w.sound = true → ∃ d, Mon.run {} w.facts = some d ∧ Rel w d) ∧
    (w.sound = false → Mon.run {} w.facts = none)

def CreatedIn (facts : List Fact) (g : Nat) : Prop :=
  .create g ∈ facts ∨ ∃ t, .workerCreate t g ∈ facts

private theorem createdIn_mono {a b : List Fact} {g : Nat} (h : a <+: b)
    (c : CreatedIn a g) : CreatedIn b g :=
  c.elim (fun m => .inl (h.subset m)) (fun ⟨t, m⟩ => .inr ⟨t, h.subset m⟩)

private theorem created_of_in {facts : List Fact} {d : Mon} {g : Nat}
    (ran : Mon.run {} facts = some d) (h : CreatedIn facts g) : g ∈ d.scan.created :=
  (scanned_created (run_scans ran)).mpr (.inr h)

def CapturedOk (facts : List Fact) (params : List Param) (captured : List (Option Nat)) : Prop :=
  ∀ (idx : Nat), params[idx]? = some Param.loan ∨ params[idx]? = some Param.owned →
    ∃ g, captured[idx]? = some (some g) ∧ CreatedIn facts g

private theorem capturedOk_mono {a b : List Fact} {params : List Param}
    {captured : List (Option Nat)} (h : a <+: b) (ok : CapturedOk a params captured) :
    CapturedOk b params captured := by
  intro idx hk
  obtain ⟨g, eq, cr⟩ := ok idx hk
  exact ⟨g, eq, createdIn_mono h cr⟩

def BindingOk (facts : List Fact) : Binding → Prop
  | .buffer g => CreatedIn facts g
  | .handle c loan captured wp _ =>
      .spawn c ∈ facts ∧
        (∀ g, loan = some g → .lend c g ∈ facts) ∧
        ∃ params, CapturedOk facts params captured ∧
          OpsChain params 0 wp.ops wp.made ∧
          (∀ b, wp.end_ = .value (some b) → BufValid params wp.made b)
  | .result _ _ end_ => ∀ g, end_ = .value (some g) → CreatedIn facts g
  | _ => True

def EnvOk (env : Env) (facts : List Fact) : Prop := ∀ e ∈ env.vars, BindingOk facts e.2

private theorem bindingOk_mono {a b : List Fact} {x : Binding} (h : a <+: b)
    (ok : BindingOk a x) : BindingOk b x := by
  cases x with
  | scalar _ | error | scope _ => trivial
  | buffer g => exact createdIn_mono h ok
  | handle c loan captured wp res =>
    obtain ⟨sp, ld, params, cap, ch, ev⟩ := ok
    exact ⟨h.subset sp, fun g eq => h.subset (ld g eq), params, capturedOk_mono h cap, ch, ev⟩
  | result _ _ end_ =>
    intro g eq
    exact createdIn_mono h (ok g eq)

private theorem envOk_mono {a b : List Fact} {env : Env} (h : a <+: b) (ok : EnvOk env a) :
    EnvOk env b := fun e m => bindingOk_mono h (ok e m)

private theorem envOk_cons {facts : List Fact} {vars : List (Nat × Binding)} {x : Nat}
    {b : Binding} {blk blk' : List Nat} {depth depth' : Nat}
    (ok : EnvOk ⟨vars, blk, depth⟩ facts) (new : BindingOk facts b) :
    EnvOk ⟨(x, b) :: vars, blk', depth'⟩ facts := by
  intro e m
  rcases List.mem_cons.mp m with rfl | m
  · exact new
  · exact ok e m

private theorem found {env : Env} {facts : List Fact} {x : Nat} {b : Binding}
    (ok : EnvOk env facts) (h : find env.vars x = some b) : BindingOk facts b := by
  simp only [find, Option.map_eq_some_iff] at h
  obtain ⟨e, h, rfl⟩ := h
  exact ok e (List.mem_of_find?_eq_some h)

private theorem good_step {w w' : World} {fs : List Fact} {ok : Bool} (good : Good w)
    (facts : w'.facts = w.facts ++ fs) (sound : w'.sound = (w.sound && ok))
    (keep : ∀ d, Mon.run {} w.facts = some d → Rel w d →
      (ok = true → ∃ d', d.run fs = some d' ∧ Rel w' d') ∧ (ok = false → d.run fs = none)) :
    Good w' := by
  unfold Good at good ⊢
  rw [facts, sound, LivenessMonitor.run_append]
  cases was : w.sound with
  | false => simp [good.2 was]
  | true =>
    obtain ⟨d, ran, rel⟩ := good.1 was
    simpa [ran] using keep d ran rel

private theorem good_choose {w : World} (c : Choice) (good : Good w) : Good (w.choose c) :=
  ⟨fun s => by
    obtain ⟨d, ran, r⟩ := good.1 s
    exact ⟨d, ran, r.made, r.dead, r.custody, r.custodyCreated, r.custodySingle, r.task,
      r.joined, r.openTask, r.joinedTask, r.loan, r.loanCustody, r.lentTask, r.unordered,
      r.acted, r.first, r.buried, r.noReturning⟩, good.2⟩

private theorem good_chooseMany {w : World} (cs : List Choice) (good : Good w) :
    Good (w.chooseMany cs) :=
  ⟨fun s => by
    obtain ⟨d, ran, r⟩ := good.1 s
    exact ⟨d, ran, r.made, r.dead, r.custody, r.custodyCreated, r.custodySingle, r.task,
      r.joined, r.openTask, r.joinedTask, r.loan, r.loanCustody, r.lentTask, r.unordered,
      r.acted, r.first, r.buried, r.noReturning⟩, good.2⟩

private theorem good_hold {w : World} (c : Nat) (good : Good w) : Good (w.hold c) :=
  ⟨fun s => by
    obtain ⟨d, ran, r⟩ := good.1 s
    exact ⟨d, ran, r.made, r.dead, r.custody, r.custodyCreated, r.custodySingle, r.task,
      r.joined, r.openTask, r.joinedTask, r.loan, r.loanCustody, r.lentTask, r.unordered,
      r.acted, r.first, r.buried, r.noReturning⟩, good.2⟩

private theorem good_settle {w : World} (c : Nat) (good : Good w) : Good (w.settle c) :=
  ⟨fun s => by
    obtain ⟨d, ran, r⟩ := good.1 s
    exact ⟨d, ran, r.made, r.dead, r.custody, r.custodyCreated, r.custodySingle, r.task,
      r.joined, r.openTask, r.joinedTask, r.loan, r.loanCustody, r.lentTask, r.unordered,
      r.acted, r.first, r.buried, r.noReturning⟩, good.2⟩

private theorem rootWhole_iff {w : World} {d : Mon} {g : Nat} (rel : Rel w d) :
    w.rootWhole g = true ↔ g ∉ d.dead ∧ (g, 0) ∈ d.custody ∧ d.back g = true := by
  simp only [World.rootWhole, Bool.and_eq_true, decide_eq_true_eq, back_iff, List.all_eq_true]
  constructor
  · rintro ⟨held, none'⟩
    have made := rel.custodyCreated g 0 held
    have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h 0 held
    refine ⟨alive, (rel.custody g 0).mp held, fun b lent => ?_⟩
    by_cases done : b ∈ d.scan.joined
    · exact done
    · obtain ⟨s, out⟩ := (rel.loan g b).mpr ⟨lent, done⟩
      exact absurd rfl (none' _ out)
  · rintro ⟨_, held, back⟩
    refine ⟨(rel.custody g 0).mpr held, ?_⟩
    rintro ⟨g', b, s⟩ out rfl
    have := (rel.loan g' b).mp ⟨s, out⟩
    exact this.2 (back b this.1)

private theorem workerCustody_back {w : World} {d : Mon} {g c : Nat} (rel : Rel w d)
    (held : (g, c) ∈ w.custody) (worker : c ≠ 0) : d.back g = true := by
  rw [back_iff]
  intro b lent
  by_cases done : b ∈ d.scan.joined
  · exact done
  · obtain ⟨s, out⟩ := (rel.loan g b).mpr ⟨lent, done⟩
    have rootHeld := rel.loanCustody g b s out
    exact absurd (rel.custodySingle g c 0 held rootHeld) worker

private theorem good_create {w : World} (good : Good w) : Good w.create := by
  refine good_step (ok := true) good (fs := [.create w.gens]) rfl (by simp [World.create]) ?_
  intro d ran rel
  refine ⟨fun _ => ?_, by simp⟩
  have fresh : w.gens ∉ d.scan.created := fun h => by have := rel.made _ h; omega
  have notCust : ∀ t, (w.gens, t) ∉ w.custody := fun t h => fresh (rel.custodyCreated _ _ h)
  have nr : d.returning = none := rel.noReturning
  refine ⟨_, by rw [run_one]; simp only [Mon.step, scanStep, fresh, ite_false, Mon.guard,
    nr, Bool.true_and, ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
  obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
    loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
  constructor <;> simp only [World.create] <;> first | assumption | grind

private theorem good_read {w : World} {g : Nat} (good : Good w) (named : CreatedIn w.facts g) :
    Good (w.read g) := by
  refine good_step (ok := decide ((g, 0) ∈ w.custody)) good (fs := [.access 0 g]) rfl rfl ?_
  intro d ran rel
  have made := created_of_in ran named
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    have held : (g, 0) ∈ w.custody := by simpa using ok
    have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h 0 held
    have cust : (g, 0) ∈ d.custody := (rel.custody g 0).mp held
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, true_or, and_self, decide_true, Bool.true_and, ite_true,
      bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.read] <;> first | assumption | grind
  · intro bad
    have notHeld : (g, 0) ∉ d.custody := fun h => by
      have : (g, 0) ∈ w.custody := (rel.custody g 0).mpr h
      simp [this] at bad
    have zeroNotSpawned : 0 ∉ d.scan.spawned := fun h => by have := (rel.task 0).mp h; omega
    simp [Mon.step, scanStep, made, Mon.guard, nr, notHeld, zeroNotSpawned]

private theorem good_write {w : World} {g : Nat} (good : Good w) (named : CreatedIn w.facts g) :
    Good (w.write g) := by
  refine good_step (ok := w.rootWhole g) good (fs := [.write g]) rfl rfl ?_
  intro d ran rel
  have made := created_of_in ran named
  have whole := rootWhole_iff rel (g := g)
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    obtain ⟨alive, cust, back⟩ := whole.mp ok
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, and_self, decide_true, back, Bool.and_self,
      ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.write] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.write g) = false := by
      cases h : d.guard (.write g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
        rw [whole.mpr ⟨h.1.1, h.1.2, h.2⟩] at bad; cases bad
    simp [Mon.step, scanStep, made, refused]

private theorem good_drop {w : World} {g : Nat} (good : Good w) (named : CreatedIn w.facts g) :
    Good (w.drop g) := by
  refine good_step (ok := w.rootWhole g) good (fs := [.destroy 0 g]) rfl rfl ?_
  intro d ran rel
  have made := created_of_in ran named
  have whole := rootWhole_iff rel (g := g)
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    obtain ⟨alive, cust, back⟩ := whole.mp ok
    have noLoans : ∀ b s, (g, b, s) ∉ w.loans := by
      simp only [World.rootWhole, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at ok
      intro b s mem
      exact ok.2 (g, b, s) mem rfl
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, alive, cust, not_false_eq_true, true_or, and_self, decide_true, back, Bool.and_self,
      ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.drop] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.destroy 0 g) = false := by
      cases h : d.guard (.destroy 0 g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
        rw [whole.mpr ⟨h.1.2.1, h.1.2.2, h.2⟩] at bad; cases bad
    simp [Mon.step, scanStep, made, refused]

/-- Extra state held right after `.spawn c` and during its `.move c g` list:
`c` is the currently-creating child, has not acted, and is ordered with every
generation created so far. -/
private structure CreatingRel (c : Nat) (w : World) (d : Mon) : Prop where
  rel : Rel w d
  creating : d.creating = some c
  isOpen : c ∈ w.open_
  idle : c ∉ d.scan.acted
  ordered : ∀ g, (g, c) ∉ d.scan.unordered

private def GoodCreating (c : Nat) (w : World) : Prop :=
  (w.sound = true → ∃ d, Mon.run {} w.facts = some d ∧ CreatingRel c w d) ∧
    (w.sound = false → Mon.run {} w.facts = none)

private theorem goodCreating_to_good {c : Nat} {w : World} (gc : GoodCreating c w) : Good w :=
  ⟨fun s => by obtain ⟨d, ran, cr⟩ := gc.1 s; exact ⟨d, ran, cr.rel⟩, gc.2⟩

private theorem good_spawnStart {w : World} (good : Good w) :
    GoodCreating w.kids w.spawnStart := by
  unfold GoodCreating
  simp only [World.spawnStart, LivenessMonitor.run_append]
  cases was : w.sound with
  | false => simp [good.2 was]
  | true =>
    obtain ⟨d, ran, rel⟩ := good.1 was
    have fresh : w.kids ∉ d.scan.spawned := fun h => by have := (rel.task _).mp h; omega
    have pos : w.kids ≠ 0 := by have := rel.first.2; omega
    have idle : w.kids ∉ d.scan.acted := fun h => (rel.acted _ h).elim pos fresh
    have ord : ∀ g, (g, w.kids) ∉ d.scan.unordered := fun g h => fresh (rel.unordered g _ h)
    have nr : d.returning = none := rel.noReturning
    simp only [ran, Option.bind_some, run_one, true_implies, reduceCtorEq, false_implies,
      and_true]
    refine ⟨_, by simp only [Mon.step, scanStep, Mon.guard, nr, fresh, pos, ne_eq,
      not_false_eq_true, and_self, decide_true, Bool.true_and, ite_true, bury, transfer,
      Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    refine ⟨?_, rfl, by simp, idle, ord⟩
    constructor <;> first | assumption | grind

private theorem good_moveOne {c g : Nat} {w : World} (gc : GoodCreating c w)
    (named : CreatedIn w.facts g) : GoodCreating c (w.moveOne c g) := by
  unfold GoodCreating at gc ⊢
  simp only [World.moveOne, LivenessMonitor.run_append]
  cases was : w.sound with
  | false => simp [gc.2 was]
  | true =>
    obtain ⟨d, ran, cr⟩ := gc.1 was
    have rel := cr.rel
    have made := created_of_in ran named
    have known := rel.openTask c cr.isOpen
    have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
    have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h cr.isOpen
    have whole := rootWhole_iff rel (g := g)
    have nr : d.returning = none := rel.noReturning
    have creating : d.creating = some c := cr.creating
    simp only [Bool.true_and, ran, Option.bind_some, run_one]
    cases ok : w.rootWhole g with
    | true =>
      obtain ⟨alive, cust, back⟩ := whole.mp ok
      have noLoans : ∀ b s, (g, b, s) ∉ w.loans := by
        simp only [World.rootWhole, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at ok
        intro b s mem
        exact ok.2 (g, b, s) mem rfl
      simp only [true_implies, reduceCtorEq, false_implies, and_true]
      refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
        nr, pos, known, unjoined, alive, cust, creating, ne_eq, not_false_eq_true, and_self,
        decide_true, back, Bool.and_self, ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
      obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
        loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
      refine ⟨?_, rfl, cr.isOpen, cr.idle, cr.ordered⟩
      constructor <;> first | assumption | grind
    | false =>
      have refused : d.guard (.move c g) = false := by
        cases h : d.guard (.move c g) with
        | false => rfl
        | true =>
          simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
          rw [whole.mpr ⟨h.1.2.2.2.1, h.1.2.2.2.2.1, h.2⟩] at ok; cases ok
      simp [Mon.step, scanStep, made, refused]

private theorem good_moveMany {c : Nat} (moved : List Nat) :
    ∀ {w : World}, GoodCreating c w → (∀ g ∈ moved, CreatedIn w.facts g) →
      GoodCreating c (w.moveMany c moved) := by
  induction moved with
  | nil => intro w gc _; exact gc
  | cons g rest ih =>
    intro w gc named
    have grow : w.facts <+: (w.moveOne c g).facts := List.prefix_append _ _
    exact ih (good_moveOne gc (named g (by simp))) fun g' m =>
      createdIn_mono grow (named g' (by simp [m]))

private theorem moveMany_facts (w : World) (c : Nat) (moved : List Nat) :
    w.facts <+: (w.moveMany c moved).facts := by
  induction moved generalizing w with
  | nil => exact List.prefix_rfl
  | cons g rest ih =>
    exact (List.prefix_append _ _).trans (ih (w.moveOne c g))

private theorem good_lendOne {c g share : Nat} {w : World} (gc : GoodCreating c w)
    (named : CreatedIn w.facts g) : Good (w.lendOne c g share) := by
  unfold Good
  simp only [World.lendOne, LivenessMonitor.run_append]
  cases was : w.sound with
  | false => simp [gc.2 was]
  | true =>
    obtain ⟨d, ran, cr⟩ := gc.1 was
    have rel := cr.rel
    have made := created_of_in ran named
    have known := rel.openTask c cr.isOpen
    have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h cr.isOpen
    have idle := cr.idle
    have ord := cr.ordered g
    have nr : d.returning = none := rel.noReturning
    simp only [Bool.true_and, ran, Option.bind_some, run_one]
    cases ok : decide ((g, 0) ∈ w.custody) with
    | true =>
      have held : (g, 0) ∈ w.custody := by simpa using ok
      have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h 0 held
      have cust : (g, 0) ∈ d.custody := (rel.custody g 0).mp held
      simp only [true_implies, reduceCtorEq, false_implies, and_true]
      refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false,
        known, unjoined, idle, ord, and_self, Mon.guard, nr, alive, cust,
        Bool.true_and, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
      obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
        loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
      constructor
      case loan =>
        intro g' b
        simp only [List.mem_cons, Prod.mk.injEq]
        constructor
        · rintro ⟨s, ⟨rfl, rfl, _⟩ | h⟩
          · exact ⟨.inl ⟨rfl, rfl⟩, unjoined⟩
          · exact ⟨.inr ((loan g' b).mp ⟨s, h⟩).1, ((loan g' b).mp ⟨s, h⟩).2⟩
        · rintro ⟨⟨rfl, rfl⟩ | h, h'⟩
          · exact ⟨share, .inl ⟨rfl, rfl, rfl⟩⟩
          · obtain ⟨s, h⟩ := (loan g' b).mpr ⟨h, h'⟩
            exact ⟨s, .inr h⟩
      all_goals first | assumption | grind
    | false =>
      have notHeld : (g, 0) ∉ d.custody := fun h => by
        have : (g, 0) ∈ w.custody := (rel.custody g 0).mpr h
        simp [this] at ok
      simp [Mon.step, scanStep, made, known, unjoined, idle, ord, Mon.guard, nr, notHeld]

private theorem good_spawn {w : World} {moved : List Nat} {loan : Option (Nat × Nat)}
    (good : Good w) (hMoved : ∀ g ∈ moved, CreatedIn w.facts g)
    (hLoan : ∀ g s, loan = some (g, s) → CreatedIn w.facts g) : Good (w.spawn moved loan) := by
  unfold World.spawn
  have grow1 : w.facts <+: w.spawnStart.facts := List.prefix_append _ _
  have gc1 := good_spawnStart good
  have gc2 := good_moveMany moved gc1 fun g m => createdIn_mono grow1 (hMoved g m)
  have grow2 : w.facts <+: (w.spawnStart.moveMany w.kids moved).facts :=
    grow1.trans (moveMany_facts w.spawnStart w.kids moved)
  cases loan with
  | none => exact goodCreating_to_good gc2
  | some entry =>
    obtain ⟨g, share⟩ := entry
    exact good_lendOne gc2 (createdIn_mono grow2 (hLoan g share rfl))

private theorem spawn_facts (w : World) (moved : List Nat) (loan : Option (Nat × Nat)) :
    w.facts <+: (w.spawn moved loan).facts ∧ .spawn w.kids ∈ (w.spawn moved loan).facts ∧
      ∀ g, loan.map Prod.fst = some g → .lend w.kids g ∈ (w.spawn moved loan).facts := by
  unfold World.spawn
  have p1 : w.facts <+: w.spawnStart.facts := List.prefix_append _ _
  have p2 : w.spawnStart.facts <+: (w.spawnStart.moveMany w.kids moved).facts :=
    moveMany_facts w.spawnStart w.kids moved
  have sp1 : .spawn w.kids ∈ w.spawnStart.facts := by simp [World.spawnStart]
  cases loan with
  | none =>
    exact ⟨p1.trans p2, p2.subset sp1, by simp⟩
  | some entry =>
    obtain ⟨g, share⟩ := entry
    have p3 : (w.spawnStart.moveMany w.kids moved).facts <+:
        ((w.spawnStart.moveMany w.kids moved).lendOne w.kids g share).facts :=
      List.prefix_append _ _
    refine ⟨(p1.trans p2).trans p3, (p2.trans p3).subset sp1, ?_⟩
    rintro g' eq; cases eq
    simp [World.lendOne]

/-! ### Worker step soundness lemmas -/

private theorem good_workerCreate {w : World} {c : Nat} (good : Good w)
    (child : .spawn c ∈ w.facts) : Good (w.workerCreate c w.gens) := by
  refine good_step (ok := decide (c ∈ w.open_)) good (fs := [.workerCreate c w.gens]) rfl rfl ?_
  intro d ran rel
  have known := spawned_of ran child
  have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
  have fresh : w.gens ∉ d.scan.created := fun h => by have := rel.made _ h; omega
  have notCust : ∀ t, (w.gens, t) ∉ w.custody := fun t h => fresh (rel.custodyCreated _ _ h)
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    have isOpen : c ∈ w.open_ := by simpa using ok
    have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h isOpen
    refine ⟨_, by simp only [Mon.step, scanStep, fresh, ite_false, Mon.guard, nr, pos, known,
      unjoined, ne_eq, not_false_eq_true, and_self, decide_true, Bool.true_and, ite_true,
      bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.workerCreate] <;> first | assumption | grind
  · intro bad
    have done : c ∈ d.scan.joined := (rel.joined c known).mpr (by simpa using bad)
    simp [Mon.step, scanStep, fresh, Mon.guard, nr, done]

private theorem good_workerRead {w : World} {c g : Nat} (good : Good w)
    (child : .spawn c ∈ w.facts) (named : CreatedIn w.facts g) : Good (w.workerRead c g) := by
  refine good_step (ok := decide (c ∈ w.open_) &&
      (decide ((g, c) ∈ w.custody) || w.loans.any fun l => decide (l.1 = g ∧ l.2.1 = c)))
    good (fs := [.access c g]) rfl (by simp [World.workerRead, Bool.and_assoc]) ?_
  intro d ran rel
  have known := spawned_of ran child
  have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
  have made := created_of_in ran named
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.any_eq_true, decide_eq_true_eq] at ok
    obtain ⟨isOpen, held | ⟨⟨g', c', s⟩, memL, rfl, rfl⟩⟩ := ok
    · have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h isOpen
      have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h c held
      have cust : (g, c) ∈ d.custody := (rel.custody g c).mp held
      refine ⟨_, by simp [Mon.step, scanStep, made, Mon.guard, nr, alive, known, unjoined, cust,
        bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
      obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
        loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
      constructor <;> simp only [World.workerRead] <;> first | assumption | grind
    · have unjoined : c' ∉ d.scan.joined := fun h => (rel.joined c' known).mp h isOpen
      have lent : (g', c') ∈ d.scan.lent := ((rel.loan g' c').mp ⟨s, memL⟩).1
      have rootHeld := rel.loanCustody g' c' s memL
      have alive : g' ∉ d.dead := fun h => (rel.dead g' made).mp h 0 rootHeld
      refine ⟨_, by simp [Mon.step, scanStep, made, Mon.guard, nr, alive, known, unjoined, lent,
        bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
      obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
        loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
      constructor <;> simp only [World.workerRead] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.access c g) = false := by
      cases h : d.guard (.access c g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, decide_eq_true_eq] at h
        obtain ⟨_, ⟨rfl, _⟩ | ⟨_, unjoined, cust | lent⟩⟩ := h
        · exact absurd rfl pos
        · have isOpen : c ∈ w.open_ :=
            Decidable.byContradiction fun h' => unjoined ((rel.joined c known).mpr h')
          have held : (g, c) ∈ w.custody := (rel.custody g c).mpr cust
          simp [isOpen, held] at bad
        · have isOpen : c ∈ w.open_ :=
            Decidable.byContradiction fun h' => unjoined ((rel.joined c known).mpr h')
          obtain ⟨s, memL⟩ := (rel.loan g c).mpr ⟨lent, unjoined⟩
          simp [isOpen] at bad
          exact absurd rfl (bad.2 g c s memL rfl)
    simp [Mon.step, scanStep, made, refused]

private theorem good_workerWrite {w : World} {c g : Nat} (good : Good w)
    (child : .spawn c ∈ w.facts) (named : CreatedIn w.facts g) : Good (w.workerWrite c g) := by
  refine good_step (ok := decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody))
    good (fs := [.workerWrite c g]) rfl (by simp [World.workerWrite, Bool.and_assoc]) ?_
  intro d ran rel
  have known := spawned_of ran child
  have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
  have made := created_of_in ran named
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
    obtain ⟨isOpen, held⟩ := ok
    have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h isOpen
    have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h c held
    have cust : (g, c) ∈ d.custody := (rel.custody g c).mp held
    refine ⟨_, by simp only [Mon.step, scanStep, made, not_true_eq_false, ite_false, Mon.guard,
      nr, pos, known, unjoined, alive, cust, ne_eq, not_false_eq_true, and_self, decide_true,
      Bool.true_and, ite_true, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.workerWrite] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.workerWrite c g) = false := by
      cases h : d.guard (.workerWrite c g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, decide_eq_true_eq] at h
        have isOpen : c ∈ w.open_ :=
          Decidable.byContradiction fun h' => h.2.2.1 ((rel.joined c known).mpr h')
        have held : (g, c) ∈ w.custody := (rel.custody g c).mpr h.2.2.2.2
        simp [isOpen, held] at bad
    simp [Mon.step, scanStep, made, refused]

private theorem good_workerDrop {w : World} {c g : Nat} (good : Good w)
    (child : .spawn c ∈ w.facts) (named : CreatedIn w.facts g) : Good (w.workerDrop c g) := by
  refine good_step (ok := decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody))
    good (fs := [.destroy c g]) rfl (by simp [World.workerDrop, Bool.and_assoc]) ?_
  intro d ran rel
  have known := spawned_of ran child
  have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
  have made := created_of_in ran named
  have nr : d.returning = none := rel.noReturning
  rw [run_one]
  constructor
  · intro ok
    simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
    obtain ⟨isOpen, held⟩ := ok
    have unjoined : c ∉ d.scan.joined := fun h => (rel.joined c known).mp h isOpen
    have alive : g ∉ d.dead := fun h => (rel.dead g made).mp h c held
    have cust : (g, c) ∈ d.custody := (rel.custody g c).mp held
    have back : d.back g = true := workerCustody_back rel held pos
    have noLoans : ∀ b s, (g, b, s) ∉ w.loans := fun b s mem =>
      absurd (rel.custodySingle g c 0 held (rel.loanCustody g b s mem)) pos
    refine ⟨_, by simp [Mon.step, scanStep, made, Mon.guard, nr, known, unjoined, alive, cust,
      back, bury, transfer, Mon.create, Fact.returns]; rfl, ?_⟩
    obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask, joinedTask,
      loan, loanCustody, lentTask, unordered, acted, first, buried, noReturning⟩ := rel
    constructor <;> simp only [World.workerDrop] <;> first | assumption | grind
  · intro bad
    have refused : d.guard (.destroy c g) = false := by
      cases h : d.guard (.destroy c g) with
      | false => rfl
      | true =>
        simp only [Mon.guard, nr, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq] at h
        obtain ⟨⟨rfl | ⟨_, unjoined⟩, _, cust⟩, _⟩ := h
        · exact absurd rfl pos
        · have isOpen : c ∈ w.open_ :=
            Decidable.byContradiction fun h' => unjoined ((rel.joined c known).mpr h')
          have held : (g, c) ∈ w.custody := (rel.custody g c).mpr cust
          simp [isOpen, held] at bad
    simp [Mon.step, scanStep, made, refused]

private theorem runWorkerOps_good {params : List Param} {c base : Nat}
    {captured : List (Option Nat)} {m m' : Nat} {ops : List WorkerOp}
    (chain : OpsChain params m ops m') :
    ∀ {w : World}, Good w → .spawn c ∈ w.facts → w.gens = base + m →
      CapturedOk w.facts params captured →
      (∀ k < m, .workerCreate c (base + k) ∈ w.facts) →
      Good (w.runWorkerOps c base captured ops) ∧
        w.facts <+: (w.runWorkerOps c base captured ops).facts ∧
        (w.runWorkerOps c base captured ops).gens = base + m' ∧
        (∀ k < m', .workerCreate c (base + k) ∈ (w.runWorkerOps c base captured ops).facts) := by
  induction chain with
  | nil m =>
    intro w good _ hgens _ hmade
    exact ⟨good, List.prefix_rfl, hgens, hmade⟩
  | @create m m' rest _ ih =>
    intro w good child hgens cap hmade
    have eq : w.workerCreate c (base + m) = w.workerCreate c w.gens := by rw [hgens]
    have good1 : Good (w.workerCreate c (base + m)) := eq ▸ good_workerCreate good child
    have grow1 : w.facts <+: (w.workerCreate c (base + m)).facts := List.prefix_append _ _
    have hgens1 : (w.workerCreate c (base + m)).gens = base + (m + 1) := by
      simp [World.workerCreate, hgens]; omega
    have hmade1 : ∀ k < m + 1, .workerCreate c (base + k) ∈ (w.workerCreate c (base + m)).facts := by
      intro k hk
      by_cases hkm : k = m
      · subst hkm; simp [World.workerCreate]
      · exact grow1.subset (hmade k (by omega))
    obtain ⟨good2, grow2, hgens2, hmade2⟩ :=
      ih good1 (grow1.subset child) hgens1 (capturedOk_mono grow1 cap) hmade1
    exact ⟨good2, grow1.trans grow2, hgens2, hmade2⟩
  | @read m m' b rest valid _ ih =>
    intro w good child hgens cap hmade
    have named : CreatedIn w.facts (resolveBuf base captured b) := by
      cases b with
      | param idx =>
        obtain ⟨g, eq, cr⟩ := cap idx valid
        simpa [resolveBuf, eq] using cr
      | made idx => exact .inr ⟨c, hmade idx valid⟩
    have good1 := good_workerRead good child named
    have grow1 : w.facts <+: (w.workerRead c (resolveBuf base captured b)).facts :=
      List.prefix_append _ _
    obtain ⟨good2, grow2, hgens2, hmade2⟩ :=
      ih good1 (grow1.subset child) hgens (capturedOk_mono grow1 cap)
        (fun k hk => grow1.subset (hmade k hk))
    exact ⟨good2, grow1.trans grow2, hgens2, hmade2⟩
  | @write m m' b rest valid _ ih =>
    intro w good child hgens cap hmade
    have named : CreatedIn w.facts (resolveBuf base captured b) := by
      cases b with
      | param idx =>
        obtain ⟨g, eq, cr⟩ := cap idx valid
        simpa [resolveBuf, eq] using cr
      | made idx => exact .inr ⟨c, hmade idx valid⟩
    have good1 := good_workerWrite good child named
    have grow1 : w.facts <+: (w.workerWrite c (resolveBuf base captured b)).facts :=
      List.prefix_append _ _
    obtain ⟨good2, grow2, hgens2, hmade2⟩ :=
      ih good1 (grow1.subset child) hgens (capturedOk_mono grow1 cap)
        (fun k hk => grow1.subset (hmade k hk))
    exact ⟨good2, grow1.trans grow2, hgens2, hmade2⟩
  | @drop m m' b rest valid _ ih =>
    intro w good child hgens cap hmade
    have named : CreatedIn w.facts (resolveBuf base captured b) := by
      cases b with
      | param idx =>
        obtain ⟨g, eq, cr⟩ := cap idx valid
        simpa [resolveBuf, eq] using cr
      | made idx => exact .inr ⟨c, hmade idx valid⟩
    have good1 := good_workerDrop good child named
    have grow1 : w.facts <+: (w.workerDrop c (resolveBuf base captured b)).facts :=
      List.prefix_append _ _
    obtain ⟨good2, grow2, hgens2, hmade2⟩ :=
      ih good1 (grow1.subset child) hgens (capturedOk_mono grow1 cap)
        (fun k hk => grow1.subset (hmade k hk))
    exact ⟨good2, grow1.trans grow2, hgens2, hmade2⟩

private theorem good_finishJoin {w : World} {c : Nat} {retBuf loan : Option Nat} (good : Good w)
    (child : .spawn c ∈ w.facts)
    (hRet : ∀ g, retBuf = some g → CreatedIn w.facts g)
    (hLoan : ∀ lg, loan = some lg → .lend c lg ∈ w.facts) :
    Good (w.finishJoin c retBuf loan) := by
  cases retBuf with
  | none =>
    refine good_step (ok := decide (c ∈ w.open_)) good (fs := finishJoinFacts c none loan)
      rfl rfl ?_
    intro d ran rel
    have known := spawned_of ran child
    have ended := rel.joined c known
    have nr : d.returning = none := rel.noReturning
    constructor
    · intro ok
      have isOpen : c ∈ w.open_ := by simpa using ok
      have unjoined : c ∉ d.scan.joined := fun h => ended.mp h isOpen
      have restRel : Rel (w.finishJoin c none loan)
          { d with scan := { d.scan with joined := c :: d.scan.joined }
                   creating := none } := by
        obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask,
          joinedTask, loan', loanCustody, lentTask, unordered, acted, first, buried,
          noReturning⟩ := rel
        constructor <;> simp only [World.finishJoin]
        case loan =>
          intro g b
          simp only [List.mem_filter, decide_eq_true_eq, List.mem_cons, not_or]
          have := loan' g b
          constructor
          · rintro ⟨s, h, ne⟩
            exact ⟨(this.mp ⟨s, h⟩).1, ne, (this.mp ⟨s, h⟩).2⟩
          · rintro ⟨h, ne, h'⟩
            obtain ⟨s, h⟩ := this.mpr ⟨h, h'⟩
            exact ⟨s, h, ne⟩
        all_goals first | assumption | grind
      cases loan with
      | none =>
        refine ⟨_, ?_, restRel⟩
        simp [finishJoinFacts, run_one, Mon.step, scanStep, Mon.guard, nr, known, unjoined,
          bury, transfer, Mon.create, Fact.returns]
      | some lg =>
        have lent := lent_of ran (hLoan lg rfl)
        obtain ⟨s, out⟩ := (rel.loan lg c).mpr ⟨lent, unjoined⟩
        have rootHeld := rel.loanCustody lg c s out
        have madeLg := rel.custodyCreated lg 0 rootHeld
        have aliveLg : lg ∉ d.dead := fun h => (rel.dead lg madeLg).mp h 0 rootHeld
        have custLg : (lg, 0) ∈ d.custody := (rel.custody lg 0).mp rootHeld
        refine ⟨_, ?_, restRel⟩
        simp [finishJoinFacts, Mon.run, Mon.step, scanStep, Mon.guard, nr, known, unjoined,
          bury, madeLg, lent, aliveLg, custLg, transfer, Mon.create, Fact.returns]
    · intro bad
      have done : c ∈ d.scan.joined := ended.mpr (by simpa using bad)
      have refused : d.step (.join c) = none := by
        simp [Mon.step, scanStep, Mon.guard, nr, done]
      cases loan <;> simp [finishJoinFacts, Mon.run, refused]
  | some g =>
    refine good_step (ok := decide (c ∈ w.open_) && decide ((g, c) ∈ w.custody))
      good (fs := finishJoinFacts c (some g) loan)
      rfl (by simp [World.finishJoin, Bool.and_assoc]) ?_
    intro d ran rel
    have known := spawned_of ran child
    have pos : c ≠ 0 := fun h => by have := (rel.task c).mp known; omega
    have ended := rel.joined c known
    have madeG := created_of_in ran (hRet g rfl)
    have nr : d.returning = none := rel.noReturning
    constructor
    · intro ok
      simp only [Bool.and_eq_true, decide_eq_true_eq] at ok
      obtain ⟨isOpen, held⟩ := ok
      have unjoined : c ∉ d.scan.joined := fun h => ended.mp h isOpen
      have aliveG : g ∉ d.dead := fun h => (rel.dead g madeG).mp h c held
      have custG : (g, c) ∈ d.custody := (rel.custody g c).mp held
      have noLoansG : ∀ b s, (g, b, s) ∉ w.loans := fun b s mem =>
        absurd (rel.custodySingle g c 0 held (rel.loanCustody g b s mem)) pos
      have step1 : d.step (.moveBack c g) =
          some { d with scan := { d.scan with
                          unordered := d.scan.spawned.map (fun t => (g, t)) ++ d.scan.unordered }
                        custody := (g, 0) :: d.custody.filter (fun e => decide (e.1 ≠ g))
                        creating := none
                        returning := some c } := by
        simp [Mon.step, scanStep, madeG, Mon.guard, nr, pos, known, unjoined, aliveG, custG,
          bury, transfer, Mon.create, Fact.returns]
      have restRel : Rel (w.finishJoin c (some g) loan)
          { d with scan := { d.scan with
                     joined := c :: d.scan.joined
                     unordered := d.scan.spawned.map (fun t => (g, t)) ++ d.scan.unordered }
                   custody := (g, 0) :: d.custody.filter (fun e => decide (e.1 ≠ g))
                   creating := none
                   returning := none } := by
        obtain ⟨made, dead, custody, custodyCreated, custodySingle, task, joined, openTask,
          joinedTask, loan', loanCustody, lentTask, unordered, acted, first, buried,
          noReturning⟩ := rel
        constructor <;> simp only [World.finishJoin]
        case loan =>
          intro g' b
          simp only [List.mem_filter, decide_eq_true_eq, List.mem_cons, not_or]
          have := loan' g' b
          constructor
          · rintro ⟨s, h, ne⟩
            exact ⟨(this.mp ⟨s, h⟩).1, ne, (this.mp ⟨s, h⟩).2⟩
          · rintro ⟨h, ne, h'⟩
            obtain ⟨s, h⟩ := this.mpr ⟨h, h'⟩
            exact ⟨s, h, ne⟩
        all_goals first | assumption | grind
      cases loan with
      | none =>
        refine ⟨_, ?_, restRel⟩
        simp only [finishJoinFacts, List.append_nil, List.cons_append, List.nil_append,
          run_cons, step1, Option.bind_some]
        simp [Mon.run, Mon.step, scanStep, Mon.guard, known, unjoined, bury, transfer, Mon.create,
          Fact.returns]
      | some lg =>
        have lent := lent_of ran (hLoan lg rfl)
        obtain ⟨s, out⟩ := (rel.loan lg c).mpr ⟨lent, unjoined⟩
        have rootHeld := rel.loanCustody lg c s out
        have madeLg := rel.custodyCreated lg 0 rootHeld
        have aliveLg : lg ∉ d.dead := fun h => (rel.dead lg madeLg).mp h 0 rootHeld
        have custLg : (lg, 0) ∈ d.custody := (rel.custody lg 0).mp rootHeld
        have neq : lg ≠ g := fun h => by subst h; exact noLoansG c s out
        refine ⟨_, ?_, restRel⟩
        simp only [finishJoinFacts, List.cons_append, List.nil_append, run_cons, step1,
          Option.bind_some]
        simp [Mon.run, Mon.step, scanStep, Mon.guard, known, unjoined, madeLg, lent, aliveLg,
          custLg, neq, bury, transfer, Mon.create, Fact.returns]
    · intro bad
      have refused : d.step (.moveBack c g) = none := by
        have gfalse : d.guard (.moveBack c g) = false := by
          cases h : d.guard (.moveBack c g) with
          | false => rfl
          | true =>
            simp only [Mon.guard, nr, Bool.true_and, decide_eq_true_eq] at h
            have isOpen : c ∈ w.open_ :=
              Decidable.byContradiction fun h' => h.2.2.1 ((rel.joined c known).mpr h')
            have held : (g, c) ∈ w.custody := (rel.custody g c).mpr h.2.2.2.2
            simp [isOpen, held] at bad
        simp [Mon.step, scanStep, madeG, gfalse]
      cases loan <;> simp [finishJoinFacts, Mon.run, refused]

private theorem good_join {w : World} {c : Nat} {loan : Option Nat}
    {params : List Param} {captured : List (Option Nat)} {wp : WorkerPath}
    (good : Good w) (child : .spawn c ∈ w.facts)
    (hLoan : ∀ g, loan = some g → .lend c g ∈ w.facts)
    (cap : CapturedOk w.facts params captured)
    (chain : OpsChain params 0 wp.ops wp.made)
    (endValid : ∀ b, wp.end_ = .value (some b) → BufValid params wp.made b) :
    let res := w.join c captured wp.ops wp.end_ loan
    Good res.1 ∧ w.facts <+: res.1.facts ∧
      (∀ g, res.2 = .value (some g) → CreatedIn res.1.facts g) := by
  dsimp only [World.join]
  obtain ⟨good1, grow1, _, hmade1⟩ :=
    runWorkerOps_good (base := w.gens) chain good child (by omega) cap (by intro k hk; omega)
  have cap1 := capturedOk_mono grow1 cap
  have hRet : ∀ g, (match match wp.end_ with
      | .value none => WorkerEnd.value none
      | .value (some b) => .value (some (resolveBuf w.gens captured b))
      | .error => .error with
    | .value (some g') => some g'
    | _ => none) = some g → CreatedIn (w.runWorkerOps c w.gens captured wp.ops).facts g := by
    intro g eq
    cases hend : wp.end_ with
    | error => rw [hend] at eq; cases eq
    | value opt =>
      cases opt with
      | none => rw [hend] at eq; cases eq
      | some b =>
        rw [hend] at eq; cases eq
        have bv := endValid b hend
        cases b with
        | param idx =>
          obtain ⟨g', eq', cr⟩ := cap1 idx bv
          simpa [resolveBuf, eq'] using cr
        | made idx => exact .inr ⟨c, hmade1 idx bv⟩
  have good2 := good_finishJoin good1 (grow1.subset child) hRet
    (fun lg eq => grow1.subset (hLoan lg eq))
  have grow2 : (w.runWorkerOps c w.gens captured wp.ops).facts <+:
      ((w.runWorkerOps c w.gens captured wp.ops).finishJoin c
        (match match wp.end_ with
            | .value none => WorkerEnd.value none
            | .value (some b) => .value (some (resolveBuf w.gens captured b))
            | .error => .error with
          | .value (some g') => some g'
          | _ => none) loan).facts := by
    cases hend : wp.end_ with
    | error => exact List.prefix_append _ _
    | value opt => cases opt <;> exact List.prefix_append _ _
  refine ⟨good2, grow1.trans grow2, ?_⟩
  intro g eq
  cases hend : wp.end_ with
  | error => rw [hend] at eq; cases eq
  | value opt =>
    cases opt with
    | none => rw [hend] at eq; cases eq
    | some b =>
      rw [hend] at eq; cases eq
      rw [hend] at grow2
      exact createdIn_mono grow2 (hRet (resolveBuf w.gens captured b) (by simp [hend]))

/-! ### Every path of `Wider.exec` keeps `Good` -/

def OutOk (facts : List Fact) : Out → Prop
  | (.fell, w) => facts <+: w.facts ∧ Good w
  | (.left, w) => ∃ w' : World, Good w' ∧ w = w'.leave
  | (.stuck, _) => True

private theorem outOk_mono {a b : List Fact} {o : Out} (h : a <+: b) (ok : OutOk b o) :
    OutOk a o := by
  obtain ⟨stop, w⟩ := o
  cases stop
  · exact ⟨h.trans ok.1, ok.2⟩
  · exact ok
  · trivial

private theorem after_ok {facts : List Fact} {outs : List Out} {rest : Code}
    {next : World → List Out} (first : ∀ o ∈ outs, OutOk facts o)
    (then_ : ∀ w, facts <+: w.facts → Good w → ∀ o ∈ next w, OutOk w.facts o) :
    ∀ o ∈ after outs rest next, OutOk facts o := by
  intro o h
  unfold after at h
  split at h
  · simp only [List.mem_singleton] at h; subst h; trivial
  · obtain ⟨⟨stop, w⟩, m, h⟩ := List.mem_flatMap.mp h
    have ok := first _ m
    cases stop
    · exact outOk_mono ok.1 (then_ w ok.1 ok.2 o h)
    all_goals
      simp only [reduceCtorEq, ite_false, List.mem_singleton] at h
      subst h; exact ok

private theorem capture_ok {env : Env} {facts : List Fact} (ok : EnvOk env facts)
    (params : List Param) :
    ∀ {args : List Arg} {cap : List (Option Nat)} {moved : List Nat} {loans : List (Nat × Nat)},
      capture env params args = some (cap, moved, loans) →
      CapturedOk facts params cap ∧
        (∀ g ∈ moved, CreatedIn facts g) ∧
        (∀ g s, (g, s) ∈ loans → CreatedIn facts g) := by
  induction params with
  | nil =>
    intro args cap moved loans h
    cases args <;> simp only [capture, reduceCtorEq, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl, rfl⟩ := h
    refine ⟨?_, by simp, by simp⟩
    intro idx hk; cases hk with | inl h | inr h => simp at h
  | cons p params ih =>
    intro args cap moved loans h
    cases p <;> cases args <;> try simp [capture] at h
    all_goals rename_i a args
    all_goals cases a <;> simp only [capture, reduceCtorEq] at h
    · split at h
      rotate_left
      · cases h
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨⟨cap', moved', loans'⟩, hcap, eq⟩ := h
      cases eq
      obtain ⟨hc, hm, hl⟩ := ih hcap
      refine ⟨?_, hm, hl⟩
      intro idx hk
      cases idx with
      | zero => cases hk with | inl h | inr h => simp at h
      | succ idx => exact hc idx hk
    · split at h
      rotate_left
      · cases h
      rename_i g is
      split at h
      rotate_left
      · cases h
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨⟨cap', moved', loans'⟩, hcap, eq⟩ := h
      cases eq
      obtain ⟨hc, hm, hl⟩ := ih hcap
      have cr : CreatedIn facts g := found ok is
      refine ⟨?_, hm, ?_⟩
      · intro idx hk
        cases idx with
        | zero => exact ⟨g, rfl, cr⟩
        | succ idx => exact hc idx hk
      · intro g' s mem
        rcases List.mem_cons.mp mem with eq | mem
        · cases eq; exact cr
        · exact hl g' s mem
    · split at h
      rotate_left
      · cases h
      rename_i g is
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨⟨cap', moved', loans'⟩, hcap, eq⟩ := h
      cases eq
      obtain ⟨hc, hm, hl⟩ := ih hcap
      have cr : CreatedIn facts g := found ok is
      refine ⟨?_, ?_, hl⟩
      · intro idx hk
        cases idx with
        | zero => exact ⟨g, rfl, cr⟩
        | succ idx => exact hc idx hk
      · intro g' mem
        rcases List.mem_cons.mp mem with rfl | mem
        · exact cr
        · exact hm g' mem

private theorem create_ok {sigs : List WorkerSig} {env : Env} {facts : List Fact}
    {s w : Nat} {args : List Arg} {plan : SpawnPlan}
    (sigsOk : ∀ sig ∈ sigs, WorkerSigOk sig) (ok : EnvOk env facts)
    (h : create sigs env s w args = some plan) :
    CapturedOk facts plan.sig.params plan.captured ∧
      (∀ g ∈ plan.moved, CreatedIn facts g) ∧
      (∀ g n, plan.loan = some (g, n) → CreatedIn facts g) ∧
      WorkerSigOk plan.sig := by
  unfold create at h
  split at h
  rotate_left
  · cases h
  cases hget : sigs[w]? with
  | none => simp only [hget] at h; cases h
  | some sig =>
    simp only [hget] at h
    have sigOk := sigsOk sig (List.mem_of_getElem? hget)
    cases hcap : capture env sig.params args with
    | none => simp only [hcap] at h; cases h
    | some triple =>
      obtain ⟨cap, moved, loans⟩ := triple
      simp only [hcap] at h
      obtain ⟨hc, hm, hl⟩ := capture_ok ok sig.params hcap
      cases loans with
      | nil =>
        cases h
        exact ⟨hc, hm, by simp, sigOk⟩
      | cons first rest =>
        cases rest with
        | nil =>
          obtain ⟨g, share⟩ := first
          cases h
          refine ⟨hc, hm, ?_, sigOk⟩
          rintro g' n eq; cases eq
          exact hl g share (by simp)
        | cons _ _ => cases h

private theorem resultBinding_ok {facts : List Fact} {res : ResultTy} {end_ : WorkerEnd Nat}
    {b : Binding} (hEnd : ∀ g, end_ = .value (some g) → CreatedIn facts g)
    (h : resultBinding res end_ = some b) : BindingOk facts b := by
  cases res with
  | scalar ty =>
    cases end_ with
    | error => simp [resultBinding] at h
    | value opt =>
      cases opt with
      | none => simp [resultBinding] at h; subst h; trivial
      | some g => simp [resultBinding] at h
  | buffer =>
    cases end_ with
    | error => simp [resultBinding] at h
    | value opt =>
      cases opt with
      | none => simp [resultBinding] at h
      | some g => simp [resultBinding] at h; subst h; exact hEnd g rfl

private theorem exec_ok {sigs : List WorkerSig} (sigsOk : ∀ sig ∈ sigs, WorkerSigOk sig)
    (result : Ty) (code : Code) :
    ∀ {env : Env} {w : World}, Good w → EnvOk env w.facts →
      ∀ o ∈ exec sigs result code env w, OutOk w.facts o := by
  have stuck {facts : List Fact} {w : World} :
      ∀ o ∈ [((.stuck, w) : Out)], OutOk facts o := by
    intro o h; simp only [List.mem_singleton] at h; subst h; trivial
  have left {facts : List Fact} {w : World} (good : Good w) :
      ∀ o ∈ [((.left, w.leave) : Out)], OutOk facts o := by
    intro o h; simp only [List.mem_singleton] at h; subst h; exact ⟨w, good, rfl⟩
  induction code with
  | done =>
    intro env w good _ o h
    simp only [exec, List.mem_singleton] at h; subst h; exact ⟨List.prefix_rfl, good⟩
  | ret v =>
    intro env w good _
    simp only [exec]; split
    · exact left good
    · exact stuck
  | raise e =>
    intro env w good _
    simp only [exec]; split
    · exact left good
    · exact stuck
  | raiseNew => intro env w good _; exact left good
  | copy x v rest ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · split
      · exact stuck
      · exact ih good (envOk_cons ok trivial)
  | read y x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      split
      · exact stuck
      · have grow : w.facts <+: (w.read g).facts := List.prefix_append _ _
        exact fun o h => outOk_mono grow (ih (good_read good (found ok is))
          (envOk_cons (b := .scalar .i32) (envOk_mono grow ok) trivial) o h)
    · exact stuck
  | write y x v rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      split
      · exact stuck
      · have grow : w.facts <+: (w.write g).facts := List.prefix_append _ _
        exact fun o h => outOk_mono grow (ih (good_write good (found ok is))
          (envOk_cons (b := .scalar .unit) (envOk_mono grow ok) trivial) o h)
    · exact stuck
  | drop x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · rename_i g is
      have grow : w.facts <+: (w.drop g).facts := List.prefix_append _ _
      exact fun o h => outOk_mono grow (ih (good_drop good (found ok is))
        (envOk_mono grow ok) o h)
    · exact stuck
  | alloc x rest ih =>
    intro env w good ok
    simp only [exec]; split
    · exact stuck
    · have grow : w.facts <+: (w.choose (.allocation true)).create.facts :=
        List.prefix_append _ _
      intro o h
      rcases List.mem_append.mp h with h | h
      · exact outOk_mono grow (ih (good_create (good_choose _ good))
          (envOk_cons (envOk_mono grow ok)
            (by exact .inl (by simp [World.create, World.choose]))) o h)
      · exact left (good_choose _ good) o h
  | allocMatch x e yes no rest ihYes ihNo ih =>
    intro env w good ok
    have grow : w.facts <+: (w.choose (.allocation true)).create.facts := List.prefix_append _ _
    simp only [exec]
    refine after_ok ?_ fun w' grow' good' => ih good' (envOk_mono grow' ok)
    intro o h
    rcases List.mem_append.mp h with h | h
    · exact outOk_mono grow (ihYes (good_create (good_choose _ good))
        (envOk_cons (envOk_mono grow ok)
          (by exact .inl (by simp [World.create, World.choose]))) o h)
    · exact ihNo (good_choose _ good)
        (envOk_cons (b := .error) (facts := w.facts) ok trivial) o h
  | spawn h s worker args rest ih =>
    intro env w good ok
    simp only [exec]
    cases hcr : create sigs env s worker args with
    | none => exact stuck
    | some plan =>
      obtain ⟨hCap, hMoved, hLoan, hSig⟩ := create_ok sigsOk ok hcr
      obtain ⟨grow, born, lent⟩ := spawn_facts (w.choose (.creation true)) plan.moved plan.loan
      have goodSp := good_spawn (good_choose (.creation true) good) hMoved hLoan
      simp only
      split
      · exact stuck
      · intro o ho
        rcases List.mem_append.mp ho with ho | ho
        · obtain ⟨wp, hwp, ho⟩ := List.mem_flatMap.mp ho
          obtain ⟨hChain, hEnd⟩ := hSig wp hwp
          have bOk : BindingOk ((w.choose (.creation true)).spawn plan.moved plan.loan).facts
              (.handle w.kids (plan.loan.map Prod.fst) plan.captured wp plan.sig.result) :=
            ⟨born, lent, plan.sig.params, capturedOk_mono grow hCap, hChain, hEnd⟩
          exact outOk_mono grow (ih (good_chooseMany _ goodSp)
            (envOk_cons (envOk_mono grow ok) bOk) o ho)
        · exact left (good_choose _ good) o ho
  | spawnMatch h e s worker args yes no rest ihYes ihNo ih =>
    intro env w good ok
    simp only [exec]
    cases hcr : create sigs env s worker args with
    | none => exact stuck
    | some plan =>
      obtain ⟨hCap, hMoved, hLoan, hSig⟩ := create_ok sigsOk ok hcr
      obtain ⟨grow, born, lent⟩ := spawn_facts (w.choose (.creation true)) plan.moved plan.loan
      have goodSp := good_spawn (good_choose (.creation true) good) hMoved hLoan
      simp only
      refine after_ok ?_ fun w' grow' good' => ih good' (envOk_mono grow' ok)
      intro o ho
      rcases List.mem_append.mp ho with ho | ho
      · obtain ⟨wp, hwp, ho⟩ := List.mem_flatMap.mp ho
        obtain ⟨hChain, hEnd⟩ := hSig wp hwp
        have bOk : BindingOk ((w.choose (.creation true)).spawn plan.moved plan.loan).facts
            (.handle w.kids (plan.loan.map Prod.fst) plan.captured wp plan.sig.result) :=
          ⟨born, lent, plan.sig.params, capturedOk_mono grow hCap, hChain, hEnd⟩
        exact outOk_mono grow (ihYes (good_chooseMany _ goodSp)
          (envOk_cons (envOk_mono grow ok) bOk) o ho)
      · exact ihNo (good_choose _ good)
          (envOk_cons (b := .error) (facts := w.facts) ok trivial) o ho
  | join form h rest ih =>
    intro env w good ok
    simp only [exec]
    cases hf : find env.vars h with
    | none => exact stuck
    | some bd =>
      cases bd with
      | scalar _ | buffer _ | result _ _ _ | error | scope _ => exact stuck
      | handle c loan captured wp res =>
        obtain ⟨child, hLoan, params, hCap, hChain, hEnd⟩ := found ok hf
        have gj := good_join good child hLoan hCap hChain hEnd
        simp only
        generalize hjoin : w.join c captured wp.ops wp.end_ loan = pair at gj ⊢
        obtain ⟨w', end_⟩ := pair
        obtain ⟨good', grow, endOk⟩ := gj
        cases form with
        | take y =>
          simp only
          split
          · exact stuck
          · cases hend : end_ with
            | error => exact left good'
            | value opt =>
              simp only
              cases hrb : resultBinding res (.value opt) with
              | none => exact stuck
              | some b =>
                have bOk := resultBinding_ok (by rw [hend] at endOk; exact endOk) hrb
                exact fun o ho => outOk_mono grow
                  (ih good' (envOk_cons (envOk_mono grow ok) bOk) o ho)
        | hold y =>
          simp only
          split
          · exact stuck
          · exact fun o ho => outOk_mono grow
              (ih (good_hold c good')
                (envOk_cons (b := .result c res end_) (envOk_mono grow ok) endOk) o ho)
        | discard =>
          simp only
          split
          · exact fun o ho => outOk_mono grow (ih good' (envOk_mono grow ok) o ho)
          · exact stuck
  | unwrap y r rest ih =>
    intro env w good ok
    simp only [exec]
    cases hf : find env.vars r with
    | none => exact stuck
    | some bd =>
      cases bd with
      | scalar _ | buffer _ | handle _ _ _ _ _ | error | scope _ => exact stuck
      | result c res end_ =>
        have endOk : ∀ g, end_ = .value (some g) → CreatedIn w.facts g := found ok hf
        simp only
        split
        · exact stuck
        · cases hend : end_ with
          | error => exact left (good_settle c good)
          | value opt =>
            simp only
            cases hrb : resultBinding res (.value opt) with
            | none => exact stuck
            | some b =>
              have bOk := resultBinding_ok (by rw [hend] at endOk; exact endOk) hrb
              exact ih (good_settle c good) (envOk_cons (facts := w.facts) ok bOk)
  | tryOutcome y e r yes no rest ihYes ihNo ih =>
    intro env w good ok
    simp only [exec]
    cases hf : find env.vars r with
    | none => exact stuck
    | some bd =>
      cases bd with
      | scalar _ | buffer _ | handle _ _ _ _ _ | error | scope _ => exact stuck
      | result c res end_ =>
        have endOk : ∀ g, end_ = .value (some g) → CreatedIn w.facts g := found ok hf
        simp only
        cases hend : end_ with
        | error =>
          exact after_ok
            (ihNo (good_settle c good) (envOk_cons (b := .error) (facts := w.facts) ok trivial))
            fun w' grow' good' => ih good' (envOk_mono grow' ok)
        | value opt =>
          simp only
          cases hrb : resultBinding res (.value opt) with
          | none => exact stuck
          | some b =>
            have bOk := resultBinding_ok (by rw [hend] at endOk; exact endOk) hrb
            exact after_ok
              (ihYes (good_settle c good) (envOk_cons (facts := w.facts) ok bOk))
              fun w' grow' good' => ih good' (envOk_mono grow' ok)
  | scope s body rest ihBody ih =>
    intro env w good ok
    simp only [exec]
    exact after_ok (ihBody good (envOk_cons (b := .scope (env.depth + 1)) (facts := w.facts) ok trivial))
      fun w' grow' good' => ih good' (envOk_mono grow' ok)

private theorem good_start : Good {} :=
  ⟨fun _ => ⟨{}, rfl, by constructor <;> simp <;> omega⟩, by simp⟩

private theorem leave_exact {w : World} (good : Good w) :
    w.leave.sound = true ↔ monitored w.leave.facts = true := by
  have facts : w.leave.facts = w.facts := rfl
  rw [facts]
  cases was : w.sound with
  | false => simp [World.leave, was, monitored, good.2 was]
  | true =>
    obtain ⟨d, ran, rel⟩ := good.1 was
    simp only [World.leave, was, Bool.true_and, monitored, ran, Mon.closed, Bool.and_eq_true,
      List.isEmpty_iff, List.all_eq_true, decide_eq_true_eq]
    constructor
    · rintro ⟨cust, open'⟩
      exact ⟨fun c h => (rel.joined c h).mpr (by simp [open']),
        fun g h => (rel.dead g h).mpr (by simp [cust])⟩
    · rintro ⟨joined, dead⟩
      refine ⟨List.eq_nil_iff_forall_not_mem.mpr fun ⟨g, t⟩ h => ?_,
        List.eq_nil_iff_forall_not_mem.mpr fun c h => ?_⟩
      · exact (rel.dead g (rel.custodyCreated g t h)).mp (dead g (rel.custodyCreated g t h)) t h
      · exact (rel.joined c (rel.openTask c h)).mp (joined c (rel.openTask c h)) h

private theorem lowered_paths {p : Program} {l : Lowered} (h : lower p = some l) :
    ∀ w ∈ l.paths, ∃ w', Good w' ∧ w = w'.leave := by
  unfold lower at h
  cases hs : signatures p.workers with
  | none => simp only [hs] at h; cases h
  | some sigs =>
    simp only [hs] at h
    split at h
    rotate_left
    · cases h
    rename_i all
    cases h
    intro w m
    obtain ⟨⟨stop, w'⟩, here, rfl⟩ := List.mem_map.mp m
    have ok := exec_ok (signatures_ok hs) p.result p.body good_start (env := {})
      (by simp [EnvOk]) _ here
    have stop_ := all.2 _ here
    simp only at stop_
    subst stop_
    exact ok

/-! ### Extended source-to-trace theorems -/

/-- **A path of the extended grammar (with moved Buffers, worker writes/drops,
worker allocations, and worker errors) satisfies the custody ledger's lifetime
rules exactly when `GenerationLiveness.decideFacts` admits its events.** -/
theorem path_sound_iff_admitted {p : Program} {l : Lowered} (h : lower p = some l) {w : World}
    (path : w ∈ l.paths) : w.sound = true ↔ decideFacts w.facts = .admitted := by
  obtain ⟨w', good, rfl⟩ := lowered_paths h w path
  rw [leave_exact good, monitored_iff_admitted (facts := w'.leave.facts)]

theorem accepted_program_is_admitted {p : Program} {l : Lowered} (h : lower p = some l)
    (accepted : l.accepted = true) : ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  intro w path
  have := List.all_eq_true.mp accepted w path
  simp only [Bool.and_eq_true] at this
  exact (path_sound_iff_admitted h path).mp this.1

/-- **Every path of an accepted extended program passes `Concurrency.check`**
and replays under `Lifetime.run`, including paths with moved Buffers and
worker-created Buffers. -/
theorem accepted_program_is_certified {p : Program} {l : Lowered} (h : lower p = some l)
    (accepted : l.accepted = true) : ∀ w ∈ l.paths,
      (Lifetime.run (LivenessPhases.program w.facts).initial
        (LivenessPhases.program w.facts).events).isSome = true ∧
      ∃ certificate, check (LivenessPhases.program w.facts).state = some certificate ∧
        certificate.premises = [.initialAuthorityAndUniqueLifetimeIds] := by
  intro w path
  have ok := accepted_program_is_admitted h accepted w path
  obtain ⟨c, checked, _, premises⟩ := LivenessPhases.admitted_program_is_certified ok
  exact ⟨LivenessPhases.admitted_program_replays ok, c, checked, premises⟩

/-- No path of an accepted extended program names a destroyed generation again. -/
theorem accepted_program_has_no_use_after_destroy {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    (before between after : List Fact) (t g : Nat) (f : Fact) (uses : f.uses = some g) :
    w.facts ≠ before ++ .destroy t g :: (between ++ f :: after) := by
  intro eq
  have ok := accepted_program_is_admitted h accepted w path
  rw [eq] at ok
  exact use_after_destroy_is_never_admitted before between after t g uses ok

/-- Every root-created generation on an accepted extended path is destroyed. -/
theorem accepted_program_destroys_every_generation {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    {g : Nat} (created : .create g ∈ w.facts) : ∃ t, .destroy t g ∈ w.facts :=
  admitted_generation_has_its_destroy
    (accepted_program_is_admitted h accepted w path) created

/-- Every worker-created generation on an accepted extended path is destroyed. -/
theorem accepted_program_destroys_every_worker_generation {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    {c g : Nat} (created : .workerCreate c g ∈ w.facts) : ∃ t, .destroy t g ∈ w.facts :=
  admitted_worker_generation_has_its_destroy
    (accepted_program_is_admitted h accepted w path) created

/-- On any accepted extended path, any root use of a Buffer moved into worker `c`
waits until `c` returns it (`moveBack`) and is joined (`join`). -/
theorem accepted_program_creator_use_after_move_waits {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    (before between after : List Fact) (c g : Nat) {use : Fact} (creator : use.creatorUses g)
    (split_ : w.facts = before ++ .move c g :: (between ++ use :: after)) :
    Fact.moveBack c g ∈ between ∧ Fact.join c ∈ between := by
  have ok := accepted_program_is_admitted h accepted w path
  rw [split_] at ok
  exact creator_use_after_move_waits_for_the_return before between after c g creator ok

/-- On any accepted extended path, any root use of a worker-created Buffer
waits until that worker returns it (`moveBack`) and is joined (`join`). -/
theorem accepted_program_creator_use_of_worker_gen_waits {p : Program} {l : Lowered}
    (h : lower p = some l) (accepted : l.accepted = true) {w : World} (path : w ∈ l.paths)
    (before between after : List Fact) (c g : Nat) {use : Fact} (creator : use.creatorUses g)
    (split_ : w.facts = before ++ .workerCreate c g :: (between ++ use :: after)) :
    Fact.moveBack c g ∈ between ∧ Fact.join c ∈ between := by
  have ok := accepted_program_is_admitted h accepted w path
  rw [split_] at ok
  exact creator_use_of_a_workers_generation_waits_for_the_return before between after c g creator ok

theorem unsound_program_has_refused_path {p : Program} {l : Lowered} (h : lower p = some l)
    (unsound : l.sound = false) : ∃ w ∈ l.paths, decideFacts w.facts ≠ .admitted := by
  simp only [Lowered.sound, List.all_eq_false] at unsound
  obtain ⟨w, path, bad⟩ := unsound
  exact ⟨w, path, fun ok => bad ((path_sound_iff_admitted h path).mpr ok)⟩

theorem sound_iff_certified {p : Program} {l : Lowered} (h : lower p = some l) :
    l.sound = true ↔ ∀ w ∈ l.paths, (∃ s, scan {} w.facts = .ok s) ∧
      authorized w.facts = true ∧
      (check (LivenessPhases.program w.facts).state).isSome = true := by
  simp only [Lowered.sound, List.all_eq_true]
  exact forall_congr' fun w => ⟨fun ok path =>
      LivenessPhases.admitted_iff_certified.mp ((path_sound_iff_admitted h path).mp (ok path)),
    fun ok path =>
      (path_sound_iff_admitted h path).mpr (LivenessPhases.admitted_iff_certified.mpr
        (ok path))⟩

theorem refused_program {p : Program} {l : Lowered} (h : lower p = some l)
    (refused : l.accepted = false) :
    (∃ w ∈ l.paths, decideFacts w.facts ≠ .admitted) ∨
      ((∀ w ∈ l.paths, decideFacts w.facts = .admitted) ∧ ∃ w ∈ l.paths, w.within = false) := by
  cases sound : l.sound with
  | false => exact .inl (unsound_program_has_refused_path h sound)
  | true =>
    have all := List.all_eq_true.mp sound
    refine .inr ⟨fun w path => (path_sound_iff_admitted h path).mp (all w path), ?_⟩
    simp only [Lowered.accepted, List.all_eq_false, Bool.and_eq_true, not_and,
      Bool.not_eq_true] at refused
    obtain ⟨w, path, bad⟩ := refused
    exact ⟨w, path, bad (all w path)⟩

theorem accepted_iff_admitted {p : Program} {l : Lowered} (h : lower p = some l)
    (within : ∀ w ∈ l.paths, w.within = true) :
    l.accepted = true ↔ ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  refine ⟨accepted_program_is_admitted h, fun all => ?_⟩
  simp only [Lowered.accepted, List.all_eq_true, Bool.and_eq_true]
  exact fun w path => ⟨(path_sound_iff_admitted h path).mpr (all w path), within w path⟩

/-! ### Concrete witnesses covering slices 2 & 3 -/

/-- Worker that takes a moved Buffer, writes to it, and returns it. -/
def moveWriteReturnWorker : Worker :=
  ⟨[(0, .owned)], .write 1 0 (.lit .i32) (.ret (some (.var 0))), .buffer⟩

/-- Entry that allocates a Buffer, moves it to `moveWriteReturnWorker`, joins to
take it back, reads it, and drops it. -/
def moveRoundTripProgram : Program :=
  ⟨[moveWriteReturnWorker], .i32,
    .alloc 0 (.scope 1
      (.spawnMatch 2 9 1 0 [.move 0]
        (.join (.take 3) 2 (.read 4 3 (.drop 3 .done)))
        (.drop 0 .done)
        .done)
      (.ret (some (.lit .i32))))⟩

/-- Worker that allocates its own Buffer (via `allocMatch`), writes to it, and
returns it on `Ok`, or raises on `Err`. -/
def workerAllocReturnWorker : Worker :=
  ⟨[], .allocMatch 0 1 (.write 2 0 (.lit .i32) (.ret (some (.var 0)))) (.raise 1) .done, .buffer⟩

/-- Entry that spawns `workerAllocReturnWorker`, holds the join Result, and
matches it with `tryOutcome`: drops the returned Buffer on `Ok`, and does
nothing on `Err`. -/
def workerAllocTryOutcomeProgram : Program :=
  ⟨[workerAllocReturnWorker], .i32,
    .scope 1
      (.spawnMatch 2 9 1 0 []
        (.join (.hold 3) 2 (.tryOutcome 4 5 3 (.drop 4 .done) .done .done))
        .done
        .done)
      (.ret (some (.lit .i32)))⟩

/-- Witness: moved Buffer written in worker and returned on join is accepted
and non-plain. -/
theorem move_round_trip_accepted :
    ∃ l, lower moveRoundTripProgram = some l ∧ l.accepted = true ∧
      l.paths.map (fun w => w.facts) =
        [[.create 1, .spawn 1, .move 1 1, .workerWrite 1 1, .moveBack 1 1, .join 1,
            .access 0 1, .destroy 0 1],
          [.create 1, .destroy 0 1], []] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> decide

/-- Witness: worker-allocated Buffer with branching `allocMatch` + `raise` +
`tryOutcome` join edge is accepted and covers both worker outcomes. -/
theorem worker_alloc_try_outcome_accepted :
    ∃ l, lower workerAllocTryOutcomeProgram = some l ∧ l.accepted = true ∧
      l.paths.map (fun w => w.facts) =
        [[.spawn 1, .workerCreate 1 1, .workerWrite 1 1, .moveBack 1 1, .join 1, .destroy 0 1],
          [.spawn 1, .join 1], []] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> decide

end Wider

/-- Top-level alias for `Wider.outcome`, used by decision-vector tables. -/
def widerOutcome (p : Wider.Program) : Option Wider.Outcome := Wider.outcome p

end QCore.SourceLivenessTrace
