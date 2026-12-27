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

import QCore.SourceLoopEmission

/-! Card LOOP-SUMMARY-ITERATION-IDENTITY (review row R06): the resource
identity each iteration of an exact summarized loop acquires
(`qcore_core::iteration_identity`).

Iteration zero keeps the literal the body writes, and iteration `k` takes
`site + k * stride`. The ledger here is the cleanup lowering's
(`cleanup_lowering::SourceProgram::validate`): what is live, and what was ever
acquired, because one identity is acquired at most once per function.

The second part (card LOOP-CALL-TRACE-IDENTITY) is the loop whose count is a
run-time value, in a function called any number of times.

This is a model of the scheme, of the checked unrolling and of the arithmetic
the emitted loop performs. It is not a refinement of the emitted C. -/

namespace QCore.SourceLoopIteration

open QCore.SourceLoopEmission (CustodyEvent)

/-- `iteration_identity::ITERATION_IDENTITY_STRIDE`. -/
def stride : Nat := 4294967296

/-- What iteration `iteration` turns a site below the stride into. -/
def shift (iteration site : Nat) : Nat := site + iteration * stride

/-- `iteration_identity::iteration_identity`. -/
def identity (site iteration : Nat) : Option Nat :=
  if iteration = 0 then some site
  else if site < stride then some (shift iteration site)
  else none

/-- The identity as the vectors spell it: `-1` for a refusal. -/
def identityValue (site iteration : Nat) : Int :=
  match identity site iteration with
  | some value => value
  | none => -1

/-- The first iteration acquires the literal the body writes. -/
theorem first_iteration_keeps_literal (site : Nat) :
    identity site 0 = some site := by
  simp [identity]

theorem identity_eq_shift {site : Nat} (iteration : Nat) (narrow : site < stride) :
    identity site iteration = some (shift iteration site) := by
  by_cases first : iteration = 0
  · simp [identity, shift, first]
  · simp [identity, first, narrow]

/-- Fail-closed: a literal at or above the stride has no second identity. -/
theorem wide_site_refused {site iteration : Nat} (wide : stride ≤ site)
    (later : iteration ≠ 0) : identity site iteration = none := by
  have outside : ¬ site < stride := by omega
  simp [identity, later, outside]

theorem shift_pair_injective {a b j k : Nat} (narrowA : a < stride)
    (narrowB : b < stride) (same : shift j a = shift k b) : a = b ∧ j = k := by
  simp only [shift, stride] at *
  omega

/-- Two iterations, or two sites, never share an identity. -/
theorem identity_injective {a b j k : Nat} (narrowA : a < stride)
    (narrowB : b < stride) (same : identity a j = identity b k) : a = b ∧ j = k := by
  rw [identity_eq_shift j narrowA, identity_eq_shift k narrowB] at same
  exact shift_pair_injective narrowA narrowB (Option.some.inj same)

/-- Every identity an admitted count needs is a `u64`. -/
theorem identity_fits_u64 {site iteration : Nat} (narrow : site < stride)
    (within : iteration < SourceLoopSummary.ceiling) :
    shift iteration site < 2 ^ 64 := by
  simp only [shift, stride, SourceLoopSummary.ceiling] at *
  omega

/-- A program can write the literal a later iteration takes. The scheme does
not prevent it; the ledger refuses it (`acquired_identity_refused`). -/
theorem written_literal_can_collide :
    identity (stride + 2) 0 = identity 2 1 := by decide

/-! The ledger. -/

structure Ledger where
  live : List Nat
  acquired : List Nat
  deriving DecidableEq, Repr

def step (ledger : Ledger) : CustodyEvent → Option Ledger
  | .acquire resource =>
    if resource ∈ ledger.acquired then none
    else some ⟨resource :: ledger.live, resource :: ledger.acquired⟩
  | .release resource =>
    if resource ∈ ledger.live then some ⟨ledger.live.erase resource, ledger.acquired⟩
    else none

def replay (ledger : Ledger) : List CustodyEvent → Option Ledger
  | [] => some ledger
  | event :: rest => (step ledger event).bind (replay · rest)

theorem replay_append (left right : List CustodyEvent) :
    ∀ ledger, replay ledger (left ++ right) =
      (replay ledger left).bind (replay · right) := by
  induction left with
  | nil => intro ledger; rfl
  | cons event rest hypothesis =>
    intro ledger
    simp only [List.cons_append, replay]
    cases step ledger event with
    | none => rfl
    | some next => exact hypothesis next

