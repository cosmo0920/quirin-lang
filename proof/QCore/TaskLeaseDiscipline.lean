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
import QCore.TaskLedger
import QCore.TaskTraceLeaseBoundary

/-! Card TASK-TRACE-LOANS-WRITES: the discipline of range write leases, as a
property of one observation.

A lease run has no F02 trace (constraint 15n), so `checkOrder` cannot be asked
about it. `disciplined` is what is asked instead. It reads the observation from
left to right and keeps the leases that are out. The ranges, their overlap and
the bound on writers are those of `QCore.TaskLedger`, the one Lean definition of
the Rust ledger.

The theorems say what a disciplined observation is, whatever produced it:

* two leases of one Buffer that are out together are disjoint;
* while a lease of a Buffer is out, no whole-payload access touches it, and a
  byte of the leased range is touched by its holder alone;
* a byte access by a child lies in a lease that child holds;
* every lease is returned, after its borrower's join;
* `referenceTrace` either encodes the whole observation or refuses it, by name,
  at the first lease opened or at a byte the root read before that.

`QCore.SourceTaskLeases` proves every run of an accepted program disciplined. -/

namespace QCore.TaskLeaseDiscipline

open QCore.TaskLedger (Range maxWriters)
open QCore.TaskTraceLeaseBoundary

/-! ## The discipline -/

/-- The payload of a Buffer is an `i32`: `BUFFER_PAYLOAD_BYTES`. -/
def payloadBytes : Nat := 4

/-- One range write lease that is out. -/
structure Lease where
  holder : Nat
  buffer : Nat
  range : Range
  deriving DecidableEq, Repr

def Range.has (range : Range) (index : Nat) : Bool :=
  decide (range.low ≤ index) && decide (index < range.high)

/-- What the observation so far says: the leases out, and the children joined. -/
structure Watch where
  leases : List Lease
  joined : List Nat
  deriving DecidableEq, Repr

def Watch.on (w : Watch) (buffer : Nat) : List Lease := w.leases.filter (·.buffer == buffer)

/-- No lease of the Buffer is out. -/
def Watch.free (w : Watch) (buffer : Nat) : Bool := w.leases.all (·.buffer != buffer)

/-- The task holds a lease over this byte. -/
def Watch.holds (w : Watch) (task buffer index : Nat) : Bool :=
  w.leases.any fun l => l.holder == task && l.buffer == buffer && Range.has l.range index

/-- A new lease: nonempty, inside the payload, below the bound on writers, and
disjoint from every lease of the Buffer. -/
def leasable (out : List Range) (range : Range) : Bool :=
  decide (range.low < range.high) && decide (range.high ≤ payloadBytes) &&
    decide (out.length < maxWriters) && out.all fun held => !held.overlaps range

def Watch.admits (w : Watch) : Observed → Bool
  | .bufferAllocated _ buffer _ => w.free buffer
  | .bufferRead _ buffer _ => w.free buffer
  | .bufferWritten _ buffer _ => w.free buffer
  | .bufferDropped _ buffer => w.free buffer
  | .bufferLoaned _ buffer => w.free buffer
  | .bufferLeased child buffer low high =>
      leasable ((w.on buffer).map (·.range)) ⟨low, high⟩ && !w.joined.contains child
  | .bufferLeaseReturned child buffer =>
      w.joined.contains child && w.leases.any fun l => l.holder == child && l.buffer == buffer
  | .bufferByteWritten task buffer index _ => w.holds task buffer index
  | .bufferByteRead task buffer index _ =>
      w.holds task buffer index || (task == 0 && w.free buffer)
  -- The root ends with every lease back.
  | .result task (.encodable _) => task != 0 || w.leases.isEmpty
  | .result _ .unrenderable => false
  | _ => true

def Watch.next (w : Watch) : Observed → Watch
  | .bufferLeased child buffer low high => ⟨⟨child, buffer, ⟨low, high⟩⟩ :: w.leases, w.joined⟩
  | .bufferLeaseReturned child buffer =>
      ⟨w.leases.filter fun l => !(l.holder == child && l.buffer == buffer), w.joined⟩
  | .join child => ⟨w.leases, child :: w.joined⟩
  | _ => w

