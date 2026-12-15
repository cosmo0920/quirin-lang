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
# A typedef name recorded twice composes only to one exact reading (card FQ-44)

Follow-up **ABI-DUPLICATE-TYPEDEF-READING**. The declared-ABI reader
(`crates/qcore-c-gateway/src/legacy_declared_abi.rs`, `read_typedefs`)
recorded a name typedef'd twice to different target words as unresolved, so
librdkafka's `rd_kafka_error_new_v(…, va_list ap)` was withdrawn with
`abi-unreadable-declaration`: its units carry glibc's
`typedef __gnuc_va_list va_list;` beside Clang's
`typedef __builtin_va_list va_list;`, and `__gnuc_va_list` is itself
`__builtin_va_list`.

`QCore.TypedefProjection.record` stays the rule for a recording that repeats
an earlier one exactly. This module models what the card adds for **distinct**
recordings: each is resolved fully (`exact_reading`, `fold` here) and the name
composes (`compose_duplicate_readings`, `compose` here) only when every
recording resolves to one exact specifier spelling and pointer depth.

## What is proved

* **Composition is sound** (`a_composed_reading_is_every_recordings_reading`):
  when `compose` answers, every recording resolved to exactly that spelling.
  An exact spelling reinterprets no word, so it names the same C type on LP64
  and LLP64 alike.
* **Everything else refuses**: no recording, any unread recording
  (`an_unread_recording_refuses`), any recording that resolves to a shape
  without type identity — an untagged aggregate or any other committed shape
  (`a_shape_recording_refuses`) — and two recordings that disagree
  (`disagreeing_recordings_refuse`), which is how a block-scope typedef
  shadowing the name with another type is read, since the reader does not
  distinguish scopes.
* **Agreement composes** (`agreeing_recordings_compose`), with the measured
  witness (`the_va_list_pair_composes`), so the admission is not vacuous.
* **Folding a pointer never manufactures a spelling**
  (`a_folded_reading_is_spelled_only_from_a_spelling`): a pointer to a shape
  stays a shape or becomes unread, and a pointer to anything else unread.
* **The widening only adds** (`the_widening_only_adds`): the reader before the
  card refused every pair of distinct recordings, so every answer now given
  was a refusal before and no earlier reading changed.

* **An unrecognised recording refuses** (card
  ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING, `an_unrecognised_recording_refuses`): a
  typedef body the reader does not recognise (`typedef int k_t[4];`, a
  declarator list) is now recorded as unread rather than skipped, so a
  block-scope one refuses a readable file-scope recording of the same name.
  `recording_only_withdraws` states the change only removes answers, and
  `a_recognised_list_reads_as_before` that a unit without such a body reads
  exactly as before.

## What this is not

A model of the reader's *decision*, not an extraction of the Rust token scanner
(trust boundary 28). Single-source decision vectors in
`crates/qcore-c-gateway/tests/vectors/duplicate_typedef_reading.vectors.json`
bind `composeTwo` and `readShadowed` to `declared_abi_census` in
`crates/qcore-c-gateway/tests/loader_abi.rs`.
-/

namespace QCore.DuplicateTypedefReading

/-- The fully resolved reading of one typedef recording (`exact_reading`).
`spelled` is a `TypedefTarget::Declarator`: an exact specifier spelling,
identified opaquely, under `stars` pointer levels. -/
inductive Exact where
  | spelled (spelling : Nat) (stars : Nat)
  | aggregate (stars : Nat)
  | otherShape
  | unread
  deriving DecidableEq, Repr

/-- Folding a further `outer` pointer levels onto a resolved link. -/
def fold : Exact → Nat → Exact
  | e, 0 => e
  | .spelled w k, s + 1 => .spelled w (k + s + 1)
  | .aggregate k, s + 1 => .aggregate (k + s + 1)
  | _, _ + 1 => .unread

/-- `compose_duplicate_readings`: the one exact spelling every recording
resolves to, or `none`. -/
def compose : List Exact → Option (Nat × Nat)
  | [] => none
  | .spelled w k :: rest =>
      if rest.all (fun r => decide (r = .spelled w k)) then some (w, k) else none
  | _ :: _ => none

/-! ### Composition is sound -/

theorem a_composed_reading_is_every_recordings_reading
    (rs : List Exact) (w k : Nat) (h : compose rs = some (w, k)) :
    ∀ r ∈ rs, r = .spelled w k := by
  cases rs with
  | nil => simp [compose] at h
  | cons e rest =>
      cases e with
      | spelled w' k' =>
          simp only [compose] at h
          split at h
          · rename_i hall
            cases h
            intro r hr
            rcases List.mem_cons.mp hr with hr | hr
            · exact hr
            · simpa using List.all_eq_true.mp hall r hr
          · cases h
      | aggregate _ => simp [compose] at h
      | otherShape => simp [compose] at h
      | unread => simp [compose] at h

