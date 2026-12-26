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

This is a model of the scheme and of the checked unrolling. It is not a
refinement of the emitted C. -/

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

end QCore.SourceLoopIteration