/-- The duplicate gate: an identity acquired before, live or released, is
refused, whoever wrote it. -/
theorem acquired_identity_refused {ledger : Ledger} {resource : Nat}
    (before : resource ∈ ledger.acquired) (rest : List CustodyEvent) :
    replay ledger (.acquire resource :: rest) = none := by
  simp [replay, step, before]

/-- Why a fresh identity is needed: with its literal, even a body that releases
what it acquires is refused at its second iteration. -/
theorem literal_identity_fails_at_second_iteration (site : Nat) :
    replay ⟨[], []⟩ [.acquire site, .release site, .acquire site, .release site] =
      none := by
  simp [replay, step]

/-! The unrolled loop. -/

def rename (f : Nat → Nat) : CustodyEvent → CustodyEvent
  | .acquire resource => .acquire (f resource)
  | .release resource => .release (f resource)

/-- `count` iterations of `body`, iteration `k` with its identities shifted. -/
def unroll (body : List CustodyEvent) : Nat → List CustodyEvent
  | 0 => []
  | count + 1 => unroll body count ++ body.map (rename (shift count))

/-- The identities a trace acquires. -/
def acquires : List CustodyEvent → List Nat
  | [] => []
  | .acquire resource :: rest => resource :: acquires rest
  | .release _ :: rest => acquires rest

/-- What `count` iterations leave live when one leaves `leaked`. -/
def leftovers (leaked : List Nat) : Nat → List Nat
  | 0 => []
  | count + 1 => leaked.map (shift count) ++ leftovers leaked count

private theorem map_erase_of_injective {f : Nat → Nat}
    (injective : ∀ a b, f a = f b → a = b) (resource : Nat) :
    ∀ live : List Nat, (live.erase resource).map f = (live.map f).erase (f resource)
  | [] => rfl
  | head :: tail => by
    by_cases same : head = resource
    · simp [same]
    · have apart : f head ≠ f resource := fun equal => same (injective _ _ equal)
      simp [same, apart, map_erase_of_injective injective resource tail]

/-- One iteration runs the same beside anything else: its renamed identities
only have to be new. -/
private theorem replay_beside {f : Nat → Nat} (injective : ∀ a b, f a = f b → a = b)
    (outer past : List Nat) :
    ∀ (body : List CustodyEvent) (start final : Ledger),
      replay start body = some final →
      (∀ site ∈ acquires body, f site ∉ past) →
      replay ⟨start.live.map f ++ outer, start.acquired.map f ++ past⟩
          (body.map (rename f)) =
        some ⟨final.live.map f ++ outer, final.acquired.map f ++ past⟩
  | [], start, final, ran, _ => by
    simp only [replay, Option.some.injEq] at ran
    subst ran
    rfl
  | .acquire resource :: rest, start, final, ran, fresh => by
    by_cases before : resource ∈ start.acquired
    · simp [replay, step, before] at ran
    · simp only [replay, step, before, ite_false, Option.bind_some] at ran
      have new : f resource ∉ start.acquired.map f ++ past := by
        intro member
        rcases List.mem_append.mp member with own | old
        · obtain ⟨other, held, same⟩ := List.mem_map.mp own
          exact before (injective _ _ same ▸ held)
        · exact fresh resource (by simp [acquires]) old
      have next := replay_beside injective outer past rest _ final ran
        (fun site member => fresh site (by simp [acquires, member]))
      simp only [List.map_cons, rename, replay, step, new, ite_false, Option.bind_some]
      simpa using next
  | .release resource :: rest, start, final, ran, fresh => by
    by_cases held : resource ∈ start.live
    · simp only [replay, step, held, ite_true, Option.bind_some] at ran
      have mapped : f resource ∈ start.live.map f := List.mem_map_of_mem held
      have next := replay_beside injective outer past rest _ final ran
        (fun site member => fresh site (by simpa [acquires] using member))
      simp only [map_erase_of_injective injective] at next
      simp only [List.map_cons, rename, replay, step, List.mem_append, mapped, true_or,
        ite_true, Option.bind_some, List.erase_append_left _ mapped]
      exact next
    · simp [replay, step, held] at ran

