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

import QCore.Concurrency

namespace QCore.CondvarJoin

/-! Card **W47-CONDVAR-JOIN-PUBLICATION** (gateway rule 10q, contract
specification §C04.10, the narrowed amendment of constraint 27): condition
variable publication (C4) and join before release (C5).

Companion to `crates/qcore-core/src/condvar_join.rs`,
`crates/qcore-c-gateway/src/condvar_census.rs` and
`crates/quirin-source-analysis/src/condvar_join_census.rs`.

* **The condvar edge.** A wait releases and reacquires its mutex, so the
  waiter's critical section is split at every wait and each wakeup's recheck
  starts a new section. The mutex totally orders sections; a schedule is a
  list of sections. When the publisher's section writes every result and then
  the predicate, and no other section writes either, any prefix of the
  schedule whose memory shows the predicate set shows exactly the published
  snapshot (`observed_done_reads_the_published_snapshot`); before the
  publication the predicate is unset (`no_claim_before_publication`).
* **The waiter.** A wakeup without the predicate waits again, whatever woke
  it; a timeout that leaves the loop claims nothing; only an observed
  predicate claims (`a_claim_needs_the_predicate`,
  `a_wakeup_without_the_predicate_claims_nothing`, `a_run_claims_only_at_an_observed_predicate`).
* **Join before release.** A thread acts only while live; only a checked,
  successful join ends it. If every live thread that retains an object was so
  joined when the object is released, no thread started before the release
  that retains it accesses it afterwards
  (`join_before_release_leaves_no_access_after_it`). A timeout, a publication,
  an unchecked or a failed join leave the live set unchanged
  (`a_timeout_is_not_a_join`, `publication_is_not_a_join`,
  `an_unchecked_or_failed_join_grants_nothing`).
* **Decisions.** The kernel's verdicts: only a discharge admits; every kept
  refusal refuses; a discharged wait is in a predicate loop under its mutex;
  a discharged signal holds the paired mutex; a discharged release saw a
  checked join on every path; the per-unit route never discharges. -/

/-! ## Verdicts -/

inductive Verdict where
  | discharged
  | unresolved
  | notDischarged
  | refused
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .discharged => 0
  | .unresolved => 1
  | .notDischarged => 2
  | .refused => 3

/-- Composition: the more severe verdict. -/
def Verdict.join (a b : Verdict) : Verdict := if b.rank > a.rank then b else a

def Verdict.admits : Verdict → Bool
  | .discharged => true
  | _ => false

theorem only_a_discharge_admits {v : Verdict} (h : v.admits = true) : v = .discharged := by
  cases v <;> simp_all [Verdict.admits]

theorem a_join_is_no_less_severe (a b : Verdict) :
    a.rank ≤ (a.join b).rank ∧ b.rank ≤ (a.join b).rank := by
  unfold Verdict.join
  by_cases h : b.rank > a.rank <;> simp [h] <;> omega

theorem a_joined_discharge_needs_both (a b : Verdict) (h : (a.join b) = .discharged) :
    a = .discharged ∧ b = .discharged := by
  cases a <;> cases b <;> simp_all [Verdict.join, Verdict.rank]

/-! ## Kept refusals (constraint 27 as amended) -/

inductive Refusal where
  | broadcast
  | waitOutsidePredicateLoop
  | signalWithoutMutex
  | condvarWithTwoMutexes
  | staticInitializer
  | c11Condvar
  | rwlock
  | tryOrTimedLock
  | recursiveOrDynamicMutex
  deriving DecidableEq, Repr

/-- A shape the lift does not name is a kept refusal: its verdict. -/
def refusalVerdict (_ : Refusal) : Verdict := .refused

theorem every_kept_refusal_refuses (r : Refusal) : (refusalVerdict r).admits = false := by
  simp [refusalVerdict, Verdict.admits]

inductive Held where
  | yes
  | no
  | unknown
  deriving DecidableEq, Repr

inductive LoopBody where
  | waitOnly
  | waitThenBreakOnNonzero
  | other
  deriving DecidableEq, Repr

/-- One wait, as the census reads it. `inLoop` is false for a wait outside a
predicate loop; `predicate` says the loop condition reads a field. -/
structure WaitSite where
  twoMutexes : Bool
  inLoop : Bool
  predicate : Bool
  held : Held
  underMutex : Bool
  body : LoopBody
  timed : Bool
  deriving DecidableEq, Repr

/-- `wait_verdict`. -/
def waitVerdict (w : WaitSite) : Verdict :=
  if w.twoMutexes then .refused
  else if !w.inLoop || !w.predicate then .refused
  else match w.held with
    | .no => .notDischarged
    | .unknown => .unresolved
    | .yes =>
      if !w.underMutex then .notDischarged
      else match w.body with
        | .waitOnly => .discharged
        | .waitThenBreakOnNonzero => if w.timed then .discharged else .unresolved
        | .other => .unresolved

theorem a_wait_outside_a_predicate_loop_refuses (w : WaitSite) (h : w.inLoop = false) :
    waitVerdict w = .refused := by
  unfold waitVerdict; cases w.twoMutexes <;> simp [h]

theorem one_condvar_with_two_mutexes_refuses_a_wait (w : WaitSite) (h : w.twoMutexes = true) :
    waitVerdict w = .refused := by
  simp [waitVerdict, h]

theorem a_discharged_wait_rechecks_under_its_mutex (w : WaitSite)
    (h : waitVerdict w = .discharged) :
    w.twoMutexes = false ∧ w.inLoop = true ∧ w.predicate = true ∧ w.held = .yes ∧
      w.underMutex = true := by
  unfold waitVerdict at h
  cases h1 : w.twoMutexes <;> cases h2 : w.inLoop <;> cases h3 : w.predicate <;>
    cases h4 : w.held <;> cases h5 : w.underMutex <;> cases h6 : w.body <;>
    cases h7 : w.timed <;> simp_all

/-- One signal: whether it is a broadcast, the condvar's pairing, and whether
the paired mutex is held (or not decided). -/
structure SignalSite where
  broadcast : Bool
  twoMutexes : Bool
  paired : Bool
  heldPaired : Bool
  heldUnknown : Bool
  deriving DecidableEq, Repr

/-- `signal_verdict`. -/
def signalVerdict (s : SignalSite) : Verdict :=
  if s.broadcast then .refused
  else if s.twoMutexes then .refused
  else if !s.paired then .unresolved
  else if s.heldPaired then .discharged
  else if s.heldUnknown then .unresolved
  else .refused

theorem a_broadcast_refuses (s : SignalSite) (h : s.broadcast = true) :
    signalVerdict s = .refused := by
  simp [signalVerdict, h]

theorem a_signal_without_the_mutex_refuses (s : SignalSite) (hb : s.broadcast = false)
    (ht : s.twoMutexes = false) (hp : s.paired = true) (hh : s.heldPaired = false)
    (hu : s.heldUnknown = false) : signalVerdict s = .refused := by
  simp [signalVerdict, hb, ht, hp, hh, hu]

theorem a_discharged_signal_holds_the_paired_mutex (s : SignalSite)
    (h : signalVerdict s = .discharged) : s.broadcast = false ∧ s.heldPaired = true := by
  unfold signalVerdict at h
  cases h1 : s.broadcast <;> cases h2 : s.twoMutexes <;> cases h3 : s.paired <;>
    cases h4 : s.heldPaired <;> cases h5 : s.heldUnknown <;> simp_all

/-- The per-unit resource route derives no thread, predicate loop or join. -/
def perUnitRouteVerdict : Verdict := .unresolved

theorem the_per_unit_route_refuses_every_synchronization_call :
    perUnitRouteVerdict.admits = false := by
  simp [perUnitRouteVerdict, Verdict.admits]

/-! ## The waiter (NC8) -/

inductive Wakeup where
  | signalled
  | spurious
  | timedOut
  deriving DecidableEq, Repr

inductive Step where
  | rewait
  | claim
  | exitWithoutClaim
  deriving DecidableEq, Repr

/-- `waiter_step`: the predicate is rechecked under the reacquired mutex after
every wakeup. -/
def waiterStep (predicate : Bool) (w : Wakeup) (breakOnTimeout : Bool) : Step :=
  if predicate then .claim
  else if w = .timedOut ∧ breakOnTimeout = true then .exitWithoutClaim
  else .rewait

theorem a_claim_needs_the_predicate {p : Bool} {w : Wakeup} {b : Bool}
    (h : waiterStep p w b = .claim) : p = true := by
  unfold waiterStep at h
  cases p <;> simp_all
  split at h <;> simp_all

theorem a_wakeup_without_the_predicate_claims_nothing (w : Wakeup) (b : Bool) :
    waiterStep false w b ≠ .claim := by
  intro h
  exact absurd (a_claim_needs_the_predicate h) (by simp)

theorem a_spurious_wakeup_waits_again (b : Bool) :
    waiterStep false .spurious b = .rewait := by
  simp [waiterStep]

theorem a_timeout_that_leaves_claims_nothing :
    waiterStep false .timedOut true = .exitWithoutClaim := by
  simp [waiterStep]

/-- `run_waiter`: `some true` claims, `some false` left without a claim. -/
def runWaiter : List (Bool × Wakeup) → Bool → Option Bool
  | [], _ => none
  | (p, w) :: rest, b =>
    match waiterStep p w b with
    | .claim => some true
    | .exitWithoutClaim => some false
    | .rewait => runWaiter rest b

theorem a_run_claims_only_at_an_observed_predicate :
    ∀ (xs : List (Bool × Wakeup)) (b : Bool), runWaiter xs b = some true →
      ∃ w, (true, w) ∈ xs
  | [], _, h => by simp [runWaiter] at h
  | (p, w) :: rest, b, h => by
    unfold runWaiter at h
    cases hs : waiterStep p w b with
    | claim =>
      have := a_claim_needs_the_predicate hs
      subst this
      exact ⟨w, by simp⟩
    | exitWithoutClaim => simp [hs] at h
    | rewait =>
      simp [hs] at h
      obtain ⟨w', hw'⟩ := a_run_claims_only_at_an_observed_predicate rest b h
      exact ⟨w', by simp [hw']⟩

/-! ## Publication through mutex sections (the condvar edge) -/

abbrev Field := Nat
abbrev Memory := Field → Nat

inductive Op where
  | write (f : Field) (v : Nat)
  | read (f : Field)
  deriving DecidableEq, Repr

def Op.writes : Op → Field → Bool
  | .write g _, f => g == f
  | .read _, _ => false

def apply (m : Memory) : Op → Memory
  | .write f v => fun g => if g = f then v else m g
  | .read _ => m

/-- One critical section, run atomically under the mutex. -/
def runSection (m : Memory) (s : List Op) : Memory := s.foldl apply m

/-- A schedule: sections in the order the mutex serialises them. -/
def run (m : Memory) (sched : List (List Op)) : Memory := sched.foldl runSection m

theorem apply_other {m : Memory} {op : Op} {f : Field} (h : op.writes f = false) :
    apply m op f = m f := by
  cases op with
  | write g v =>
    simp [Op.writes] at h
    simp [apply]
    intro hfg
    exact absurd hfg.symm h
  | read g => simp [apply]

theorem runSection_other :
    ∀ (s : List Op) (m : Memory) (f : Field), (∀ op ∈ s, op.writes f = false) →
      runSection m s f = m f
  | [], _, _, _ => rfl
  | op :: rest, m, f, h => by
    simp only [runSection, List.foldl_cons]
    have hop : op.writes f = false := h op (by simp)
    have := runSection_other rest (apply m op) f (fun o ho => h o (by simp [ho]))
    simp only [runSection] at this
    rw [this, apply_other hop]

theorem run_other :
    ∀ (sched : List (List Op)) (m : Memory) (f : Field),
      (∀ s ∈ sched, ∀ op ∈ s, op.writes f = false) → run m sched f = m f
  | [], _, _, _ => rfl
  | s :: rest, m, f, h => by
    simp only [run, List.foldl_cons]
    have := run_other rest (runSection m s) f (fun t ht => h t (by simp [ht]))
    simp only [run] at this
    rw [this, runSection_other s m f (h s (by simp))]

theorem run_append (m : Memory) (a b : List (List Op)) : run m (a ++ b) = run (run m a) b := by
  simp [run, List.foldl_append]

/-- The publisher's section: every result field gets its snapshot value, then
the predicate is set. -/
def publication (results : List Field) (snap : Field → Nat) (done : Field) : List Op :=
  results.map (fun f => Op.write f (snap f)) ++ [Op.write done 1]