def Watch.after (w : Watch) (t : List Observed) : Watch := t.foldl Watch.next w

def Watch.admitsAll (w : Watch) : List Observed → Bool
  | [] => true
  | e :: rest => w.admits e && (w.next e).admitsAll rest

def start : Watch := ⟨[], []⟩

/-- Every event is admitted, and nothing is out at the end. -/
def disciplined (t : List Observed) : Bool :=
  start.admitsAll t && (start.after t).leases.isEmpty

/-! ## Reading it at a position -/

theorem after_append (w : Watch) (a b : List Observed) :
    w.after (a ++ b) = (w.after a).after b := by
  simp [Watch.after]

theorem admitsAll_append (w : Watch) (a b : List Observed) :
    w.admitsAll (a ++ b) = (w.admitsAll a && (w.after a).admitsAll b) := by
  induction a generalizing w with
  | nil => simp [Watch.admitsAll, Watch.after]
  | cons e rest ih => simp [Watch.admitsAll, ih, Watch.after, Bool.and_assoc]

theorem admitted_at {t a d : List Observed} {e : Observed} (h : disciplined t = true)
    (at_ : t = a ++ e :: d) : (start.after a).admits e = true := by
  subst at_
  simp only [disciplined, admitsAll_append, Watch.admitsAll, Bool.and_eq_true] at h
  exact h.1.2.1