private theorem acquired_after :
    ∀ (body : List CustodyEvent) (start final : Ledger),
      replay start body = some final →
      ∀ resource ∈ final.acquired, resource ∈ start.acquired ∨ resource ∈ acquires body
  | [], start, final, ran, resource, member => by
    simp only [replay, Option.some.injEq] at ran
    subst ran
    exact .inl member
  | .acquire taken :: rest, start, final, ran, resource, member => by
    by_cases before : taken ∈ start.acquired
    · simp [replay, step, before] at ran
    · simp only [replay, step, before, ite_false, Option.bind_some] at ran
      have later := acquired_after rest _ final ran resource member
      simp only [List.mem_cons, acquires] at later ⊢
      rcases later with (same | old) | new
      · exact .inr (.inl same)
      · exact .inl old
      · exact .inr (.inr new)
  | .release given_back :: rest, start, final, ran, resource, member => by
    by_cases held : given_back ∈ start.live
    · simp only [replay, step, held, ite_true, Option.bind_some] at ran
      simpa [acquires] using acquired_after rest _ final ran resource member
    · simp [replay, step, held] at ran

/-- Every count runs, and leaves the outer ledger plus what each iteration
leaked under that iteration's own identities. The premises: one iteration runs
from nothing, its sites are below the stride, and no iteration's identity was
acquired before the loop. -/
theorem unrolled_loop_runs {body : List CustodyEvent} {leaked taken : List Nat}
    (outer past : List Nat)
    (once : replay ⟨[], []⟩ body = some ⟨leaked, taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) :
    ∀ count, (∀ k < count, ∀ site ∈ acquires body, shift k site ∉ past) →
      ∃ acquired, replay ⟨outer, past⟩ (unroll body count) =
          some ⟨leftovers leaked count ++ outer, acquired⟩ ∧
        ∀ resource ∈ acquired, resource ∈ past ∨
          ∃ k < count, ∃ site ∈ acquires body, resource = shift k site
  | 0, _ => ⟨past, rfl, fun _ member => .inl member⟩
  | count + 1, fresh => by
    obtain ⟨acquired, ran, origin⟩ := unrolled_loop_runs outer past once narrow count
      (fun k below => fresh k (by omega))
    have new : ∀ site ∈ acquires body, shift count site ∉ acquired := by
      intro site member old
      rcases origin _ old with written | ⟨k, below, other, held, same⟩
      · exact fresh count (by omega) site member written
      · have := (shift_pair_injective (narrow site member) (narrow other held) same).2
        omega
    have injective : ∀ a b, shift count a = shift count b → a = b := by
      intro a b same
      simp only [shift] at same
      omega
    have last := replay_beside injective (leftovers leaked count ++ outer) acquired body
      ⟨[], []⟩ ⟨leaked, taken⟩ once new
    refine ⟨taken.map (shift count) ++ acquired, ?_, ?_⟩
    · rw [unroll, replay_append, ran]
      simpa [leftovers, List.append_assoc] using last
    · intro resource member
      rcases List.mem_append.mp member with own | old
      · obtain ⟨site, held, same⟩ := List.mem_map.mp own
        have inBody : site ∈ acquires body := by
          simpa using acquired_after body _ _ once site held
        exact .inr ⟨count, by omega, site, inBody, same.symm⟩
      · rcases origin _ old with written | ⟨k, below, rest⟩
        · exact .inl written
        · exact .inr ⟨k, by omega, rest⟩

/-- An exact loop whose body releases what it acquires leaves the live ledger it
found, at every count. -/
theorem identity_body_admitted_at_every_count {body : List CustodyEvent}
    {taken : List Nat} (outer past : List Nat)
    (once : replay ⟨[], []⟩ body = some ⟨[], taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) (count : Nat)
    (fresh : ∀ k < count, ∀ site ∈ acquires body, shift k site ∉ past) :
    ∃ acquired, replay ⟨outer, past⟩ (unroll body count) = some ⟨outer, acquired⟩ := by
  obtain ⟨acquired, ran, _⟩ := unrolled_loop_runs outer past once narrow count fresh
  have nothing : ∀ n, leftovers [] n = [] := by
    intro n
    induction n with
    | zero => rfl
    | succ n hypothesis => simp [leftovers, hypothesis]
  exact ⟨acquired, by simpa [nothing] using ran⟩

