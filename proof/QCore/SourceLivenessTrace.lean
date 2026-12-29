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

/-- One more share of `g` fits: no other Buffer lent, at most two readers, and at
most the full share together. -/
def World.fits (w : World) (g share : Nat) : Bool :=
  (w.loans.all fun l => decide (l.1 = g)) && decide (w.loans.length < 2) &&
    decide ((w.loans.map fun l => l.2.2).sum + share ≤ fullShare)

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

/-- Two different Buffers lent at once. -/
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
event checker over them could refuse these four and take their neighbours. -/
theorem acceptance_is_stricter :
    ∀ p ∈ [thirdReader, oversubscribed, twoBuffersLent, leakedResult],
      ∃ l, lower p = some l ∧ l.accepted = false ∧
        ∀ w ∈ l.paths, decideFacts w.facts = .admitted := by
  have run : ∀ p ∈ [thirdReader, oversubscribed, twoBuffersLent, leakedResult],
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

/-- The same shapes with one rule kept, so the theorems above are about
something: an accepted program with paths that lend, read and destroy. -/
theorem accepted_example :
    ∃ l, lower (inScope (reading 2 0 1 (joining 5 2 .done))) = some l ∧ l.accepted = true ∧
      l.paths.map (fun w => w.facts) =
        [[.create 1, .spawn 1, .lend 1 1, .access 1 1, .join 1, .giveBack 1 1, .destroy 0 1],
          [.create 1, .destroy 0 1], []] := by
  refine ⟨_, rfl, ?_, ?_⟩ <;> decide

end QCore.SourceLivenessTrace