/-! ### Everything else refuses -/

theorem no_recording_refuses : compose [] = none := rfl

theorem an_unread_recording_refuses (rs : List Exact) (h : Exact.unread ∈ rs) :
    compose rs = none := by
  cases hc : compose rs with
  | none => rfl
  | some p =>
      have := a_composed_reading_is_every_recordings_reading rs p.1 p.2 (by simpa using hc)
      exact absurd (this _ h) (by simp)

theorem a_shape_recording_refuses (rs : List Exact) (e : Exact)
    (hs : ∀ w k, e ≠ .spelled w k) (h : e ∈ rs) : compose rs = none := by
  cases hc : compose rs with
  | none => rfl
  | some p =>
      have := a_composed_reading_is_every_recordings_reading rs p.1 p.2 (by simpa using hc)
      exact absurd (this _ h) (hs p.1 p.2)

theorem disagreeing_recordings_refuse (rs : List Exact) (a b : Exact)
    (ha : a ∈ rs) (hb : b ∈ rs) (hne : a ≠ b) : compose rs = none := by
  cases hc : compose rs with
  | none => rfl
  | some p =>
      have h := a_composed_reading_is_every_recordings_reading rs p.1 p.2 (by simpa using hc)
      exact absurd ((h a ha).trans (h b hb).symm) hne

/-! ### Agreement composes -/

theorem agreeing_recordings_compose (w k n : Nat) :
    compose (List.replicate (n + 1) (.spelled w k)) = some (w, k) := by
  simp [List.replicate_succ, compose]

/-- `va_list` through `__gnuc_va_list` and `va_list` directly: both resolve to
the builtin's spelling (`0` here) at no pointer level. -/
theorem the_va_list_pair_composes :
    compose [fold (.spelled 0 0) 0, .spelled 0 0] = some (0, 0) := by decide

/-! ### Folding a pointer never manufactures a spelling -/

theorem a_folded_reading_is_spelled_only_from_a_spelling (e : Exact) (s w k : Nat)
    (h : fold e s = .spelled w k) : ∃ w' k', e = .spelled w' k' := by
  cases s with
  | zero => exact ⟨w, k, by simpa [fold] using h⟩
  | succ s =>
      cases e with
      | spelled w' k' => exact ⟨w', k', rfl⟩
      | aggregate k' => simp [fold] at h
      | otherShape => simp [fold] at h
      | unread => simp [fold] at h

theorem a_pointer_to_a_shape_never_composes (rs : List Exact) (s : Nat)
    (h : fold .otherShape (s + 1) ∈ rs) : compose rs = none :=
  an_unread_recording_refuses rs (by simpa [fold] using h)

/-! ### The widening only adds -/

/-- The reader before the card: distinct recordings of one name never
composed. -/
def composeBase : List Exact → Option (Nat × Nat) := fun _ => none

theorem the_widening_only_adds (rs : List Exact) (p : Nat × Nat)
    (h : composeBase rs = some p) : compose rs = some p := by
  simp [composeBase] at h

/-! ### The decision table the Rust binding replays -/

/-- How one recording of the binding's `k_t` resolves. -/
inductive ReadingKind where
  | vaList
  | uint
  | aggregate
  | unread
  deriving DecidableEq, Repr

/-- What the census reads for `k_t` after two distinct recordings. -/
inductive Outcome where
  | vaList
  | uint
  | refused
  deriving DecidableEq, Repr

def kindExact : ReadingKind → Exact
  | .vaList => .spelled 0 0
  | .uint => .spelled 1 0
  | .aggregate => .aggregate 0
  | .unread => .unread

def outcomeOf : Option (Nat × Nat) → Outcome
  | some (0, 0) => .vaList
  | some (1, 0) => .uint
  | _ => .refused

/-- Two distinct recordings of one name, as the binding writes them. -/
def composeTwo (first second : ReadingKind) : Outcome :=
  outcomeOf (compose [kindExact first, kindExact second])

theorem compose_two_composes_only_agreement (a b : ReadingKind)
    (h : composeTwo a b ≠ .refused) : a = b := by
  cases a <;> cases b <;> simp_all [composeTwo, kindExact, compose, outcomeOf]

theorem compose_two_refuses_every_shape (a : ReadingKind) :
    composeTwo a .aggregate = .refused ∧ composeTwo .aggregate a = .refused
      ∧ composeTwo a .unread = .refused ∧ composeTwo .unread a = .refused := by
  cases a <;> decide