/-- Fresh identities do not hide a leak: a body that leaves something live
never returns to the ledger it found, at any positive count. -/
theorem leaking_body_never_restores_the_ledger {body : List CustodyEvent}
    {leaked taken : List Nat} (outer past : List Nat) (leaks : leaked ≠ [])
    (once : replay ⟨[], []⟩ body = some ⟨leaked, taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) (count : Nat)
    (fresh : ∀ k < count + 1, ∀ site ∈ acquires body, shift k site ∉ past)
    (acquired : List Nat) :
    replay ⟨outer, past⟩ (unroll body (count + 1)) ≠ some ⟨outer, acquired⟩ := by
  obtain ⟨_, ran, _⟩ := unrolled_loop_runs outer past once narrow (count + 1) fresh
  rw [ran]
  intro same
  have lengths := congrArg List.length (Ledger.mk.inj (Option.some.inj same)).1
  have positive := List.length_pos_iff.mpr leaks
  simp only [leftovers, List.length_append, List.length_map] at lengths
  omega

/-! The source decision the vectors bind: a function that acquires `1`, runs the
loop and releases `1` unless the body did. -/

/-- A statement of a summarized body with two sites, `2` and `3`. -/
inductive BodyStatement where
  | acquireFirst
  | dropFirst
  | acquireSecond
  | dropSecond
  | dropOuter
  deriving DecidableEq, Repr

/-- The statement in iteration `k`; the outer resource is not the body's. -/
def BodyStatement.event (k : Nat) : BodyStatement → CustodyEvent
  | .acquireFirst => .acquire (shift k 2)
  | .dropFirst => .release (shift k 2)
  | .acquireSecond => .acquire (shift k 3)
  | .dropSecond => .release (shift k 3)
  | .dropOuter => .release 1

def sourceTrace (body : List BodyStatement) : Nat → List CustodyEvent
  | 0 => []
  | count + 1 => sourceTrace body count ++ body.map (·.event count)

/-- Whether the function is admitted: it runs and returns with nothing live. -/
def exactLoopAdmitted (body : List BodyStatement) (count : Nat) : Bool :=
  let trace := .acquire 1 :: sourceTrace body count ++
    (if .dropOuter ∈ body then [] else [.release 1])
  match replay ⟨[], []⟩ trace with
  | some ledger => ledger.live.isEmpty
  | none => false

/-- The bound decision is about the unrolling the theorems above are about. -/
theorem sourceTrace_eq_unroll {body : List BodyStatement} (own : .dropOuter ∉ body) :
    ∀ count, sourceTrace body count = unroll (body.map (·.event 0)) count
  | 0 => rfl
  | count + 1 => by
    rw [sourceTrace, unroll, sourceTrace_eq_unroll own count, List.map_map]
    congr 1
    apply List.map_congr_left
    intro statement member
    cases statement with
    | dropOuter => exact absurd member own
    | _ => simp [BodyStatement.event, rename, shift]

/-- Whether a function of two exact loops, each acquiring and releasing at one
site, is admitted (card LOOP-SUMMARY-LOOP-SCOPE). The names the bodies bind are
not part of the ledger, so they do not decide. -/
def twoLoopsAdmitted (firstSite firstCount secondSite secondCount : Nat) : Bool :=
  let narrow := fun (site count : Nat) => decide (count ≤ 1 ∨ site < stride)
  let loop := fun (site : Nat) => unroll [.acquire site, .release site]
  narrow firstSite firstCount && narrow secondSite secondCount &&
    match replay ⟨[], []⟩ (loop firstSite firstCount ++ loop secondSite secondCount) with
    | some ledger => ledger.live.isEmpty
    | none => false

/-! # A count known only at run time (card LOOP-CALL-TRACE-IDENTITY)

A parameter-bounded loop runs `iterations argument` times in one emitted
function that is called any number of times (`qcore_core::bounded_call`). A call
starts at an *epoch*, and iteration `k` acquires `site + (epoch + k) * stride`.
The next call starts where this one's epochs end. -/

open QCore.SourceLoopEmission (iterations)

/-- `iteration_identity::IDENTITY_EPOCHS`. -/
def epochLimit : Nat := 4294967296

/-- The values of a `uint64_t`. -/
def word : Nat := 18446744073709551616

inductive EpochOutcome where
  | occupied (first afterLast : Nat)
  | noFreshIdentity
  | exhausted
  deriving DecidableEq, Repr

/-- `iteration_identity::identity_epochs`. -/
def callEpochs (site epoch count : Nat) : EpochOutcome :=
  if count = 0 then .occupied epoch epoch
  else if 1 < count ∧ stride ≤ site then .noFreshIdentity
  else if epoch + site / stride + count ≤ epochLimit then
    .occupied (epoch + site / stride) (epoch + site / stride + count)
  else .exhausted