theorem writes_set :
    ∀ (fs : List Field) (m : Memory) (snap : Field → Nat) (f : Field), f ∈ fs →
      runSection m (fs.map (fun g => Op.write g (snap g))) f = snap f
  | [], _, _, _, h => by simp at h
  | g :: rest, m, snap, f, h => by
    simp only [List.map_cons, runSection, List.foldl_cons]
    by_cases hin : f ∈ rest
    · have := writes_set rest (apply m (Op.write g (snap g))) snap f hin
      simpa [runSection] using this
    · have hfg : f = g := by simpa [hin] using h
      subst hfg
      have hother : ∀ op ∈ rest.map (fun g => Op.write g (snap g)), op.writes f = false := by
        intro op hop
        simp only [List.mem_map] at hop
        obtain ⟨g', hg', rfl⟩ := hop
        simp [Op.writes]
        intro heq
        exact hin (heq ▸ hg')
      have := runSection_other _ (apply m (Op.write f (snap f))) f hother
      simp only [runSection] at this
      rw [this]
      simp [apply]

theorem publication_sets (results : List Field) (snap : Field → Nat) (done : Field)
    (hd : done ∉ results) (m : Memory) :
    runSection m (publication results snap done) done = 1 ∧
      ∀ f ∈ results, runSection m (publication results snap done) f = snap f := by
  unfold publication runSection
  rw [List.foldl_append]
  constructor
  · simp [apply]
  · intro f hf
    have hne : f ≠ done := fun h => hd (h ▸ hf)
    simp only [List.foldl_cons, List.foldl_nil, apply, hne, ↓reduceIte]
    exact writes_set results m snap f hf

/-- No section other than the publication writes the predicate or a result. -/
def Quiet (results : List Field) (done : Field) (sched : List (List Op)) : Prop :=
  ∀ s ∈ sched, ∀ op ∈ s, op.writes done = false ∧ ∀ f ∈ results, op.writes f = false

/-- Before the publication the predicate is unset: a waiter rechecking it
under the mutex makes no result claim. -/
theorem no_claim_before_publication (results : List Field) (done : Field) (m0 : Memory)
    (h0 : m0 done = 0) (pre : List (List Op)) (hq : Quiet results done pre) (k : Nat) :
    run m0 (pre.take k) done = 0 := by
  rw [run_other]
  · exact h0
  · intro s hs op hop
    exact (hq s (List.mem_of_mem_take hs) op hop).1

/-- After the publication every recheck that sees the predicate reads the
published snapshot. -/
theorem after_publication_the_snapshot_holds (results : List Field) (snap : Field → Nat)
    (done : Field) (hd : done ∉ results) (m0 : Memory) (pre post : List (List Op))
    (hq : Quiet results done post) (k : Nat) :
    run m0 (pre ++ publication results snap done :: post.take k) done = 1 ∧
      ∀ f ∈ results, run m0 (pre ++ publication results snap done :: post.take k) f = snap f := by
  have split : pre ++ publication results snap done :: post.take k =
      (pre ++ [publication results snap done]) ++ post.take k := by simp
  rw [split, run_append, run_append]
  have hpub := publication_sets results snap done hd (run m0 pre)
  simp only [run, List.foldl_cons, List.foldl_nil] at hpub ⊢
  constructor
  · have := run_other (post.take k) (runSection (run m0 pre) (publication results snap done)) done
      (fun s hs op hop => (hq s (List.mem_of_mem_take hs) op hop).1)
    simp only [run] at this
    rw [this]
    exact hpub.1
  · intro f hf
    have := run_other (post.take k) (runSection (run m0 pre) (publication results snap done)) f
      (fun s hs op hop => (hq s (List.mem_of_mem_take hs) op hop).2 f hf)
    simp only [run] at this
    rw [this]
    exact hpub.2 f hf

/-- **C4.** In a schedule `pre ++ W :: post` whose only writer of the predicate
and the results is the publication `W`, every prefix in which the predicate is
observed set reads exactly the published snapshot. -/
theorem observed_done_reads_the_published_snapshot (results : List Field)
    (snap : Field → Nat) (done : Field) (hd : done ∉ results) (m0 : Memory)
    (h0 : m0 done = 0) (pre post : List (List Op)) (hpre : Quiet results done pre)
    (hpost : Quiet results done post) (n : Nat)
    (seen : run m0 ((pre ++ publication results snap done :: post).take n) done = 1) :
    ∀ f ∈ results, run m0 ((pre ++ publication results snap done :: post).take n) f = snap f := by
  rw [List.take_append] at seen ⊢
  by_cases hn : n ≤ pre.length
  · have hz : n - pre.length = 0 := by omega
    rw [hz] at seen
    simp only [List.take_zero, List.append_nil] at seen
    rw [no_claim_before_publication results done m0 h0 pre hpre n] at seen
    simp at seen
  · have hpre_all : pre.take n = pre := List.take_of_length_le (by omega)
    obtain ⟨k, hk⟩ : ∃ k, n - pre.length = k + 1 := ⟨n - pre.length - 1, by omega⟩
    rw [hpre_all, hk, List.take_succ_cons]
    exact (after_publication_the_snapshot_holds results snap done hd m0 pre post hpost k).2

/-! ## Join before release (C5) -/

abbrev Thread := Nat
abbrev Obj := Nat

structure ThreadState where
  started : List Thread
  live : List Thread
  released : List Obj
  deriving DecidableEq, Repr

inductive Event where
  | spawn (t : Thread)
  | access (t : Thread) (o : Obj)
  /-- A join whose zero result the path checked. -/
  | joinChecked (t : Thread)
  /-- A join whose result is unchecked, or known to have failed. -/
  | joinUnchecked (t : Thread)
  | joinFailed (t : Thread)
  | timeout
  | publish (t : Thread)
  | release (o : Obj)
  deriving DecidableEq, Repr

/-- The release rule: every live thread that retains the object has ended. -/
def ReleaseOk (retains : Thread → Obj → Bool) (s : ThreadState) (o : Obj) : Prop :=
  ∀ t ∈ s.live, retains t o = false

/-- Execution: a thread acts only while live; a spawned thread is fresh; only
a checked join ends a thread; a release must satisfy the rule. -/
def step (retains : Thread → Obj → Bool) (s : ThreadState) : Event → Option ThreadState
  | .spawn t => if t ∈ s.started then none
      else some { s with started := t :: s.started, live := t :: s.live }
  | .access t o => if t ∈ s.live ∧ o ∉ s.released then some s else none
  | .joinChecked t => some { s with live := s.live.filter (· ≠ t) }
  | .joinUnchecked _ | .joinFailed _ | .timeout | .publish _ => some s
  | .release o => if (s.live.all fun t => !retains t o) then
      some { s with released := o :: s.released } else none

def exec (retains : Thread → Obj → Bool) : ThreadState → List Event → Option ThreadState
  | s, [] => some s
  | s, e :: rest => (step retains s e).bind (fun s' => exec retains s' rest)

theorem a_timeout_is_not_a_join (retains : Thread → Obj → Bool) (s : ThreadState) :
    step retains s .timeout = some s := rfl

theorem publication_is_not_a_join (retains : Thread → Obj → Bool) (s : ThreadState)
    (t : Thread) : step retains s (.publish t) = some s := rfl

theorem an_unchecked_or_failed_join_grants_nothing (retains : Thread → Obj → Bool)
    (s : ThreadState) (t : Thread) :
    step retains s (.joinUnchecked t) = some s ∧ step retains s (.joinFailed t) = some s :=
  ⟨rfl, rfl⟩

/-- A release is accepted exactly under the rule. -/
theorem an_accepted_release_joined_every_retainer (retains : Thread → Obj → Bool)
    (s s' : ThreadState) (o : Obj) (h : step retains s (.release o) = some s') :
    ReleaseOk retains s o := by
  simp only [step] at h
  split at h
  · rename_i hall
    intro t ht
    have := List.all_eq_true.mp hall t ht
    simpa using this
  · simp at h

/-- While a started thread is not live, no step makes it live again. -/
theorem ended_stays_ended (retains : Thread → Obj → Bool) (t : Thread) :
    ∀ (evs : List Event) (s s' : ThreadState), t ∈ s.started → t ∉ s.live →
      exec retains s evs = some s' → t ∈ s'.started ∧ t ∉ s'.live
  | [], s, s', hs, hl, h => by
    simp [exec] at h
    subst h
    exact ⟨hs, hl⟩
  | e :: rest, s, s', hs, hl, h => by
    simp only [exec] at h
    cases hstep : step retains s e with
    | none => simp [hstep] at h
    | some s1 =>
      simp [hstep] at h
      have hs1 : t ∈ s1.started ∧ t ∉ s1.live := by
        cases e with
        | spawn u =>
          simp only [step] at hstep
          split at hstep
          · simp at hstep
          · rename_i hu
            simp only [Option.some.injEq] at hstep
            subst hstep
            refine ⟨by simp [hs], ?_⟩
            simp only [List.mem_cons, not_or]
            exact ⟨fun htu => hu (htu ▸ hs), hl⟩
        | access u o =>
          simp only [step] at hstep
          split at hstep
          · simp only [Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
          · simp at hstep
        | joinChecked u =>
          simp only [step, Option.some.injEq] at hstep
          subst hstep
          refine ⟨hs, ?_⟩
          simp [List.mem_filter, hl]
        | joinUnchecked u =>
          simp only [step, Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
        | joinFailed u =>
          simp only [step, Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
        | timeout =>
          simp only [step, Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
        | publish u =>
          simp only [step, Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
        | release o =>
          simp only [step] at hstep
          split at hstep
          · simp only [Option.some.injEq] at hstep; subst hstep; exact ⟨hs, hl⟩
          · simp at hstep
      exact ended_stays_ended retains t rest s1 s' hs1.1 hs1.2 h

/-- An ended thread (started, not live) never acts again. -/
theorem an_ended_thread_never_acts (retains : Thread → Obj → Bool) (t : Thread) (o : Obj) :
    ∀ (post : List Event) (s s' : ThreadState), t ∈ s.started → t ∉ s.live →
      exec retains s post = some s' → Event.access t o ∉ post
  | [], _, _, _, _, _ => by simp
  | e :: rest, s, s', hs, hl, h => by
    simp only [exec] at h
    cases hstep : step retains s e with
    | none => simp [hstep] at h
    | some s1 =>
      simp [hstep] at h
      intro hmem
      rcases List.mem_cons.mp hmem with heq | hrest
      · subst heq
        simp only [step] at hstep
        split at hstep
        · rename_i hcond
          exact hl hcond.1
        · simp at hstep
      · have hs1 := ended_stays_ended retains t [e] s s1 hs hl (by simp [exec, hstep])
        exact an_ended_thread_never_acts retains t o rest s1 s' hs1.1 hs1.2 h hrest

/-- **C5.** If every live thread that retains `o` has ended (a checked join)
when `o` is released, no thread started before the release that retains `o`
accesses it afterwards. -/
theorem join_before_release_leaves_no_access_after_it (retains : Thread → Obj → Bool)
    (s : ThreadState) (o : Obj) (hok : ReleaseOk retains s o) (t : Thread)
    (hstarted : t ∈ s.started) (hret : retains t o = true) (post : List Event)
    (s' : ThreadState) (h : exec retains s post = some s') : Event.access t o ∉ post := by
  have hnot : t ∉ s.live := fun hl => by
    have := hok t hl
    simp [hret] at this
  exact an_ended_thread_never_acts retains t o post s s' hstarted hnot h

/-! ## The release decision -/

inductive Evidence where
  | checkedSuccess
  | unchecked
  | failed
  | absent
  deriving DecidableEq, Repr

/-- `release_verdict`: every path of every live thread needs a checked join;
otherwise refused, and unresolved when a premise is open. -/
def releaseVerdict (paths : List Evidence) (openPremise : Bool) : Verdict :=
  if paths.all (· == .checkedSuccess) then
    (if openPremise then .unresolved else .discharged)
  else .notDischarged

theorem a_discharged_release_saw_a_checked_join_on_every_path (paths : List Evidence)
    (o : Bool) (h : releaseVerdict paths o = .discharged) :
    (∀ e ∈ paths, e = .checkedSuccess) ∧ o = false := by
  unfold releaseVerdict at h
  split at h
  · rename_i hall
    cases o
    · refine ⟨fun e he => ?_, rfl⟩
      have := List.all_eq_true.mp hall e he
      simpa using this
    · simp at h
  · simp at h

theorem publication_timeout_or_an_unchecked_join_refuses (paths : List Evidence) (o : Bool)
    (e : Evidence) (he : e ∈ paths) (hne : e ≠ .checkedSuccess) :
    releaseVerdict paths o = .notDischarged := by
  unfold releaseVerdict
  have : paths.all (· == .checkedSuccess) = false := by
    rw [List.all_eq_false]
    exact ⟨e, he, by simpa using hne⟩
  simp [this]

/-! ## The condvar edge on the Cycle 14 lifetime model (`QCore.Concurrency`)

A wait is the waiter's unlock and relock of its mutex. Lowered this way, the
publish/await/join shape is an accepted `QCore.Concurrency.Lifetime` trace, and
the release before the join is refused there too: the Rust checker's vector
clocks supply `priorAccessesOrdered = false` for it (the publisher's accesses
are not ordered before the waiter's release), which the projection refuses. -/

section Lifetime
open QCore.Concurrency.Lifetime

/-- A wait on task `t`'s mutex: the unlock that starts it and the relock at
its wakeup. Another task's critical section runs between the two. -/
def waitEdge (t : Nat) (between : List QCore.Concurrency.Lifetime.Event) :
    List QCore.Concurrency.Lifetime.Event :=
  [QCore.Concurrency.Lifetime.Event.unlock t] ++ between ++
    [QCore.Concurrency.Lifetime.Event.lock t]

def lifetimeExec (s : QCore.Concurrency.Lifetime.State) :
    List QCore.Concurrency.Lifetime.Event → Option QCore.Concurrency.Lifetime.State
  | [] => some s
  | e :: rest => (QCore.Concurrency.Lifetime.step s e).bind (fun s' => lifetimeExec s' rest)

/-- The waiter (task 0) owns the storage (resource 7) and starts the publisher
(task 1). -/
def lifetimeStart : QCore.Concurrency.Lifetime.State := { custody := [(7, 0)] }

open QCore.Concurrency.Lifetime.Event in
/-- The publisher's critical section. -/
def publisherSection : List QCore.Concurrency.Lifetime.Event :=
  [lock 1, access 1 7, unlock 1]

open QCore.Concurrency.Lifetime.Event in
/-- Publish under the mutex, await through the condvar edge, join, release. -/
def publishAwaitJoin : List QCore.Concurrency.Lifetime.Event :=
  [spawn 0 1, lock 0] ++ waitEdge 0 publisherSection ++
    [access 0 7, unlock 0, join 0 1, destroy 0 7 true]

open QCore.Concurrency.Lifetime.Event in
/-- The same shape releasing before the join: the publisher's accesses are not
ordered before the release, so the vector clocks supply `false`. -/
def releaseBeforeJoin : List QCore.Concurrency.Lifetime.Event :=
  [spawn 0 1, lock 0] ++ waitEdge 0 publisherSection ++
    [access 0 7, unlock 0, destroy 0 7 false, join 0 1]

theorem the_condvar_edge_is_an_accepted_lifetime_trace :
    (lifetimeExec lifetimeStart publishAwaitJoin).isSome = true := by
  decide

theorem a_release_before_the_join_is_refused_by_the_lifetime_model :
    lifetimeExec lifetimeStart releaseBeforeJoin = none := by
  decide

end Lifetime

/-! ## Stop paths (card W47-CONDVAR-JOIN-STOP-PATHS)

Companion to `null_branch_excluded`, `join_succeeds`, `JoinEvidence::{UncheckedFirst,
Repeated}`, `DescendantJoin` and `release_verdict` in
`crates/qcore-core/src/condvar_join.rs`.

* **An excluded null arm.** After a dereference of `X->F`, an analysed execution
  (named premise P-DEREF: a null dereference ends it) has `X->F` non-null. A
  pre-publication store writes an object nobody else can reach yet, so it never
  writes a reachable one; if every store in the window is one, the field is still
  non-null at the test (`the_null_arm_is_infeasible_after_a_dereference`). A store
  to a reachable object can null it (`a_published_store_can_null_the_field`), and
  the decision drops the arm only with every part of its derivation
  (`a_dropped_null_arm_had_its_derivation`).
* **An unchecked first join.** Under the named premise P-POSIX-JOIN (the model
  `posixSucceeds`), a join returns 0 unless the target is not joinable, already
  joined, awaited by another joiner, the caller, or in a join cycle with it. Each
  derived exclusion certifies the absence of its case; with all four and a first
  join on the path the join succeeds
  (`an_unchecked_first_join_with_every_case_excluded_succeeds`). A detached
  target, a repeated join and a join from the thread itself never count.
* **Descendants.** A live thread that retains the object blocks its release,
  whoever started it (`a_live_descendant_blocks_the_release`); the decision needs
  every descendant derived joined (`a_discharged_release_joined_every_descendant`).
* **The two tests' shapes.** The old test's release paths and the fixed test's
  (a checked join, a first join whose busy case is not excluded, a repeated join)
  are both not discharged. -/

section StopPaths

/-! ### The null arm -/

structure Heap where
  field : Nat → Option Nat
  reachable : List Nat

inductive Store where
  | store (o : Nat) (v : Option Nat)

def applyStore (h : Heap) : Store → Heap
  | .store o v => { h with field := fun p => if p = o then v else h.field p }

def runStores (h : Heap) (stores : List Store) : Heap := stores.foldl applyStore h

/-- A pre-publication store writes an object no one else can reach yet. -/
def PrePublication (h : Heap) : Store → Prop
  | .store o _ => o ∉ h.reachable

theorem applyStore_reachable (h : Heap) (s : Store) : (applyStore h s).reachable = h.reachable := by
  cases s; rfl

theorem a_pre_publication_store_leaves_a_reachable_field (h : Heap) (s : Store) (x : Nat)
    (hx : x ∈ h.reachable) (hs : PrePublication h s) : (applyStore h s).field x = h.field x := by
  cases s with
  | store o v =>
    simp only [PrePublication] at hs
    have hne : x ≠ o := fun heq => hs (heq ▸ hx)
    simp [applyStore, hne]

theorem pre_publication_stores_leave_a_reachable_field :
    ∀ (stores : List Store) (h : Heap) (x : Nat), x ∈ h.reachable →
      (∀ s ∈ stores, ∀ h' : Heap, h'.reachable = h.reachable → PrePublication h' s) →
      (runStores h stores).field x = h.field x ∧ (runStores h stores).reachable = h.reachable
  | [], h, _, _, _ => by simp [runStores]
  | s :: rest, h, x, hx, hall => by
    have hs : PrePublication h s := hall s (by simp) h rfl
    have h1 := a_pre_publication_store_leaves_a_reachable_field h s x hx hs
    have hr := applyStore_reachable h s
    have ih := pre_publication_stores_leave_a_reachable_field rest (applyStore h s) x
      (by rw [hr]; exact hx)
      (fun s' hs' h' hh' => hall s' (by simp [hs']) h' (by rw [hh', hr]))
    simp only [runStores, List.foldl_cons] at ih ⊢
    exact ⟨by rw [ih.1, h1], by rw [ih.2, hr]⟩

/-- **P-DEREF.** A dereference of `x`'s field in an analysed execution saw it
non-null; if every store until the test is a pre-publication store, the test
sees it non-null: the null arm is infeasible. -/
theorem the_null_arm_is_infeasible_after_a_dereference (h : Heap) (x : Nat)
    (hx : x ∈ h.reachable) (hderef : h.field x ≠ none) (stores : List Store)
    (hall : ∀ s ∈ stores, ∀ h' : Heap, h'.reachable = h.reachable → PrePublication h' s) :
    (runStores h stores).field x ≠ none := by
  rw [(pre_publication_stores_leave_a_reachable_field stores h x hx hall).1]
  exact hderef

/-- A store to a reachable object is not a pre-publication store and can null
the field: without the derivation the arm stays. -/
theorem a_published_store_can_null_the_field (h : Heap) (x : Nat) (hx : x ∈ h.reachable) :
    ¬ PrePublication h (.store x none) ∧ (applyStore h (.store x none)).field x = none := by
  refine ⟨fun hs => hs hx, ?_⟩
  simp [applyStore]

/-- The kernel's decision (`null_branch_excluded`): every part of the
derivation, the dominating dereference first. -/
structure NullBranchEvidence where
  dominatingDereference : Bool
  localDefeat : Bool
  baseTypeRead : Bool
  unresolvedWrites : Bool
  everyStorePrePublication : Bool
  deriving DecidableEq, Repr

def nullBranchExcluded (e : NullBranchEvidence) : Bool :=
  e.dominatingDereference && !e.localDefeat && e.baseTypeRead && !e.unresolvedWrites &&
    e.everyStorePrePublication

inductive Arm where
  | null
  | nonNull
  deriving DecidableEq, Repr

/-- The arms the path reader follows at a null test. -/
def arms (e : NullBranchEvidence) : List Arm :=
  if nullBranchExcluded e then [.nonNull] else [.null, .nonNull]

theorem a_dropped_null_arm_had_its_derivation (e : NullBranchEvidence)
    (h : Arm.null ∉ arms e) :
    e.dominatingDereference = true ∧ e.localDefeat = false ∧ e.baseTypeRead = true ∧
      e.unresolvedWrites = false ∧ e.everyStorePrePublication = true := by
  unfold arms at h
  split at h
  · rename_i hx
    simp only [nullBranchExcluded, Bool.and_eq_true, Bool.not_eq_true'] at hx
    exact ⟨hx.1.1.1.1, hx.1.1.1.2, hx.1.1.2, hx.1.2, hx.2⟩
  · simp at h

theorem without_a_dominating_dereference_the_null_arm_stays (e : NullBranchEvidence)
    (h : e.dominatingDereference = false) : Arm.null ∈ arms e := by
  simp [arms, nullBranchExcluded, h]

theorem a_store_after_publication_keeps_the_null_arm (e : NullBranchEvidence)
    (h : e.everyStorePrePublication = false) : Arm.null ∈ arms e := by
  simp [arms, nullBranchExcluded, h]

/-! ### Joins under P-POSIX-JOIN -/

/-- The facts of one join that decide its POSIX result. -/
structure JoinFacts where
  joinable : Bool
  joinedBefore : Bool
  otherJoiner : Bool
  isSelf : Bool
  cycle : Bool
  deriving DecidableEq, Repr

/-- **P-POSIX-JOIN** (the named premise, as a model of the standard): the join
returns 0 exactly when none of its error cases holds. -/
def posixSucceeds (f : JoinFacts) : Bool :=
  f.joinable && !f.joinedBefore && !f.otherJoiner && !f.isSelf && !f.cycle

/-- The four derived exclusions of an unchecked first join (`JoinExclusions`). -/
structure JoinExclusions where
  joinable : Bool
  notBusy : Bool
  notSelf : Bool
  noCycle : Bool
  deriving DecidableEq, Repr

def joinSucceeds (e : JoinExclusions) : Bool :=
  e.joinable && e.notBusy && e.notSelf && e.noCycle

/-- What a derived exclusion certifies about the join it excludes. -/
def Certifies (e : JoinExclusions) (f : JoinFacts) : Prop :=
  (e.joinable = true → f.joinable = true) ∧ (e.notBusy = true → f.otherJoiner = false) ∧
    (e.notSelf = true → f.isSelf = false) ∧ (e.noCycle = true → f.cycle = false)

theorem an_unchecked_first_join_with_every_case_excluded_succeeds (e : JoinExclusions)
    (f : JoinFacts) (hc : Certifies e f) (hfirst : f.joinedBefore = false)
    (h : joinSucceeds e = true) : posixSucceeds f = true := by
  simp only [joinSucceeds, Bool.and_eq_true] at h
  obtain ⟨⟨⟨hj, hb⟩, hs⟩, hy⟩ := h
  obtain ⟨cj, cb, cs, cy⟩ := hc
  simp [posixSucceeds, cj hj, cb hb, cs hs, cy hy, hfirst]

theorem a_detached_thread_join_never_succeeds (f : JoinFacts) (h : f.joinable = false) :
    posixSucceeds f = false := by
  simp [posixSucceeds, h]

theorem a_repeated_join_never_succeeds (f : JoinFacts) (h : f.joinedBefore = true) :
    posixSucceeds f = false := by
  simp [posixSucceeds, h]

theorem a_join_from_the_thread_itself_never_succeeds (f : JoinFacts) (h : f.isSelf = true) :
    posixSucceeds f = false := by
  simp [posixSucceeds, h]

theorem an_underived_case_does_not_count (e : JoinExclusions)
    (h : e.joinable = false ∨ e.notBusy = false ∨ e.notSelf = false ∨ e.noCycle = false) :
    joinSucceeds e = false := by
  rcases h with h | h | h | h <;> simp [joinSucceeds, h]

/-! ### The release decision with stop paths -/

inductive StopEvidence where
  | checkedSuccess
  | unchecked
  | uncheckedFirst (e : JoinExclusions)
  | repeated
  | failed
  | absent
  deriving DecidableEq, Repr

def StopEvidence.admitted : StopEvidence → Bool
  | .checkedSuccess => true
  | .uncheckedFirst e => joinSucceeds e
  | _ => false

inductive Descendant where
  | joined
  | neverJoined
  | unresolved
  deriving DecidableEq, Repr

/-- `release_verdict` with stop paths: every path admitted, then no descendant
never joined, then nothing open. -/
def stopReleaseVerdict (paths : List StopEvidence) (descendants : List Descendant)
    (openPremise : Bool) : Verdict :=
  if paths.all StopEvidence.admitted then
    if descendants.contains .neverJoined then .notDischarged
    else if openPremise || descendants.contains .unresolved then .unresolved
    else .discharged
  else .notDischarged

theorem a_discharged_release_joined_every_descendant (paths : List StopEvidence)
    (ds : List Descendant) (o : Bool) (h : stopReleaseVerdict paths ds o = .discharged) :
    (∀ e ∈ paths, e.admitted = true) ∧ (∀ d ∈ ds, d = .joined) ∧ o = false := by
  unfold stopReleaseVerdict at h
  split at h
  · rename_i hall
    split at h
    · simp at h
    · rename_i hnever
      split at h
      · simp at h
      · rename_i hopen
        simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hopen
        refine ⟨fun e he => List.all_eq_true.mp hall e he, fun d hd => ?_, hopen.1⟩
        cases d with
        | joined => rfl
        | neverJoined => exact absurd (List.elem_eq_true_of_mem hd) (by simpa using hnever)
        | unresolved =>
          exact absurd (List.elem_eq_true_of_mem hd) (by simpa using hopen.2)
  · simp at h

theorem a_repeated_join_refuses (paths : List StopEvidence) (ds : List Descendant) (o : Bool)
    (h : StopEvidence.repeated ∈ paths) : stopReleaseVerdict paths ds o = .notDischarged := by
  have : paths.all StopEvidence.admitted = false := by
    rw [List.all_eq_false]
    exact ⟨_, h, by simp [StopEvidence.admitted]⟩
  simp [stopReleaseVerdict, this]

theorem an_unchecked_first_join_counts_only_with_every_case_excluded (e : JoinExclusions) :
    (StopEvidence.uncheckedFirst e).admitted = true ↔ joinSucceeds e = true := by
  simp [StopEvidence.admitted]

theorem an_unresolved_descendant_blocks_the_discharge (paths : List StopEvidence)
    (ds : List Descendant) (o : Bool) (h : Descendant.unresolved ∈ ds) :
    stopReleaseVerdict paths ds o ≠ .discharged := by
  intro hd
  have := (a_discharged_release_joined_every_descendant paths ds o hd).2.1 _ h
  cases this

theorem a_never_joined_descendant_refuses (paths : List StopEvidence) (ds : List Descendant)
    (o : Bool) (hall : paths.all StopEvidence.admitted = true) (h : Descendant.neverJoined ∈ ds) :
    stopReleaseVerdict paths ds o = .notDischarged := by
  simp [stopReleaseVerdict, hall, h]

/-- Operationally: a live thread that retains the object blocks its release,
whoever started it; only its join (removing it from `live`) lifts the block. -/
theorem a_live_descendant_blocks_the_release (retains : Thread → Obj → Bool)
    (s : ThreadState) (t : Thread) (o : Obj) (hl : t ∈ s.live) (hr : retains t o = true) :
    step retains s (.release o) = none := by
  have : (s.live.all fun u => !retains u o) = false := by
    rw [List.all_eq_false]
    exact ⟨t, hl, by simp [hr]⟩
  simp [step, this]

/-! ### The two tests' shapes (negative control and fixed test) -/

/-- The busy case of the fixed test's status-branch join is not excluded (the
same entry-named identifier is joined on six other threads). -/
def statusBranchJoin : JoinExclusions :=
  { joinable := true, notBusy := false, notSelf := true, noCycle := true }

/-- The fixed test's release: a checked join (the main path), the status
branch's first join, and the repeated join after `flb_start`'s failure. -/
def fixedTestPaths : List StopEvidence :=
  [.checkedSuccess, .uncheckedFirst statusBranchJoin, .repeated]

/-- The old test's `unlink` before `flb_stop`, and its `flb_destroy` after an
unchecked `flb_stop` whose join may have failed. -/
def oldTestUnlinkPaths : List StopEvidence := [.absent]
def oldTestDestroyPaths : List StopEvidence :=
  [.checkedSuccess, .failed, .uncheckedFirst statusBranchJoin, .repeated]

theorem the_fixed_test_release_is_not_discharged :
    stopReleaseVerdict fixedTestPaths [.unresolved] false = .notDischarged := by decide

theorem the_old_test_stays_not_discharged :
    stopReleaseVerdict oldTestUnlinkPaths [.unresolved] false = .notDischarged ∧
      stopReleaseVerdict oldTestDestroyPaths [.unresolved] false = .notDischarged := by decide

/-- Even with the busy case excluded, the repeated join alone keeps the fixed
test's release not discharged. -/
theorem the_repeated_join_alone_keeps_the_fixed_test_not_discharged (ds : List Descendant)
    (o : Bool) :
    stopReleaseVerdict [.checkedSuccess,
      .uncheckedFirst { joinable := true, notBusy := true, notSelf := true, noCycle := true },
      .repeated] ds o = .notDischarged :=
  a_repeated_join_refuses _ ds o (by simp)

end StopPaths

/-! ## The strictly paired start/stop lifecycle (W47-FLB-LIB-LIFECYCLE, W47-FLB-LIB-STRICT-PAIRING)

Companion to `crates/qcore-core/src/paired_lifecycle.rs`,
`crates/qcore-c-gateway/src/condvar_census/lifecycle.rs` and
`crates/quirin-source-analysis/src/lifecycle_census.rs` (gateway rule 10q as
amended, contract specification §C04.11).

* **The state machine.** `lstep` is `paired_lifecycle::step` under the user's
  decision of 2026-09-29: a start only from created (a restart is not
  derived), a stop only from started-ok (a start that returned 0), a destroy
  from created, start-failed or stopped, nothing after a destroy. A stop after
  a failed start, a second stop, a stop of a never-started context, a double
  start and a destroy of a running context are refused (`none`); so is a stop
  or a destroy after a start whose value is undecided (not established).
* **At most one stop.** A history the machine accepts stops at most once, so
  with L2 in force a conforming path joins the engine thread exactly once,
  and that join is its first.
* **Body clauses.** L2 is in force only where every followed path of the stop
  joins the started thread exactly once; L7 only where no followed nonzero
  return of the start leaves a thread it began unjoined.
* **The gate.** A path whose history the machine refuses never discharges its
  release; without a refusal the release decision is unchanged. The fixed
  test's failed-start path is refused; its conforming paths and the old
  test's shape stay not discharged. -/

section Lifecycle

inductive LOp where
  | start
  | stop
  | destroy
  deriving DecidableEq, Repr

inductive LOutcome where
  | succeeded
  | failed
  | undecided
  deriving DecidableEq, Repr

inductive LState where
  | created
  | started (o : LOutcome)
  | stopped
  | destroyed
  deriving DecidableEq, Repr

/-- `paired_lifecycle::step` (the strict pair); `none` is a refused
precondition (a violation, or one not established). -/
def lstep : LState → LOp → LOutcome → Option LState
  | .destroyed, _, _ => none
  | .created, .start, o => some (.started o)
  | .stopped, .start, _ => none
  | .started _, .start, _ => none
  | .started .succeeded, .stop, _ => some .stopped
  | .started .failed, .stop, _ => none
  | .started .undecided, .stop, _ => none
  | .created, .stop, _ => none
  | .stopped, .stop, _ => none
  | .created, .destroy, _ => some .destroyed
  | .started .failed, .destroy, _ => some .destroyed
  | .stopped, .destroy, _ => some .destroyed
  | .started .succeeded, .destroy, _ => none
  | .started .undecided, .destroy, _ => none

/-- A history run from a state. -/
def lrun : LState → List (LOp × LOutcome) → Option LState
  | s, [] => some s
  | s, (op, o) :: rest => (lstep s op o).bind (fun s' => lrun s' rest)

theorem lrun_append (xs ys : List (LOp × LOutcome)) (t : LState) :
    lrun t (xs ++ ys) = (lrun t xs).bind (fun u => lrun u ys) := by
  induction xs generalizing t with
  | nil => simp [lrun]
  | cons x xs ih =>
    obtain ⟨op, oc⟩ := x
    simp only [List.cons_append, lrun]
    cases lstep t op oc with
    | none => rfl
    | some u => exact ih u

/-- A refused step anywhere rejects the whole history. -/
theorem a_refused_step_rejects_the_history (pre rest : List (LOp × LOutcome)) (s : LState)
    (op : LOp) (o : LOutcome) (hpre : lrun .created pre = some s) (hs : lstep s op o = none) :
    lrun .created (pre ++ (op, o) :: rest) = none := by
  rw [lrun_append, hpre]
  simp [lrun, hs]

theorem starting_twice_is_rejected (o o' : LOutcome) : lstep (.started o) .start o' = none := rfl

theorem a_restart_after_a_stop_is_rejected (o : LOutcome) : lstep .stopped .start o = none := rfl

theorem nothing_follows_a_destroy (op : LOp) (o : LOutcome) : lstep .destroyed op o = none := by
  cases op <;> rfl

/-- A stop is admitted only from started-ok, and leads to stopped. -/
theorem a_stop_is_admitted_only_from_started_ok (s s' : LState) (o : LOutcome)
    (h : lstep s .stop o = some s') : s = .started .succeeded ∧ s' = .stopped := by
  cases s with
  | started oc => cases oc <;> simp_all [lstep]
  | _ => simp_all [lstep]

theorem a_stop_after_a_failed_start_is_a_violation (o : LOutcome) :
    lstep (.started .failed) .stop o = none := rfl

theorem a_second_stop_is_a_violation (o o' : LOutcome) :
    lrun .created [(.start, .succeeded), (.stop, o), (.stop, o')] = none := rfl

theorem a_stop_of_a_never_started_context_is_a_violation (o : LOutcome) :
    lstep .created .stop o = none := rfl

/-- A start is accepted only from created. -/
theorem an_accepted_start_began_created (s s' : LState) (o : LOutcome)
    (h : lstep s .start o = some s') : s = .created := by
  cases s <;> simp_all [lstep]

/-- A destroy is accepted only from created, start-failed or stopped. -/
theorem an_accepted_destroy_was_not_running (s s' : LState) (o : LOutcome)
    (h : lstep s .destroy o = some s') :
    s = .created ∨ s = .started .failed ∨ s = .stopped := by
  cases s with
  | started oc => cases oc <;> simp_all [lstep]
  | _ => simp_all [lstep]

theorem destroying_a_running_context_is_rejected (o : LOutcome) :
    lstep (.started .succeeded) .destroy o = none := rfl

theorem a_destroy_after_a_failed_start_is_admitted (o : LOutcome) :
    lstep (.started .failed) .destroy o = some .destroyed := rfl

/-- The conforming sequences: start, stop, destroy; a failed start, then
destroy; a destroy of a never-started context. -/
theorem the_strict_sequences_are_accepted (o o' : LOutcome) :
    lrun .created [(.start, .succeeded), (.stop, o), (.destroy, o')] = some .destroyed ∧
      lrun .created [(.start, .failed), (.destroy, o)] = some .destroyed ∧
      lrun .created [(.destroy, o)] = some .destroyed := ⟨rfl, rfl, rfl⟩

/-- A double start anywhere in a history rejects the whole history. -/
theorem a_history_with_a_double_start_is_rejected (o o' : LOutcome)
    (pre rest : List (LOp × LOutcome)) (hpre : lrun .created pre = some .created) :
    lrun .created (pre ++ (.start, o) :: (.start, o') :: rest) = none := by
  rw [lrun_append, hpre]
  simp [lrun, lstep]

/-- How many stops a history holds. -/
def stopsIn : List (LOp × LOutcome) → Nat
  | [] => 0
  | (op, _) :: rest => (if op = .stop then 1 else 0) + stopsIn rest

/-- How many more stops a state admits. -/
def stopBudget : LState → Nat
  | .created => 1
  | .started .succeeded => 1
  | _ => 0

/-- One accepted step spends a stop's budget, and never adds any. -/
theorem an_accepted_step_spends_its_stop (s u : LState) (op : LOp) (o : LOutcome)
    (h : lstep s op o = some u) : (if op = .stop then 1 else 0) + stopBudget u ≤ stopBudget s := by
  cases s with
  | destroyed => simp [lstep] at h
  | created =>
    cases op with
    | start => simp only [lstep, Option.some.injEq] at h; subst h; cases o <;> simp [stopBudget]
    | stop => simp [lstep] at h
    | destroy => simp only [lstep, Option.some.injEq] at h; subst h; simp [stopBudget]
  | started so =>
    cases so <;> cases op <;> simp [lstep] at h <;> subst h <;> simp [stopBudget]
  | stopped =>
    cases op <;> simp [lstep] at h <;> subst h <;> simp [stopBudget]

theorem an_accepted_history_stays_within_its_stop_budget (h : List (LOp × LOutcome)) :
    ∀ (s t : LState), lrun s h = some t → stopsIn h ≤ stopBudget s := by
  induction h with
  | nil => intro s t _; simp [stopsIn]
  | cons x rest ih =>
    obtain ⟨op, oc⟩ := x
    intro s t hrun
    simp only [lrun] at hrun
    cases hstep : lstep s op oc with
    | none => simp [hstep] at hrun
    | some u =>
      simp only [hstep, Option.bind_some] at hrun
      have hrest := ih u t hrun
      have hb := an_accepted_step_spends_its_stop s u op oc hstep
      simp only [stopsIn]
      by_cases hop : op = .stop <;> simp only [hop, ite_true, ite_false] at hb ⊢ <;> omega

/-- A history the strict pair accepts stops at most once. -/
theorem a_conforming_history_stops_at_most_once (h : List (LOp × LOutcome)) (t : LState)
    (hrun : lrun .created h = some t) : stopsIn h ≤ 1 :=
  an_accepted_history_stays_within_its_stop_budget h .created t hrun

/-! ### Body clauses -/

inductive BJoin where
  | firstOfStarted
  | repeated
  | notStarted
  | unresolved
  deriving DecidableEq, Repr

/-- One followed path of a declared stop's body: its joins and whether the
reader left anything open on it. -/
structure BPath where
  joins : List BJoin
  isOpen : Bool
  deriving DecidableEq, Repr

inductive CStatus where
  | inForce
  | refuted
  | held
  deriving DecidableEq, Repr

/-- The first stop ends the started thread on a path: one join, its first. -/
def endsStarted (p : BPath) : Bool := p.joins == [.firstOfStarted]

/-- `ends_started_status` (L2). -/
def endsStartedStatus (ps : List BPath) : CStatus :=
  if ps.isEmpty then .held
  else if ps.all (fun p => !endsStarted p && !p.joins.contains .unresolved) then .refuted
  else if ps.any (fun p => !endsStarted p) then .held
  else if ps.any (fun p => p.isOpen) then .held
  else .inForce

theorem the_first_stop_clause_is_in_force_only_if_every_path_joins_the_started_thread_once
    (ps : List BPath) (h : endsStartedStatus ps = .inForce) :
    ∀ p ∈ ps, p.joins = [.firstOfStarted] ∧ p.isOpen = false := by
  unfold endsStartedStatus at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · rename_i _ _ hends hopen
          intro p hp
          have he : ¬ (!endsStarted p) = true := by
            intro hx; exact hends (List.any_eq_true.mpr ⟨p, hp, hx⟩)
          have ho : ¬ p.isOpen = true := by
            intro hx; exact hopen (List.any_eq_true.mpr ⟨p, hp, hx⟩)
          refine ⟨?_, by simpa using ho⟩
          simpa [endsStarted] using he

/-- One followed nonzero return of a declared start: whether it leaves a
thread it began unjoined, and whether the reader left anything open. -/
structure SPath where
  leavesThread : Bool
  isOpen : Bool
  deriving DecidableEq, Repr

/-- `failed_start_status` (L7). -/
def failedStartStatus (ps : List SPath) : CStatus :=
  if ps.isEmpty then .held
  else if ps.all (fun p => p.leavesThread) then .refuted
  else if ps.any (fun p => p.leavesThread) then .held
  else if ps.any (fun p => p.isOpen) then .held
  else .inForce

theorem the_failed_start_clause_is_in_force_only_if_no_return_leaves_a_thread
    (ps : List SPath) (h : failedStartStatus ps = .inForce) :
    ∀ p ∈ ps, p.leavesThread = false ∧ p.isOpen = false := by
  unfold failedStartStatus at h
  split at h
  · cases h
  · split at h
    · cases h
    · split at h
      · cases h
      · split at h
        · cases h
        · rename_i _ _ hleave hopen
          intro p hp
          have hl : ¬ p.leavesThread = true := by
            intro hx; exact hleave (List.any_eq_true.mpr ⟨p, hp, hx⟩)
          have ho : ¬ p.isOpen = true := by
            intro hx; exact hopen (List.any_eq_true.mpr ⟨p, hp, hx⟩)
          exact ⟨by simpa using hl, by simpa using ho⟩

/-- A body with no followed path decides nothing. -/
theorem no_followed_path_holds_the_clause :
    endsStartedStatus [] = .held ∧ failedStartStatus [] = .held := ⟨rfl, rfl⟩

/-- L2 in force: a conforming path that stops joins the engine thread exactly
once, whichever followed body path its one stop took, and that join is the
thread's first. -/
theorem a_conforming_path_has_exactly_one_engine_join (h : List (LOp × LOutcome)) (t : LState)
    (hrun : lrun .created h = some t) (hstop : 1 ≤ stopsIn h) (ps : List BPath)
    (hl2 : endsStartedStatus ps = .inForce) (p : BPath) (hp : p ∈ ps) :
    stopsIn h = 1 ∧ p.joins = [.firstOfStarted] :=
  ⟨Nat.le_antisymm (a_conforming_history_stops_at_most_once h t hrun) hstop,
    (the_first_stop_clause_is_in_force_only_if_every_path_joins_the_started_thread_once
      ps hl2 p hp).1⟩

/-! ### The gate on a release -/

/-- `lifecycle_gate` joined before the release decision. -/
def gatedVerdict (violated : Bool) (v : Verdict) : Verdict :=
  (if violated then Verdict.notDischarged else Verdict.discharged).join v

theorem a_lifecycle_violation_blocks_the_release (v : Verdict) :
    gatedVerdict true v ≠ .discharged := by
  cases v <;> simp [gatedVerdict, Verdict.join, Verdict.rank]

theorem without_a_violation_the_release_is_unchanged (v : Verdict) :
    gatedVerdict false v = v := by
  cases v <;> simp [gatedVerdict, Verdict.join, Verdict.rank]

/-- The gate of one path: refused where the strict pair refuses its history. -/
def historyGate (h : List (LOp × LOutcome)) (v : Verdict) : Verdict :=
  gatedVerdict (lrun .created h).isNone v

theorem a_refused_history_never_discharges (h : List (LOp × LOutcome)) (v : Verdict)
    (hv : lrun .created h = none) : historyGate h v ≠ .discharged := by
  simp only [historyGate, hv, Option.isNone_none]
  exact a_lifecycle_violation_blocks_the_release v

/-- A stop after a failed start, and a second stop, never discharge whatever
the release's own reading. -/
theorem a_stop_after_a_failed_start_or_a_second_stop_never_discharges (o o' : LOutcome)
    (rest : List (LOp × LOutcome)) (v : Verdict) :
    historyGate ((.start, .failed) :: (.stop, o) :: rest) v ≠ .discharged ∧
      historyGate ((.start, .succeeded) :: (.stop, o) :: (.stop, o') :: rest) v ≠
        .discharged :=
  ⟨a_refused_history_never_discharges _ v rfl, a_refused_history_never_discharges _ v rfl⟩

/-! ### The two tests' shapes under the strict pair -/

/-- The status branch's first join on the fixed test's conforming paths: its
busy and cycle cases are not excluded (the census's `not busy` and `no cycle`
exclusions fail at the three trees). -/
def conformingStatusBranchJoin : JoinExclusions :=
  { joinable := true, notBusy := false, notSelf := true, noCycle := false }

/-- The fixed test's conforming paths (after a start that returned 0): the
checked join at :1077, or the status branch's unchecked first join at :1058.
No repeated join. -/
def fixedTestConformingPaths : List StopEvidence :=
  [.checkedSuccess, .uncheckedFirst conformingStatusBranchJoin]

/-- The fixed test under the strict pair: its failed-start path (start
returned nonzero, stop, destroy) is refused and never discharges; its
conforming path (start returned 0, stop, destroy) is accepted, joins the
engine thread once per path, and stays not discharged, since the status
branch's join is not counted; even with every POSIX case excluded, the
unresolved descendants keep it from discharging. -/
theorem the_fixed_test_under_the_strict_pair (v : Verdict) :
    historyGate [(.start, .failed), (.stop, .undecided), (.destroy, .undecided)] v ≠
        .discharged ∧
      lrun .created [(.start, .succeeded), (.stop, .undecided), (.destroy, .undecided)] =
        some .destroyed ∧
      StopEvidence.repeated ∉ fixedTestConformingPaths ∧
      historyGate [(.start, .succeeded), (.stop, .undecided), (.destroy, .undecided)]
          (stopReleaseVerdict fixedTestConformingPaths [.unresolved] false) = .notDischarged ∧
      stopReleaseVerdict [.checkedSuccess,
          .uncheckedFirst { joinable := true, notBusy := true, notSelf := true, noCycle := true }]
          [.unresolved] false ≠ .discharged := by
  refine ⟨a_refused_history_never_discharges _ v rfl, rfl, by decide, by decide, ?_⟩
  exact an_unresolved_descendant_blocks_the_discharge _ _ false (by simp)

/-- The old test (negative control): its `unlink` before the stop conforms
and stays not discharged (no join on its paths); its `flb_destroy` after the
unguarded stop is refused on the failed-start path and not discharged on the
conforming ones (a failed join at :1077 on a path). -/
theorem the_old_and_fixed_test_shapes_stay_not_discharged (o : LOutcome) :
    historyGate [(.start, o)] (stopReleaseVerdict oldTestUnlinkPaths [.unresolved] false) =
        .notDischarged ∧
      historyGate [(.start, .failed), (.stop, .undecided), (.destroy, .undecided)]
          (stopReleaseVerdict oldTestDestroyPaths [.unresolved] false) = .notDischarged ∧
      historyGate [(.start, .succeeded), (.stop, .undecided), (.destroy, .undecided)]
          (stopReleaseVerdict [.checkedSuccess, .failed,
            .uncheckedFirst conformingStatusBranchJoin] [.unresolved] false) =
        .notDischarged ∧
      historyGate [(.start, .succeeded), (.stop, .undecided), (.destroy, .undecided)]
          (stopReleaseVerdict fixedTestConformingPaths [.unresolved] false) = .notDischarged := by
  cases o <;> decide

end Lifecycle

/-! ## A respawn of a possibly running entry (card FQ-69)

`W47-CONDVAR-JOIN-RESPAWN-COLLAPSE`. The C5 path reader keys a thread by its
spawn entry (`Global::threads` in `condvar_census.rs`), and a join names the
thread its entry's identifier holds: the one the entry's latest spawn wrote
(P-JOIN-IDENTITY). A second spawn of an entry whose earlier thread may still
run overwrites that record, so one checked join would look like it ended both.
The reader therefore marks the path unresolved whenever it spawns an entry
whose record may still run (`may_still_run`).

* **The concrete paths.** Threads are distinct; a spawn of `e` starts a new
  thread and makes it `e`'s latest; a checked join of `e` ends `e`'s latest
  thread; any other join ends nothing.
* **Soundness.** On a path the reader leaves unmarked, every running thread of
  an entry is that entry's latest, and the entry's record says it may still
  run (`the_reader_bounds_every_running_thread`). So where the record of every
  entry is "never spawned" or "joined with its zero result checked", no thread
  is running (`an_unmarked_all_joined_path_has_no_running_thread`).
* **The collapse.** Without the mark, two spawns and one checked join read as
  every thread joined while one still runs
  (`the_unmarked_reading_of_a_double_spawn_collapses`); with the mark the path
  is unresolved and its release never discharges
  (`a_double_spawn_never_discharges`). A respawn after a checked join stays
  unmarked (`a_respawn_after_a_checked_join_is_not_marked`). -/

section Respawn

abbrev Entry := Nat

/-- The reader's record of an entry's thread on a path (`Joined`): live, a join
whose result is not yet checked, or a decided join. -/
inductive Slot where
  | live
  | pending
  | done (e : Evidence)
  deriving DecidableEq, Repr

/-- `may_still_run`: only an entry never spawned on the path, or one whose join
returned a checked zero, has no thread that may still run. -/
def mayStillRun : Option Slot → Bool
  | none => false
  | some (.done .checkedSuccess) => false
  | some _ => true

inductive REvent where
  | spawn (e : Entry)
  /-- A join of the entry's thread whose zero result the path checked. -/
  | joinChecked (e : Entry)
  /-- A join whose result is unchecked, or known to have failed. -/
  | joinOther (e : Entry)
  deriving DecidableEq, Repr

def REvent.entry : REvent → Entry
  | .spawn e | .joinChecked e | .joinOther e => e

/-- The reader's path state: a record per entry and the unresolved mark. -/
structure RState where
  slot : Entry → Option Slot
  unresolved : Bool

def setSlot (f : Entry → Option Slot) (e : Entry) (v : Option Slot) : Entry → Option Slot :=
  fun x => if x = e then v else f x

/-- The reader's step; `mark` is whether a respawn of a possibly running entry
marks the path (card FQ-69: it does). A join of a thread the path never
started changes nothing; a checked join of a live thread ends it; any other
join of a recorded thread (a repeated one included) leaves it undecided. -/
def rstepWith (mark : Bool) (r : RState) : REvent → RState
  | .spawn e => { slot := setSlot r.slot e (some .live),
                  unresolved := r.unresolved || (mark && mayStillRun (r.slot e)) }
  | .joinChecked e => match r.slot e with
      | none => r
      | some .live => { r with slot := setSlot r.slot e (some (.done .checkedSuccess)) }
      | some _ => { r with slot := setSlot r.slot e (some (.done .failed)) }
  | .joinOther e => match r.slot e with
      | none => r
      | some _ => { r with slot := setSlot r.slot e (some (.done .unchecked)) }

def rstep : RState → REvent → RState := rstepWith true

def rrunWith (mark : Bool) (r : RState) (evs : List REvent) : RState :=
  evs.foldl (rstepWith mark) r

def rrun : RState → List REvent → RState := rrunWith true

def rinit : RState := { slot := fun _ => none, unresolved := false }

/-- The concrete path: running threads with their entries, each entry's latest
thread (the one its identifier holds), and the next fresh thread. -/
structure CState where
  running : List (Nat × Entry)
  latest : Entry → Option Nat
  fresh : Nat

def cstep (c : CState) : REvent → CState
  | .spawn e => { running := (c.fresh, e) :: c.running,
                  latest := fun x => if x = e then some c.fresh else c.latest x,
                  fresh := c.fresh + 1 }
  | .joinChecked e => match c.latest e with
      | none => c
      | some t => { c with running := c.running.filter (fun p => p != (t, e)) }
  | .joinOther _ => c

def crun (c : CState) (evs : List REvent) : CState := evs.foldl cstep c

def cinit : CState := { running := [], latest := fun _ => none, fresh := 0 }

/-- The simulation: every running thread is its entry's latest, and the
entry's record says it may still run. -/
def Bounds (c : CState) (r : RState) : Prop :=
  ∀ t e, (t, e) ∈ c.running → mayStillRun (r.slot e) = true ∧ c.latest e = some t

theorem rstep_unresolved_mono (r : RState) (ev : REvent)
    (h : (rstep r ev).unresolved = false) : r.unresolved = false := by
  cases ev with
  | spawn e =>
    simp only [rstep, rstepWith, Bool.or_eq_false_iff] at h
    exact h.1
  | joinChecked e =>
    simp only [rstep, rstepWith] at h
    split at h <;> simpa using h
  | joinOther e =>
    simp only [rstep, rstepWith] at h
    split at h <;> simpa using h

theorem rstep_slot_other (r : RState) (ev : REvent) (x : Entry) (hx : x ≠ ev.entry) :
    (rstep r ev).slot x = r.slot x := by
  cases ev with
  | spawn e =>
    simp only [REvent.entry] at hx
    simp [rstep, rstepWith, setSlot, hx]
  | joinChecked e =>
    simp only [REvent.entry] at hx
    simp only [rstep, rstepWith]
    split <;> simp [setSlot, hx]
  | joinOther e =>
    simp only [REvent.entry] at hx
    simp only [rstep, rstepWith]
    split <;> simp [setSlot, hx]

theorem cstep_join_latest (c : CState) (e : Entry) :
    (cstep c (.joinChecked e)).latest = c.latest := by
  simp only [cstep]
  split <;> rfl

theorem cstep_join_running (c : CState) (e : Entry) (t : Nat) (x : Entry)
    (h : (t, x) ∈ (cstep c (.joinChecked e)).running) :
    (t, x) ∈ c.running ∧ (x = e → c.latest e ≠ some t) := by
  simp only [cstep] at h
  split at h
  · rename_i hl
    exact ⟨h, fun _ => by simp [hl]⟩
  · rename_i t0 hl
    simp only [List.mem_filter, bne_iff_ne, ne_eq, Prod.mk.injEq, not_and] at h
    refine ⟨h.1, fun hxe hlt => ?_⟩
    rw [hl] at hlt
    exact h.2 (Option.some.inj hlt).symm hxe

/-- One step keeps the simulation on a path the reader leaves unmarked. -/
theorem bounds_step (c : CState) (r : RState) (ev : REvent) (hb : Bounds c r)
    (hu : (rstep r ev).unresolved = false) : Bounds (cstep c ev) (rstep r ev) := by
  intro t x hm
  cases ev with
  | spawn e =>
    simp only [rstep, rstepWith, Bool.or_eq_false_iff, Bool.true_and] at hu
    simp only [cstep, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · simp [rstep, rstepWith, cstep, setSlot, mayStillRun]
    · obtain ⟨hm1, hm2⟩ := hb t x hm
      have hx : x ≠ e := by
        intro hxe
        subst hxe
        rw [hm1] at hu
        exact Bool.noConfusion hu.2
      simp [rstep, rstepWith, cstep, setSlot, hx, hm1, hm2]
  | joinChecked e =>
    obtain ⟨hr, hne⟩ := cstep_join_running c e t x hm
    obtain ⟨hm1, hm2⟩ := hb t x hr
    have hx : x ≠ e := fun hxe => hne hxe (hxe ▸ hm2)
    rw [rstep_slot_other r (.joinChecked e) x hx, cstep_join_latest]
    exact ⟨hm1, hm2⟩
  | joinOther e =>
    simp only [cstep] at hm ⊢
    obtain ⟨hm1, hm2⟩ := hb t x hm
    refine ⟨?_, hm2⟩
    by_cases hx : x = e
    · subst hx
      simp only [rstep, rstepWith]
      split
      · exact hm1
      · simp [setSlot, mayStillRun]
    · rw [rstep_slot_other r (.joinOther e) x hx]
      exact hm1

/-- **Soundness of the entry-keyed reading.** On a path the reader leaves
unmarked, every running thread is its entry's latest and its entry's record
may still run. -/
theorem the_reader_bounds_every_running_thread :
    ∀ (evs : List REvent) (c : CState) (r : RState), Bounds c r →
      (rrun r evs).unresolved = false → Bounds (crun c evs) (rrun r evs)
  | [], _, _, hb, _ => hb
  | ev :: rest, c, r, hb, hu => by
    have hu1 : (rstep r ev).unresolved = false := by
      have mono : ∀ (evs : List REvent) (s : RState),
          (rrun s evs).unresolved = false → s.unresolved = false := by
        intro evs
        induction evs with
        | nil => intro s h; exact h
        | cons e es ih =>
          intro s h
          exact rstep_unresolved_mono s e (ih (rstep s e) h)
      exact mono rest (rstep r ev) hu
    exact the_reader_bounds_every_running_thread rest (cstep c ev) (rstep r ev)
      (bounds_step c r ev hb hu1) hu

/-- Where the reader leaves a path unmarked and records every entry as never
spawned or joined with a checked zero, no thread is running: the release the
reader then discharges (`releaseVerdict` over checked joins, no open premise)
is not reached by a thread it did not see. -/
theorem an_unmarked_all_joined_path_has_no_running_thread (evs : List REvent)
    (hu : (rrun rinit evs).unresolved = false)
    (hall : ∀ e, mayStillRun ((rrun rinit evs).slot e) = false) :
    (crun cinit evs).running = [] := by
  have hb := the_reader_bounds_every_running_thread evs cinit rinit
    (fun _ _ h => by simp [cinit] at h) hu
  cases hr : (crun cinit evs).running with
  | nil => rfl
  | cons p ps =>
    obtain ⟨t, e⟩ := p
    have := (hb t e (by simp [hr])).1
    rw [hall e] at this
    exact Bool.noConfusion this

/-- The negative control (`nc_a_second_spawn_of_a_live_entry_is_unresolved`):
two spawns of one entry and one checked join. -/
def doubleSpawn : List REvent := [.spawn 0, .spawn 0, .joinChecked 0]

/-- Without the mark the reader records the entry as joined, path unmarked,
while one thread still runs. -/
theorem the_unmarked_reading_of_a_double_spawn_collapses :
    (rrunWith false rinit doubleSpawn).unresolved = false ∧
      (rrunWith false rinit doubleSpawn).slot 0 = some (.done .checkedSuccess) ∧
      (crun cinit doubleSpawn).running = [(0, 0)] := by
  decide

/-- With the mark the path is unresolved, so the release it reaches never
discharges. -/
theorem a_double_spawn_never_discharges :
    (rrun rinit doubleSpawn).unresolved = true ∧
      releaseVerdict [.checkedSuccess] (rrun rinit doubleSpawn).unresolved ≠ .discharged := by
  decide

/-- The positive control (`a_respawn_after_a_checked_join_still_discharges`):
a respawn after a checked join is unmarked. -/
theorem a_respawn_after_a_checked_join_is_not_marked :
    (rrun rinit [.spawn 0, .joinChecked 0, .spawn 0, .joinChecked 0]).unresolved = false ∧
      (rrun rinit [.spawn 0, .joinChecked 0, .spawn 0, .joinChecked 0]).slot 0 =
        some (.done .checkedSuccess) := by
  decide

/-- The second negative control (`nc_a_respawn_after_an_unchecked_join_is_unresolved`):
a respawn after a join whose result was not checked is marked. -/
theorem a_respawn_after_an_unchecked_join_is_marked :
    (rrun rinit [.spawn 0, .joinOther 0, .spawn 0, .joinChecked 0]).unresolved = true := by
  decide

end Respawn

/-! ## A reading a budget cut (card SYNC-PREPASS-WALL-TIME, remainder)

The path reader runs a test root under a step budget and keeps a bounded
number of distinct states, and it does not enter a callee it cannot read or
that nests too deeply. A root is a list of statements over a set of path
states; one of them may be the release, which records each state's evidence.
The complete reading follows every state through every statement. The budgeted
one stops when its steps run out, keeps only the first states of a full set
and records nothing under a callee it does not enter; each of the three marks
the **run** cut, and a cut run leaves the sites its root can reach open
(`C5::close_run`).

* A run that is not cut is the complete reading
  (`an_uncut_run_is_the_complete_reading`), and whatever a cut run did record
  is in the complete one (`a_budgeted_run_records_only_what_the_complete_one_does`).
* So a site the budgeted readings admit is one the complete readings admit,
  over any number of roots
  (`a_cut_reading_admits_only_what_the_complete_reading_admits`).
* A marker carried by the kept states alone is not enough: the reading that
  forgets the run was cut admits a site the complete one refuses
  (`forgetting_the_cut_admits_a_refused_site`).

Not modelled: that the Rust enumeration of the sites under a root covers every
site its run could reach (trust boundary 28). The complete reading is the
reader's own model of the program, in which a loop body runs at most once. -/

section Budgets

/-- One statement of a root's run: the states it leaves, the evidence it
records for a state when it is the release, and whether the reader enters it. -/
structure RStmt (σ : Type) where
  next : σ → List σ
  seen : σ → Option StopEvidence
  entered : Bool := true

/-- What one root's run recorded at the site, and whether it was cut. -/
structure RunReading where
  seen : List StopEvidence
  cut : Bool
  deriving DecidableEq, Repr

variable {σ : Type}

def completeSeen : List (RStmt σ) → List σ → List StopEvidence
  | [], _ => []
  | s :: rest, states => states.filterMap s.seen ++ completeSeen rest (states.flatMap s.next)

def completeRun (program : List (RStmt σ)) (states : List σ) : RunReading :=
  { seen := completeSeen program states, cut := false }

def budgetedRun (cap : Nat) : Nat → List (RStmt σ) → List σ → RunReading
  | _, [], _ => { seen := [], cut := false }
  | steps, s :: rest, states =>
    if steps = 0 then { seen := [], cut := true }
    else
      let next := states.flatMap s.next
      let tail := budgetedRun cap (steps - max states.length 1) rest (next.take cap)
      { seen := (if s.entered then states.filterMap s.seen else []) ++ tail.seen
        cut := !s.entered || tail.cut || decide (cap < next.length) }

/-- The site's verdict over every root's reading: no evidence and nothing open
derives no phase; a cut run leaves the site open. -/
def siteVerdict (runs : List RunReading) : Verdict :=
  let seen := runs.flatMap RunReading.seen
  let isOpen := runs.any RunReading.cut
  if seen.isEmpty && !isOpen then .unresolved else stopReleaseVerdict seen [] isOpen

theorem an_uncut_run_is_the_complete_reading (cap : Nat) :
    ∀ (program : List (RStmt σ)) (steps : Nat) (states : List σ),
      (budgetedRun cap steps program states).cut = false →
        budgetedRun cap steps program states = completeRun program states := by
  intro program
  induction program with
  | nil => intro steps states _; rfl
  | cons s rest ih =>
    intro steps states h
    by_cases hsteps : steps = 0
    · simp [budgetedRun, hsteps] at h
    · simp only [budgetedRun, hsteps, ite_false, Bool.or_eq_false_iff, Bool.not_eq_false',
        decide_eq_false_iff_not, Nat.not_lt] at h
      obtain ⟨⟨hentered, htail⟩, hcap⟩ := h
      have hr := ih _ _ htail
      rw [List.take_of_length_le hcap] at hr
      simp [budgetedRun, hsteps, hentered, List.take_of_length_le hcap, hr, completeRun,
        completeSeen, Nat.not_lt.mpr hcap, -List.length_flatMap]

theorem completeSeen_mono :
    ∀ (program : List (RStmt σ)) (part whole : List σ), part ⊆ whole →
      completeSeen program part ⊆ completeSeen program whole := by
  intro program
  induction program with
  | nil => intro _ _ _ e he; simp [completeSeen] at he
  | cons s rest ih =>
    intro part whole h e he
    simp only [completeSeen, List.mem_append, List.mem_filterMap] at he ⊢
    rcases he with ⟨x, hx, hs⟩ | he
    · exact Or.inl ⟨x, h hx, hs⟩
    · refine Or.inr (ih _ _ ?_ he)
      intro y hy
      simp only [List.mem_flatMap] at hy ⊢
      obtain ⟨x, hx, hn⟩ := hy
      exact ⟨x, h hx, hn⟩

theorem a_budgeted_run_records_only_what_the_complete_one_does (cap : Nat) :
    ∀ (program : List (RStmt σ)) (steps : Nat) (states : List σ),
      (budgetedRun cap steps program states).seen ⊆ completeSeen program states := by
  intro program
  induction program with
  | nil => intro _ _ e he; simp [budgetedRun] at he
  | cons s rest ih =>
    intro steps states e he
    by_cases hsteps : steps = 0
    · simp [budgetedRun, hsteps] at he
    · simp only [budgetedRun, hsteps, ite_false, List.mem_append] at he
      simp only [completeSeen, List.mem_append]
      rcases he with he | he
      · cases hentered : s.entered with
        | true => exact Or.inl (by simpa [hentered] using he)
        | false => simp [hentered] at he
      · exact Or.inr (completeSeen_mono rest _ _ (List.take_subset _ _) (ih _ _ he))

/-- A discharged site had no cut run. -/
theorem a_cut_run_never_discharges (runs : List RunReading) (r : RunReading)
    (hr : r ∈ runs) (hcut : r.cut = true) : siteVerdict runs ≠ .discharged := by
  intro h
  have hopen : runs.any RunReading.cut = true := List.any_eq_true.mpr ⟨r, hr, hcut⟩
  simp only [siteVerdict, hopen, Bool.not_true, Bool.and_false, Bool.false_eq_true,
    ite_false] at h
  exact absurd (a_discharged_release_joined_every_descendant _ _ _ h).2.2 (by simp)

/-- One root's run: its program, its first states and its step budget. -/
structure Root (σ : Type) where
  program : List (RStmt σ)
  states : List σ
  steps : Nat

theorem a_cut_reading_admits_only_what_the_complete_reading_admits (cap : Nat)
    (roots : List (Root σ))
    (h : (siteVerdict (roots.map fun r => budgetedRun cap r.steps r.program r.states)).admits
      = true) :
    (siteVerdict (roots.map fun r => completeRun r.program r.states)).admits = true := by
  have hsame : (roots.map fun r => budgetedRun cap r.steps r.program r.states) =
      roots.map fun r => completeRun r.program r.states := by
    refine List.map_congr_left fun r hr => ?_
    refine an_uncut_run_is_the_complete_reading cap _ _ _ ?_
    cases hcut : (budgetedRun cap r.steps r.program r.states).cut with
    | false => rfl
    | true =>
      exact absurd (only_a_discharge_admits h)
        (a_cut_run_never_discharges _ _ (List.mem_map_of_mem hr) hcut)
  rwa [hsame] at h

/-! ### The controls' shape

Two roots reach one `destroy`: one joined its thread and checked the result,
the other branches and, on one arm, leaves its thread running. -/

/-- What keeps the second root's run from the site. -/
inductive Limit where
  | none
  | steps
  | states
  | nesting
  deriving DecidableEq, Repr

def joinedRoot : Root Nat :=
  { program := [{ next := fun s => [s], seen := fun _ => some .checkedSuccess }]
    states := [0], steps := 1 }

def unjoinedRoot (limit : Limit) : Root Nat :=
  { program :=
      [{ next := fun s => [s, s + 1], seen := fun _ => Option.none },
       { next := fun s => [s], seen := fun s => if s = 0 then Option.none else some .absent
         entered := limit != .nesting }]
    states := [0], steps := if limit = .steps then 1 else 8 }

def controlRuns (joined unjoined : Bool) (limit : Limit) : List RunReading :=
  ((if joined then [joinedRoot] else []) ++ (if unjoined then [unjoinedRoot limit] else [])).map
    fun r => budgetedRun (if limit = .states then 1 else 8) r.steps r.program r.states

def controlVerdict (joined unjoined : Bool) (limit : Limit) : Verdict :=
  siteVerdict (controlRuns joined unjoined limit)

/-- Each limit hides the unjoined arm; a reading that keeps no record of it
settles the site on the other root's join, which the complete one refuses. -/
theorem forgetting_the_cut_admits_a_refused_site :
    (∀ limit ∈ [Limit.steps, .states, .nesting],
      siteVerdict ((controlRuns true true limit).map fun r => { r with cut := false }) =
        .discharged) ∧
      controlVerdict true true .none = .notDischarged := by
  decide

end Budgets

/-! ## Which live threads a release counts (card CONDVAR-RETAINER-PATHS)

A live thread is left out of a release only where the program derives that it
cannot use storage it does not own: its entry is read under its own name, and
everything its code names is its own local. No reading at all, an unread
function and a named foreign object each make it count
(`cannot_use_released_storage`). The rule replaces a table of two file paths,
under which a thread whose file the table did not match was left out.

* A thread left out uses no other object
  (`an_excluded_thread_uses_no_other_object`).
* A discharged release joined or excluded every live thread
  (`a_discharged_release_joined_or_excluded_every_thread`), so none that
  retains the object is live (`a_discharged_release_satisfies_the_release_rule`).
* A thread that is not excluded never helps admit: with it, the site is
  admitted only if it is admitted without it and every path joined it
  (`an_unmatched_thread_never_helps_admit`).
* The table admits a running thread that uses the storage
  (`a_table_that_misses_the_file_admits_a_running_thread`).

Not modelled: the Rust reader that classifies what a body names
(`condvar_census/confined.rs`, trust boundary 28). -/

section Retention

/-- One thing a thread's code names. -/
inductive Touch where
  | own
  | object (o : Obj)
  | unread
  deriving DecidableEq, Repr

structure Reach where
  entryRead : Bool
  touches : List Touch
  deriving DecidableEq, Repr

/-- `cannot_use_released_storage`; `none` is a thread no reading matches. -/
def cannotUse : Option Reach → Bool
  | none => false
  | some r => r.entryRead && r.touches.all (· == .own)

def Touch.mayUse : Touch → Obj → Prop
  | .own, _ => False
  | .object p, o => p = o
  | .unread, _ => True

/-- What the thread may use, as far as the reading says. -/
def MayUse : Option Reach → Obj → Prop
  | none, _ => True
  | some r, o => r.entryRead = false ∨ ∃ t ∈ r.touches, t.mayUse o

theorem an_excluded_thread_uses_no_other_object (r : Option Reach) (o : Obj)
    (h : cannotUse r = true) : ¬ MayUse r o := by
  cases r with
  | none => simp [cannotUse] at h
  | some r =>
    simp only [cannotUse, Bool.and_eq_true, List.all_eq_true, beq_iff_eq] at h
    rintro (hread | ⟨t, ht, huse⟩)
    · simp [h.1] at hread
    · simp [h.2 t ht, Touch.mayUse] at huse

/-- A thread live at the release, with its join evidence per path. -/
structure LiveAtRelease where
  reach : Option Reach
  paths : List StopEvidence

/-- `release_site`: the evidence of every thread that is not excluded. -/
def retentionVerdict (threads : List LiveAtRelease) (ds : List Descendant) (o : Bool) : Verdict :=
  stopReleaseVerdict ((threads.filter fun t => !cannotUse t.reach).flatMap (·.paths)) ds o

theorem a_discharged_release_joined_or_excluded_every_thread (threads : List LiveAtRelease)
    (ds : List Descendant) (o : Bool) (h : retentionVerdict threads ds o = .discharged) :
    ∀ t ∈ threads, cannotUse t.reach = true ∨ ∀ e ∈ t.paths, e.admitted = true := by
  intro t ht
  cases hx : cannotUse t.reach with
  | true => exact Or.inl rfl
  | false =>
    refine Or.inr fun e he => ?_
    refine (a_discharged_release_joined_every_descendant _ ds o h).1 e ?_
    exact List.mem_flatMap.mpr ⟨t, List.mem_filter.mpr ⟨ht, by simp [hx]⟩, he⟩

/-- If each thread still running at the release is one of the threads read,
retains only what its reading says it may use and has a path that did not join
it, then a discharge gives the operational release rule. -/
theorem a_discharged_release_satisfies_the_release_rule (retains : Thread → Obj → Bool)
    (s : ThreadState) (obj : Obj) (threads : List LiveAtRelease) (ds : List Descendant)
    (o : Bool)
    (hread : ∀ t ∈ s.live, ∃ l ∈ threads, (retains t obj = true → MayUse l.reach obj) ∧
      ∃ e ∈ l.paths, e.admitted = false)
    (h : retentionVerdict threads ds o = .discharged) : ReleaseOk retains s obj := by
  intro t ht
  obtain ⟨l, hl, huse, e, he, hopen⟩ := hread t ht
  rcases a_discharged_release_joined_or_excluded_every_thread threads ds o h l hl with hx | hj
  · cases hr : retains t obj with
    | false => rfl
    | true => exact absurd (huse hr) (an_excluded_thread_uses_no_other_object _ _ hx)
  · simp [hj e he] at hopen

/-- A thread that is not excluded (no reading matches it, or its reading
names something else) only adds an obligation. -/
theorem an_unmatched_thread_never_helps_admit (t : LiveAtRelease)
    (hcount : cannotUse t.reach = false) (threads : List LiveAtRelease)
    (ds : List Descendant) (o : Bool)
    (h : retentionVerdict (t :: threads) ds o = .discharged) :
    retentionVerdict threads ds o = .discharged ∧ ∀ e ∈ t.paths, e.admitted = true := by
  have hall := a_discharged_release_joined_every_descendant _ ds o h
  refine ⟨?_, fun e he => hall.1 e ?_⟩
  · have hpaths : ((threads.filter fun t => !cannotUse t.reach).flatMap (·.paths)).all
        StopEvidence.admitted = true := by
      refine List.all_eq_true.mpr fun e he => hall.1 e ?_
      simp only [List.filter_cons, hcount, Bool.not_false, ite_true, List.flatMap_cons,
        List.mem_append]
      exact Or.inr he
    have hnever : ds.contains .neverJoined = false := by
      cases hc : ds.contains Descendant.neverJoined with
      | false => rfl
      | true => cases hall.2.1 _ (List.contains_iff_mem.mp hc)
    have hopen : ds.contains .unresolved = false := by
      cases hc : ds.contains Descendant.unresolved with
      | false => rfl
      | true => cases hall.2.1 _ (List.contains_iff_mem.mp hc)
    simp only [retentionVerdict, stopReleaseVerdict, hpaths, hnever, hopen, hall.2.2,
      ite_true, Bool.false_eq_true, ite_false, Bool.or_false]
  · simp only [List.filter_cons, hcount, Bool.not_false, ite_true, List.flatMap_cons,
      List.mem_append]
    exact Or.inl he

/-! ### The controls' shape -/

/-- How the program's file is spelled: as the former table listed it, the
same file under an absolute or a Windows name, and a file it never listed. -/
inductive Naming where
  | relative
  | absolute
  | windows
  | unlisted
  deriving DecidableEq, Repr

inductive Worker where
  | storage
  | confined
  | unread
  | global
  deriving DecidableEq, Repr

def workerReach : Worker → Reach
  | .storage => { entryRead := true, touches := [.object 0] }
  | .confined => { entryRead := true, touches := [.own, .own] }
  | .unread => { entryRead := true, touches := [.unread] }
  | .global => { entryRead := true, touches := [.object 1] }

def workerAtRelease (w : Worker) (joined : Bool) : LiveAtRelease :=
  { reach := some (workerReach w), paths := [if joined then .checkedSuccess else .absent] }

/-- A joined thread that called a function no one read may have started another
(section `UnseenStarts`). -/
def workerChildren : Worker → List Descendant
  | .unread => [.unresolved]
  | _ => []

/-- The file's name decides nothing. -/
def retentionControl (_naming : Naming) (w : Worker) (joined : Bool) : Verdict :=
  retentionVerdict [workerAtRelease w joined]
    (if cannotUse (some (workerReach w)) then [] else workerChildren w) false

/-- The former rule: a thread counts only where the table lists its file. -/
def tableVerdict (naming : Naming) (w : Worker) (joined : Bool) : Verdict :=
  stopReleaseVerdict
    (if naming = .relative then (workerAtRelease w joined).paths else []) [] false

theorem a_table_that_misses_the_file_admits_a_running_thread :
    ∀ naming ∈ [Naming.absolute, .windows, .unlisted],
      tableVerdict naming .storage false = .discharged ∧
        retentionControl naming .storage false = .notDischarged := by
  decide

end Retention

/-! ## Loops the path reader runs once (card CONDVAR-PATH-LOOP-ITERATIONS)

The path reader runs a loop body zero times or once. Here a state is the
record of the threads a path started and joined. Where no statement of the
body changes that record, one iteration sees every evidence any number of
iterations sees; where one may, the reader leaves the releases in and after
the loop open (`C5::repeats_a_thread_change`).

Not modelled: that the reader finds every call that starts or joins a thread
(trust boundary 28). A local whose value a further iteration changes is
section `Constants`. -/

section Loops

variable {σ : Type}

/-- The reader's reading of `loop body; rest`: no iteration and one. -/
def loopReading (changes : Bool) (body rest : List (RStmt σ)) (states : List σ) : RunReading :=
  { seen := completeSeen rest states ++ completeSeen (body ++ rest) states, cut := changes }

/-- `n` iterations, then the rest. -/
def iterated (n : Nat) (body rest : List (RStmt σ)) : List (RStmt σ) :=
  (List.replicate n body).flatten ++ rest

theorem completeSeen_append_left (body rest : List (RStmt σ)) :
    ∀ states : List σ, completeSeen body states ⊆ completeSeen (body ++ rest) states := by
  induction body with
  | nil => intro _ e he; simp [completeSeen] at he
  | cons s tail ih =>
    intro states e he
    simp only [List.cons_append, completeSeen, List.mem_append] at he ⊢
    exact he.imp id fun h => ih _ h

theorem completeSeen_append_of_unchanged (body rest : List (RStmt σ))
    (h : ∀ s ∈ body, ∀ x, s.next x ⊆ [x]) :
    ∀ states : List σ,
      completeSeen (body ++ rest) states ⊆ completeSeen body states ++ completeSeen rest states := by
  induction body with
  | nil => intro _ e he; simpa [completeSeen] using he
  | cons s tail ih =>
    intro states e he
    simp only [List.cons_append, completeSeen, List.mem_append] at he ⊢
    rcases he with he | he
    · exact Or.inl (Or.inl he)
    · have hsub : states.flatMap s.next ⊆ states := by
        intro y hy
        obtain ⟨x, hx, hn⟩ := List.mem_flatMap.mp hy
        have := h s (List.mem_cons_self ..) x hn
        simp only [List.mem_singleton] at this
        exact this ▸ hx
      have := ih (fun s hs => h s (List.mem_cons_of_mem _ hs)) _ he
      rcases List.mem_append.mp this with hb | hr
      · exact Or.inl (Or.inr hb)
      · exact Or.inr (completeSeen_mono rest _ _ hsub hr)

/-- A site the loop's reading admits has admitted evidence only, however many
iterations run. -/
theorem a_loop_reading_admits_only_what_every_iteration_count_admits (changes : Bool)
    (body rest : List (RStmt σ)) (states : List σ)
    (hbody : changes = false → ∀ s ∈ body, ∀ x, s.next x ⊆ [x])
    (h : siteVerdict [loopReading changes body rest states] = .discharged) (n : Nat) :
    ∀ e ∈ completeSeen (iterated n body rest) states, e.admitted = true := by
  have hchanges : changes = false := by
    cases changes with
    | false => rfl
    | true => exact absurd h (a_cut_run_never_discharges _ _ (List.mem_singleton.mpr rfl) rfl)
  have hseen : ∀ e ∈ (loopReading changes body rest states).seen, e.admitted = true := by
    intro e he
    simp only [siteVerdict, List.flatMap_cons, List.flatMap_nil, List.append_nil] at h
    split at h
    · cases h
    · exact (a_discharged_release_joined_every_descendant _ _ _ h).1 e he
  have hsub : ∀ n, completeSeen (iterated n body rest) states ⊆
      completeSeen body states ++ completeSeen rest states := by
    intro n
    induction n with
    | zero => intro e he; exact List.mem_append.mpr (Or.inr (by simpa [iterated] using he))
    | succ n ih =>
      intro e he
      have happ : iterated (n + 1) body rest = body ++ iterated n body rest := by
        simp [iterated, List.replicate_succ]
      rw [happ] at he
      rcases List.mem_append.mp
        (completeSeen_append_of_unchanged body _ (hbody hchanges) states he) with hb | hr
      · exact List.mem_append.mpr (Or.inl hb)
      · exact ih hr
  intro e he
  refine hseen e (List.mem_append.mpr ?_)
  rcases List.mem_append.mp (hsub n he) with hb | hr
  · exact Or.inr (completeSeen_append_left body rest states hb)
  · exact Or.inl hr

/-- `for (…) { release; spawn; }` after a checked join: state 0 has every
thread joined, state 1 one running. -/
def releaseThenSpawn : List (RStmt Nat) :=
  [{ next := fun s => [s], seen := fun s => some (if s = 0 then .checkedSuccess else .absent) },
   { next := fun _ => [1], seen := fun _ => Option.none }]

theorem reading_the_body_once_admits_what_the_second_iteration_refuses :
    siteVerdict [loopReading false releaseThenSpawn [] [0]] = .discharged ∧
      siteVerdict [completeRun (iterated 2 releaseThenSpawn []) [0]] = .notDischarged ∧
      siteVerdict [loopReading true releaseThenSpawn [] [0]] = .unresolved := by
  decide

end Loops

/-! ## Threads the path reader does not see (card CONDVAR-THREAD-GAPS)

The path reader follows calls by name into read bodies. A call through a
pointer, of a function with no read body and with no role, or of a macro whose
replacement is not inert may start any thread. The reader records no thread for
it, so it leaves the path open (`condvar_census/unseen.rs`).

* On a path the reader leaves closed, every running thread is one it recorded
  (`a_closed_path_records_every_running_thread`), so a discharged release has
  no running thread (`a_discharged_path_has_no_running_thread`).
* Without the mark, the reader admits a release under a thread started out of
  its sight (`the_unmarked_reading_admits_an_unseen_thread`).

Not modelled: the reader that classifies a call (trust boundary 28), and that a
function with a role does only what the role says. -/

section UnseenStarts

/-- What one step of a path does to the threads. A join is a checked one. -/
inductive PStep where
  | quiet
  | start (t : Thread)
  | join (t : Thread)
  | unseen
  deriving DecidableEq, Repr

/-- The program: an unseen step starts any threads, or none. -/
inductive Ran : List PStep → List Thread → List Thread → Prop where
  | done (r : List Thread) : Ran [] r r
  | quiet {rest r s} : Ran rest r s → Ran (.quiet :: rest) r s
  | start {rest r s} (t : Thread) : Ran rest (t :: r) s → Ran (.start t :: rest) r s
  | join {rest r s} (t : Thread) :
      Ran rest (r.filter (· != t)) s → Ran (.join t :: rest) r s
  | unseen {rest r s} (new : List Thread) : Ran rest (new ++ r) s → Ran (.unseen :: rest) r s

structure PathRead where
  live : List Thread
  isOpen : Bool
  deriving DecidableEq, Repr

/-- The reader, with the mark (`mark = true`) or as it was. -/
def readStep (mark : Bool) (p : PathRead) : PStep → PathRead
  | .quiet => p
  | .start t => { p with live := t :: p.live }
  | .join t => { p with live := p.live.filter (· != t) }
  | .unseen => { p with isOpen := p.isOpen || mark }

def readPath (mark : Bool) (steps : List PStep) (p : PathRead) : PathRead :=
  steps.foldl (readStep mark) p

def pathVerdict (p : PathRead) (children : List Descendant) : Verdict :=
  stopReleaseVerdict (p.live.map fun _ => .absent) children p.isOpen

theorem an_open_path_stays_open (mark : Bool) (steps : List PStep) :
    ∀ p : PathRead, p.isOpen = true → (readPath mark steps p).isOpen = true := by
  induction steps with
  | nil => intro p h; exact h
  | cons s rest ih =>
    intro p h
    refine ih _ ?_
    cases s <;> simp [readStep, h]

theorem a_closed_path_records_every_running_thread {steps : List PStep} {r s : List Thread}
    (hran : Ran steps r s) :
    ∀ p : PathRead, r ⊆ p.live → (readPath true steps p).isOpen = false →
      s ⊆ (readPath true steps p).live := by
  induction hran with
  | done r => intro p h _; exact h
  | quiet _ ih => intro p h hc; exact ih p h hc
  | start t _ ih =>
    intro p h hc
    exact ih (readStep true p (.start t)) (List.cons_subset_cons t h) hc
  | join t _ ih =>
    intro p h hc
    refine ih (readStep true p (.join t)) ?_ hc
    intro x hx
    simp only [readStep, List.mem_filter] at hx ⊢
    exact ⟨h hx.1, hx.2⟩
  | @unseen rest r s new _ ih =>
    intro p h hc
    have hopen := an_open_path_stays_open true rest (readStep true p .unseen) (by simp [readStep])
    simp only [readPath, List.foldl_cons] at hc hopen
    rw [hopen] at hc
    cases hc

theorem a_discharged_path_has_no_running_thread {steps : List PStep} {s : List Thread}
    (children : List Descendant) (hran : Ran steps [] s)
    (h : pathVerdict (readPath true steps { live := [], isOpen := false }) children =
      .discharged) : s = [] := by
  obtain ⟨hpaths, _, hclosed⟩ := a_discharged_release_joined_every_descendant _ _ _ h
  have hsub := a_closed_path_records_every_running_thread hran _ (List.nil_subset _) hclosed
  cases hl : (readPath true steps { live := [], isOpen := false }).live with
  | nil => rw [hl] at hsub; exact List.eq_nil_of_subset_nil hsub
  | cons t rest =>
    have := hpaths .absent (by simp [hl])
    simp [StopEvidence.admitted] at this

theorem the_unmarked_reading_admits_an_unseen_thread :
    Ran [.unseen] [] [0] ∧
      pathVerdict (readPath false [.unseen] { live := [], isOpen := false }) [] = .discharged ∧
      pathVerdict (readPath true [.unseen] { live := [], isOpen := false }) [] = .unresolved :=
  ⟨.unseen [0] (.done _), by decide, by decide⟩

/-! ### The controls' shape -/

/-- How the control calls a function: of a read body that starts no thread, of
one that starts one, or in a way the reader cannot follow. -/
inductive Call where
  | quiet
  | starts
  | field
  | pointer
  | unread
  | macro
  | included
  | twoBodies
  deriving DecidableEq, Repr

def Call.steps : Call → List PStep
  | .quiet => [.quiet]
  | .starts => [.start 0]
  | _ => [.unseen]

/-- Where the call stands: on the releasing path, under a function it calls, or
in a thread that path joined. -/
inductive Place where
  | path
  | callee
  | joinedThread
  deriving DecidableEq, Repr

/-- The children of a joined thread that made the call: one it never joins, or
one nobody saw. A thread's descendants are read from every body of a called
name, so the child of either body is one. -/
def Call.children : Call → List Descendant
  | .quiet => []
  | .starts => [.neverJoined]
  | .twoBodies => [.neverJoined, .unresolved]
  | _ => [.unresolved]

def startControl (call : Call) : Place → Verdict
  | .joinedThread =>
    pathVerdict (readPath true [.start 1, .join 1] { live := [], isOpen := false }) call.children
  | _ => pathVerdict (readPath true call.steps { live := [], isOpen := false }) []

end UnseenStarts

/-! ## The values a path remembers (card CONDVAR-THREAD-GAPS)

The path reader drops the arm of a test it decides from a local's remembered
value. The value must be the local's own at that point: every other write
forgets it, and a loop's head forgets what the loop writes.

* Whatever the writes store, the remembered values are true of the store
  (`the_remembered_values_are_true`), at a loop's head after any number of
  iterations (`the_head_values_are_true_after_any_iterations`), so an arm the
  reader drops is not taken (`a_dropped_arm_is_not_taken`).
* A reader that keeps the value over a write drops the arm that runs
  (`a_kept_value_drops_the_arm_that_runs`).

Not modelled: the reader that finds every write (`unseen::written`), that a
local whose address is taken elsewhere is never remembered
(`unseen::tracked_locals`; trust boundary 28). That a C object holds the
integer assigned to it is section `HeldValues`. -/

section Constants

abbrev Local := Nat
abbrev LocalStore := Local → Int
abbrev LocalEnv := Local → Option Int

/-- One write: of a literal, or of something the reader does not evaluate. -/
inductive Write where
  | literal (x : Local) (v : Int)
  | other (x : Local)
  deriving DecidableEq, Repr

def Write.target : Write → Local
  | .literal x _ => x
  | .other x => x

def setAt {α : Type} (f : Local → α) (x : Local) (v : α) : Local → α :=
  fun y => if y = x then v else f y

inductive Wrote : List Write → LocalStore → LocalStore → Prop where
  | done (σ : LocalStore) : Wrote [] σ σ
  | literal {rest σ τ} (x : Local) (v : Int) :
      Wrote rest (setAt σ x v) τ → Wrote (.literal x v :: rest) σ τ
  | other {rest σ τ} (x : Local) (v : Int) :
      Wrote rest (setAt σ x v) τ → Wrote (.other x :: rest) σ τ

/-- The reader, forgetting on every other write (`forget = true`) or as it was. -/
def envStep (forget : Bool) (env : LocalEnv) : Write → LocalEnv
  | .literal x v => setAt env x (some v)
  | .other x => if forget then setAt env x none else env

def envRun (forget : Bool) (ws : List Write) (env : LocalEnv) : LocalEnv := ws.foldl (envStep forget) env

/-- The values known at the head of a loop that makes these writes. -/
def headEnv (body : List Write) (env : LocalEnv) : LocalEnv :=
  fun x => if body.any (·.target == x) then none else env x

def TrueOf (env : LocalEnv) (σ : LocalStore) : Prop := ∀ x v, env x = some v → σ x = v

theorem a_set_value_is_true (env : LocalEnv) (σ : LocalStore) (h : TrueOf env σ) (x : Local) (v : Int)
    (known : Option Int) (hk : ∀ w, known = some w → v = w) :
    TrueOf (setAt env x known) (setAt σ x v) := by
  intro y w hy
  unfold setAt at hy ⊢
  split at hy
  · rename_i hyx; simp [hyx, hk w hy]
  · rename_i hyx; simp [hyx, h y w hy]

theorem the_remembered_values_are_true {ws : List Write} {σ τ : LocalStore} (hw : Wrote ws σ τ) :
    ∀ env : LocalEnv, TrueOf env σ → TrueOf (envRun true ws env) τ := by
  induction hw with
  | done σ => intro env h; exact h
  | literal x v _ ih =>
    intro env h
    exact ih _ (a_set_value_is_true env _ h x v (some v) (by simp))
  | other x v _ ih =>
    intro env h
    exact ih _ (a_set_value_is_true env _ h x v none (by simp))

theorem a_write_keeps_every_other_local {ws : List Write} {σ τ : LocalStore} (hw : Wrote ws σ τ)
    (y : Local) (hy : ws.any (·.target == y) = false) : τ y = σ y := by
  induction hw with
  | done σ => rfl
  | literal x v _ ih =>
    simp only [List.any_cons, Bool.or_eq_false_iff, Write.target, beq_eq_false_iff_ne] at hy
    rw [ih hy.2]; simp [setAt, Ne.symm hy.1]
  | other x v _ ih =>
    simp only [List.any_cons, Bool.or_eq_false_iff, Write.target, beq_eq_false_iff_ne] at hy
    rw [ih hy.2]; simp [setAt, Ne.symm hy.1]

/-- `n` iterations, each making some of the body's writes (its arms differ). -/
inductive Iterated (body : List Write) : Nat → LocalStore → LocalStore → Prop where
  | zero (σ : LocalStore) : Iterated body 0 σ σ
  | succ {n σ τ υ} (ws : List Write) (hsub : ws ⊆ body) :
      Wrote ws σ τ → Iterated body n τ υ → Iterated body (n + 1) σ υ

theorem the_head_values_are_true_after_any_iterations {body : List Write} {n : Nat}
    {σ τ : LocalStore} (hi : Iterated body n σ τ) (env : LocalEnv) (h : TrueOf env σ) :
    TrueOf (headEnv body env) τ := by
  have hkeep : ∀ y, body.any (·.target == y) = false → τ y = σ y := by
    intro y hy
    clear h
    induction hi with
    | zero => rfl
    | succ ws hsub hw _ ih =>
      have hws : ws.any (·.target == y) = false := by
        simp only [List.any_eq_false] at hy ⊢
        exact fun w hw => hy w (hsub hw)
      rw [ih, a_write_keeps_every_other_local hw y hws]
  intro y v hy
  unfold headEnv at hy
  split at hy
  · cases hy
  · rename_i hb
    rw [hkeep y (by simpa using hb)]
    exact h y v hy

/-- `if (x == c)`: which arms the reader keeps, `(taken, not taken)`. -/
def keptArms (env : LocalEnv) (x : Local) (c : Int) : Bool × Bool :=
  match env x with
  | some v => (v == c, v != c)
  | none => (true, true)

theorem a_dropped_arm_is_not_taken (env : LocalEnv) (σ : LocalStore) (h : TrueOf env σ) (x : Local)
    (c : Int) : ((keptArms env x c).1 = false → σ x ≠ c) ∧
      ((keptArms env x c).2 = false → σ x = c) := by
  unfold keptArms
  cases hx : env x with
  | none => simp
  | some v => simp [h x v hx]

/-! ### The controls' shape

`i = 0; CHANGE; if (i != 0) { spawn }`: the arm runs where the change left
something other than zero. -/

inductive Change where
  | kept
  | stepped
  | compound
  | addressTaken
  | nested
  | loop
  | shadowed
  deriving DecidableEq, Repr

def Change.after (forget : Bool) (env : LocalEnv) : Change → LocalEnv
  | .kept => env
  | .loop => if forget then headEnv [.other 0] env else env
  | _ => envStep forget env (.other 0)

/-- The release after the test, read with the arms that are kept: the spawn
stands on the `not equal` arm. -/
def constantVerdict (forget : Bool) (change : Change) : Verdict :=
  let env := change.after forget (setAt (fun _ => none) 0 (some 0))
  stopReleaseVerdict (if (keptArms env 0 0).2 then [.absent] else []) [] false

def constantControl (change : Change) : Verdict := constantVerdict true change

theorem a_kept_value_drops_the_arm_that_runs :
    ∀ change ∈ [Change.stepped, .compound, .addressTaken, .nested, .loop, .shadowed],
      constantVerdict false change = .discharged ∧ constantControl change = .notDischarged := by
  decide

end Constants

/-! ## Spawned functions of one name (card CONDVAR-THREAD-GAPS)

The path reader keys a thread, its join identities and its exit by the entry's
name. Where two spawned functions have one name, the first one's exit answered
for both. A shared name now leaves every path that spawns it, and its exit,
open (`unseen::shared_entries`).

* A name's exit is read as joined only where the one function of that name
  joins (`a_joined_exit_is_the_threads_own`).
* The first function's exit admits the release after the second one's thread,
  whose child still runs (`the_first_exit_of_a_shared_name_admits_the_other`). -/

section EntryNames

/-- A spawned function: its name, and whether it joins its child. -/
structure Spawned where
  name : Nat
  joins : Bool
  deriving DecidableEq, Repr

def ownExit (s : Spawned) : Descendant := if s.joins then .joined else .unresolved

/-- The former reading: the first function of the name. -/
def firstExit (all : List Spawned) (name : Nat) : Descendant :=
  match all.filter (·.name == name) with
  | s :: _ => ownExit s
  | [] => .unresolved

def exitOf (all : List Spawned) (name : Nat) : Descendant :=
  match all.filter (·.name == name) with
  | [s] => ownExit s
  | _ => .unresolved

theorem a_joined_exit_is_the_threads_own (all : List Spawned) (s : Spawned) (hs : s ∈ all)
    (h : exitOf all s.name = .joined) : s.joins = true := by
  have hmem : s ∈ all.filter (·.name == s.name) := List.mem_filter.mpr ⟨hs, by simp⟩
  unfold exitOf at h
  split at h
  · rename_i t ht
    rw [ht, List.mem_singleton] at hmem
    subst hmem
    unfold ownExit at h
    split at h
    · assumption
    · cases h
  · cases h

/-- The release after a checked join of the second function's thread. -/
def entryControl (oneName firstJoins secondJoins : Bool) : Verdict :=
  let second : Spawned := { name := if oneName then 0 else 1, joins := secondJoins }
  stopReleaseVerdict [.checkedSuccess]
    [exitOf [{ name := 0, joins := firstJoins }, second] second.name] false

theorem the_first_exit_of_a_shared_name_admits_the_other :
    stopReleaseVerdict [.checkedSuccess]
        [firstExit [{ name := 0, joins := true }, { name := 0, joins := false }] 0] false =
        .discharged ∧
      entryControl true true false = .unresolved := by
  decide

end EntryNames

/-! ## Calls an expression may not make (card CONDVAR-REMAINING-GAPS)

C makes a call on the right of `&&` or `||`, or in an arm of `?:`, only where
the left side says so, and one under `sizeof` never. The path reader made all
of them. It now reads such a call both ways (`evaluated::may_be_skipped`).

* Every run of the program is one of the readings (`every_run_is_read`), so
  where each reading discharges, no thread runs
  (`no_thread_runs_where_every_reading_discharges`).
* The reader that always makes the call admits the release while the thread it
  did not join runs (`a_call_always_made_admits_a_running_thread`).

Not modelled: the operator scan itself (trust boundary 28). -/

section ConditionalCalls

inductive CStep where
  | made (s : PStep)
  | guarded (s : PStep)
  deriving DecidableEq, Repr

inductive CRan : List CStep → List Thread → List Thread → Prop where
  | done (r : List Thread) : CRan [] r r
  | made {rest r m t} (s : PStep) : Ran [s] r m → CRan rest m t → CRan (.made s :: rest) r t
  | taken {rest r m t} (s : PStep) : Ran [s] r m → CRan rest m t → CRan (.guarded s :: rest) r t
  | skipped {rest r t} (s : PStep) : CRan rest r t → CRan (.guarded s :: rest) r t

/-- The paths the reader follows, with both readings of a guarded call
(`both = true`) or as it was. -/
def readings (both : Bool) : List CStep → List (List PStep)
  | [] => [[]]
  | .made s :: rest => (readings both rest).map (s :: ·)
  | .guarded s :: rest =>
    (readings both rest).map (s :: ·) ++ if both then readings both rest else []

theorem a_first_step_runs_before_the_rest {s : PStep} {rest : List PStep} {r m t : List Thread}
    (h : Ran [s] r m) (hrest : Ran rest m t) : Ran (s :: rest) r t := by
  cases h with
  | quiet h => cases h; exact .quiet hrest
  | start x h => cases h; exact .start x hrest
  | join x h => cases h; exact .join x hrest
  | unseen new h => cases h; exact .unseen new hrest

theorem every_run_is_read {steps : List CStep} {r t : List Thread} (h : CRan steps r t) :
    ∃ path ∈ readings true steps, Ran path r t := by
  induction h with
  | done r => exact ⟨[], by simp [readings], .done r⟩
  | made s hs _ ih =>
    obtain ⟨path, hmem, hran⟩ := ih
    exact ⟨s :: path, by simp [readings, hmem], a_first_step_runs_before_the_rest hs hran⟩
  | taken s hs _ ih =>
    obtain ⟨path, hmem, hran⟩ := ih
    exact ⟨s :: path, by simp [readings, hmem], a_first_step_runs_before_the_rest hs hran⟩
  | skipped s _ ih =>
    obtain ⟨path, hmem, hran⟩ := ih
    exact ⟨path, by simp [readings, hmem], hran⟩

/-- The release after these steps: the join of its paths' verdicts. -/
def conditionalVerdict (both : Bool) (steps : List CStep) : Verdict :=
  ((readings both steps).map fun path =>
    pathVerdict (readPath true path { live := [], isOpen := false }) []).foldr Verdict.join
      .discharged

theorem a_joined_verdict_discharges_only_with_each (vs : List Verdict)
    (h : vs.foldr Verdict.join .discharged = .discharged) : ∀ v ∈ vs, v = .discharged := by
  induction vs with
  | nil => simp
  | cons v rest ih =>
    have both : ∀ a b : Verdict, a.join b = .discharged → a = .discharged ∧ b = .discharged := by
      intro a b
      cases a <;> cases b <;> simp [Verdict.join, Verdict.rank]
    obtain ⟨hv, hrest⟩ := both _ _ h
    intro w hw
    rcases List.mem_cons.mp hw with rfl | hw
    · exact hv
    · exact ih hrest w hw

theorem no_thread_runs_where_every_reading_discharges {steps : List CStep} {t : List Thread}
    (hran : CRan steps [] t) (h : conditionalVerdict true steps = .discharged) : t = [] := by
  obtain ⟨path, hmem, hpath⟩ := every_run_is_read hran
  exact a_discharged_path_has_no_running_thread [] hpath
    (a_joined_verdict_discharges_only_with_each _ h _ (List.mem_map_of_mem hmem))

theorem a_call_always_made_admits_a_running_thread :
    CRan [.made (.start 0), .guarded (.join 0)] [] [0] ∧
      conditionalVerdict false [.made (.start 0), .guarded (.join 0)] = .discharged ∧
      conditionalVerdict true [.made (.start 0), .guarded (.join 0)] = .notDischarged :=
  ⟨.made _ (.start 0 (.done _)) (.skipped _ (.done _)), by decide, by decide⟩

/-- Where the join stands in the control's expression. -/
inductive Position where
  | alone
  | leftOfGuard
  | afterComma
  | argument
  | rightOfAnd
  | rightOfOr
  | thenArm
  | elseArm
  | commaInArm
  | unevaluated
  | macroArgument
  | macroGuard
  | statementExpression
  deriving DecidableEq, Repr

def Position.step (s : PStep) : Position → CStep
  | .alone | .leftOfGuard | .afterComma | .argument => .made s
  | _ => .guarded s

def conditionalControl (position : Position) : Verdict :=
  conditionalVerdict true [.made (.start 0), position.step (.join 0)]

end ConditionalCalls

/-! ## The value an object holds (card CONDVAR-REMAINING-GAPS)

C converts a value to the object's type when it is stored. The path reader
remembered the literal as written: `char c = 256` was not zero.

* A value the reader keeps is the stored one, under every width and signedness
  the declaration may have (`a_kept_value_is_the_stored_one`); an error number
  kept as nonzero is nonzero (`an_error_number_stays_nonzero`).
* A reader that keeps every value drops the arm that runs
  (`an_unconverted_value_drops_the_arm_that_runs`), and so does one that reads
  an octal literal in base ten (`a_decimal_reading_of_an_octal_literal_differs`).

Not modelled: the reader of a declaration's words (`values::Holds::of`) and a
floating type, which holds zero and one (trust boundary 28). -/

section HeldValues

/-- An integer type of the target. -/
inductive CInt where
  | signed (bits : Nat)
  | unsigned (bits : Nat)
  | bool
  deriving DecidableEq, Repr

def CInt.store : CInt → Int → Int
  | .signed bits, v =>
    if v % 2 ^ bits < 2 ^ (bits - 1) then v % 2 ^ bits else v % 2 ^ bits - 2 ^ bits
  | .unsigned bits, v => v % 2 ^ bits
  | .bool, v => if v = 0 then 0 else 1

/-- What the declaration's words say. -/
inductive Declared where
  | char
  | short
  | unsignedShort
  | int
  | unsigned
  | bool
  | other
  deriving DecidableEq, Repr

/-- The types it may be: `int` stands for `long` too, and a word the reader does
not know for any. -/
def Declared.types : Declared → List CInt
  | .char => [.signed 8, .unsigned 8]
  | .short => [.signed 16]
  | .unsignedShort => [.unsigned 16]
  | .int => [.signed 32, .signed 64]
  | .unsigned => [.unsigned 32, .unsigned 64]
  | .bool => [.bool]
  | .other => [.bool, .signed 8, .unsigned 8, .signed 16, .unsigned 16, .signed 32, .unsigned 32,
      .signed 64, .unsigned 64]

def Declared.least : Declared → Int
  | .short => -32768
  | .int => -2147483648
  | _ => 0

def Declared.most : Declared → Int
  | .char => 127
  | .short | .unsignedShort => 32767
  | .int | .unsigned => 2147483647
  | .bool | .other => 1

def Declared.keeps (d : Declared) (v : Int) : Bool := decide (d.least ≤ v ∧ v ≤ d.most)

/-- Whether an error number stays nonzero in it. -/
def Declared.nonzero : Declared → Bool
  | .int | .unsigned | .bool => true
  | _ => false

theorem a_kept_value_is_the_stored_one (d : Declared) (t : CInt) (ht : t ∈ d.types) (v : Int)
    (h : d.keeps v = true) : t.store v = v := by
  simp only [Declared.keeps, decide_eq_true_eq] at h
  obtain ⟨hl, hm⟩ := h
  cases d <;> simp only [Declared.types, Declared.least, Declared.most] at ht hl hm <;>
    (repeat' rcases ht with _ | ⟨_, ht⟩) <;> simp only [CInt.store] <;> (try split) <;> omega

theorem an_error_number_stays_nonzero (d : Declared) (hd : d.nonzero = true) (t : CInt)
    (ht : t ∈ d.types) (v : Int) (hl : -2147483648 ≤ v) (hm : v ≤ 2147483647) (hv : v ≠ 0) :
    t.store v ≠ 0 := by
  cases d <;> simp only [Declared.nonzero, Bool.false_eq_true] at hd <;>
    simp only [Declared.types] at ht <;>
    (repeat' rcases ht with _ | ⟨_, ht⟩) <;> simp only [CInt.store] <;> (try split) <;> omega

/-- A literal's value: its digits, most significant first, in its base. -/
def literalValue (base : Nat) (digits : List Nat) : Nat :=
  digits.foldl (fun value digit => value * base + digit) 0

theorem a_decimal_reading_of_an_octal_literal_differs :
    literalValue 10 [0, 1, 0] = 10 ∧ literalValue 8 [0, 1, 0] = 8 := by decide

/-- `T x; x = V; if (x == V) { … } else { spawn }`, with the value kept where
the type holds it (`typed = true`) or as it was. -/
def valueVerdict (typed : Bool) (d : Declared) (v : Nat) : Verdict :=
  let env := setAt (fun _ => none) 0 (if !typed || d.keeps v then some (v : Int) else none)
  stopReleaseVerdict (if (keptArms env 0 v).2 then [.absent] else []) [] false

def valueControl (d : Declared) (v : Nat) : Verdict := valueVerdict true d v

theorem an_unconverted_value_drops_the_arm_that_runs :
    (∀ t ∈ Declared.char.types, t.store 256 ≠ 256) ∧
      valueVerdict false .char 256 = .discharged ∧ valueControl .char 256 = .notDischarged := by
  decide

end HeldValues

/-! ## The last use of a condvar (card CONDVAR-REMAINING-GAPS)

A waiter that observed the predicate destroys the condvar without a join, since
the one signal is over. That says nothing of a second waiter, of a second run of
the signaller, or of a predicate somebody else set.

* The starts the reader counts bound the starts of every run
  (`the_counted_starts_bound_every_run`).
* Where the predicate is set only by the section that signals, and at most one
  such section runs, none runs after the observation
  (`no_signal_follows_the_observed_predicate`).
* So after a discharged destroy only the destroying thread uses the condvar
  (`a_discharged_destroy_follows_the_last_use`).
* Without the count, or without the other waiters, a use follows
  (`two_starts_leave_a_signal_after_the_observation`,
  `another_waiter_still_uses_the_condvar`).

Not modelled: the readers that find the stores, the calls and the waits
(`last_use.rs`, the adapter's `last_use`; trust boundary 28). -/

section LastUse

/-- What a function does to the signaller's thread: starts it, or runs other
code in turn, on one of two arms, or again and again. -/
inductive Body where
  | start
  | quiet
  | seq (a b : Body)
  | arms (a b : Body)
  | loop (a : Body)
  deriving DecidableEq, Repr

/-- The starts one run makes. -/
inductive Body.Runs : Body → Nat → Prop where
  | start : Runs .start 1
  | quiet : Runs .quiet 0
  | seq {a b m n} : Runs a m → Runs b n → Runs (.seq a b) (m + n)
  | left {a b m} : Runs a m → Runs (.arms a b) m
  | right {a b m} : Runs b m → Runs (.arms a b) m
  | stop {a} : Runs (.loop a) 0
  | again {a m n} : Runs a m → Runs (.loop a) n → Runs (.loop a) (m + n)

/-- The reader's count (`LastUse::runs`): both arms add up, a loop doubles. -/
def Body.count : Body → Nat
  | .start => 1
  | .quiet => 0
  | .seq a b | .arms a b => a.count + b.count
  | .loop a => 2 * a.count

theorem the_counted_starts_bound_every_run {b : Body} {n : Nat} (h : b.Runs n)
    (hone : b.count ≤ 1) : n ≤ b.count := by
  induction h with
  | start => exact Nat.le_refl _
  | quiet => exact Nat.le_refl _
  | seq _ _ iha ihb =>
    simp only [Body.count] at hone ⊢
    have := iha (by omega)
    have := ihb (by omega)
    omega
  | left _ ih =>
    simp only [Body.count] at hone ⊢
    have := ih (by omega)
    omega
  | right _ ih =>
    simp only [Body.count] at hone ⊢
    have := ih (by omega)
    omega
  | stop => exact Nat.zero_le _
  | again _ _ iha ihb =>
    simp only [Body.count] at hone iha ihb ⊢
    have := iha (by omega)
    have := ihb (by omega)
    omega

/-- What happens to one condvar and its predicate, each under the mutex:
`publish` is the section that sets the predicate and signals. -/
inductive CondEvent where
  | publish (t : Thread)
  | set (t : Thread) (v : Bool)
  | use (t : Thread)
  deriving DecidableEq, Repr

def predicateAfter (trace : List CondEvent) (p : Bool) : Bool :=
  trace.foldl (fun p e => match e with
    | .publish _ => true
    | .set _ v => v
    | .use _ => p) p

def CondEvent.isPublish : CondEvent → Bool
  | .publish _ => true
  | _ => false

/-- The thread that uses the condvar in this event, if it is a use. -/
def CondEvent.user : CondEvent → Option Thread
  | .publish t | .use t => some t
  | .set .. => none

theorem a_true_predicate_was_published (trace : List CondEvent)
    (hset : ∀ t, CondEvent.set t true ∉ trace) (h : predicateAfter trace false = true) :
    0 < trace.countP CondEvent.isPublish := by
  suffices ∀ p, predicateAfter trace p = true → p = true ∨ 0 < trace.countP CondEvent.isPublish by
    rcases this false h with h | h
    · cases h
    · exact h
  clear h
  induction trace with
  | nil => intro p h; exact .inl h
  | cons e rest ih =>
    intro p h
    have hrest : ∀ t, CondEvent.set t true ∉ rest := fun t ht => hset t (List.mem_cons_of_mem _ ht)
    cases e with
    | publish t => exact .inr (by simp [CondEvent.isPublish])
    | set t v =>
      cases v with
      | true => exact absurd List.mem_cons_self (hset t)
      | false =>
        rcases ih hrest false h with h | h
        · cases h
        · exact .inr (by simpa [List.countP_cons, CondEvent.isPublish] using h)
    | use t =>
      rcases ih hrest p h with h | h
      · exact .inl h
      · exact .inr (by simpa [List.countP_cons, CondEvent.isPublish] using h)

theorem no_signal_follows_the_observed_predicate (before after : List CondEvent)
    (hone : (before ++ after).countP CondEvent.isPublish ≤ 1)
    (hset : ∀ t, CondEvent.set t true ∉ before) (h : predicateAfter before false = true) :
    ∀ e ∈ after, e.isPublish = false := by
  have hbefore := a_true_predicate_was_published before hset h
  rw [List.countP_append] at hone
  have hafter : after.countP CondEvent.isPublish = 0 := by omega
  intro e he
  simpa using List.countP_eq_zero.mp hafter e he

/-- What the readers derived of a condvar whose predicate was observed. -/
structure LastUseRead where
  starts : Body
  onlyPublished : Bool
  users : List Thread
  deriving DecidableEq, Repr

/-- `condvar_join::last_use_derived`, with the two readings under it. -/
def lastUse (own : Thread) (r : LastUseRead) : Bool :=
  decide (r.starts.count ≤ 1) && r.onlyPublished && r.users.all (· == own)

theorem a_discharged_destroy_follows_the_last_use (own : Thread) (r : LastUseRead)
    (before after : List CondEvent) (n : Nat) (h : lastUse own r = true)
    (hruns : r.starts.Runs n) (hone : (before ++ after).countP CondEvent.isPublish ≤ n)
    (hset : r.onlyPublished = true → ∀ t, CondEvent.set t true ∉ before)
    (husers : ∀ t, CondEvent.use t ∈ after → t ∈ r.users)
    (hobserved : predicateAfter before false = true) :
    ∀ e ∈ after, ∀ t, e.user = some t → t = own := by
  simp only [lastUse, Bool.and_eq_true, decide_eq_true_eq] at h
  obtain ⟨⟨hcount, honly⟩, hall⟩ := h
  have hn := the_counted_starts_bound_every_run hruns hcount
  have hnone := no_signal_follows_the_observed_predicate before after (by omega) (hset honly)
    hobserved
  intro e he t ht
  cases e with
  | publish s => exact absurd (hnone _ he) (by simp [CondEvent.isPublish])
  | set s v => cases ht
  | use s =>
    cases ht
    simpa using List.all_eq_true.mp hall _ (husers _ he)

/-- `spawn(signaller); spawn(signaller); wait; destroy`: the second one signals
after the destroy. -/
theorem two_starts_leave_a_signal_after_the_observation :
    Body.Runs (.seq .start .start) 2 ∧
      predicateAfter [.publish 1] false = true ∧
      CondEvent.user (.publish 2) = some 2 ∧
      lastUse 0 { starts := .seq .start .start, onlyPublished := true, users := [0] } = false :=
  ⟨.seq .start .start, by decide, by decide, by decide⟩

theorem another_waiter_still_uses_the_condvar :
    predicateAfter [.publish 1] false = true ∧ CondEvent.user (.use 2) = some 2 ∧
      lastUse 0 { starts := .start, onlyPublished := true, users := [0, 2] } = false ∧
      lastUse 0 { starts := .start, onlyPublished := true, users := [0] } = true := by
  decide

/-- How the control starts the signaller. -/
inductive Starts where
  | once
  | twice
  | loop
  | calledTwice
  | arms
  deriving DecidableEq, Repr

def Starts.body : Starts → Body
  | .once => .start
  | .twice | .calledTwice => .seq .start .start
  | .arms => .arms .start .start
  | .loop => .loop .start

/-- The destroy after an observed predicate, with no join: where the signal is
not the last use, the running threads decide. -/
def lastUseControl (starts : Starts) (setElsewhere otherWaiter : Bool) : Verdict :=
  let users := if otherWaiter then [0, 2] else [0]
  let read : LastUseRead := ⟨starts.body, !setElsewhere, users⟩
  if lastUse 0 read then .discharged else stopReleaseVerdict [.absent] [] false

end LastUse

/-! ## A condvar that still exists (card CONDVAR-REPEATED-DESTROY)

A quiescent phase says that no other thread uses a condvar, not that it exists:
a thread that destroys it twice in a loop is quiet each time. The reader follows
the destroys along every path, together with the objects no destroy may have
reached since they were initialised.

* A path's reading holds of the objects themselves: a name it allows is of a
  condvar that is not destroyed and that no running thread destroys
  (`an_allowed_name_is_not_destroyed`).
* What two paths, or two callers, agree on holds after either
  (`a_joined_reading_holds_after_either_path`).
* So where a program is read to its end, no use in any run, over any number of
  iterations, is of a destroyed condvar
  (`a_read_program_uses_no_destroyed_condvar`).
* Reading a loop's body once, or an `init` of another name as one of this
  object, admits such a use (`reading_a_loop_once_admits_the_second_destroy`,
  `an_init_of_another_name_makes_nothing`).

A call is modelled as its body in place. Not modelled: the reader that finds the
destroys, the names and the calls, and the summaries it keeps of a function
(`condvar_census/destroyed.rs`; trust boundary 28). -/

section Existence

abbrev Name := Nat

/-- What a statement does to the condvar in the object a name stands for;
`start` starts a thread that destroys it at some later time. -/
inductive XOp where
  | destroy (n : Name)
  | init (n : Name)
  | use (n : Name)
  | start (n : Name)
  deriving DecidableEq, Repr

inductive XBody where
  | skip
  | op (o : XOp)
  | seq (a b : XBody)
  | arms (a b : XBody)
  | loop (a : XBody)
  deriving DecidableEq, Repr

/-- The condvars that are destroyed, and those a running thread will destroy. -/
structure XStore where
  gone : Obj → Bool
  threat : Obj → Bool

/-- Any of the running threads may have destroyed its condvar by now. -/
def Elapsed (s t : XStore) : Prop :=
  t.threat = s.threat ∧ ∀ o, t.gone o = true → s.gone o = true ∨ s.threat o = true

def XOp.apply (ρ : Name → Obj) (s : XStore) : XOp → XStore
  | .destroy n => { s with gone := fun o => if o = ρ n then true else s.gone o }
  | .init n => { s with gone := fun o => if o = ρ n then false else s.gone o }
  | .use _ => s
  | .start n => { s with threat := fun o => if o = ρ n then true else s.threat o }

/-- Whether the condvar a destroy or a use names is destroyed when it runs. -/
def XOp.late (ρ : Name → Obj) (s : XStore) : XOp → List Bool
  | .destroy n | .use n => [s.gone (ρ n)]
  | .init _ | .start _ => []

/-- One run of a body, with every use it makes. -/
inductive XBody.Runs (ρ : Name → Obj) : XBody → XStore → List Bool → XStore → Prop where
  | skip {s} : Runs ρ .skip s [] s
  | op {o s t} : Elapsed s t → Runs ρ (.op o) s (o.late ρ t) (o.apply ρ t)
  | seq {a b s t u us vs} : Runs ρ a s us t → Runs ρ b t vs u → Runs ρ (.seq a b) s (us ++ vs) u
  | left {a b s t us} : Runs ρ a s us t → Runs ρ (.arms a b) s us t
  | right {a b s t us} : Runs ρ b s us t → Runs ρ (.arms a b) s us t
  | stop {a s} : Runs ρ (.loop a) s [] s
  | again {a s t u us vs} :
      Runs ρ a s us t → Runs ρ (.loop a) t vs u → Runs ρ (.loop a) s (us ++ vs) u

/-- `destroyed::State`: the names destroyed so far, whether a thread destroys
one, and the names of objects that are made. -/
structure XSeen where
  gone : List Name
  elsewhere : Bool
  made : List Name
  deriving DecidableEq, Repr

/-- `State::destroyer` finds none. `apart` holds of two names of different
objects. -/
def XSeen.allows (apart : Name → Name → Bool) (s : XSeen) (n : Name) : Bool :=
  s.made.contains n || (!s.elsewhere && s.gone.all (apart · n))

def XSeen.join (apart : Name → Name → Bool) (s t : XSeen) : XSeen :=
  { gone := s.gone ++ t.gone
    elsewhere := s.elsewhere || t.elsewhere
    made := (s.made ++ t.made).filter fun n => s.allows apart n && t.allows apart n }

/-- Everything `t` says holds where `s` does. -/
def XSeen.covers (apart : Name → Name → Bool) (s t : XSeen) : Bool :=
  t.gone.all (s.gone.contains ·) && (!t.elsewhere || s.elsewhere) &&
    s.made.all (t.allows apart ·)

def XOp.read (apart : Name → Name → Bool) (s : XSeen) : XOp → Option XSeen
  | .destroy n =>
    if s.allows apart n then
      some { s with gone := n :: s.gone, made := s.made.filter (apart n ·) }
    else none
  | .init n => 
    some (if s.elsewhere then s
      else { s with gone := s.gone.filter (· ≠ n), made := n :: s.made })
  | .use n => if s.allows apart n then some s else none
  | .start _ => some { s with elsewhere := true, made := [] }

/-- A loop's head is joined with the end of its body until nothing changes. -/
def settle (apart : Name → Name → Bool) (body : XSeen → Option XSeen) :
    Nat → XSeen → Option XSeen
  | 0, _ => none
  | fuel + 1, s =>
    match body s with
    | none => none
    | some t => if s.covers apart t then some s else settle apart body fuel (s.join apart t)

/-- The reading of a body, if every use in it is allowed. -/
def XBody.read (apart : Name → Name → Bool) (fuel : Nat) : XBody → XSeen → Option XSeen
  | .skip, s => some s
  | .op o, s => o.read apart s
  | .seq a b, s => (a.read apart fuel s).bind (b.read apart fuel)
  | .arms a b, s =>
    match a.read apart fuel s, b.read apart fuel s with
    | some t, some u => some (t.join apart u)
    | _, _ => none
  | .loop a, s => settle apart (a.read apart fuel) fuel s

/-- What a reading says of the store. -/
structure Holds (ρ : Name → Obj) (s : XSeen) (σ : XStore) : Prop where
  made : ∀ n ∈ s.made, σ.gone (ρ n) = false ∧ σ.threat (ρ n) = false
  gone : ∀ o, σ.gone o = true → s.elsewhere = true ∨ ∃ n ∈ s.gone, ρ n = o
  quiet : s.elsewhere = false → ∀ o, σ.threat o = false

variable {apart : Name → Name → Bool} {ρ : Name → Obj}

theorem an_allowed_name_is_not_destroyed (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {s : XSeen} {σ : XStore} (h : Holds ρ s σ) {n : Name} (ha : s.allows apart n = true) :
    σ.gone (ρ n) = false ∧ σ.threat (ρ n) = false := by
  simp only [XSeen.allows, Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true',
    List.contains_iff_mem, List.all_eq_true] at ha
  rcases ha with hm | ⟨he, hall⟩
  · exact h.made n hm
  · refine ⟨?_, h.quiet he _⟩
    cases hg : σ.gone (ρ n) with
    | false => rfl
    | true =>
      rcases h.gone _ hg with hx | ⟨m, hm, heq⟩
      · rw [he] at hx; cases hx
      · exact absurd heq (hapart m n (hall m hm))

theorem a_covered_reading_holds (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {s t : XSeen} {σ : XStore} (hc : s.covers apart t = true) (h : Holds ρ t σ) :
    Holds ρ s σ := by
  simp only [XSeen.covers, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    List.all_eq_true, List.contains_iff_mem] at hc
  obtain ⟨⟨hgone, helse⟩, hmade⟩ := hc
  refine ⟨fun n hn => an_allowed_name_is_not_destroyed hapart h (hmade n hn), ?_, ?_⟩
  · intro o ho
    rcases h.gone o ho with hx | ⟨n, hn, heq⟩
    · rcases helse with hf | ht
      · rw [hx] at hf; cases hf
      · exact .inl ht
    · exact .inr ⟨n, hgone n hn, heq⟩
  · intro hs
    rcases helse with hf | ht
    · exact h.quiet hf
    · rw [hs] at ht; cases ht

theorem a_join_covers_both (s t : XSeen) :
    (s.join apart t).covers apart s = true ∧ (s.join apart t).covers apart t = true := by
  constructor <;>
    simp only [XSeen.covers, XSeen.join, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
      List.all_eq_true, List.contains_iff_mem, List.mem_append, List.mem_filter] <;>
    refine ⟨⟨fun n hn => by simp [hn], ?_⟩, fun n hn => by simp [hn.2]⟩
  · cases s.elsewhere <;> simp
  · cases t.elsewhere <;> simp

theorem a_joined_reading_holds_after_either_path
    (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n) {s t : XSeen} {σ : XStore}
    (h : Holds ρ s σ ∨ Holds ρ t σ) : Holds ρ (s.join apart t) σ := by
  rcases h with h | h
  · exact a_covered_reading_holds hapart (a_join_covers_both s t).1 h
  · exact a_covered_reading_holds hapart (a_join_covers_both s t).2 h

theorem a_reading_holds_as_time_passes {s : XSeen} {σ τ : XStore} (h : Holds ρ s σ)
    (he : Elapsed σ τ) : Holds ρ s τ := by
  obtain ⟨ht, hg⟩ := he
  refine ⟨fun n hn => ?_, fun o ho => ?_, fun hs o => by rw [ht]; exact h.quiet hs o⟩
  · obtain ⟨h1, h2⟩ := h.made n hn
    refine ⟨?_, by rw [ht]; exact h2⟩
    cases hx : τ.gone (ρ n) with
    | false => rfl
    | true => rcases hg _ hx with h3 | h3 <;> simp_all
  · rcases hg o ho with h1 | h1
    · exact h.gone o h1
    · cases hs : s.elsewhere with
      | true => exact .inl rfl
      | false => rw [h.quiet hs o] at h1; cases h1

theorem a_read_step_is_sound (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {o : XOp} {s t : XSeen} {σ : XStore} (hr : o.read apart s = some t) (h : Holds ρ s σ) :
    (∀ u ∈ o.late ρ σ, u = false) ∧ Holds ρ t (o.apply ρ σ) := by
  cases o with
  | destroy n =>
    simp only [XOp.read] at hr
    split at hr
    · rename_i ha
      cases hr
      refine ⟨by simp [XOp.late, (an_allowed_name_is_not_destroyed hapart h ha).1], ?_, ?_, ?_⟩
      · intro m hm
        rw [List.mem_filter] at hm
        have hne : ρ m ≠ ρ n := fun heq => hapart n m hm.2 heq.symm
        simpa [XOp.apply, hne] using h.made m hm.1
      · intro o ho
        by_cases heq : o = ρ n
        · exact .inr ⟨n, List.mem_cons_self, heq.symm⟩
        · simp only [XOp.apply, heq, ite_false] at ho
          rcases h.gone o ho with hx | ⟨m, hm, hmo⟩
          · exact .inl hx
          · exact .inr ⟨m, List.mem_cons_of_mem _ hm, hmo⟩
      · exact h.quiet
    · cases hr
  | init n =>
    simp only [XOp.read, Option.some.injEq] at hr
    refine ⟨by simp [XOp.late], ?_⟩
    have hgone : ∀ o, (XOp.apply ρ σ (.init n)).gone o = true → σ.gone o = true := by
      intro o ho
      by_cases heq : o = ρ n <;> simp_all [XOp.apply]
    cases hs : s.elsewhere with
    | true =>
      rw [hs] at hr
      cases hr
      refine ⟨fun m hm => ?_, fun o ho => h.gone o (hgone o ho), h.quiet⟩
      obtain ⟨h1, h2⟩ := h.made m hm
      refine ⟨?_, h2⟩
      cases hx : (XOp.apply ρ σ (.init n)).gone (ρ m) with
      | false => rfl
      | true => rw [hgone _ hx] at h1; cases h1
    | false =>
      simp only [hs, Bool.false_eq_true, ite_false] at hr
      subst hr
      refine ⟨fun m hm => ⟨?_, h.quiet hs _⟩, fun o ho => ?_, fun _ => h.quiet hs⟩
      rotate_left
      · have hne : o ≠ ρ n := fun heq => by simp [XOp.apply, heq] at ho
        rcases h.gone o (hgone o ho) with hx | ⟨m, hm, heq⟩
        · rw [hs] at hx; cases hx
        · refine .inr ⟨m, List.mem_filter.mpr ⟨hm, ?_⟩, heq⟩
          simpa using fun hmn : m = n => hne (by rw [← heq, hmn])
      rcases List.mem_cons.mp hm with rfl | hm
      · simp [XOp.apply]
      · cases hx : (XOp.apply ρ σ (.init n)).gone (ρ m) with
        | false => rfl
        | true => exact absurd (hgone _ hx) (by simp [(h.made m hm).1])
  | use n =>
    simp only [XOp.read] at hr
    split at hr
    · rename_i ha
      cases hr
      exact ⟨by simp [XOp.late, (an_allowed_name_is_not_destroyed hapart h ha).1], h⟩
    · cases hr
  | start n =>
    simp only [XOp.read, Option.some.injEq] at hr
    cases hr
    exact ⟨by simp [XOp.late], by simp, fun _ _ => .inl rfl, by simp⟩

theorem a_settled_loop_is_covered {body : XSeen → Option XSeen} :
    ∀ {fuel : Nat} {s t : XSeen}, settle apart body fuel s = some t →
      (∀ {σ : XStore}, (∀ m n, apart m n = true → ρ m ≠ ρ n) → Holds ρ s σ → Holds ρ t σ) ∧
        ∃ u, body t = some u ∧ t.covers apart u = true := by
  intro fuel
  induction fuel with
  | zero => intro s t h; cases h
  | succ fuel ih =>
    intro s t h
    simp only [settle] at h
    split at h
    · cases h
    · rename_i u hu
      split at h
      · rename_i hc
        cases h
        exact ⟨fun _ h => h, u, hu, hc⟩
      · obtain ⟨h1, h2⟩ := ih h
        exact ⟨fun hapart h =>
          h1 hapart (a_joined_reading_holds_after_either_path hapart (.inl h)), h2⟩

/-- A program the reader reads to its end uses no destroyed condvar, on any
path, over any number of iterations, whenever the other threads run. -/
theorem a_read_program_uses_no_destroyed_condvar
    (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n) {fuel : Nat} {b : XBody}
    {σ τ : XStore} {us : List Bool} (hrun : b.Runs ρ σ us τ) :
    ∀ {s t : XSeen}, b.read apart fuel s = some t → Holds ρ s σ →
      (∀ u ∈ us, u = false) ∧ Holds ρ t τ := by
  induction hrun with
  | skip =>
    intro s t hr h
    simp only [XBody.read, Option.some.injEq] at hr
    exact ⟨by simp, hr ▸ h⟩
  | op he =>
    intro s t hr h
    exact a_read_step_is_sound hapart hr (a_reading_holds_as_time_passes h he)
  | seq _ _ iha ihb =>
    intro s t hr h
    simp only [XBody.read, Option.bind_eq_some_iff] at hr
    obtain ⟨m, ha, hb⟩ := hr
    obtain ⟨h1, h2⟩ := iha ha h
    obtain ⟨h3, h4⟩ := ihb hb h2
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩
  | left _ ih =>
    intro s t hr h
    simp only [XBody.read] at hr
    split at hr
    · rename_i ha _
      cases hr
      obtain ⟨h1, h2⟩ := ih ha h
      exact ⟨h1, a_joined_reading_holds_after_either_path hapart (.inl h2)⟩
    · cases hr
  | right _ ih =>
    intro s t hr h
    simp only [XBody.read] at hr
    split at hr
    · rename_i hb
      cases hr
      obtain ⟨h1, h2⟩ := ih hb h
      exact ⟨h1, a_joined_reading_holds_after_either_path hapart (.inr h2)⟩
    · cases hr
  | stop =>
    intro s t hr h
    exact ⟨by simp, (a_settled_loop_is_covered hr).1 hapart h⟩
  | @again a _ _ _ _ _ _ _ iha ihb =>
    intro s t hr h
    have hr' : settle apart (a.read apart fuel) fuel s = some t := hr
    obtain ⟨hst, u, hu, hc⟩ := a_settled_loop_is_covered (ρ := ρ) hr'
    obtain ⟨h1, h2⟩ := iha hu (hst hapart h)
    have ht := a_covered_reading_holds hapart hc h2
    -- The settled head settles at once.
    have hsettled : XBody.read apart fuel (.loop a) t = some t := by
      cases fuel with
      | zero => cases hr'
      | succ fuel => simp only [XBody.read, settle, hu, hc, ite_true]
    obtain ⟨h3, h4⟩ := ihb hsettled ht
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩

/-- Nothing is destroyed yet, and two different names may be one object. -/
def fresh : XSeen := { gone := [], elsewhere := false, made := [] }

def admitsUses (b : XBody) : Bool := (b.read (fun _ _ => false) 8 fresh).isSome

/-- `for (…) { destroy(&b); }`: a body read once has no second destroy. -/
theorem reading_a_loop_once_admits_the_second_destroy :
    admitsUses (.op (.destroy 0)) = true ∧ admitsUses (.loop (.op (.destroy 0))) = false ∧
      XBody.Runs id (.loop (.op (.destroy 0))) ⟨fun _ => false, fun _ => false⟩ [false, true]
        (XOp.apply id (XOp.apply id ⟨fun _ => false, fun _ => false⟩ (.destroy 0)) (.destroy 0)) :=
  ⟨by decide, by decide,
    .again (.op ⟨rfl, fun _ h => .inl h⟩) (.again (.op ⟨rfl, fun _ h => .inl h⟩) .stop)⟩

/-- `destroy(&b); init(&a); destroy(&b);` -/
theorem an_init_of_another_name_makes_nothing :
    admitsUses (.seq (.op (.destroy 0)) (.seq (.op (.init 1)) (.op (.destroy 0)))) = false ∧
      admitsUses (.seq (.op (.destroy 0)) (.seq (.op (.init 0)) (.op (.destroy 0)))) = true := by
  decide

/-- Where the control's earlier destroy stands. -/
inductive Shape where
  | once
  | inOrder
  | arms
  | loop
  | twoFunctions
  | calledTwice
  | recursion
  | laterThread
  | earlierThread
  deriving DecidableEq, Repr

inductive Again where
  | destroy
  | wait
  | signal
  deriving DecidableEq, Repr

def Again.op : Again → XOp
  | .destroy => .destroy 0
  | .wait | .signal => .use 0

/-- The program of one control: the use `again`, with an `init` just before it
or not. A repeated body destroys after its use. A wait or signal beside a thread
that destroys is decided at that destroy (section `LastUse`), so only its own
path is read. -/
def Shape.program (again : Again) (init : Bool) : Shape → XBody :=
  let use : XBody := .seq (if init then .op (.init 0) else .skip) (.op again.op)
  let whole : XBody := if again = .destroy then use else .seq use (.op (.destroy 0))
  fun
  | .once => use
  | .inOrder | .twoFunctions | .laterThread => .seq (.op (.destroy 0)) use
  | .arms => .seq (.arms (.op (.destroy 0)) .skip) use
  | .loop | .recursion => .loop whole
  | .calledTwice => .seq whole whole
  | .earlierThread => if again = .destroy then .seq (.op (.start 0)) use else use

def existenceControl (shape : Shape) (again : Again) (init : Bool) : Verdict :=
  if admitsUses (shape.program again init) then .discharged else .unresolved

end Existence

/-! ## A condvar that was made (card CONDVAR-NEVER-INITIALISED)

A condvar no destroy came near need not exist either: a new object holds none
until an `init`. The reader follows the names that are **ready**, and the raw
objects other names may find in memory.

* A program that is read to its end uses only condvars an `init` made, on any
  path, over any number of iterations
  (`a_read_program_uses_only_initialised_condvars`).
* Taking a declared object as ready, as the reader did, admits a use of one that
  is not (`a_new_object_read_as_ready_admits_a_raw_use`).
* An `init` on one path, in a loop that may not run, or of another object makes
  nothing (`an_init_some_path_misses_makes_nothing`).

A static initialiser is an `init` where the object is made, a call is its body in
place, and an `init` whose failure is tested is one arm of two. Not modelled: the
reader that finds the objects and the names, its refusal of what unread code
makes, a second name for a raw object, and an object another thread meets before
its `init` (`condvar_census/initialised.rs`; trust boundary 28). -/

section Initialisation

/-- `new` binds a name to a new object, `load` to one found in memory, and
`publish` stores the address of one there. -/
inductive IOp where
  | new (n : Name)
  | init (n : Name)
  | use (n : Name)
  | copy (n m : Name)
  | publish (n : Name)
  | load (n : Name)
  deriving DecidableEq, Repr

inductive IBody where
  | skip
  | op (o : IOp)
  | seq (a b : IBody)
  | arms (a b : IBody)
  | loop (a : IBody)
  deriving DecidableEq, Repr

/-- What each name stands for, the objects that hold an initialised condvar, and
those whose address is in memory. -/
structure IStore where
  names : Name → Obj
  made : Obj → Bool
  shared : Obj → Bool

def IStore.bind (σ : IStore) (n : Name) (o : Obj) : IStore :=
  { σ with names := fun m => if m = n then o else σ.names m }

/-- One step, with whether each condvar it uses was made. -/
inductive IOp.Step : IOp → IStore → List Bool → IStore → Prop where
  | new {n o σ} : σ.shared o = false → (∀ m, m ≠ n → σ.names m ≠ o) →
      Step (.new n) σ [] { σ.bind n o with made := fun p => if p = o then false else σ.made p }
  | init {n σ} : Step (.init n) σ []
      { σ with made := fun p => if p = σ.names n then true else σ.made p }
  | use {n σ} : Step (.use n) σ [σ.made (σ.names n)] σ
  | copy {n m σ} : Step (.copy n m) σ [] (σ.bind n (σ.names m))
  | publish {n σ} : Step (.publish n) σ []
      { σ with shared := fun p => if p = σ.names n then true else σ.shared p }
  | load {n o σ} : σ.shared o = true → Step (.load n) σ [] (σ.bind n o)

inductive IBody.Runs : IBody → IStore → List Bool → IStore → Prop where
  | skip {s} : Runs .skip s [] s
  | op {o s us t} : o.Step s us t → Runs (.op o) s us t
  | seq {a b s t u us vs} : Runs a s us t → Runs b t vs u → Runs (.seq a b) s (us ++ vs) u
  | left {a b s t us} : Runs a s us t → Runs (.arms a b) s us t
  | right {a b s t us} : Runs b s us t → Runs (.arms a b) s us t
  | stop {a s} : Runs (.loop a) s [] s
  | again {a s t u us vs} :
      Runs a s us t → Runs (.loop a) t vs u → Runs (.loop a) s (us ++ vs) u

/-- `initialised::State`: the names of condvars that are made, the names of raw
objects memory leads to, and whether it leads to one with no such name. -/
structure ISeen where
  ready : List Name
  lost : List Name
  adrift : Bool
  deriving DecidableEq, Repr

/-- The name stands for something else from here on. -/
def ISeen.rename (s : ISeen) (n : Name) (ready : Bool) : ISeen :=
  { ready := (if ready then [n] else []) ++ s.ready.filter (· ≠ n)
    lost := s.lost.filter (· ≠ n)
    adrift := s.adrift || s.lost.contains n }

def ISeen.join (s t : ISeen) : ISeen :=
  { ready := s.ready.filter (t.ready.contains ·)
    lost := s.lost ++ t.lost
    adrift := s.adrift || t.adrift }

/-- Everything `t` says holds where `s` does. -/
def ISeen.covers (s t : ISeen) : Bool :=
  s.ready.all (t.ready.contains ·) && t.lost.all (s.lost.contains ·) && (!t.adrift || s.adrift)

def IOp.read (s : ISeen) : IOp → Option ISeen
  | .new n => some (s.rename n false)
  | .init n => some { s with ready := n :: s.ready, lost := s.lost.filter (· ≠ n) }
  | .use n => if s.ready.contains n then some s else none
  | .copy n m => some (s.rename n (s.ready.contains m))
  | .publish n => some (if s.ready.contains n then s else { s with lost := n :: s.lost })
  | .load n => some (s.rename n (s.lost.isEmpty && !s.adrift))

/-- A loop's head is joined with the end of its body until nothing changes. -/
def settleMade (body : ISeen → Option ISeen) : Nat → ISeen → Option ISeen
  | 0, _ => none
  | fuel + 1, s =>
    match body s with
    | none => none
    | some t => if s.covers t then some s else settleMade body fuel (s.join t)

/-- The reading of a body, if every use in it is of a ready name. -/
def IBody.read (fuel : Nat) : IBody → ISeen → Option ISeen
  | .skip, s => some s
  | .op o, s => o.read s
  | .seq a b, s => (a.read fuel s).bind (b.read fuel)
  | .arms a b, s =>
    match a.read fuel s, b.read fuel s with
    | some t, some u => some (t.join u)
    | _, _ => none
  | .loop a, s => settleMade (a.read fuel) fuel s

/-- What a reading says of the store. -/
structure Made (s : ISeen) (σ : IStore) : Prop where
  ready : ∀ n ∈ s.ready, σ.made (σ.names n) = true
  raw : ∀ o, σ.shared o = true → σ.made o = false →
    s.adrift = true ∨ ∃ n ∈ s.lost, σ.names n = o

theorem a_covered_reading_is_made {s t : ISeen} {σ : IStore} (hc : s.covers t = true)
    (h : Made t σ) : Made s σ := by
  simp only [ISeen.covers, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    List.all_eq_true, List.contains_iff_mem] at hc
  obtain ⟨⟨hready, hlost⟩, hadrift⟩ := hc
  refine ⟨fun n hn => h.ready n (hready n hn), fun o ho hm => ?_⟩
  rcases h.raw o ho hm with hx | ⟨n, hn, heq⟩
  · rcases hadrift with hf | ht
    · rw [hx] at hf; cases hf
    · exact .inl ht
  · exact .inr ⟨n, hlost n hn, heq⟩

theorem a_join_covers_both_readings (s t : ISeen) :
    (s.join t).covers s = true ∧ (s.join t).covers t = true := by
  constructor <;>
    simp only [ISeen.covers, ISeen.join, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
      List.all_eq_true, List.contains_iff_mem, List.mem_append, List.mem_filter]
  · exact ⟨⟨fun n hn => hn.1, fun n hn => .inl hn⟩, by cases s.adrift <;> simp⟩
  · exact ⟨⟨fun n hn => hn.2, fun n hn => .inr hn⟩, by cases t.adrift <;> simp⟩

theorem a_joined_reading_is_made_after_either_path {s t : ISeen} {σ : IStore}
    (h : Made s σ ∨ Made t σ) : Made (s.join t) σ := by
  rcases h with h | h
  · exact a_covered_reading_is_made (a_join_covers_both_readings s t).1 h
  · exact a_covered_reading_is_made (a_join_covers_both_readings s t).2 h

/-- A name that is bound again is ready only if its new object is. -/
theorem a_renamed_reading_is_made {s : ISeen} {σ : IStore} (h : Made s σ) (n : Name) (o : Obj)
    (ready : Bool) (hr : ready = true → σ.made o = true) :
    Made (s.rename n ready) (σ.bind n o) := by
  refine ⟨fun m hm => ?_, fun p hp hm => ?_⟩
  · simp only [ISeen.rename, List.mem_append, List.mem_filter, decide_eq_true_eq] at hm
    rcases hm with hm | ⟨hm, hne⟩
    · cases ready with
      | false => simp at hm
      | true =>
        simp only [ite_true, List.mem_singleton] at hm
        subst hm
        simpa [IStore.bind] using hr rfl
    · simpa [IStore.bind, hne] using h.ready m hm
  · rcases h.raw p hp hm with hx | ⟨m, hl, heq⟩
    · exact .inl (by simp [ISeen.rename, hx])
    · by_cases hmn : m = n
      · subst hmn
        exact .inl (by simp [ISeen.rename, hl])
      · refine .inr ⟨m, ?_, by simpa [IStore.bind, hmn] using heq⟩
        simp [ISeen.rename, hl, hmn]

theorem a_read_step_is_made {o : IOp} {s t : ISeen} {σ τ : IStore} {us : List Bool}
    (hs : o.Step σ us τ) (hr : o.read s = some t) (h : Made s σ) :
    (∀ u ∈ us, u = true) ∧ Made t τ := by
  cases hs with
  | @new n o _ hshared hfresh =>
    simp only [IOp.read, Option.some.injEq] at hr
    subst hr
    have hb := a_renamed_reading_is_made h n o false (by simp)
    refine ⟨by simp, fun m hm => ?_, fun p hp hm => ?_⟩
    · have hne : m ≠ n := by
        simp only [ISeen.rename, Bool.false_eq_true, ite_false, List.nil_append, List.mem_filter,
          decide_eq_true_eq] at hm
        exact hm.2
      have h1 := hb.ready m hm
      simp only [IStore.bind, hne, ite_false] at h1 ⊢
      simpa [hfresh m hne] using h1
    · have hne : p ≠ o := fun heq => by
        subst heq
        simp only [IStore.bind] at hp
        rw [hshared] at hp
        cases hp
      exact hb.raw p hp (by simpa [IStore.bind, hne] using hm)
  | @init n =>
    simp only [IOp.read, Option.some.injEq] at hr
    subst hr
    refine ⟨by simp, fun m hm => ?_, fun p hp hm => ?_⟩
    · rcases List.mem_cons.mp hm with rfl | hm
      · simp
      · simp [h.ready m hm]
    · have hne : p ≠ σ.names n := fun heq => by simp [heq] at hm
      simp only [hne, ite_false] at hm
      rcases h.raw p hp hm with hx | ⟨m, hl, heq⟩
      · exact .inl hx
      · refine .inr ⟨m, ?_, heq⟩
        have hmn : m ≠ n := fun hmn => hne (by rw [← heq, hmn])
        simp [hl, hmn]
  | @use n =>
    simp only [IOp.read] at hr
    split at hr
    · rename_i hc
      cases hr
      exact ⟨by simp [h.ready n (List.contains_iff_mem.mp hc)], h⟩
    · cases hr
  | @copy n m =>
    simp only [IOp.read, Option.some.injEq] at hr
    subst hr
    exact ⟨by simp, a_renamed_reading_is_made h n _ _
      fun hc => h.ready m (List.contains_iff_mem.mp hc)⟩
  | @publish n =>
    simp only [IOp.read, Option.some.injEq] at hr
    subst hr
    refine ⟨by simp, ?_⟩
    split
    · rename_i hc
      refine ⟨h.ready, fun p hp hm => ?_⟩
      by_cases heq : p = σ.names n
      · subst heq
        have h1 := h.ready n (List.contains_iff_mem.mp hc)
        simp only at hm
        rw [h1] at hm
        cases hm
      · exact h.raw p (by simpa [heq] using hp) hm
    · refine ⟨h.ready, fun p hp hm => ?_⟩
      by_cases heq : p = σ.names n
      · exact .inr ⟨n, List.mem_cons_self, heq.symm⟩
      · rcases h.raw p (by simpa [heq] using hp) hm with hx | ⟨m, hl, hmp⟩
        · exact .inl hx
        · exact .inr ⟨m, List.mem_cons_of_mem _ hl, hmp⟩
  | @load n o _ hshared =>
    simp only [IOp.read, Option.some.injEq] at hr
    subst hr
    refine ⟨by simp, a_renamed_reading_is_made h n o _ fun hc => ?_⟩
    simp only [Bool.and_eq_true, List.isEmpty_iff, Bool.not_eq_true'] at hc
    cases hm : σ.made o with
    | true => rfl
    | false =>
      rcases h.raw o hshared hm with hx | ⟨m, hl, _⟩
      · rw [hc.2] at hx; cases hx
      · rw [hc.1] at hl; cases hl

theorem a_settled_loop_covers_its_body {body : ISeen → Option ISeen} :
    ∀ {fuel : Nat} {s t : ISeen}, settleMade body fuel s = some t →
      (∀ {σ : IStore}, Made s σ → Made t σ) ∧ ∃ u, body t = some u ∧ t.covers u = true := by
  intro fuel
  induction fuel with
  | zero => intro s t h; cases h
  | succ fuel ih =>
    intro s t h
    simp only [settleMade] at h
    split at h
    · cases h
    · rename_i u hu
      split at h
      · rename_i hc
        cases h
        exact ⟨fun h => h, u, hu, hc⟩
      · obtain ⟨h1, h2⟩ := ih h
        exact ⟨fun h => h1 (a_joined_reading_is_made_after_either_path (.inl h)), h2⟩

/-- A program the reader reads to its end uses only condvars that were made, on
any path, over any number of iterations. -/
theorem a_read_program_uses_only_initialised_condvars {fuel : Nat} {b : IBody} {σ τ : IStore}
    {us : List Bool} (hrun : b.Runs σ us τ) :
    ∀ {s t : ISeen}, b.read fuel s = some t → Made s σ → (∀ u ∈ us, u = true) ∧ Made t τ := by
  induction hrun with
  | skip =>
    intro s t hr h
    simp only [IBody.read, Option.some.injEq] at hr
    exact ⟨by simp, hr ▸ h⟩
  | op hs =>
    intro s t hr h
    exact a_read_step_is_made hs hr h
  | seq _ _ iha ihb =>
    intro s t hr h
    simp only [IBody.read, Option.bind_eq_some_iff] at hr
    obtain ⟨m, ha, hb⟩ := hr
    obtain ⟨h1, h2⟩ := iha ha h
    obtain ⟨h3, h4⟩ := ihb hb h2
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩
  | left _ ih =>
    intro s t hr h
    simp only [IBody.read] at hr
    split at hr
    · rename_i ha _
      cases hr
      obtain ⟨h1, h2⟩ := ih ha h
      exact ⟨h1, a_joined_reading_is_made_after_either_path (.inl h2)⟩
    · cases hr
  | right _ ih =>
    intro s t hr h
    simp only [IBody.read] at hr
    split at hr
    · rename_i hb
      cases hr
      obtain ⟨h1, h2⟩ := ih hb h
      exact ⟨h1, a_joined_reading_is_made_after_either_path (.inr h2)⟩
    · cases hr
  | stop =>
    intro s t hr h
    exact ⟨by simp, (a_settled_loop_covers_its_body hr).1 h⟩
  | @again a _ _ _ _ _ _ _ iha ihb =>
    intro s t hr h
    have hr' : settleMade (a.read fuel) fuel s = some t := hr
    obtain ⟨hst, u, hu, hc⟩ := a_settled_loop_covers_its_body hr'
    obtain ⟨h1, h2⟩ := iha hu (hst h)
    have ht := a_covered_reading_is_made hc h2
    have hsettled : IBody.read fuel (.loop a) t = some t := by
      cases fuel with
      | zero => cases hr'
      | succ fuel => simp only [IBody.read, settleMade, hu, hc, ite_true]
    obtain ⟨h3, h4⟩ := ihb hsettled ht
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩

/-- Nothing is made, and nothing is in memory. -/
def unmade : ISeen := { ready := [], lost := [], adrift := false }

def usesMade (b : IBody) : Bool := (b.read 8 unmade).isSome

/-- `struct box b; destroy(&b);`: the reading that starts with `b` ready admits
it, and the run uses a condvar nothing made. -/
theorem a_new_object_read_as_ready_admits_a_raw_use :
    usesMade (.seq (.op (.new 0)) (.op (.use 0))) = false ∧
      ((IBody.op (.use 0)).read 8 { unmade with ready := [0] }).isSome = true ∧
      ∃ τ, IBody.Runs (.seq (.op (.new 0)) (.op (.use 0)))
        ⟨fun n => n + 1, fun _ => false, fun _ => false⟩ [false] τ :=
  ⟨by decide, by decide, _, .seq (us := []) (.op (.new (o := 0) rfl (by simp))) (.op .use)⟩

theorem an_init_some_path_misses_makes_nothing :
    usesMade (.seq (.op (.new 0)) (.seq (.arms (.op (.init 0)) .skip) (.op (.use 0)))) = false ∧
      usesMade (.seq (.op (.new 0)) (.seq (.loop (.op (.init 0))) (.op (.use 0)))) = false ∧
      usesMade (.seq (.op (.new 0)) (.seq (.op (.new 1))
        (.seq (.op (.init 1)) (.op (.use 0))))) = false ∧
      usesMade (.seq (.op (.new 0)) (.seq (.op (.init 0)) (.op (.use 0)))) = true := by
  decide

/-- Where the control's object comes from. -/
inductive Origin where
  | declared
  | initialiser
  | allocated
  | foundMade
  | foundRaw
  deriving DecidableEq, Repr

/-- Where its `init` stands. -/
inductive Placed where
  | absent
  | before
  | oneArm
  | bothArms
  | mayNotRun
  | failureReturns
  | failureGoesOn
  | inHelper
  | otherObject
  | after
  deriving DecidableEq, Repr

def Origin.program : Origin → IBody
  | .declared | .allocated => .op (.new 0)
  | .initialiser => .seq (.op (.new 0)) (.op (.init 0))
  | .foundMade =>
    .seq (.op (.new 1)) (.seq (.op (.init 1)) (.seq (.op (.publish 1)) (.op (.load 0))))
  | .foundRaw => .seq (.op (.new 1)) (.seq (.op (.publish 1)) (.op (.load 0)))

def Placed.program : Placed → IBody
  | .absent => .op (.use 0)
  | .before | .failureReturns | .inHelper => .seq (.op (.init 0)) (.op (.use 0))
  | .oneArm | .failureGoesOn => .seq (.arms (.op (.init 0)) .skip) (.op (.use 0))
  | .bothArms => .seq (.arms (.op (.init 0)) (.op (.init 0))) (.op (.use 0))
  | .mayNotRun => .seq (.loop (.op (.init 0))) (.op (.use 0))
  | .otherObject => .seq (.op (.new 2)) (.seq (.op (.init 2)) (.op (.use 0)))
  | .after => .seq (.op (.use 0)) (.op (.init 0))

/-- One control: a destroy, a wait and a signal are the same use here. The reader
is stricter in one: a failed second `init` of a named condvar withdraws it. -/
def initialisationControl (origin : Origin) (placed : Placed) : Verdict :=
  if usesMade (.seq origin.program placed.program) then .discharged else .unresolved

end Initialisation

/-! ## Repeated initialisation (card CONDVAR-REPEATED-INIT)

POSIX leaves initialising an already-initialised condition variable undefined.
The reader follows every path, loop and call with the condvars that may already
be initialised (`live`), those another thread may initialise concurrently
(`elsewhere`), and the names known clean (`clean`: freshly declared without a
static initialiser, freshly allocated, destroyed since the last `init`, or whose
tested `init` failed).

* A program that is read to its end never initialises an already-initialised
  condvar, on any path, over any number of iterations, whenever other threads
  run (`a_read_program_never_reinitialises_a_condvar`).
* Two `init`s in a row on the same condvar are refused, while re-init after a
  `destroy` or after a failed `init` (`tryInit`) stays admitted
  (`two_inits_in_a_row_are_refused`).
* Reading a loop body once admits the second iteration's `init`; the fixed-point
  reading refuses it (`reading_a_loop_once_admits_the_second_init`).
* A `destroy` of another name does not clean the condvar
  (`a_destroy_of_another_name_cleans_nothing`).

A static initialiser (`PTHREAD_COND_INITIALIZER`) is modelled as an `init` at
declaration, a call as its body in place, and a tested `init` that fails as
`tryInit` (which checks the condvar is not already initialised and leaves it
uninitialised). -/

section Reinitialisation

inductive ROp where
  | init (n : Name)
  | tryInit (n : Name)
  | destroy (n : Name)
  | start (n : Name)
  deriving DecidableEq, Repr

inductive RBody where
  | skip
  | op (o : ROp)
  | seq (a b : RBody)
  | arms (a b : RBody)
  | loop (a : RBody)
  deriving DecidableEq, Repr

/-- Whether each object is currently initialised (`live`), and whether another
thread may initialise it at any time (`threat`). -/
structure RStore where
  live : Obj → Bool
  threat : Obj → Bool

/-- Other threads may only initialise objects under `threat`. -/
def RElapsed (σ τ : RStore) : Prop :=
  τ.threat = σ.threat ∧ ∀ o, τ.live o = true → σ.live o = true ∨ σ.threat o = true

def ROp.apply (ρ : Name → Obj) (σ : RStore) : ROp → RStore
  | .init n => { σ with live := fun o => if o = ρ n then true else σ.live o }
  | .tryInit _ => σ
  | .destroy n => { σ with live := fun o => if o = ρ n then false else σ.live o }
  | .start n => { σ with threat := fun o => if o = ρ n then true else σ.threat o }

/-- Whether each `init` attempt in the step saw an already-initialised condvar
(`true` = repeated init, `false` = clean). -/
def ROp.repeated (ρ : Name → Obj) (σ : RStore) : ROp → List Bool
  | .init n | .tryInit n => [σ.live (ρ n)]
  | .destroy _ | .start _ => []

inductive RBody.Runs (ρ : Name → Obj) : RBody → RStore → List Bool → RStore → Prop where
  | skip {s} : Runs ρ .skip s [] s
  | op {o s t} : RElapsed s t → Runs ρ (.op o) s (o.repeated ρ t) (o.apply ρ t)
  | seq {a b s t u us vs} :
      Runs ρ a s us t → Runs ρ b t vs u → Runs ρ (.seq a b) s (us ++ vs) u
  | left {a b s t us} : Runs ρ a s us t → Runs ρ (.arms a b) s us t
  | right {a b s t us} : Runs ρ b s us t → Runs ρ (.arms a b) s us t
  | stop {a s} : Runs ρ (.loop a) s [] s
  | again {a s t u us vs} :
      Runs ρ a s us t → Runs ρ (.loop a) t vs u → Runs ρ (.loop a) s (us ++ vs) u

/-- `reinitialised::State`: names that may be initialised, whether another
thread may initialise any condvar, and names known clean. -/
structure RSeen where
  live : List Name
  elsewhere : Bool
  clean : List Name
  deriving DecidableEq, Repr

/-- Whether `s` allows an `init` of `n`. -/
def RSeen.allows (apart : Name → Name → Bool) (s : RSeen) (n : Name) : Bool :=
  s.clean.contains n || (!s.elsewhere && s.live.all (apart · n))

def RSeen.join (apart : Name → Name → Bool) (s t : RSeen) : RSeen :=
  { live := s.live ++ t.live
    elsewhere := s.elsewhere || t.elsewhere
    clean := (s.clean ++ t.clean).filter fun n => s.allows apart n && t.allows apart n }

/-- Everything `t` says holds where `s` does. -/
def RSeen.covers (apart : Name → Name → Bool) (s t : RSeen) : Bool :=
  t.live.all (s.live.contains ·) && (!t.elsewhere || s.elsewhere) &&
    s.clean.all (t.allows apart ·)

def ROp.read (apart : Name → Name → Bool) (s : RSeen) : ROp → Option RSeen
  | .init n =>
    if s.allows apart n then
      some { s with live := n :: s.live, clean := s.clean.filter (apart n ·) }
    else none
  | .tryInit n => if s.allows apart n then some s else none
  | .destroy n =>
    some (if s.elsewhere then s
      else { s with live := s.live.filter (· ≠ n), clean := n :: s.clean })
  | .start _ => some { s with elsewhere := true, clean := [] }

/-- A loop's head is joined with the end of its body until nothing changes. -/
def settleReinit (apart : Name → Name → Bool) (body : RSeen → Option RSeen) :
    Nat → RSeen → Option RSeen
  | 0, _ => none
  | fuel + 1, s =>
    match body s with
    | none => none
    | some t => if s.covers apart t then some s else settleReinit apart body fuel (s.join apart t)

/-- The reading of a body, if every `init` in it is allowed. -/
def RBody.read (apart : Name → Name → Bool) (fuel : Nat) : RBody → RSeen → Option RSeen
  | .skip, s => some s
  | .op o, s => o.read apart s
  | .seq a b, s => (a.read apart fuel s).bind (b.read apart fuel)
  | .arms a b, s =>
    match a.read apart fuel s, b.read apart fuel s with
    | some t, some u => some (t.join apart u)
    | _, _ => none
  | .loop a, s => settleReinit apart (a.read apart fuel) fuel s

/-- What a reading says of the store. -/
structure RHolds (ρ : Name → Obj) (s : RSeen) (σ : RStore) : Prop where
  clean : ∀ n ∈ s.clean, σ.live (ρ n) = false ∧ σ.threat (ρ n) = false
  live : ∀ o, σ.live o = true → s.elsewhere = true ∨ ∃ n ∈ s.live, ρ n = o
  quiet : s.elsewhere = false → ∀ o, σ.threat o = false

variable {apart : Name → Name → Bool} {ρ : Name → Obj}

theorem an_allowed_init_is_not_initialised (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {s : RSeen} {σ : RStore} (h : RHolds ρ s σ) {n : Name} (ha : s.allows apart n = true) :
    σ.live (ρ n) = false ∧ σ.threat (ρ n) = false := by
  simp only [RSeen.allows, Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true',
    List.contains_iff_mem, List.all_eq_true] at ha
  rcases ha with hc | ⟨he, hall⟩
  · exact h.clean n hc
  · refine ⟨?_, h.quiet he _⟩
    cases hl : σ.live (ρ n) with
    | false => rfl
    | true =>
      rcases h.live _ hl with hx | ⟨m, hm, heq⟩
      · rw [he] at hx; cases hx
      · exact absurd heq (hapart m n (hall m hm))

theorem a_covered_reinit_reading_holds (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {s t : RSeen} {σ : RStore} (hc : s.covers apart t = true) (h : RHolds ρ t σ) :
    RHolds ρ s σ := by
  simp only [RSeen.covers, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    List.all_eq_true, List.contains_iff_mem] at hc
  obtain ⟨⟨hlive, helse⟩, hclean⟩ := hc
  refine ⟨fun n hn => an_allowed_init_is_not_initialised hapart h (hclean n hn), ?_, ?_⟩
  · intro o ho
    rcases h.live o ho with hx | ⟨n, hn, heq⟩
    · rcases helse with hf | ht
      · rw [hx] at hf; cases hf
      · exact .inl ht
    · exact .inr ⟨n, hlive n hn, heq⟩
  · intro hs
    rcases helse with hf | ht
    · exact h.quiet hf
    · rw [hs] at ht; cases ht

theorem a_reinit_join_covers_both (s t : RSeen) :
    (s.join apart t).covers apart s = true ∧ (s.join apart t).covers apart t = true := by
  constructor <;>
    simp only [RSeen.covers, RSeen.join, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
      List.all_eq_true, List.contains_iff_mem, List.mem_append, List.mem_filter] <;>
    refine ⟨⟨fun n hn => by simp [hn], ?_⟩, fun n hn => by simp [hn.2]⟩
  · cases s.elsewhere <;> simp
  · cases t.elsewhere <;> simp

theorem a_joined_reinit_reading_holds_after_either_path
    (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n) {s t : RSeen} {σ : RStore}
    (h : RHolds ρ s σ ∨ RHolds ρ t σ) : RHolds ρ (s.join apart t) σ := by
  rcases h with h | h
  · exact a_covered_reinit_reading_holds hapart (a_reinit_join_covers_both s t).1 h
  · exact a_covered_reinit_reading_holds hapart (a_reinit_join_covers_both s t).2 h

theorem a_reinit_reading_holds_as_time_passes {s : RSeen} {σ τ : RStore} (h : RHolds ρ s σ)
    (he : RElapsed σ τ) : RHolds ρ s τ := by
  obtain ⟨ht, hl⟩ := he
  refine ⟨fun n hn => ?_, fun o ho => ?_, fun hs o => by rw [ht]; exact h.quiet hs o⟩
  · obtain ⟨h1, h2⟩ := h.clean n hn
    refine ⟨?_, by rw [ht]; exact h2⟩
    cases hx : τ.live (ρ n) with
    | false => rfl
    | true => rcases hl _ hx with h3 | h3 <;> simp_all
  · rcases hl o ho with h1 | h1
    · exact h.live o h1
    · cases hs : s.elsewhere with
      | true => exact .inl rfl
      | false => rw [h.quiet hs o] at h1; cases h1

theorem a_reinit_read_step_is_sound (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n)
    {o : ROp} {s t : RSeen} {σ : RStore} (hr : o.read apart s = some t) (h : RHolds ρ s σ) :
    (∀ u ∈ o.repeated ρ σ, u = false) ∧ RHolds ρ t (o.apply ρ σ) := by
  cases o with
  | init n =>
    simp only [ROp.read] at hr
    split at hr
    · rename_i ha
      cases hr
      refine ⟨by simp [ROp.repeated, (an_allowed_init_is_not_initialised hapart h ha).1],
        ?_, ?_, ?_⟩
      · intro m hm
        rw [List.mem_filter] at hm
        have hne : ρ m ≠ ρ n := fun heq => hapart n m hm.2 heq.symm
        simpa [ROp.apply, hne] using h.clean m hm.1
      · intro o ho
        by_cases heq : o = ρ n
        · exact .inr ⟨n, List.mem_cons_self, heq.symm⟩
        · simp only [ROp.apply, heq, ite_false] at ho
          rcases h.live o ho with hx | ⟨m, hm, hmo⟩
          · exact .inl hx
          · exact .inr ⟨m, List.mem_cons_of_mem _ hm, hmo⟩
      · exact h.quiet
    · cases hr
  | tryInit n =>
    simp only [ROp.read] at hr
    split at hr
    · rename_i ha
      cases hr
      exact ⟨by simp [ROp.repeated, (an_allowed_init_is_not_initialised hapart h ha).1], h⟩
    · cases hr
  | destroy n =>
    simp only [ROp.read, Option.some.injEq] at hr
    refine ⟨by simp [ROp.repeated], ?_⟩
    have hlive : ∀ o, (ROp.apply ρ σ (.destroy n)).live o = true → σ.live o = true := by
      intro o ho
      by_cases heq : o = ρ n <;> simp_all [ROp.apply]
    cases hs : s.elsewhere with
    | true =>
      rw [hs] at hr
      cases hr
      refine ⟨fun m hm => ?_, fun o ho => h.live o (hlive o ho), h.quiet⟩
      obtain ⟨h1, h2⟩ := h.clean m hm
      refine ⟨?_, h2⟩
      cases hx : (ROp.apply ρ σ (.destroy n)).live (ρ m) with
      | false => rfl
      | true => rw [hlive _ hx] at h1; cases h1
    | false =>
      simp only [hs, Bool.false_eq_true, ite_false] at hr
      subst hr
      refine ⟨fun m hm => ⟨?_, h.quiet hs _⟩, fun o ho => ?_, fun _ => h.quiet hs⟩
      rotate_left
      · have hne : o ≠ ρ n := fun heq => by simp [ROp.apply, heq] at ho
        rcases h.live o (hlive o ho) with hx | ⟨m, hm, heq⟩
        · rw [hs] at hx; cases hx
        · refine .inr ⟨m, List.mem_filter.mpr ⟨hm, ?_⟩, heq⟩
          simpa using fun hmn : m = n => hne (by rw [← heq, hmn])
      rcases List.mem_cons.mp hm with rfl | hm
      · simp [ROp.apply]
      · cases hx : (ROp.apply ρ σ (.destroy n)).live (ρ m) with
        | false => rfl
        | true => exact absurd (hlive _ hx) (by simp [(h.clean m hm).1])
  | start n =>
    simp only [ROp.read, Option.some.injEq] at hr
    cases hr
    exact ⟨by simp [ROp.repeated], by simp, fun _ _ => .inl rfl, by simp⟩

theorem a_settled_reinit_loop_is_covered {body : RSeen → Option RSeen} :
    ∀ {fuel : Nat} {s t : RSeen}, settleReinit apart body fuel s = some t →
      (∀ {σ : RStore}, (∀ m n, apart m n = true → ρ m ≠ ρ n) → RHolds ρ s σ → RHolds ρ t σ) ∧
        ∃ u, body t = some u ∧ t.covers apart u = true := by
  intro fuel
  induction fuel with
  | zero => intro s t h; cases h
  | succ fuel ih =>
    intro s t h
    simp only [settleReinit] at h
    split at h
    · cases h
    · rename_i u hu
      split at h
      · rename_i hc
        cases h
        exact ⟨fun _ h => h, u, hu, hc⟩
      · obtain ⟨h1, h2⟩ := ih h
        exact ⟨fun hapart h =>
          h1 hapart (a_joined_reinit_reading_holds_after_either_path hapart (.inl h)), h2⟩

/-- A program the reader reads to its end never initialises an already-initialised
condvar, on any path, over any number of iterations, whenever other threads run. -/
theorem a_read_program_never_reinitialises_a_condvar
    (hapart : ∀ m n, apart m n = true → ρ m ≠ ρ n) {fuel : Nat} {b : RBody}
    {σ τ : RStore} {us : List Bool} (hrun : b.Runs ρ σ us τ) :
    ∀ {s t : RSeen}, b.read apart fuel s = some t → RHolds ρ s σ →
      (∀ u ∈ us, u = false) ∧ RHolds ρ t τ := by
  induction hrun with
  | skip =>
    intro s t hr h
    simp only [RBody.read, Option.some.injEq] at hr
    exact ⟨by simp, hr ▸ h⟩
  | op he =>
    intro s t hr h
    exact a_reinit_read_step_is_sound hapart hr (a_reinit_reading_holds_as_time_passes h he)
  | seq _ _ iha ihb =>
    intro s t hr h
    simp only [RBody.read, Option.bind_eq_some_iff] at hr
    obtain ⟨m, ha, hb⟩ := hr
    obtain ⟨h1, h2⟩ := iha ha h
    obtain ⟨h3, h4⟩ := ihb hb h2
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩
  | left _ ih =>
    intro s t hr h
    simp only [RBody.read] at hr
    split at hr
    · rename_i ha _
      cases hr
      obtain ⟨h1, h2⟩ := ih ha h
      exact ⟨h1, a_joined_reinit_reading_holds_after_either_path hapart (.inl h2)⟩
    · cases hr
  | right _ ih =>
    intro s t hr h
    simp only [RBody.read] at hr
    split at hr
    · rename_i hb
      cases hr
      obtain ⟨h1, h2⟩ := ih hb h
      exact ⟨h1, a_joined_reinit_reading_holds_after_either_path hapart (.inr h2)⟩
    · cases hr
  | stop =>
    intro s t hr h
    exact ⟨by simp, (a_settled_reinit_loop_is_covered hr).1 hapart h⟩
  | @again a _ _ _ _ _ _ _ iha ihb =>
    intro s t hr h
    have hr' : settleReinit apart (a.read apart fuel) fuel s = some t := hr
    obtain ⟨hst, u, hu, hc⟩ := a_settled_reinit_loop_is_covered (ρ := ρ) hr'
    obtain ⟨h1, h2⟩ := iha hu (hst hapart h)
    have ht := a_covered_reinit_reading_holds hapart hc h2
    have hsettled : RBody.read apart fuel (.loop a) t = some t := by
      cases fuel with
      | zero => cases hr'
      | succ fuel => simp only [RBody.read, settleReinit, hu, hc, ite_true]
    obtain ⟨h3, h4⟩ := ihb hsettled ht
    exact ⟨fun u hu => (List.mem_append.mp hu).elim (h1 u) (h3 u), h4⟩

/-- Nothing is initialised yet, and two different names may be one object. -/
def cleanInit : RSeen := { live := [], elsewhere := false, clean := [] }

def admitsInits (b : RBody) : Bool := (b.read (fun _ _ => false) 8 cleanInit).isSome

/-- Two `init`s in a row on the same condvar are refused, while re-init after a
`destroy` or after a failed `init` (`tryInit`) stays admitted. -/
theorem two_inits_in_a_row_are_refused :
    admitsInits (.seq (.op (.init 0)) (.op (.init 0))) = false ∧
      admitsInits (.seq (.op (.init 0)) (.seq (.op (.destroy 0)) (.op (.init 0)))) = true ∧
      admitsInits (.seq (.op (.tryInit 0)) (.op (.init 0))) = true ∧
      RBody.Runs id (.seq (.op (.init 0)) (.op (.init 0)))
        ⟨fun _ => false, fun _ => false⟩ [false, true]
        (ROp.apply id (ROp.apply id ⟨fun _ => false, fun _ => false⟩ (.init 0)) (.init 0)) :=
  ⟨by decide, by decide, by decide,
    .seq (.op ⟨rfl, fun _ h => .inl h⟩) (.op ⟨rfl, fun _ h => .inl h⟩)⟩

/-- `for (…) { init(&b); }`: a body read once has no second `init`, whereas the
loop run hits a repeated `init` on its second iteration. -/
theorem reading_a_loop_once_admits_the_second_init :
    admitsInits (.op (.init 0)) = true ∧ admitsInits (.loop (.op (.init 0))) = false ∧
      RBody.Runs id (.loop (.op (.init 0))) ⟨fun _ => false, fun _ => false⟩ [false, true]
        (ROp.apply id (ROp.apply id ⟨fun _ => false, fun _ => false⟩ (.init 0)) (.init 0)) :=
  ⟨by decide, by decide,
    .again (.op ⟨rfl, fun _ h => .inl h⟩) (.again (.op ⟨rfl, fun _ h => .inl h⟩) .stop)⟩

/-- `init(&b); destroy(&a); init(&b);` -/
theorem a_destroy_of_another_name_cleans_nothing :
    admitsInits (.seq (.op (.init 0)) (.seq (.op (.destroy 1)) (.op (.init 0)))) = false ∧
      admitsInits (.seq (.op (.init 0)) (.seq (.op (.destroy 0)) (.op (.init 0)))) = true := by
  decide

end Reinitialisation

/-! ## Unkeyed objects and wrapper caller keying (card CONDVAR-UNKEYED-OBJECTS)

A wait whose condvar or mutex has no field key cannot be silently dropped from
`Pairing`: an unkeyed condvar may name any condvar with a second mutex, and a
keyed condvar with an unkeyed mutex may pair that condvar with a second mutex.
A signal or wait through a wrapper's parameter is counted under the keys every
caller passes when the caller set is complete (nonempty, no non-call reference
or address-taken use); anything else fails closed. -/

section UnkeyedObjects

abbrev CondKey := Nat
abbrev MutexKey := Nat

/-- One wait observation: either a keyed `(condvar, mutex)` pair, a keyed
condvar with an unkeyed mutex, or an unkeyed condvar. -/
inductive WaitObs where
  | keyed (c : CondKey) (m : MutexKey)
  | unkeyedMutex (c : CondKey)
  | unkeyedCondvar
  deriving DecidableEq, Repr

/-- Whether a wait observation allows a concrete `(c, m)` execution. -/
def WaitObs.allows (obs : WaitObs) (c : CondKey) (m : MutexKey) : Prop :=
  match obs with
  | .keyed c' m' => c = c' ∧ m = m'
  | .unkeyedMutex c' => c = c'
  | .unkeyedCondvar => True

/-- Fail-closed pairing state over a list of wait observations. -/
structure PairingState where
  pairs : List (CondKey × MutexKey)
  unkeyedMutexFor : List CondKey
  unkeyedCondvar : Bool
  deriving DecidableEq, Repr

def PairingState.empty : PairingState :=
  { pairs := [], unkeyedMutexFor := [], unkeyedCondvar := false }

def PairingState.record (st : PairingState) : WaitObs → PairingState
  | .keyed c m => { st with pairs := (c, m) :: st.pairs }
  | .unkeyedMutex c => { st with unkeyedMutexFor := c :: st.unkeyedMutexFor }
  | .unkeyedCondvar => { st with unkeyedCondvar := true }

def buildPairing (ws : List WaitObs) : PairingState :=
  ws.foldl PairingState.record PairingState.empty

/-- Whether `c`'s pairing is withheld by an unkeyed wait. -/
def PairingState.isUnresolved (st : PairingState) (c : CondKey) : Bool :=
  st.unkeyedCondvar || st.unkeyedMutexFor.any (· == c)

/-- `c` is admitted as paired with `m` only when pairing is not withheld, at
least one wait pairs `(c, m)`, and no recorded wait pairs `c` with `m' ≠ m`. -/
def PairingState.admitsPair (st : PairingState) (c : CondKey) (m : MutexKey) : Bool :=
  !st.isUnresolved c &&
    st.pairs.any (fun p => p.1 == c && p.2 == m) &&
    st.pairs.all (fun p => p.1 != c || p.2 == m)

private theorem foldl_record_unkeyedCondvar_mono :
    ∀ (ws : List WaitObs) (st : PairingState),
      st.unkeyedCondvar = true → (ws.foldl PairingState.record st).unkeyedCondvar = true
  | [], _, h => h
  | w :: rest, st, h => by
    simp only [List.foldl_cons]
    apply foldl_record_unkeyedCondvar_mono rest
    cases w <;> simp [PairingState.record, h]

private theorem foldl_record_unkeyedMutex_mono :
    ∀ (ws : List WaitObs) (st : PairingState) (c : CondKey),
      c ∈ st.unkeyedMutexFor → c ∈ (ws.foldl PairingState.record st).unkeyedMutexFor
  | [], _, _, h => h
  | w :: rest, st, c, h => by
    simp only [List.foldl_cons]
    apply foldl_record_unkeyedMutex_mono rest
    cases w <;> simp [PairingState.record, h]

private theorem foldl_record_pairs_mono :
    ∀ (ws : List WaitObs) (st : PairingState) (p : CondKey × MutexKey),
      p ∈ st.pairs → p ∈ (ws.foldl PairingState.record st).pairs
  | [], _, _, h => h
  | w :: rest, st, p, h => by
    simp only [List.foldl_cons]
    apply foldl_record_pairs_mono rest
    cases w <;> simp [PairingState.record, h]

private theorem foldl_record_mem_unkeyedCondvar :
    ∀ (ws : List WaitObs) (st : PairingState),
      .unkeyedCondvar ∈ ws → (ws.foldl PairingState.record st).unkeyedCondvar = true
  | [], _, h => by simp at h
  | w :: rest, st, h => by
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp h with rfl | hmem
    · exact foldl_record_unkeyedCondvar_mono rest _ (by simp [PairingState.record])
    · exact foldl_record_mem_unkeyedCondvar rest _ hmem

private theorem foldl_record_mem_unkeyedMutex :
    ∀ (ws : List WaitObs) (st : PairingState) (c : CondKey),
      .unkeyedMutex c ∈ ws → c ∈ (ws.foldl PairingState.record st).unkeyedMutexFor
  | [], _, _, h => by simp at h
  | w :: rest, st, c, h => by
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp h with rfl | hmem
    · exact foldl_record_unkeyedMutex_mono rest _ c (by simp [PairingState.record])
    · exact foldl_record_mem_unkeyedMutex rest _ c hmem

private theorem foldl_record_mem_keyed :
    ∀ (ws : List WaitObs) (st : PairingState) (c : CondKey) (m : MutexKey),
      .keyed c m ∈ ws → (c, m) ∈ (ws.foldl PairingState.record st).pairs
  | [], _, _, _, h => by simp at h
  | w :: rest, st, c, m, h => by
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp h with rfl | hmem
    · exact foldl_record_pairs_mono rest _ (c, m) (by simp [PairingState.record])
    · exact foldl_record_mem_keyed rest _ c m hmem

/-- An unkeyed wait withholds pairing: an unkeyed condvar withholds every
condvar, and an unkeyed mutex on `c` withholds `c`. -/
theorem an_unkeyed_wait_withholds_pairing (ws : List WaitObs) (c : CondKey) (m : MutexKey)
    (h : .unkeyedCondvar ∈ ws ∨ .unkeyedMutex c ∈ ws) :
    (buildPairing ws).admitsPair c m = false := by
  unfold buildPairing PairingState.admitsPair PairingState.isUnresolved
  rcases h with huc | hum
  · have hflag := foldl_record_mem_unkeyedCondvar ws PairingState.empty huc
    simp [hflag]
  · have hmem := foldl_record_mem_unkeyedMutex ws PairingState.empty c hum
    have hany : (ws.foldl PairingState.record PairingState.empty).unkeyedMutexFor.any (· == c) = true :=
      List.any_eq_true.mpr ⟨c, hmem, by simp⟩
    simp [hany]

/-- Soundness of fail-closed pairing: if `buildPairing ws` admits `(c, m)`,
then every concrete execution allowed by any wait in `ws` on `c` uses `m`
(no unkeyed or keyed wait can introduce a second mutex `m' ≠ m`). -/
theorem a_paired_condvar_has_one_mutex_across_all_waits
    (ws : List WaitObs) (c : CondKey) (m m' : MutexKey)
    (hadmit : (buildPairing ws).admitsPair c m = true)
    (obs : WaitObs) (hobs : obs ∈ ws) (hallows : obs.allows c m') :
    m' = m := by
  cases obs with
  | keyed c' m'' =>
    obtain ⟨rfl, rfl⟩ := hallows
    have hmem := foldl_record_mem_keyed ws PairingState.empty c m' hobs
    unfold buildPairing PairingState.admitsPair at hadmit
    simp only [Bool.and_eq_true, List.all_eq_true] at hadmit
    have hall := hadmit.2 (c, m') hmem
    simp only [Bool.or_eq_true, bne_iff_ne, ne_eq, not_true_eq_false, beq_iff_eq, false_or] at hall
    exact hall
  | unkeyedMutex c' =>
    have hEq : c = c' := hallows
    subst hEq
    have hfalse := an_unkeyed_wait_withholds_pairing ws c m (.inr hobs)
    simp [hfalse] at hadmit
  | unkeyedCondvar =>
    have hfalse := an_unkeyed_wait_withholds_pairing ws c m (.inl hobs)
    simp [hfalse] at hadmit

/-- The former pairing dropped unkeyed waits altogether. -/
def legacyAdmitsPair (ws : List WaitObs) (c : CondKey) (m : MutexKey) : Bool :=
  let pairs := ws.filterMap fun
    | .keyed c' m' => some (c', m')
    | .unkeyedMutex _ | .unkeyedCondvar => none
  pairs.any (fun p => p.1 == c && p.2 == m) &&
    pairs.all (fun p => p.1 != c || p.2 == m)

/-- Counterexample: dropping unkeyed waits admits `(0, 1)` even when an
unkeyed wait allows a second mutex `(0, 2)`; fail-closed pairing withholds it. -/
theorem dropping_unkeyed_waits_admits_a_second_mutex :
    legacyAdmitsPair [.keyed 0 1, .unkeyedMutex 0] 0 1 = true ∧
      (buildPairing [.keyed 0 1, .unkeyedMutex 0]).admitsPair 0 1 = false ∧
      WaitObs.allows (.unkeyedMutex 0) 0 2 ∧
      legacyAdmitsPair [.keyed 0 1, .unkeyedCondvar] 0 1 = true ∧
      (buildPairing [.keyed 0 1, .unkeyedCondvar]).admitsPair 0 1 = false ∧
      WaitObs.allows .unkeyedCondvar 0 2 := by
  exact ⟨by decide, by decide, rfl, by decide, by decide, trivial⟩

/-- Resolve a signal wrapper's callers: succeeds only when the caller set is
complete (no address-taken / unread / macro / ambiguous callers), nonempty,
and every caller supplies a field key. -/
def resolveSignalWrapper (complete : Bool) (callers : List (Option CondKey)) :
    Option (List CondKey) :=
  if !complete || callers.isEmpty then none
  else callers.mapM id

/-- Whether a signal wrapper may signal `c`: if resolved to `ks`, only keys
in `ks`; if unresolved (`none`), fail-closed (may signal any condvar). -/
def wrapperMaySignal (resolved : Option (List CondKey)) (c : CondKey) : Bool :=
  match resolved with
  | some ks => ks.any (· == c)
  | none => true

private theorem mapM_id_some_mem :
    ∀ (xs : List (Option CondKey)) (ks : List CondKey),
      xs.mapM id = some ks → ∀ a ∈ xs, ∃ k ∈ ks, a = some k
  | [], ks, h, a, ha => by simp at ha
  | x :: rest, ks, h, a, ha => by
    cases x with
    | none => simp [List.mapM_cons] at h
    | some k =>
      simp only [List.mapM_cons, id_eq, Option.pure_def, Option.bind_eq_bind,
        Option.bind_some] at h
      cases hrest : rest.mapM id with
      | none => simp [hrest] at h
      | some ks' =>
        simp only [hrest, Option.bind_some, Option.some.injEq] at h
        subst h
        rcases List.mem_cons.mp ha with rfl | hmem
        · exact ⟨k, by simp, rfl⟩
        · obtain ⟨k', hk', heq⟩ := mapM_id_some_mem rest ks' hrest a hmem
          exact ⟨k', by simp [hk'], heq⟩

private theorem mapM_id_none_of_mem_none :
    ∀ (xs : List (Option CondKey)), none ∈ xs → xs.mapM id = none
  | [], h => by simp at h
  | x :: rest, h => by
    rcases List.mem_cons.mp h with rfl | hmem
    · simp [List.mapM_cons]
    · cases x with
      | none => simp [List.mapM_cons]
      | some k =>
        simp [List.mapM_cons, mapM_id_none_of_mem_none rest hmem]

/-- Every concrete call to a resolved signal wrapper is accounted for in its
resolved key list, and the caller set was complete and nonempty. -/
theorem a_resolved_signal_wrapper_preserves_every_call_key
    (complete : Bool) (callers : List (Option CondKey)) (ks : List CondKey)
    (h : resolveSignalWrapper complete callers = some ks) :
    complete = true ∧ callers ≠ [] ∧ ∀ a ∈ callers, ∃ k ∈ ks, a = some k := by
  unfold resolveSignalWrapper at h
  cases complete with
  | false => simp at h
  | true =>
    cases callers with
    | nil => simp at h
    | cons x rest =>
      simp only [Bool.not_true, List.isEmpty_cons, Bool.or_self, Bool.false_eq_true, ↓reduceIte] at h
      exact ⟨rfl, List.cons_ne_nil x rest, mapM_id_some_mem (x :: rest) ks h⟩

/-- If the caller set is incomplete, empty, or contains an unkeyed caller,
signal wrapper resolution fails closed and withholds every condvar. -/
theorem an_unresolved_signal_wrapper_withholds_every_condvar
    (complete : Bool) (callers : List (Option CondKey))
    (h : complete = false ∨ callers = [] ∨ none ∈ callers) :
    resolveSignalWrapper complete callers = none ∧
      ∀ c, wrapperMaySignal (resolveSignalWrapper complete callers) c = true := by
  have hnone : resolveSignalWrapper complete callers = none := by
    unfold resolveSignalWrapper
    rcases h with rfl | rfl | hmem
    · simp
    · simp
    · split
      · rfl
      · exact mapM_id_none_of_mem_none callers hmem
  exact ⟨hnone, fun c => by simp [hnone, wrapperMaySignal]⟩

/-- Precision: a signal wrapper whose callers only signal condvar `1` does not
signal condvar `0`, while still counting under condvar `1`. -/
theorem a_resolved_signal_wrapper_does_not_signal_other_condvars :
    wrapperMaySignal (resolveSignalWrapper true [some 1]) 0 = false ∧
      wrapperMaySignal (resolveSignalWrapper true [some 1]) 1 = true := by
  decide

/-- Resolve a wait wrapper's callers into `WaitObs` entries. Incomplete or
empty caller sets fail closed to `[.unkeyedCondvar]`. -/
def resolveWaitWrapper (complete : Bool)
    (callers : List (Option CondKey × Option MutexKey)) : List WaitObs :=
  if !complete || callers.isEmpty then [.unkeyedCondvar]
  else callers.map fun
    | (some c, some m) => .keyed c m
    | (some c, none) => .unkeyedMutex c
    | (none, _) => .unkeyedCondvar

/-- An incomplete or empty wait wrapper withholds pairing for every condvar. -/
theorem an_incomplete_or_empty_wait_wrapper_withholds_pairing
    (direct : List WaitObs) (complete : Bool)
    (callers : List (Option CondKey × Option MutexKey))
    (c : CondKey) (m : MutexKey)
    (h : complete = false ∨ callers = []) :
    (buildPairing (direct ++ resolveWaitWrapper complete callers)).admitsPair c m = false := by
  apply an_unkeyed_wait_withholds_pairing
  left
  apply List.mem_append_right
  unfold resolveWaitWrapper
  rcases h with rfl | rfl <;> simp

/-- A resolved wait wrapper whose caller pairs condvar `0` with a second mutex
`2` refuses pairing `(0, 1)`, whereas a wait wrapper on another condvar `1`
keeps `(0, 1)` paired. -/
theorem a_resolved_wait_wrapper_separates_conflict_and_unrelated :
    (buildPairing ([.keyed 0 1] ++ resolveWaitWrapper true [(some 0, some 2)])).admitsPair 0 1 = false ∧
      (buildPairing ([.keyed 0 1] ++ resolveWaitWrapper true [(some 1, some 2)])).admitsPair 0 1 = true ∧
      (buildPairing ([.keyed 0 1] ++ resolveWaitWrapper true [(some 1, some 2)])).admitsPair 1 2 = true := by
  decide

end UnkeyedObjects

/-! ## Sound state merging and pre-cut release scoping (card CONDVAR-PATH-BUDGET-CUT-ROOTS)

Companion to `C5::prune_env`, callee memoization in `C5::run_function`, and
cut-scoping in `C5::close_run` (`crates/qcore-c-gateway/src/condvar_census.rs`,
gateway rule 10q).

* **State deduplication / merging.** A canonicalization `canon : σ → σ` (in
  Rust: pruning dead local variables from `Env`) that preserves every
  statement's release evidence and transitions up to `canon` induces a
  bisimulation: any state-set merge that preserves canonical equivalence
  produces the exact same set of release evidence as the unmerged complete
  reading (`merged_complete_preserves_evidence`). Merging therefore never drops
  a real violation or turns a `notDischarged` release into `discharged`.
* **Cut-scoping when no state was dropped.** Each statement carries `hasSite`,
  indicating whether it (or any callee it reaches) can reach the release site
  being decided (`ScopedSound`). When the step budget hits zero and no state
  was dropped earlier (`dropped = false`), only sites present in skipped
  statements are marked cut; if any state was dropped (`dropped = true`), the
  run is marked cut unconditionally. Every admission under the merged,
  cut-scoped budgeted reading is an admission of the complete unmerged reading
  (`scoped_budgeted_admits_only_what_complete_admits`), and a `notDischarged`
  complete verdict is never turned into `discharged`
  (`scoped_budgeted_never_discharges_a_refused_site`). -/

section BudgetReduction

/-- A statement of a root's run annotated with whether it (or any callee it
reaches) syntactically contains the release site being decided. -/
structure ScopedStmt (σ : Type) where
  next : σ → List σ
  seen : σ → Option StopEvidence
  entered : Bool := true
  hasSite : Bool := true

/-- Soundness of the syntactic `hasSite` annotation: a statement that can record
evidence at the site has `hasSite = true`. -/
def ScopedSound {σ : Type} (program : List (ScopedStmt σ)) : Prop :=
  ∀ s ∈ program, ∀ x e, s.seen x = some e → s.hasSite = true

/-- `canon` is a bisimulation over `program`: equivalent states produce the
same release evidence and transition to canonically equivalent successor sets. -/
def CanonBisim {σ : Type} (canon : σ → σ) (program : List (ScopedStmt σ)) : Prop :=
  (∀ s ∈ program, ∀ x, s.seen (canon x) = s.seen x) ∧
  (∀ s ∈ program, ∀ x y, canon x = canon y →
    (∀ x' ∈ s.next x, ∃ y' ∈ s.next y, canon x' = canon y') ∧
    (∀ y' ∈ s.next y, ∃ x' ∈ s.next x, canon x' = canon y'))

/-- Two state lists represent the same set of states modulo `canon`. -/
def StateEquiv {σ : Type} (canon : σ → σ) (xs ys : List σ) : Prop :=
  (∀ x ∈ xs, ∃ y ∈ ys, canon x = canon y) ∧
  (∀ y ∈ ys, ∃ x ∈ xs, canon x = canon y)

/-- A state-merging / deduplication operator preserves canonical equivalence. -/
def SoundMerge {σ : Type} (canon : σ → σ) (merge : List σ → List σ) : Prop :=
  ∀ xs, StateEquiv canon xs (merge xs)

variable {σ : Type}

def scopedCompleteSeen : List (ScopedStmt σ) → List σ → List StopEvidence
  | [], _ => []
  | s :: rest, states => states.filterMap s.seen ++ scopedCompleteSeen rest (states.flatMap s.next)

def scopedMergedCompleteSeen (merge : List σ → List σ) :
    List (ScopedStmt σ) → List σ → List StopEvidence
  | [], _ => []
  | s :: rest, states =>
    let merged := merge states
    merged.filterMap s.seen ++ scopedMergedCompleteSeen merge rest (merged.flatMap s.next)

def scopedCompleteRun (program : List (ScopedStmt σ)) (states : List σ) : RunReading :=
  { seen := scopedCompleteSeen program states, cut := false }

/-- Budgeted run with state merging (`merge`) and pre-cut release scoping:
when `steps = 0` and no state was dropped (`dropped = false`), only a site
present in the skipped tail `(s :: rest)` is marked `cut`. If any state was
dropped (`dropped = true`), the run is marked `cut` unconditionally. -/
def scopedBudgetedRun (cap : Nat) (merge : List σ → List σ) :
    Nat → Bool → List (ScopedStmt σ) → List σ → RunReading
  | _, dropped, [], _ => { seen := [], cut := dropped }
  | steps, dropped, s :: rest, states =>
    if steps = 0 then
      { seen := [], cut := dropped || (s :: rest).any ScopedStmt.hasSite }
    else
      let merged := merge states
      let next := merge (merged.flatMap s.next)
      let droppedHere := decide (cap < next.length)
      let tail :=
        scopedBudgetedRun cap merge (steps - max merged.length 1) (dropped || droppedHere)
          rest (next.take cap)
      { seen := (if s.entered then merged.filterMap s.seen else []) ++ tail.seen
        cut := (!s.entered && s.hasSite) || tail.cut || droppedHere }

private theorem stateEquiv_trans {canon : σ → σ} {a b c : List σ}
    (hab : StateEquiv canon a b) (hbc : StateEquiv canon b c) : StateEquiv canon a c := by
  constructor
  · intro x hx
    obtain ⟨y, hy, hxy⟩ := hab.1 x hx
    obtain ⟨z, hz, hyz⟩ := hbc.1 y hy
    exact ⟨z, hz, hxy.trans hyz⟩
  · intro z hz
    obtain ⟨y, hy, hyz⟩ := hbc.2 z hz
    obtain ⟨x, hx, hxy⟩ := hab.2 y hy
    exact ⟨x, hx, hxy.trans hyz⟩

private theorem stateEquiv_symm {canon : σ → σ} {a b : List σ}
    (h : StateEquiv canon a b) : StateEquiv canon b a :=
  ⟨fun y hy => let ⟨x, hx, hxy⟩ := h.2 y hy; ⟨x, hx, hxy.symm⟩,
   fun x hx => let ⟨y, hy, hxy⟩ := h.1 x hx; ⟨y, hy, hxy.symm⟩⟩

private theorem seen_eq_of_canon {canon : σ → σ} {s : ScopedStmt σ}
    (hseen : ∀ x, s.seen (canon x) = s.seen x) {x y : σ} (hxy : canon x = canon y) :
    s.seen x = s.seen y := by
  rw [← hseen x, hxy, hseen y]

private theorem stateEquiv_flatMap {canon : σ → σ} {s : ScopedStmt σ}
    (hnext : ∀ x y, canon x = canon y →
      (∀ x' ∈ s.next x, ∃ y' ∈ s.next y, canon x' = canon y') ∧
      (∀ y' ∈ s.next y, ∃ x' ∈ s.next x, canon x' = canon y'))
    {xs ys : List σ} (heq : StateEquiv canon xs ys) :
    StateEquiv canon (xs.flatMap s.next) (ys.flatMap s.next) := by
  constructor
  · intro x' hx'
    simp only [List.mem_flatMap] at hx' ⊢
    obtain ⟨x, hx, hnx⟩ := hx'
    obtain ⟨y, hy, hxy⟩ := heq.1 x hx
    obtain ⟨y', hny, hxy'⟩ := (hnext x y hxy).1 x' hnx
    exact ⟨y', ⟨y, hy, hny⟩, hxy'⟩
  · intro y' hy'
    simp only [List.mem_flatMap] at hy' ⊢
    obtain ⟨y, hy, hny⟩ := hy'
    obtain ⟨x, hx, hxy⟩ := heq.2 y hy
    obtain ⟨x', hnx, hxy'⟩ := (hnext x y hxy).2 y' hny
    exact ⟨x', ⟨x, hx, hnx⟩, hxy'⟩

private theorem filterMap_mem_iff_of_stateEquiv {canon : σ → σ} {s : ScopedStmt σ}
    (hseen : ∀ x, s.seen (canon x) = s.seen x)
    {xs ys : List σ} (heq : StateEquiv canon xs ys) (e : StopEvidence) :
    e ∈ xs.filterMap s.seen ↔ e ∈ ys.filterMap s.seen := by
  simp only [List.mem_filterMap]
  constructor
  · rintro ⟨x, hx, hse⟩
    obtain ⟨y, hy, hxy⟩ := heq.1 x hx
    exact ⟨y, hy, (seen_eq_of_canon hseen hxy).symm.trans hse⟩
  · rintro ⟨y, hy, hse⟩
    obtain ⟨x, hx, hxy⟩ := heq.2 y hy
    exact ⟨x, hx, (seen_eq_of_canon hseen hxy).trans hse⟩

/-- Merging canonically equivalent states preserves the exact set of release
evidence: no real violation is ever dropped, and no spurious evidence is
introduced. -/
theorem merged_complete_preserves_evidence (canon : σ → σ) (merge : List σ → List σ)
    (hmerge : SoundMerge canon merge) :
    ∀ (program : List (ScopedStmt σ)), CanonBisim canon program →
      ∀ (xs ys : List σ), StateEquiv canon xs ys →
        ∀ e, e ∈ scopedMergedCompleteSeen merge program xs ↔ e ∈ scopedCompleteSeen program ys
  | [], _, _, _, _, e => by simp [scopedMergedCompleteSeen, scopedCompleteSeen]
  | s :: rest, hbisim, xs, ys, heq, e => by
    have hseen_s : ∀ x, s.seen (canon x) = s.seen x := hbisim.1 s (by simp)
    have hnext_s := hbisim.2 s (by simp)
    have hbisim_rest : CanonBisim canon rest :=
      ⟨fun t ht => hbisim.1 t (by simp [ht]), fun t ht => hbisim.2 t (by simp [ht])⟩
    have hm_eq : StateEquiv canon (merge xs) ys :=
      stateEquiv_trans (stateEquiv_symm (hmerge xs)) heq
    have hhead := filterMap_mem_iff_of_stateEquiv hseen_s hm_eq e
    have htail := merged_complete_preserves_evidence canon merge hmerge rest hbisim_rest
      ((merge xs).flatMap s.next) (ys.flatMap s.next) (stateEquiv_flatMap hnext_s hm_eq) e
    simp only [scopedMergedCompleteSeen, scopedCompleteSeen, List.mem_append]
    exact or_congr hhead htail

private theorem scopedCompleteSeen_empty_of_no_site :
    ∀ (program : List (ScopedStmt σ)), ScopedSound program →
      program.any ScopedStmt.hasSite = false →
      ∀ (states : List σ), scopedCompleteSeen program states = []
  | [], _, _, _ => rfl
  | s :: rest, hsound, hno, states => by
    simp only [List.any_cons, Bool.or_eq_false_iff] at hno
    obtain ⟨hns, hnr⟩ := hno
    have hhead : states.filterMap s.seen = [] := by
      cases hfm : states.filterMap s.seen with
      | nil => rfl
      | cons e es =>
        have hmem : e ∈ states.filterMap s.seen := by simp [hfm]
        obtain ⟨x, _, hse⟩ := List.mem_filterMap.mp hmem
        exact absurd (hsound s (by simp) x e hse) (by simp [hns])
    have hrest : scopedCompleteSeen rest (states.flatMap s.next) = [] :=
      scopedCompleteSeen_empty_of_no_site rest (fun t ht => hsound t (by simp [ht])) hnr _
    simp [scopedCompleteSeen, hhead, hrest]

private theorem scopedBudgetedRun_cut_of_dropped (cap : Nat) (merge : List σ → List σ) :
    ∀ (program : List (ScopedStmt σ)) (steps : Nat) (states : List σ),
      (scopedBudgetedRun cap merge steps true program states).cut = true
  | [], _, _ => by simp [scopedBudgetedRun]
  | s :: rest, steps, states => by
    by_cases hsteps : steps = 0
    · simp [scopedBudgetedRun, hsteps]
    · simp only [scopedBudgetedRun, hsteps, ite_false, Bool.true_or]
      rw [scopedBudgetedRun_cut_of_dropped cap merge rest _ _]
      simp

/-- An uncut run under state merging and pre-cut release scoping records the
exact same set of evidence as the complete unmerged reading. -/
theorem scoped_uncut_run_matches_complete_evidence (cap : Nat)
    (canon : σ → σ) (merge : List σ → List σ) (hmerge : SoundMerge canon merge) :
    ∀ (program : List (ScopedStmt σ)),
      ScopedSound program → CanonBisim canon program →
      ∀ (steps : Nat) (xs ys : List σ), StateEquiv canon xs ys →
        (scopedBudgetedRun cap merge steps false program xs).cut = false →
        ∀ e, e ∈ (scopedBudgetedRun cap merge steps false program xs).seen ↔
          e ∈ scopedCompleteSeen program ys
  | [], _, _, _, _, _, _, _, e => by simp [scopedBudgetedRun, scopedCompleteSeen]
  | s :: rest, hsound, hbisim, steps, xs, ys, heq, hcut, e => by
    by_cases hsteps : steps = 0
    · simp only [scopedBudgetedRun, hsteps, ite_true, Bool.false_or] at hcut ⊢
      rw [scopedCompleteSeen_empty_of_no_site (s :: rest) hsound hcut ys]
    · simp only [scopedBudgetedRun, hsteps, ite_false, Bool.false_or, Bool.or_eq_false_iff,
        decide_eq_false_iff_not, Nat.not_lt] at hcut ⊢
      obtain ⟨⟨hnot_skip, htail_cut⟩, hcap⟩ := hcut
      have hdrop_false : decide (cap < (merge ((merge xs).flatMap s.next)).length) = false :=
        decide_eq_false (Nat.not_lt.mpr hcap)
      rw [hdrop_false] at htail_cut
      have hseen_s : ∀ x, s.seen (canon x) = s.seen x := hbisim.1 s (by simp)
      have hnext_s := hbisim.2 s (by simp)
      have hsound_rest : ScopedSound rest := fun t ht => hsound t (by simp [ht])
      have hbisim_rest : CanonBisim canon rest :=
        ⟨fun t ht => hbisim.1 t (by simp [ht]), fun t ht => hbisim.2 t (by simp [ht])⟩
      have hm_eq : StateEquiv canon (merge xs) ys :=
        stateEquiv_trans (stateEquiv_symm (hmerge xs)) heq
      have hnext_eq : StateEquiv canon
          ((merge ((merge xs).flatMap s.next)).take cap) (ys.flatMap s.next) := by
        rw [List.take_of_length_le hcap]
        exact stateEquiv_trans (stateEquiv_symm (hmerge _)) (stateEquiv_flatMap hnext_s hm_eq)
      have htail := scoped_uncut_run_matches_complete_evidence cap canon merge hmerge rest
        hsound_rest hbisim_rest _ _ _ hnext_eq htail_cut e
      rw [hdrop_false]
      simp only [scopedCompleteSeen, List.mem_append]
      have hhead : e ∈ (if s.entered then (merge xs).filterMap s.seen else []) ↔
          e ∈ ys.filterMap s.seen := by
        cases hentered : s.entered with
        | true =>
          simpa [hentered] using filterMap_mem_iff_of_stateEquiv hseen_s hm_eq e
        | false =>
          simp only [hentered, Bool.not_false, Bool.true_and] at hnot_skip
          simp only [Bool.false_eq_true, ite_false, List.not_mem_nil, false_iff]
          intro hmem
          obtain ⟨y, _, hse⟩ := List.mem_filterMap.mp hmem
          exact absurd (hsound s (by simp) y e hse) (by simp [hnot_skip])
      exact or_congr hhead htail

/-- One root for the scoped, merged budget model. -/
structure ScopedRoot (σ : Type) where
  program : List (ScopedStmt σ)
  states : List σ
  steps : Nat

private theorem siteVerdict_eq_of_mem_iff {r1 r2 : List RunReading}
    (hcut : r1.any RunReading.cut = r2.any RunReading.cut)
    (hmem : ∀ e, e ∈ r1.flatMap RunReading.seen ↔ e ∈ r2.flatMap RunReading.seen) :
    siteVerdict r1 = siteVerdict r2 := by
  unfold siteVerdict
  have hempty : (r1.flatMap RunReading.seen).isEmpty = (r2.flatMap RunReading.seen).isEmpty := by
    cases h1 : r1.flatMap RunReading.seen with
    | nil =>
      cases h2 : r2.flatMap RunReading.seen with
      | nil => rfl
      | cons e _ =>
        have : e ∈ r1.flatMap RunReading.seen := (hmem e).mpr (by simp [h2])
        simp [h1] at this
    | cons e _ =>
      cases h2 : r2.flatMap RunReading.seen with
      | nil =>
        have : e ∈ r2.flatMap RunReading.seen := (hmem e).mp (by simp [h1])
        simp [h2] at this
      | cons _ _ => rfl
  have hall : (r1.flatMap RunReading.seen).all StopEvidence.admitted =
      (r2.flatMap RunReading.seen).all StopEvidence.admitted := by
    apply Bool.eq_iff_iff.mpr
    simp only [List.all_eq_true]
    constructor
    · intro h e he; exact h e ((hmem e).mpr he)
    · intro h e he; exact h e ((hmem e).mp he)
  simp only [hcut, hempty, stopReleaseVerdict, hall]

/-- Over any roots, an admission under state merging and pre-cut release
scoping is an admission of the complete unmerged reading. -/
theorem scoped_budgeted_admits_only_what_complete_admits (cap : Nat)
    (canon : σ → σ) (merge : List σ → List σ) (hmerge : SoundMerge canon merge)
    (roots : List (ScopedRoot σ))
    (hsound : ∀ r ∈ roots, ScopedSound r.program)
    (hbisim : ∀ r ∈ roots, CanonBisim canon r.program)
    (h : (siteVerdict (roots.map fun r =>
            scopedBudgetedRun cap merge r.steps false r.program r.states)).admits = true) :
    (siteVerdict (roots.map fun r => scopedCompleteRun r.program r.states)).admits = true := by
  have hnocut : ∀ r ∈ roots,
      (scopedBudgetedRun cap merge r.steps false r.program r.states).cut = false := by
    intro r hr
    cases hc : (scopedBudgetedRun cap merge r.steps false r.program r.states).cut with
    | false => rfl
    | true =>
      exact absurd (only_a_discharge_admits h)
        (a_cut_run_never_discharges _ _ (List.mem_map_of_mem hr) hc)
  have hcut_eq :
      (roots.map fun r => scopedBudgetedRun cap merge r.steps false r.program r.states).any
        RunReading.cut =
      (roots.map fun r => scopedCompleteRun r.program r.states).any RunReading.cut := by
    have h1 : (roots.map fun r =>
        scopedBudgetedRun cap merge r.steps false r.program r.states).any RunReading.cut = false := by
      rw [List.any_eq_false]
      intro rr hrr
      obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hrr
      simp [hnocut r hr]
    have h2 : (roots.map fun r => scopedCompleteRun r.program r.states).any RunReading.cut = false := by
      rw [List.any_eq_false]
      intro rr hrr
      obtain ⟨r, _, rfl⟩ := List.mem_map.mp hrr
      simp [scopedCompleteRun]
    rw [h1, h2]
  have hmem : ∀ e,
      e ∈ (roots.map fun r =>
            scopedBudgetedRun cap merge r.steps false r.program r.states).flatMap RunReading.seen ↔
      e ∈ (roots.map fun r => scopedCompleteRun r.program r.states).flatMap RunReading.seen := by
    intro e
    simp only [List.mem_flatMap, List.mem_map]
    constructor
    · rintro ⟨_, ⟨r, hr, rfl⟩, he⟩
      refine ⟨scopedCompleteRun r.program r.states, ⟨r, hr, rfl⟩, ?_⟩
      have hrefl : StateEquiv canon r.states r.states :=
        ⟨fun x hx => ⟨x, hx, rfl⟩, fun x hx => ⟨x, hx, rfl⟩⟩
      exact (scoped_uncut_run_matches_complete_evidence cap canon merge hmerge r.program
        (hsound r hr) (hbisim r hr) r.steps r.states r.states hrefl (hnocut r hr) e).mp he
    · rintro ⟨_, ⟨r, hr, rfl⟩, he⟩
      refine ⟨scopedBudgetedRun cap merge r.steps false r.program r.states, ⟨r, hr, rfl⟩, ?_⟩
      have hrefl : StateEquiv canon r.states r.states :=
        ⟨fun x hx => ⟨x, hx, rfl⟩, fun x hx => ⟨x, hx, rfl⟩⟩
      exact (scoped_uncut_run_matches_complete_evidence cap canon merge hmerge r.program
        (hsound r hr) (hbisim r hr) r.steps r.states r.states hrefl (hnocut r hr) e).mpr he
  rw [← siteVerdict_eq_of_mem_iff hcut_eq hmem]
  exact h

/-- Corollary: state merging and pre-cut release scoping never turn a
`notDischarged` release into `discharged`. -/
theorem scoped_budgeted_never_discharges_a_refused_site (cap : Nat)
    (canon : σ → σ) (merge : List σ → List σ) (hmerge : SoundMerge canon merge)
    (roots : List (ScopedRoot σ))
    (hsound : ∀ r ∈ roots, ScopedSound r.program)
    (hbisim : ∀ r ∈ roots, CanonBisim canon r.program)
    (href : siteVerdict (roots.map fun r => scopedCompleteRun r.program r.states) = .notDischarged) :
    siteVerdict (roots.map fun r =>
      scopedBudgetedRun cap merge r.steps false r.program r.states) ≠ .discharged := by
  intro hdis
  have hadm : (siteVerdict (roots.map fun r =>
      scopedBudgetedRun cap merge r.steps false r.program r.states)).admits = true := by
    simp [hdis, Verdict.admits]
  have hcomp := scoped_budgeted_admits_only_what_complete_admits cap canon merge hmerge
    roots hsound hbisim hadm
  simp [href, Verdict.admits] at hcomp

/-- Concrete witness: with 1 step (so the second statement is cut and no state
was dropped), a release *before* the cut discharges cleanly, a release *after*
the cut stays `unresolved`, and an unjoined violation before the cut stays
`notDischarged`. -/
theorem pre_cut_release_discharges_while_post_cut_stays_unresolved :
    let preCutSite : ScopedRoot Nat :=
      { program :=
          [{ next := fun s => [s], seen := fun _ => some .checkedSuccess, hasSite := true },
           { next := fun s => [s], seen := fun _ => Option.none, hasSite := false }]
        states := [0], steps := 1 }
    let postCutSite : ScopedRoot Nat :=
      { program :=
          [{ next := fun s => [s], seen := fun _ => Option.none, hasSite := false },
           { next := fun s => [s], seen := fun _ => some .checkedSuccess, hasSite := true }]
        states := [0], steps := 1 }
    let violatedPreCut : ScopedRoot Nat :=
      { program :=
          [{ next := fun s => [s], seen := fun _ => some .absent, hasSite := true },
           { next := fun s => [s], seen := fun _ => Option.none, hasSite := false }]
        states := [0], steps := 1 }
    siteVerdict [scopedBudgetedRun 8 id preCutSite.steps false preCutSite.program preCutSite.states] =
        .discharged ∧
      siteVerdict [scopedBudgetedRun 8 id postCutSite.steps false postCutSite.program postCutSite.states] =
        .unresolved ∧
      siteVerdict [scopedBudgetedRun 8 id violatedPreCut.steps false violatedPreCut.program violatedPreCut.states] =
        .notDischarged := by
  decide

end BudgetReduction

end QCore.CondvarJoin