/-- A lease stays out until its return. -/
theorem stays_out {l : Lease} {m : List Observed}
    (kept : Observed.bufferLeaseReturned l.holder l.buffer ∉ m) :
    ∀ {w : Watch}, l ∈ w.leases → l ∈ (w.after m).leases := by
  induction m with
  | nil => intro w h; exact h
  | cons e rest ih =>
    intro w h
    simp only [List.mem_cons, not_or] at kept
    refine ih kept.2 (w := w.next e) ?_
    cases e <;> simp only [Watch.next] <;> try exact h
    · exact List.mem_cons_of_mem _ h
    · refine List.mem_filter.mpr ⟨h, ?_⟩
      have := kept.1
      simp only [Observed.bufferLeaseReturned.injEq] at this
      simp only [Bool.not_eq_true', Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq]
      exact Decidable.not_and_iff_not_or_not.mp this

/-- A lease that is out was out before, or was opened, and is not returned since. -/
theorem was_opened {l : Lease} {t : List Observed} :
    ∀ {w : Watch}, l ∈ (w.after t).leases →
      (l ∈ w.leases ∧ Observed.bufferLeaseReturned l.holder l.buffer ∉ t) ∨
      ∃ a d, t = a ++ .bufferLeased l.holder l.buffer l.range.low l.range.high :: d ∧
        Observed.bufferLeaseReturned l.holder l.buffer ∉ d := by
  induction t with
  | nil => intro w h; exact Or.inl ⟨h, by simp⟩
  | cons e rest ih =>
    intro w h
    rcases ih (w := w.next e) h with ⟨now, kept⟩ | ⟨a, d, rfl, kept⟩
    · cases e <;> simp only [Watch.next] at now <;>
        try exact Or.inl ⟨now, by simpa using kept⟩
      · rcases List.mem_cons.mp now with rfl | now
        · exact Or.inr ⟨[], rest, rfl, kept⟩
        · exact Or.inl ⟨now, by simpa using kept⟩
      · obtain ⟨now, other⟩ := List.mem_filter.mp now
        refine Or.inl ⟨now, ?_⟩
        simp only [List.mem_cons, Observed.bufferLeaseReturned.injEq, not_or]
        refine ⟨fun ⟨c, b⟩ => ?_, kept⟩
        simp [c, b] at other
    · exact Or.inr ⟨e :: a, d, rfl, kept⟩

theorem joined_after {c : Nat} {t : List Observed} :
    ∀ {w : Watch}, c ∈ (w.after t).joined ↔ c ∈ w.joined ∨ Observed.join c ∈ t := by
  induction t with
  | nil => intro w; simp [Watch.after]
  | cons e rest ih =>
    intro w
    have : w.after (e :: rest) = (w.next e).after rest := rfl
    rw [this, ih]
    cases e <;> simp [Watch.next, or_assoc, or_left_comm]

/-- An opened lease is out right after, and until it is returned. -/
private theorem out_after {a m : List Observed} {c b low high : Nat}
    (kept : Observed.bufferLeaseReturned c b ∉ m) :
    (⟨c, b, ⟨low, high⟩⟩ : Lease) ∈
      (start.after (a ++ .bufferLeased c b low high :: m)).leases := by
  rw [after_append]
  exact stays_out kept (w := (start.after a).next _) List.mem_cons_self

private theorem taken {w : Watch} {l : Lease} (out : l ∈ w.leases) : w.free l.buffer = false := by
  simp only [Watch.free, List.all_eq_false]
  exact ⟨l, out, by simp⟩

/-- No byte has two holders. -/
def Exclusive (w : Watch) : Prop :=
  ∀ x ∈ w.leases, ∀ y ∈ w.leases, ∀ i, x.buffer = y.buffer → Range.has x.range i = true →
    Range.has y.range i = true → x.holder = y.holder

private theorem apart {x y : Range} {i : Nat} (disjoint : x.overlaps y = false)
    (inX : Range.has x i = true) (inY : Range.has y i = true) : False := by
  simp only [Range.has, Bool.and_eq_true, decide_eq_true_eq, Range.overlaps,
    decide_eq_false_iff_not] at *
  omega

private theorem apart_from {w : Watch} {b : Nat} {r : Range}
    (ok : leasable ((w.on b).map (·.range)) r = true) {l : Lease} (out : l ∈ w.leases)
    (on : l.buffer = b) : l.range.overlaps r = false := by
  simp only [leasable, Bool.and_eq_true, List.all_eq_true, Bool.not_eq_true'] at ok
  exact ok.2 _ (List.mem_map.mpr ⟨l, List.mem_filter.mpr ⟨out, by simpa using on⟩, rfl⟩)

private theorem exclusive_after {t : List Observed} :
    ∀ {w : Watch}, Exclusive w → w.admitsAll t = true → Exclusive (w.after t) := by
  induction t with
  | nil => intro w h _; exact h
  | cons e rest ih =>
    intro w h ok
    simp only [Watch.admitsAll, Bool.and_eq_true] at ok
    refine ih (w := w.next e) ?_ ok.2
    cases e <;> simp only [Watch.next] <;> try exact h
    · have free := ok.1
      simp only [Watch.admits, Bool.and_eq_true] at free
      intro x hx y hy i same inX inY
      rcases List.mem_cons.mp hx with rfl | hx <;> rcases List.mem_cons.mp hy with rfl | hy
      · rfl
      · exact (apart (apart_from free.1 hy same.symm) inY inX).elim
      · exact (apart (apart_from free.1 hx same) inX inY).elim
      · exact h x hx y hy i same inX inY
    · intro x hx y hy
      exact h x (List.mem_filter.mp hx).1 y (List.mem_filter.mp hy).1

/-! ## What a disciplined observation is -/

/-- **Two leases of one Buffer that are out together share no byte.** -/
theorem leases_out_together_are_disjoint {t a m d : List Observed}
    {c c' b low high low' high' : Nat} (h : disciplined t = true)
    (at_ : t = a ++ .bufferLeased c b low high :: (m ++ .bufferLeased c' b low' high' :: d))
    (kept : Observed.bufferLeaseReturned c b ∉ m) :
    (⟨low, high⟩ : Range).overlaps ⟨low', high'⟩ = false := by
  have ok := admitted_at h (a := a ++ .bufferLeased c b low high :: m) (by simpa using at_)
  simp only [Watch.admits, Bool.and_eq_true] at ok
  exact apart_from ok.1 (out_after kept) rfl

/-- The event reads, writes, creates, releases or lends the whole payload. -/
def touches (b : Nat) : Observed → Bool
  | .bufferAllocated _ c _ => c == b
  | .bufferRead _ c _ => c == b
  | .bufferWritten _ c _ => c == b
  | .bufferDropped _ c => c == b
  | .bufferLoaned _ c => c == b
  | _ => false

/-- **While a lease of a Buffer is out, nobody uses the whole of it**: no task
reads, writes, releases or lends it, its owner included. -/
theorem no_whole_access_under_a_lease {t a m d : List Observed} {c b low high : Nat}
    {e : Observed} (h : disciplined t = true)
    (at_ : t = a ++ .bufferLeased c b low high :: (m ++ e :: d))
    (kept : Observed.bufferLeaseReturned c b ∉ m) : touches b e = false := by
  have ok := admitted_at h (a := a ++ .bufferLeased c b low high :: m) (by simpa using at_)
  have busy := taken (out_after (a := a) (low := low) (high := high) kept)
  cases touched : touches b e with
  | false => rfl
  | true =>
    cases e <;> simp only [touches, beq_iff_eq, Bool.false_eq_true] at touched <;> subst touched <;>
      simp only [Watch.admits] at ok <;> rw [busy] at ok <;> cases ok

/-- The task and the byte of a byte access to the Buffer. -/
def byteUse (b : Nat) : Observed → Option (Nat × Nat)
  | .bufferByteWritten task c index _ => if c = b then some (task, index) else none
  | .bufferByteRead task c index _ => if c = b then some (task, index) else none
  | _ => none

private theorem byte_use_admitted {w : Watch} {b task index : Nat} {e : Observed}
    (ok : w.admits e = true) (use : byteUse b e = some (task, index)) :
    w.holds task b index = true ∨ (task = 0 ∧ w.free b = true) := by
  cases e <;> simp only [byteUse, reduceCtorEq] at use <;> split at use <;> cases use <;>
    rename_i same <;> subst same <;> simp only [Watch.admits] at ok
  · exact Or.inl ok
  · simpa using ok

private theorem holds_iff {w : Watch} {task b index : Nat} (h : w.holds task b index = true) :
    ∃ l ∈ w.leases, l.holder = task ∧ l.buffer = b ∧ Range.has l.range index = true := by
  simpa [Watch.holds, and_assoc] using h

/-- **While a lease is out, a byte of its range is used by its holder alone**, the
owner included: no byte has two users, so no two tasks write one byte and none
reads a byte another may write. -/
theorem a_leased_byte_has_one_user {t a m d : List Observed}
    {c b low high task index : Nat} {e : Observed} (h : disciplined t = true)
    (at_ : t = a ++ .bufferLeased c b low high :: (m ++ e :: d))
    (kept : Observed.bufferLeaseReturned c b ∉ m) (use : byteUse b e = some (task, index))
    (inside : low ≤ index ∧ index < high) : task = c := by
  have split_ : t = (a ++ .bufferLeased c b low high :: m) ++ e :: d := by simpa using at_
  have ok := admitted_at h split_
  have out := out_after (a := a) (low := low) (high := high) kept
  rcases byte_use_admitted ok use with holds | ⟨_, free⟩
  · obtain ⟨l, hl, rfl, on, has⟩ := holds_iff holds
    have all : start.admitsAll (a ++ .bufferLeased c b low high :: m) = true := by
      simp only [disciplined, split_, admitsAll_append, Bool.and_eq_true] at h
      simpa only [admitsAll_append, Bool.and_eq_true] using h.1.1
    exact exclusive_after (w := start) (by intro x hx; cases hx) all l hl _ out index on has
      (by simp [Range.has, inside])
  · rw [taken out] at free
    cases free

/-- **A child reads or writes a byte only inside a lease it holds**; so does the
root when it writes one, which it never does. -/
theorem a_byte_access_is_inside_its_lease {t a d : List Observed} {b task index : Nat}
    {e : Observed} (h : disciplined t = true) (at_ : t = a ++ e :: d)
    (use : byteUse b e = some (task, index)) (child : task ≠ 0) :
    ∃ a' m low high, a = a' ++ .bufferLeased task b low high :: m ∧
      Observed.bufferLeaseReturned task b ∉ m ∧ low ≤ index ∧ index < high := by
  rcases byte_use_admitted (admitted_at h at_) use with holds | ⟨root, _⟩
  · obtain ⟨l, hl, rfl, rfl, has⟩ := holds_iff holds
    rcases was_opened hl with ⟨none_, _⟩ | ⟨a', m, eq, kept⟩
    · cases none_
    · simp only [Range.has, Bool.and_eq_true, decide_eq_true_eq] at has
      exact ⟨a', m, _, _, eq, kept, has.1, has.2⟩
  · exact absurd root child

/-- **Every lease is returned, after its borrower's join.** -/
theorem a_lease_is_returned_after_the_join {t a d : List Observed} {c b low high : Nat}
    (h : disciplined t = true) (at_ : t = a ++ .bufferLeased c b low high :: d) :
    ∃ m d', d = m ++ .bufferLeaseReturned c b :: d' ∧ Observed.join c ∈ m := by
  have back : Observed.bufferLeaseReturned c b ∈ d := by
    refine Classical.byContradiction fun kept => ?_
    have out := out_after (a := a) (low := low) (high := high) kept
    simp only [disciplined, Bool.and_eq_true, List.isEmpty_iff] at h
    rw [← at_, h.2] at out
    cases out
  obtain ⟨m, d', rfl⟩ := List.append_of_mem back
  refine ⟨m, d', rfl, ?_⟩
  have opened := admitted_at h at_
  have closed := admitted_at h (a := a ++ .bufferLeased c b low high :: m) (by simpa using at_)
  simp only [Watch.admits, Bool.and_eq_true, List.contains_iff_mem, joined_after] at closed
  simp only [Watch.admits, Bool.and_eq_true, Bool.not_eq_true'] at opened
  have before : ¬ c ∈ (start.after a).joined := by
    intro mem
    have := opened.2
    simp [mem] at this
  rw [joined_after] at before
  rcases closed.1 with none_ | seen
  · cases none_
  · rcases List.mem_append.mp seen with seen | seen
    · exact absurd (Or.inr seen) before
    · simpa using seen

/-! ## The refusal -/

/-- The root reads a byte of a Buffer it owns. -/
def ownerByte : Observed → Bool
  | .bufferByteRead 0 _ _ _ => true
  | _ => false

def opening : Observed → Bool
  | .bufferLeased .. => true
  | _ => false

private theorem quiet_prefix {t : List Observed} :
    ∀ {w : Watch}, w.leases = [] → (∀ e ∈ t, isRefusable e = false) → (w.after t).leases = [] := by
  induction t with
  | nil => intro w h _; exact h
  | cons e rest ih =>
    intro w h quiet
    refine ih (w := w.next e) ?_ fun e he => quiet e (List.mem_cons_of_mem _ he)
    have := quiet e List.mem_cons_self
    cases e <;> simp_all [Watch.next, isRefusable]

private theorem split_at {t : List Observed} {i : Nat} {e : Observed} (h : t[i]? = some e) :
    t = t.take i ++ e :: t.drop (i + 1) := by
  obtain ⟨lt, rfl⟩ := List.getElem?_eq_some_iff.mp h
  rw [List.getElem_cons_drop, List.take_append_drop]

/-- **`referenceTrace` refuses a disciplined observation by name**, at its first
opened lease or at a byte the root read before one, and at nothing else. -/
theorem refused_at_a_lease_or_an_owner_byte {t : List Observed} {refusal : Refusal}
    (h : disciplined t = true) (refused : referenceTrace t = .error refusal) :
    ∃ i e, refusal = .unsupportedObservedEvent i ∧ t[i]? = some e ∧
      (opening e = true ∨ ownerByte e = true) ∧
      ∀ j e', t[j]? = some e' → j < i → isRefusable e' = false := by
  obtain ⟨e, here, enc⟩ := refusal_points_at_a_refused_event refused
  have first := refusal_is_the_first refused
  have ok := admitted_at h (split_at here)
  have none_ : (start.after (t.take refusal.index)).leases = [] := by
    refine quiet_prefix rfl fun e' mem => ?_
    obtain ⟨j, lt, rfl⟩ := List.getElem_of_mem mem
    have small : j < refusal.index := by
      have := lt
      simp only [List.length_take] at this
      omega
    refine first j _ ?_ small
    rw [List.getElem_take, List.getElem?_eq_getElem]
  refine ⟨refusal.index, e, ?_, here, ?_, first⟩
  · cases e with
    | result task outcome =>
      cases outcome with
      | encodable _ => simp [encodeEventAt] at enc
      | unrenderable => simp [Watch.admits] at ok
    | _ => simp_all [encodeEventAt]
  · cases e with
    | result task outcome =>
      cases outcome with
      | encodable _ => simp [encodeEventAt] at enc
      | unrenderable => simp [Watch.admits] at ok
    | bufferLeased => exact Or.inl rfl
    | bufferByteRead task buffer index byte =>
      simp only [Watch.admits, Watch.holds, none_, List.any_nil, Bool.false_or, Bool.and_eq_true,
        beq_iff_eq] at ok
      exact Or.inr (by rw [ok.1]; rfl)
    | _ => simp_all [encodeEventAt, Watch.admits, Watch.holds]

/-- **The refusal is at exactly the first lease event**, for every disciplined
observation in which the root read no byte before it. The event there opens the
lease. -/
theorem refused_at_the_first_lease {t : List Observed} {i : Nat} (h : disciplined t = true)
    (first : t.findIdx? isLease = some i) (whole : (t.take i).any ownerByte = false) :
    referenceTrace t = .error (.unsupportedObservedEvent i) ∧
      ∃ c b low high, t[i]? = some (.bufferLeased c b low high) := by
  obtain ⟨lt, lease, before⟩ := List.findIdx?_eq_some_iff_getElem.mp first
  obtain ⟨refusal, refused⟩ := a_lease_carrying_observation_is_refused
    (List.any_eq_true.mpr ⟨_, List.getElem_mem lt, lease⟩)
  obtain ⟨j, e, rfl, here, kind, earliest⟩ := refused_at_a_lease_or_an_owner_byte h refused
  have le : j ≤ i := by
    refine Nat.le_of_not_lt fun gt => ?_
    have := earliest i _ (List.getElem?_eq_getElem lt) gt
    rw [lease_is_refusable lease] at this
    cases this
  have same : j = i := by
    refine Nat.le_antisymm le (Nat.le_of_not_lt fun gt => ?_)
    obtain ⟨ltj, rfl⟩ := List.getElem?_eq_some_iff.mp here
    rcases kind with kind | kind
    · have := before j gt
      cases ev : t[j] <;> simp [ev, opening, isLease] at kind this
    · have : (t.take i).any ownerByte = true :=
        List.any_eq_true.mpr ⟨t[j], List.mem_take_iff_getElem.mpr ⟨j, by omega, rfl⟩, kind⟩
      rw [whole] at this
      cases this
  subst same
  refine ⟨refused, ?_⟩
  have eq : t[j] = e := by simpa [lt] using here
  rcases kind with kind | kind
  · cases e <;> simp [opening] at kind
    exact ⟨_, _, _, _, here⟩
  · rw [eq] at lease
    cases e <;> simp [ownerByte, isLease] at kind lease

/-! ## The rule is the ledger's -/

/-- For a range inside the payload, which the frontend checks and the ledger does
not, `leasable` is the admission of `QCore.TaskLedger`: for a Buffer its owner
holds, with `leases` out, and a holder that has none of them. -/
theorem leasable_is_the_ledgers_rule {l : QCore.TaskLedger.Ledger} {owner b : Nat}
    {holder : QCore.TaskLedger.Holder} {range : Range}
    {leases : List (QCore.TaskLedger.Holder × Range)}
    (state : l.resources.get b = some (.leased owner leases) ∨
      (l.resources.get b = some (.live (.task owner)) ∧ leases = []))
    (new : leases.any (·.1 == holder) = false) (inside : range.high ≤ payloadBytes) :
    (∃ l', l.lease owner holder (b, range) = .ok l') ↔
      leasable (leases.map (·.2)) range = true := by
  have search : leases.find? (fun entry => entry.2.overlaps range) = none ↔
      (leases.map (·.2)).all (fun held => !held.overlaps range) = true := by
    simp [List.find?_eq_none]
  have admit : (∃ l', l.lease owner holder (b, range) = .ok l') ↔
      ¬ range.high ≤ range.low ∧ ¬ maxWriters ≤ leases.length ∧
        leases.find? (fun entry => entry.2.overlaps range) = none := by
    unfold QCore.TaskLedger.Ledger.lease
    by_cases empty : range.high ≤ range.low
    · simp [empty]
    · by_cases many : maxWriters ≤ leases.length
      · rcases state with state | ⟨state, rfl⟩
        · simp [empty, state, many]
        · simp [maxWriters] at many
      · cases found : leases.find? (fun entry => entry.2.overlaps range) with
        | some held =>
          rcases state with state | ⟨state, rfl⟩
          · simp [empty, state, many, found]
          · simp at found
        | none =>
          rcases state with state | ⟨state, rfl⟩
          · simp [empty, state, many, found, new]
          · simp [empty, state, maxWriters]
  rw [admit, search]
  simp only [leasable, Bool.and_eq_true, decide_eq_true_eq, inside, and_true, List.length_map,
    Nat.not_le, and_assoc]

/-! ## The discipline refuses each defect -/

/-- One lease of the bytes 0 and 1, with `during` while it is out. -/
def oneLeaseRun (during : List Observed) : List Observed :=
  [.bufferAllocated 0 1 7, .spawn 1 0, .bufferLeased 1 1 0 2] ++ during ++
    [.result 1 (.encodable .unit), .join 1, .bufferLeaseReturned 1 1, .bufferDropped 0 1,
      .result 0 (.encodable .unit)]

/-- The run is disciplined as it stands and with an access inside the lease; it is
not once the owner reads or releases the Buffer or a byte of it, the child leaves
its range, another child uses a byte, or a second lease shares one. Nor is a run
that returns the lease before the join, or never. -/
theorem defective_runs_are_not_disciplined :
    disciplined (oneLeaseRun []) = true ∧
    disciplined (oneLeaseRun [.bufferByteWritten 1 1 1 9]) = true ∧
    disciplined (oneLeaseRun [.bufferRead 0 1 7]) = false ∧
    disciplined (oneLeaseRun [.bufferByteRead 0 1 3 0]) = false ∧
    disciplined (oneLeaseRun [.bufferDropped 0 1]) = false ∧
    disciplined (oneLeaseRun [.bufferByteWritten 1 1 2 9]) = false ∧
    disciplined (oneLeaseRun [.bufferByteRead 2 1 0 7]) = false ∧
    disciplined (oneLeaseRun [.spawn 2 0, .bufferLeased 2 1 1 3, .join 2,
      .bufferLeaseReturned 2 1]) = false ∧
    disciplined [.bufferAllocated 0 1 7, .spawn 1 0, .bufferLeased 1 1 0 2,
      .bufferLeaseReturned 1 1, .join 1, .result 0 (.encodable .unit)] = false ∧
    disciplined [.bufferAllocated 0 1 7, .spawn 1 0, .bufferLeased 1 1 0 2, .join 1,
      .result 0 (.encodable .unit)] = false := by
  decide

end QCore.TaskLeaseDiscipline