/-- The outcome as the vectors spell it: the end, or a negative refusal. -/
def callEpochsEnd (site epoch count : Nat) : Int :=
  match callEpochs site epoch count with
  | .occupied _ afterLast => afterLast
  | .noFreshIdentity => -1
  | .exhausted => -2

/-- `iteration_identity::call_identity`. -/
def callIdentity (site epoch iteration : Nat) : Option Nat :=
  match identity site iteration with
  | some value =>
    if value + epoch * stride < word then some (value + epoch * stride) else none
  | none => none

def callIdentityValue (site epoch iteration : Nat) : Int :=
  match callIdentity site epoch iteration with
  | some value => value
  | none => -1

/-- The bound: what `callEpochs` admits has an identity for every iteration,
that identity fits `u64`, and its epoch is one of the call's. -/
theorem admitted_iteration_has_identity {site epoch count first afterLast k : Nat}
    (admitted : callEpochs site epoch count = .occupied first afterLast)
    (runs : k < count) :
    callIdentity site epoch k = some (shift (epoch + k) site) ∧
      shift (epoch + k) site < word ∧
      epoch * stride ≤ shift (epoch + k) site ∧
      shift (epoch + k) site < afterLast * stride := by
  have some_run : count ≠ 0 := by omega
  by_cases wide : 1 < count ∧ stride ≤ site
  · simp [callEpochs, some_run, wide] at admitted
  · by_cases room : epoch + site / stride + count ≤ epochLimit
    · simp only [callEpochs, some_run, wide, room, ite_false, ite_true,
        EpochOutcome.occupied.injEq] at admitted
      have written : identity site k = some (shift k site) := by
        by_cases start : k = 0
        · simp [identity, shift, start]
        · exact identity_eq_shift k (by omega)
      have moved : shift k site + epoch * stride = shift (epoch + k) site := by
        simp only [shift, stride]
        omega
      have fits : shift (epoch + k) site < word := by
        simp only [shift, stride, word, epochLimit] at *
        omega
      refine ⟨by simp [callIdentity, written, moved, fits], fits, ?_, ?_⟩ <;>
        simp only [shift, stride] at * <;> omega
    · simp [callEpochs, some_run, wide, room] at admitted

/-- The largest `u32` count is admitted, from the first epoch or the second. -/
theorem u32_maximum_admitted {site epoch : Nat} (narrow : site < stride)
    (early : epoch ≤ 1) :
    callEpochs site epoch 4294967295 = .occupied epoch (epoch + 4294967295) := by
  have low : site / stride = 0 := Nat.div_eq_of_lt narrow
  have thin : ¬ stride ≤ site := by omega
  have room : epoch + 4294967295 ≤ epochLimit := by
    simp only [epochLimit]
    omega
  simp [callEpochs, low, thin, room]

/-- Fail-closed: no site has identities for more iterations than there are
epochs, so the largest `i64` and `u64` counts are refused. -/
theorem count_above_epochs_refused (site epoch : Nat) {count : Nat}
    (above : epochLimit < count) :
    callEpochs site epoch count = .noFreshIdentity ∨
      callEpochs site epoch count = .exhausted := by
  have some_run : count ≠ 0 := by omega
  have full : ¬ epoch + site / stride + count ≤ epochLimit := by
    generalize site / stride = high
    omega
  by_cases wide : 1 < count ∧ stride ≤ site
  · simp [callEpochs, some_run, wide]
  · simp [callEpochs, some_run, wide, full]

/-! ## The emitted arithmetic. -/

/-- `UINT64_C(site) + (q_epoch + (uint64_t)q_i) * UINT64_C(4294967296)`, each
operation modulo `2 ^ 64`. -/
def emittedIdentity (site epoch counter : Nat) : Nat :=
  (site + (epoch + counter) % word * stride % word) % word

/-- What the emitted loop publishes for one site, counter from `i`; `none` when
the counter would overflow or the fuel runs out. -/
def publishing (maximum : Nat) (bound : Int) (site epoch : Nat) :
    Nat → Nat → Option (List Nat)
  | 0, _ => none
  | fuel + 1, i =>
    if (i : Int) < bound then
      if i < maximum then
        (publishing maximum bound site epoch fuel (i + 1)).map
          (emittedIdentity site epoch i :: ·)
      else none
    else some []

/-- The identities a site acquires in a call that runs it `count` times. -/
def siteIdentities (site epoch count : Nat) : List Nat :=
  (List.range count).map fun k => shift (epoch + k) site