/-! ### An unrecognised recording refuses (card ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING) -/

/-- One `typedef` body of a name, as `read_typedefs` meets it: a shape
`read_typedef_declarator` commits to, resolved, or one it does not
recognise. -/
inductive Body where
  | recognised (e : Exact)
  | unrecognised
  deriving DecidableEq, Repr

/-- The recordings of a name since the card: an unrecognised body is an
unread recording (`unread_typedef_names`). -/
def record : List Body → List Exact
  | [] => []
  | .recognised e :: rest => e :: record rest
  | .unrecognised :: rest => .unread :: record rest

/-- The recordings before the card: an unrecognised body was skipped. -/
def recordBase : List Body → List Exact
  | [] => []
  | .recognised e :: rest => e :: recordBase rest
  | .unrecognised :: rest => recordBase rest

/-- What the reader reads for a name: one recording is its own reading unless
it is unread; more go through `compose`. -/
def readName : List Exact → Option Exact
  | [] => none
  | [e] => if e = .unread then none else some e
  | rs => (compose rs).map fun p => .spelled p.1 p.2

theorem an_unread_reading_refuses (rs : List Exact) (h : Exact.unread ∈ rs) :
    readName rs = none := by
  match rs, h with
  | [e], h =>
      have : e = .unread := (List.mem_singleton.mp h).symm
      simp [readName, this]
  | e₁ :: e₂ :: rest, h =>
      simp only [readName, an_unread_recording_refuses _ h, Option.map_none]

theorem record_keeps_an_unrecognised_body (bs : List Body)
    (h : Body.unrecognised ∈ bs) : Exact.unread ∈ record bs := by
  induction bs with
  | nil => simp at h
  | cons b rest ih =>
      cases b with
      | recognised e =>
          rcases List.mem_cons.mp h with h | h
          · cases h
          · exact List.mem_cons_of_mem _ (ih h)
      | unrecognised => exact List.mem_cons_self

/-- The card's statement: a name with any unrecognised body is never read. -/
theorem an_unrecognised_recording_refuses (bs : List Body)
    (h : Body.unrecognised ∈ bs) : readName (record bs) = none :=
  an_unread_reading_refuses _ (record_keeps_an_unrecognised_body bs h)

theorem a_recognised_list_reads_as_before (bs : List Body)
    (h : Body.unrecognised ∉ bs) : record bs = recordBase bs := by
  induction bs with
  | nil => rfl
  | cons b rest ih =>
      cases b with
      | recognised e =>
          simp only [record, recordBase]
          rw [ih (fun hr => h (List.mem_cons_of_mem _ hr))]
      | unrecognised => exact absurd List.mem_cons_self h

/-- The change only withdraws: every reading given now was given before. -/
theorem recording_only_withdraws (bs : List Body) (e : Exact)
    (h : readName (record bs) = some e) : readName (recordBase bs) = some e := by
  by_cases hu : Body.unrecognised ∈ bs
  · rw [an_unrecognised_recording_refuses bs hu] at h
    cases h
  · rwa [← a_recognised_list_reads_as_before bs hu]

/-! ### The decision table the Rust binding replays -/

/-- The file-scope recording of the binding's `k_t`. -/
inductive FileScope where
  | vaList
  | uint
  | unread
  deriving DecidableEq, Repr

/-- A block-scope typedef of `k_t` beside it. -/
inductive Shadow where
  | absent
  | arrayTypedef
  | declaratorList
  deriving DecidableEq, Repr

def fileExact : FileScope → Exact
  | .vaList => .spelled 0 0
  | .uint => .spelled 1 0
  | .unread => .unread

def shadowBodies : Shadow → List Body
  | .absent => []
  | .arrayTypedef => [.unrecognised]
  | .declaratorList => [.unrecognised]

def readOutcome : Option Exact → Outcome
  | some (.spelled 0 0) => .vaList
  | some (.spelled 1 0) => .uint
  | _ => .refused

/-- The file-scope recording followed by the block-scope one. -/
def readShadowed (file : FileScope) (shadow : Shadow) : Outcome :=
  readOutcome (readName (record (.recognised (fileExact file) :: shadowBodies shadow)))

theorem read_shadowed_refuses_every_unrecognised_shadow (file : FileScope)
    (shadow : Shadow) (h : shadow ≠ .absent) : readShadowed file shadow = .refused := by
  cases file <;> cases shadow <;> simp_all <;> decide

theorem read_shadowed_keeps_the_plain_reading :
    readShadowed .vaList .absent = .vaList ∧ readShadowed .uint .absent = .uint := by
  decide

end QCore.DuplicateTypedefReading