private theorem publishing_from {maximum : Nat} {bound : Int} {site epoch : Nat}
    (held : bound ≤ (maximum : Int))
    (exact : ∀ k < iterations bound,
      emittedIdentity site epoch k = shift (epoch + k) site) :
    ∀ remaining i, i + remaining = iterations bound →
      publishing maximum bound site epoch (remaining + 1) i =
        some ((List.range' i remaining).map fun k => shift (epoch + k) site)
  | 0, i, reached => by
    have stop : ¬ (i : Int) < bound := by simp only [iterations] at reached; omega
    simp [publishing, stop]
  | remaining + 1, i, reached => by
    have go : (i : Int) < bound := by simp only [iterations] at reached; omega
    have room : i < maximum := by omega
    have next := publishing_from held exact remaining (i + 1) (by omega)
    rw [publishing, ite_eq_left go, ite_eq_left room, next, exact i (by omega)]
    simp [List.range'_succ]

/-- For an argument its parameter holds, the emitted loop publishes exactly the
identities of its iterations: neither the counter nor the identity wraps. -/
theorem emitted_loop_publishes_its_identities {maximum : Nat} {argument : Int}
    {site epoch first afterLast : Nat} (held : argument ≤ (maximum : Int))
    (admitted : callEpochs site epoch (iterations argument) =
      .occupied first afterLast) :
    publishing maximum argument site epoch (iterations argument + 1) 0 =
      some (siteIdentities site epoch (iterations argument)) := by
  have exact : ∀ k < iterations argument,
      emittedIdentity site epoch k = shift (epoch + k) site := by
    intro k runs
    have fits := (admitted_iteration_has_identity admitted runs).2.1
    simp only [emittedIdentity, shift, stride, word] at *
    omega
  rw [publishing_from held exact _ 0 (by omega), siteIdentities, List.range_eq_range']

/-! ## A whole run. -/

/-- One acquisition site of a called function and how often the call runs it:
once outside a loop, `iterations argument` times inside one. -/
structure Acquisition where
  site : Nat
  count : Nat
  deriving DecidableEq, Repr

/-- Two sites of one call would share an identity
(`BoundedCallRefusal::IdentityCollision`). -/
def overlap (a b : Acquisition) : Bool :=
  decide (a.count ≠ 0 ∧ b.count ≠ 0 ∧ a.site % stride = b.site % stride ∧
    a.site / stride < b.site / stride + b.count ∧
    b.site / stride < a.site / stride + a.count)

def sitesApart : List Acquisition → Bool
  | [] => true
  | a :: rest => rest.all (fun b => !overlap a b) && sitesApart rest

/-- The end of the epochs a call uses, or `none` when a site has none. -/
def callEnd (epoch : Nat) : List Acquisition → Option Nat
  | [] => some epoch
  | a :: rest =>
    match callEpochs a.site epoch a.count, callEnd epoch rest with
    | .occupied _ afterLast, some other => some (max afterLast other)
    | _, _ => none

/-- `BoundedCall::new`'s identity gates: where the next call starts. -/
def admitCall (epoch : Nat) (call : List Acquisition) : Option Nat :=
  if sitesApart call then callEnd epoch call else none

/-- The calls of one run, of any functions, each from where the last ended. -/
def admitRun : Nat → List (List Acquisition) → Option Nat
  | epoch, [] => some epoch
  | epoch, call :: rest => (admitCall epoch call).bind (admitRun · rest)

/-- Every identity a call acquires, site by site. The order of the trace is not
stated: uniqueness does not depend on it. -/
def callIdentities (epoch : Nat) : List Acquisition → List Nat
  | [] => []
  | a :: rest => siteIdentities a.site epoch a.count ++ callIdentities epoch rest

def runIdentities : Nat → List (List Acquisition) → List Nat
  | _, [] => []
  | epoch, call :: rest =>
    callIdentities epoch call ++
      match admitCall epoch call with
      | some next => runIdentities next rest
      | none => []

private theorem mem_site {site epoch count value : Nat} :
    value ∈ siteIdentities site epoch count ↔
      ∃ k < count, shift (epoch + k) site = value := by
  simp [siteIdentities]

private theorem site_unique (site epoch count : Nat) :
    (siteIdentities site epoch count).Nodup := by
  unfold siteIdentities List.Nodup
  rw [List.pairwise_map]
  refine List.Pairwise.imp ?_ (List.nodup_range (n := count))
  intro j k apart same
  simp only [shift, stride] at same
  omega

private theorem mem_call {epoch value : Nat} :
    ∀ {call : List Acquisition}, value ∈ callIdentities epoch call →
      ∃ a ∈ call, value ∈ siteIdentities a.site epoch a.count
  | a :: rest, member => by
    rcases List.mem_append.mp member with own | later
    · exact ⟨a, by simp, own⟩
    · obtain ⟨b, held, found⟩ := mem_call later
      exact ⟨b, by simp [held], found⟩

private theorem call_unique (epoch : Nat) :
    ∀ call : List Acquisition, sitesApart call = true →
      (callIdentities epoch call).Nodup
  | [], _ => List.nodup_nil
  | a :: rest, apart => by
    simp only [sitesApart, Bool.and_eq_true, List.all_eq_true] at apart
    unfold callIdentities List.Nodup
    rw [List.pairwise_append]
    refine ⟨site_unique _ _ _, call_unique epoch rest apart.2, ?_⟩
    intro value own other later same
    subst same
    obtain ⟨b, held, found⟩ := mem_call later
    obtain ⟨j, runsA, atA⟩ := mem_site.mp own
    obtain ⟨k, runsB, atB⟩ := mem_site.mp found
    have clear := apart.1 b held
    simp only [overlap, Bool.not_eq_true', decide_eq_false_iff_not] at clear
    apply clear
    simp only [shift, stride] at *
    omega

private theorem call_bounds (epoch : Nat) :
    ∀ (call : List Acquisition) (last : Nat), callEnd epoch call = some last →
      epoch ≤ last ∧ ∀ value ∈ callIdentities epoch call,
        epoch * stride ≤ value ∧ value < last * stride ∧ value < word
  | [], last, ends => by
    simp only [callEnd, Option.some.injEq] at ends
    simp [callIdentities, ends]
  | a :: rest, last, ends => by
    cases own : callEpochs a.site epoch a.count with
    | noFreshIdentity => simp [callEnd, own] at ends
    | exhausted => simp [callEnd, own] at ends
    | occupied first afterLast =>
      cases later : callEnd epoch rest with
      | none => simp [callEnd, own, later] at ends
      | some other =>
        simp only [callEnd, own, later, Option.some.injEq] at ends
        have below := call_bounds epoch rest other later
        refine ⟨by omega, ?_⟩
        intro value member
        rcases List.mem_append.mp member with mine | theirs
        · obtain ⟨k, runs, same⟩ := mem_site.mp mine
          have bound := (admitted_iteration_has_identity own runs).2
          rw [same] at bound
          refine ⟨bound.2.1, ?_, bound.1⟩
          simp only [stride] at *
          omega
        · have bound := below.2 value theirs
          refine ⟨bound.1, ?_, bound.2.2⟩
          simp only [stride] at *
          omega

private theorem run_bounds :
    ∀ (calls : List (List Acquisition)) (epoch last : Nat),
      admitRun epoch calls = some last →
      (runIdentities epoch calls).Nodup ∧
        ∀ value ∈ runIdentities epoch calls, epoch * stride ≤ value ∧ value < word
  | [], _, _, _ => ⟨List.nodup_nil, by simp [runIdentities]⟩
  | call :: rest, epoch, last, ran => by
    cases admitted : admitCall epoch call with
    | none => simp [admitRun, admitted] at ran
    | some next =>
      simp only [admitRun, admitted, Option.bind_some] at ran
      have later := run_bounds rest next last ran
      by_cases apart : sitesApart call = true
      · simp only [admitCall, apart, ite_true] at admitted
        have bound := call_bounds epoch call next admitted
        simp only [runIdentities, admitCall, apart, ite_true, admitted]
        constructor
        · unfold List.Nodup
          rw [List.pairwise_append]
          refine ⟨call_unique epoch call apart, later.1, ?_⟩
          intro value own other after same
          have before := bound.2 value own
          have beyond := later.2 other after
          omega
        · intro value member
          rcases List.mem_append.mp member with own | after
          · exact ⟨(bound.2 value own).1, (bound.2 value own).2.2⟩
          · have beyond := later.2 value after
            exact ⟨Nat.le_trans (Nat.mul_le_mul_right stride bound.1) beyond.1, beyond.2⟩
      · simp [admitCall, apart] at admitted

/-- In an admitted run no two allocations share an identity, across the
iterations of a loop, the sites of a function, the calls of one function and the
calls of different functions; and every identity fits `u64`. -/
theorem run_identities_unique {calls : List (List Acquisition)} {last : Nat}
    (admitted : admitRun 0 calls = some last) :
    (runIdentities 0 calls).Nodup ∧ ∀ value ∈ runIdentities 0 calls, value < word :=
  ⟨(run_bounds calls 0 last admitted).1,
    fun value member => ((run_bounds calls 0 last admitted).2 value member).2⟩

/-- `SourceProgram::validate` over a caller that acquires `outer` itself. -/
def programAdmitted (outer : List Nat) (calls : List (List Acquisition)) : Bool :=
  decide outer.Nodup && (admitRun 0 calls).isSome &&
    outer.all fun own => decide (own ∉ runIdentities 0 calls) &&
      calls.all fun call => call.all fun a => decide (a.site ≠ own)

/-- The caller's written literals are part of the same guarantee. -/
theorem program_identities_unique {outer : List Nat}
    {calls : List (List Acquisition)} (admitted : programAdmitted outer calls = true) :
    (outer ++ runIdentities 0 calls).Nodup := by
  simp only [programAdmitted, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true,
    Option.isSome_iff_exists] at admitted
  obtain ⟨⟨own, last, ran⟩, apart⟩ := admitted
  unfold List.Nodup
  rw [List.pairwise_append]
  refine ⟨own, (run_identities_unique ran).1, ?_⟩
  intro value mine other theirs same
  exact (apart value mine).1 (same ▸ theirs)

/-- Fail-closed: a caller literal that a call computes is refused. -/
theorem written_computed_identity_refused {outer : List Nat}
    {calls : List (List Acquisition)} {value : Nat} (written : value ∈ outer)
    (computed : value ∈ runIdentities 0 calls) :
    programAdmitted outer calls = false := by
  cases decision : programAdmitted outer calls with
  | false => rfl
  | true =>
    simp only [programAdmitted, Bool.and_eq_true, decide_eq_true_eq,
      List.all_eq_true] at decision
    exact absurd computed (decision.2 value written).1

/-- Why a call needs its epoch: from one epoch, any two calls that run a site
share its first identity. -/
theorem one_epoch_repeats_across_calls (site epoch : Nat) {first second : Nat}
    (runsFirst : 0 < first) (runsSecond : 0 < second) :
    ¬ (siteIdentities site epoch first ++ siteIdentities site epoch second).Nodup := by
  intro unique
  unfold List.Nodup at unique
  rw [List.pairwise_append] at unique
  exact unique.2.2 _ (mem_site.mpr ⟨0, runsFirst, rfl⟩) _
    (mem_site.mpr ⟨0, runsSecond, rfl⟩) rfl

/-- A called loop whose body releases what it acquires leaves the live ledger it
found, at every run-time count and from every epoch: `unroll` moved by the
epoch is iteration `k` at `epoch + k`. -/
theorem called_loop_restores_the_ledger {body : List CustodyEvent} {taken : List Nat}
    (outer past : List Nat) (once : replay ⟨[], []⟩ body = some ⟨[], taken⟩)
    (narrow : ∀ site ∈ acquires body, site < stride) (epoch : Nat) (argument : Int)
    (fresh : ∀ value ∈ acquires (unroll body (iterations argument)),
      shift epoch value ∉ past) :
    ∃ acquired, replay ⟨outer, past⟩
        ((unroll body (iterations argument)).map (rename (shift epoch))) =
      some ⟨outer, acquired⟩ := by
  obtain ⟨acquired, ran⟩ := identity_body_admitted_at_every_count [] [] once narrow
    (iterations argument) (by simp)
  have injective : ∀ a b, shift epoch a = shift epoch b → a = b := by
    intro a b same
    simp only [shift] at same
    omega
  exact ⟨_, by simpa using replay_beside injective outer past _ _ _ ran fresh⟩

/-- The two shifts are one: iteration `k` of a call at `epoch`. -/
theorem epoch_shift_composes (site epoch k : Nat) :
    shift epoch (shift k site) = shift (epoch + k) site := by
  simp only [shift, stride]
  omega

/-- The source decision the vectors bind: `helper` acquires `beside` once and `2`
in its loop, and the entry acquires `outer`, then calls `helper(first)` and
`helper(second)`. One function names a literal at one site only. -/
def twoCallsAdmitted (outer beside first second : Nat) : Bool :=
  decide (beside ≠ 2) &&
    programAdmitted [outer] [[⟨beside, 1⟩, ⟨2, first⟩], [⟨beside, 1⟩, ⟨2, second⟩]]

end QCore.SourceLoopIteration
