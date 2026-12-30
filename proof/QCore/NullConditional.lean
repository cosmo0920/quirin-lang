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
# The null property's conditional reading (card OTEL-PROTO-NULL-CONDITIONAL-READING)

Gateway rule 93; the Lean model of `qcore_core::null_conditional`, bound to
it by the shared vectors below (`crates/qcore-core/tests/null_conditional.rs`
reads them from this text).

* **Facts** hold on every reaching path: `index < count` with a nonnegative
  index, `0 < count`, a discriminant equal to a number, a non-NULL member.
  A fact is judged in a `World` that interprets every place (`Key`): an
  integer value and a pointer value. The must-join keeps a fact only when
  both paths carry it (`join_sound`); a write to a variable keeps exactly the
  facts not naming it (`writeVariable_sound`); a call or memory store keeps
  the facts on variables and the persistent ones, those inside a marked
  message, under the premise that no write reaches an unpacked message
  (`writeMemory_sound`); a store into a protocol record keeps only the facts
  on variables (`forgetProtocol_sound`).
* **Marks** say what a pointer is: `message` (NULL or an unpacked message) or
  `array c` (the element array of a repeated message field of an unpacked
  message whose count is the place `c`). `WellFormed` is protobuf-c's unpack
  postcondition over a `Heap` (the premise on the C runtime, as in
  `QCore.OtelProtoObligations`), closed under children: the elements below a
  repeated field's count and its array under a positive count, the selected
  oneof member and a present singular member are non-NULL and unpacked.
* **Readings** (`memberReading`, `elementReading`, `arrayBase`) are sound
  under `WellFormed` when the keys denote the heap's places
  (`element_reading_sound`, `array_base_sound`, `singular_reading_sound`,
  `repeated_reading_sound`, `selected_reading_sound`); an unmarked value
  reads nothing (`unmarked_reads_nothing`).
* **Discharge** of a `quant wellformed` precondition at a call establishes
  the callee's entry mark (`discharged_sound`).
* A signed index converted to the count's unsigned type stands for a
  nonnegative one when the count is below half the unsigned range
  (`converted_index_nonnegative`).
-/

namespace QCore.NullConditional

/-- A place a fact names (the walk keys it as a string; any decidable name
serves the model). -/
abbrev Key := Nat

inductive Mark where
  | message
  | array (count : Key)
  | bytes (len : Key)
  deriving DecidableEq, Repr

inductive Fact where
  | below (index count : Key)
  | positive (count : Key)
  | case_ (place : Key) (number : Int)
  | present (member : Key)
  deriving DecidableEq, Repr

/-- The places a fact names. -/
def Fact.places : Fact → List Key
  | .below i c => [i, c]
  | .positive c => [c]
  | .case_ k _ => [k]
  | .present m => [m]

/-- Facts with their persistence (inside a marked message). -/
abbrev Facts := List (Fact × Bool)

def holds (fs : Facts) (f : Fact) : Bool := fs.any (fun p => p.1 == f)

/-- The must-join of two reaching paths. -/
def join (a b : Facts) : Facts :=
  a.filterMap (fun p => if holds b p.1 then some (p.1, p.2 && (b.find? (fun q => q.1 == p.1)).any (·.2)) else none)

/-- A write to the variable `x`: `names k x` decides whether a place names it. -/
def writeVariable (names : Key → Bool) (fs : Facts) : Facts :=
  fs.filter (fun p => !(p.1.places.any names))

/-- A call or a store to memory: `isVar` decides a whole-variable place. -/
def writeMemory (isVar : Key → Bool) (fs : Facts) : Facts :=
  fs.filter (fun p => p.2 || p.1.places.all isVar)

/-- A store into a protocol message record. -/
def forgetProtocol (isVar : Key → Bool) (fs : Facts) : Facts :=
  fs.filter (fun p => p.1.places.all isVar)

/-! ## Facts in a world -/

structure World where
  val : Key → Int
  ptr : Key → Option Nat

def Fact.sat (w : World) : Fact → Prop
  | .below i c => 0 ≤ w.val i ∧ w.val i < w.val c
  | .positive c => 0 < w.val c
  | .case_ k n => w.val k = n
  | .present m => (w.ptr m).isSome

def sat (w : World) (fs : Facts) : Prop := ∀ p ∈ fs, p.1.sat w

theorem holds_mem {fs : Facts} {f : Fact} (h : holds fs f = true) : ∃ b, (f, b) ∈ fs := by
  unfold holds at h
  obtain ⟨p, hp, he⟩ := List.any_eq_true.mp h
  have : p.1 = f := by simpa using he
  exact ⟨p.2, by cases p; simp_all⟩

theorem join_mem {a b : Facts} {p : Fact × Bool} (h : p ∈ join a b) :
    (∃ x, (p.1, x) ∈ a) ∧ (∃ y, (p.1, y) ∈ b) := by
  unfold join at h
  obtain ⟨q, hq, hs⟩ := List.mem_filterMap.mp h
  by_cases hb : holds b q.1 = true
  · simp [hb] at hs
    subst hs
    exact ⟨⟨q.2, by cases q; simpa using hq⟩, holds_mem hb⟩
  · simp [hb] at hs

/-- A fact after the join holds on whichever path reached. -/
theorem join_sound (w : World) (a b : Facts) (h : sat w a ∨ sat w b) : sat w (join a b) := by
  intro p hp
  obtain ⟨⟨x, hx⟩, ⟨y, hy⟩⟩ := join_mem hp
  rcases h with ha | hb
  · exact ha (p.1, x) hx
  · exact hb (p.1, y) hy

/-- A write to a variable: a world that changed only places naming it keeps
every fact the write kept. -/
theorem writeVariable_sound (names : Key → Bool) (w w' : World) (fs : Facts)
    (hsame : ∀ k, names k = false → w.val k = w'.val k ∧ w.ptr k = w'.ptr k)
    (h : sat w fs) : sat w' (writeVariable names fs) := by
  intro p hp
  unfold writeVariable at hp
  obtain ⟨hmem, hkeep⟩ := List.mem_filter.mp hp
  have hnot : ∀ k ∈ p.1.places, names k = false := by
    intro k hk
    have hany : (p.1.places.any names) = false := by simpa using hkeep
    have := List.any_eq_false.mp hany k hk
    simpa using this
  have hp1 := h p hmem
  cases hf : p.1 with
  | below i c =>
    rw [hf] at hp1 hnot
    simp [Fact.places] at hnot
    simp only [Fact.sat] at hp1 ⊢
    rw [← (hsame i hnot.1).1, ← (hsame c hnot.2).1]; exact hp1
  | positive c =>
    rw [hf] at hp1 hnot
    simp [Fact.places] at hnot
    simp only [Fact.sat] at hp1 ⊢
    rw [← (hsame c hnot).1]; exact hp1
  | case_ k n =>
    rw [hf] at hp1 hnot
    simp [Fact.places] at hnot
    simp only [Fact.sat] at hp1 ⊢
    rw [← (hsame k hnot).1]; exact hp1
  | present m =>
    rw [hf] at hp1 hnot
    simp [Fact.places] at hnot
    simp only [Fact.sat] at hp1 ⊢
    rw [← (hsame m hnot).2]; exact hp1

/-- Every place of a fact unchanged keeps it. -/
theorem fact_kept (w w' : World) (f : Fact)
    (hsame : ∀ k ∈ f.places, w.val k = w'.val k ∧ w.ptr k = w'.ptr k)
    (h : f.sat w) : f.sat w' := by
  cases f with
  | below i c =>
    simp [Fact.places] at hsame
    simp only [Fact.sat] at h ⊢
    rw [← hsame.1.1, ← hsame.2.1]; exact h
  | positive c =>
    simp [Fact.places] at hsame
    simp only [Fact.sat] at h ⊢
    rw [← hsame.1]; exact h
  | case_ k n =>
    simp [Fact.places] at hsame
    simp only [Fact.sat] at h ⊢
    rw [← hsame.1]; exact h
  | present m =>
    simp [Fact.places] at hsame
    simp only [Fact.sat] at h ⊢
    rw [← hsame.2]; exact h

/-- A call or a memory store changes no variable place and (the premise that
no write reaches an unpacked message) no place of a persistent fact: every
fact the write kept still holds. -/
theorem writeMemory_sound (isVar : Key → Bool) (w w' : World) (fs : Facts)
    (hvars : ∀ k, isVar k = true → w.val k = w'.val k ∧ w.ptr k = w'.ptr k)
    (hpersist : ∀ p ∈ fs, p.2 = true → ∀ k ∈ p.1.places, w.val k = w'.val k ∧ w.ptr k = w'.ptr k)
    (h : sat w fs) : sat w' (writeMemory isVar fs) := by
  intro p hp
  unfold writeMemory at hp
  obtain ⟨hmem, hkeep⟩ := List.mem_filter.mp hp
  apply fact_kept w w' p.1 _ (h p hmem)
  intro k hk
  rcases Bool.or_eq_true_iff.mp hkeep with hpers | hall
  · exact hpersist p hmem hpers k hk
  · exact hvars k (List.all_eq_true.mp hall k hk)

/-- A store into a protocol record changes no variable place: the facts on
variables still hold. -/
theorem forgetProtocol_sound (isVar : Key → Bool) (w w' : World) (fs : Facts)
    (hvars : ∀ k, isVar k = true → w.val k = w'.val k ∧ w.ptr k = w'.ptr k)
    (h : sat w fs) : sat w' (forgetProtocol isVar fs) := by
  intro p hp
  unfold forgetProtocol at hp
  obtain ⟨hmem, hall⟩ := List.mem_filter.mp hp
  exact fact_kept w w' p.1 (fun k hk => hvars k (List.all_eq_true.mp hall k hk)) (h p hmem)

/-! ## Marks, the unpack postcondition and the readings -/

/-- The unpacked messages of one run and their pointer members. A message
is named by a positive number; a field by a number. -/
structure Heap where
  unpacked : Nat → Prop
  /-- A singular message member (`none`: NULL). -/
  sub : Nat → Nat → Option Nat
  /-- A repeated message member's array pointer and its element count. -/
  arr : Nat → Nat → Option Nat
  count : Nat → Nat → Int
  /-- The element at an index of an array. -/
  elem : Nat → Int → Option Nat
  /-- The oneof discriminant governing a member, and the member's number. -/
  caseOf : Nat → Nat → Int
  number : Nat → Int
  member : Nat → Nat → Option Nat
  /-- A singular string member (`none`: NULL). -/
  str : Nat → Nat → Option Nat
  /-- A oneof string member (`none`: NULL). -/
  strMember : Nat → Nat → Option Nat
  /-- A singular bytes member's `data` pointer and its `len`. -/
  bytesData : Nat → Nat → Option Nat
  bytesLen : Nat → Nat → Int
  /-- A oneof bytes member's `data` pointer and its `len`. -/
  bytesMemberData : Nat → Nat → Option Nat
  bytesMemberLen : Nat → Nat → Int

/-- protobuf-c's unpack postcondition, closed under children (the premise on
the vendored runtime). -/
structure WellFormed (h : Heap) : Prop where
  elements : ∀ m f i, h.unpacked m → 0 ≤ i → i < h.count m f →
    ∃ a e, h.arr m f = some a ∧ h.elem a i = some e ∧ h.unpacked e
  array : ∀ m f, h.unpacked m → 0 < h.count m f → ∃ a, h.arr m f = some a
  singular : ∀ m f s, h.unpacked m → h.sub m f = some s → h.unpacked s
  selected : ∀ m f, h.unpacked m → h.caseOf m f = h.number f →
    ∃ v, h.member m f = some v ∧ h.unpacked v
  string_ : ∀ m f, h.unpacked m → ∃ s, h.str m f = some s
  selected_string : ∀ m f, h.unpacked m → h.caseOf m f = h.number f →
    ∃ s, h.strMember m f = some s
  bytes_data : ∀ m f, h.unpacked m → 0 < h.bytesLen m f →
    ∃ d, h.bytesData m f = some d
  selected_bytes_data : ∀ m f, h.unpacked m → h.caseOf m f = h.number f →
    0 < h.bytesMemberLen m f → ∃ d, h.bytesMemberData m f = some d

/-- What a mark says of a pointer value in a world. -/
def Mark.sat (h : Heap) (w : World) (v : Option Nat) : Mark → Prop
  | .message => v = none ∨ ∃ n, v = some n ∧ h.unpacked n
  | .array c => ∃ m f, h.unpacked m ∧ v = h.arr m f ∧ w.val c = h.count m f
  | .bytes l =>
    (∃ m f, h.unpacked m ∧ v = h.bytesData m f ∧ w.val l = h.bytesLen m f) ∨
    (∃ m f, h.unpacked m ∧ h.caseOf m f = h.number f ∧
      v = h.bytesMemberData m f ∧ w.val l = h.bytesMemberLen m f)

/-- How a marked message's member is laid out: the keys of its count and
discriminant. -/
inductive Field where
  | singular
  | repeated (count : Key)
  | member (place : Key) (number : Int)
  | string
  | stringMember (place : Key) (number : Int)
  | bytes (len : Key)
  | bytesMember (place : Key) (number : Int) (len : Key)
  | other
  deriving DecidableEq, Repr

inductive Why where
  | present
  | array
  | selected
  | element
  | string
  | bytesData
  deriving DecidableEq, Repr

structure Reading where
  nonNull : Option Why
  mark : Option Mark
  deriving DecidableEq, Repr

def positive (c : Key) (fs : Facts) : Bool :=
  fs.any (fun p => match p.1 with
    | .positive c' => c' == c
    | .below _ c' => c' == c
    | _ => false)

def memberReading (base : Option Mark) (field : Field) (key : Key) (fs : Facts) : Reading :=
  if base != some .message then ⟨none, none⟩ else
  match field with
  | .singular => ⟨if holds fs (.present key) then some .present else none, some .message⟩
  | .repeated c => ⟨if positive c fs then some .array else none, some (.array c)⟩
  | .member k n => if holds fs (.case_ k n) then ⟨some .selected, some .message⟩ else ⟨none, none⟩
  | .string => ⟨some .string, none⟩
  | .stringMember k n => if holds fs (.case_ k n) then ⟨some .string, none⟩ else ⟨none, none⟩
  | .bytes l => ⟨none, some (.bytes l)⟩
  | .bytesMember k n l => if holds fs (.case_ k n) then ⟨none, some (.bytes l)⟩ else ⟨none, none⟩
  | .other => ⟨none, none⟩

def elementReading (array : Option Mark) (index : Key) (fs : Facts) : Reading :=
  match array with
  | some (.array c) => if holds fs (.below index c) then ⟨some .element, some .message⟩ else ⟨none, none⟩
  | _ => ⟨none, none⟩

def bytesDataReading (bytes : Option Mark) (fs : Facts) : Reading :=
  match bytes with
  | some (.bytes l) => if positive l fs then ⟨some .bytesData, none⟩ else ⟨none, none⟩
  | _ => ⟨none, none⟩

def arrayBase (array : Option Mark) (fs : Facts) : Bool :=
  match array with
  | some (.array c) => positive c fs
  | _ => false

inductive Form where
  | message
  | array (count : Nat)
  deriving DecidableEq, Repr

def discharged (form : Form) (actual : Option Mark) (actualNull : Bool) (countActual : Option Key) : Bool :=
  match form with
  | .message => actual == some .message || actualNull
  | .array _ => match actual, countActual with
    | some (.array c), some c' => c == c'
    | _, _ => false

/-- An unmarked value reads nothing. -/
theorem unmarked_reads_nothing (field : Field) (key : Key) (fs : Facts) (index : Key) :
    memberReading none field key fs = ⟨none, none⟩ ∧
    elementReading none index fs = ⟨none, none⟩ ∧
    bytesDataReading none fs = ⟨none, none⟩ := by
  simp [memberReading, elementReading, bytesDataReading]

theorem positive_sound (w : World) (fs : Facts) (c : Key) (hs : sat w fs) (hp : positive c fs = true) :
    0 < w.val c := by
  unfold positive at hp
  obtain ⟨p, hmem, hm⟩ := List.any_eq_true.mp hp
  have := hs p hmem
  cases hf : p.1 with
  | positive c' =>
    rw [hf] at hm this; simp at hm; subst hm; exact this
  | below i c' =>
    rw [hf] at hm this; simp at hm; subst hm
    simp only [Fact.sat] at this; omega
  | case_ _ _ => rw [hf] at hm; simp at hm
  | present _ => rw [hf] at hm; simp at hm

theorem holds_sound (w : World) (fs : Facts) (f : Fact) (hs : sat w fs) (h : holds fs f = true) :
    f.sat w := by
  obtain ⟨b, hb⟩ := holds_mem h
  exact hs _ hb

/-- An element below a marked array's count is non-NULL and unpacked. -/
theorem element_reading_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (v : Option Nat) (c i : Key) (hm : (Mark.array c).sat h w v) (hs : sat w fs)
    (hr : (elementReading (some (.array c)) i fs).nonNull = some .element) :
    ∃ a e, v = some a ∧ h.elem a (w.val i) = some e ∧ h.unpacked e := by
  obtain ⟨m, f, hu, hv, hc⟩ := hm
  have hb : holds fs (.below i c) = true := by
    unfold elementReading at hr
    by_cases hh : holds fs (.below i c) = true
    · exact hh
    · simp [hh] at hr
  have hsat := holds_sound w fs _ hs hb
  simp only [Fact.sat] at hsat
  obtain ⟨a, e, ha, he, hue⟩ := hw.elements m f (w.val i) hu hsat.1 (by rw [← hc]; exact hsat.2)
  exact ⟨a, e, by rw [hv, ha], he, hue⟩

/-- A marked array under a positive count is non-NULL. -/
theorem array_base_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (v : Option Nat) (c : Key) (hm : (Mark.array c).sat h w v) (hs : sat w fs)
    (hb : arrayBase (some (.array c)) fs = true) : ∃ a, v = some a := by
  obtain ⟨m, f, hu, hv, hc⟩ := hm
  have hp := positive_sound w fs c hs hb
  obtain ⟨a, ha⟩ := hw.array m f hu (by rw [← hc]; exact hp)
  exact ⟨a, by rw [hv, ha]⟩

/-- A marked message's singular member is marked; tested present, non-NULL. -/
theorem singular_reading_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (m f : Nat) (key : Key) (hu : h.unpacked m) (hkey : w.ptr key = h.sub m f) (hs : sat w fs) :
    Mark.message.sat h w (h.sub m f) ∧
      ((memberReading (some .message) .singular key fs).nonNull = some .present →
        ∃ s, h.sub m f = some s) := by
  constructor
  · cases hsub : h.sub m f with
    | none => exact Or.inl rfl
    | some s => exact Or.inr ⟨s, rfl, hw.singular m f s hu hsub⟩
  · intro hr
    have hp : holds fs (.present key) = true := by
      unfold memberReading at hr
      by_cases hh : holds fs (.present key) = true
      · exact hh
      · simp [hh] at hr
    have hsat := holds_sound w fs _ hs hp
    simp only [Fact.sat] at hsat
    rw [hkey] at hsat
    exact Option.isSome_iff_exists.mp hsat

/-- A marked message's repeated member is an array marked with its count. -/
theorem repeated_reading_sound (h : Heap) (w : World) (m f : Nat) (c : Key)
    (hu : h.unpacked m) (hcount : w.val c = h.count m f) :
    (Mark.array c).sat h w (h.arr m f) :=
  ⟨m, f, hu, rfl, hcount⟩

/-- A marked message's oneof member under its tested case is non-NULL and
unpacked. -/
theorem selected_reading_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (m f : Nat) (k : Key) (n : Int) (hu : h.unpacked m) (hk : w.val k = h.caseOf m f)
    (hn : n = h.number f) (hs : sat w fs)
    (hr : (memberReading (some .message) (.member k n) 0 fs).nonNull = some .selected) :
    ∃ v, h.member m f = some v ∧ h.unpacked v := by
  have hc : holds fs (.case_ k n) = true := by
    unfold memberReading at hr
    by_cases hh : holds fs (.case_ k n) = true
    · exact hh
    · simp [hh] at hr
  have hsat := holds_sound w fs _ hs hc
  simp only [Fact.sat] at hsat
  exact hw.selected m f hu (by rw [← hk, hsat, hn])

/-- Card OTEL-NULL-STRING-BYTES-FACTS: a marked message's singular string
member is non-NULL (`otp_string_nonnull`). -/
theorem string_reading_sound (h : Heap) (hw : WellFormed h) (m f : Nat) (fs : Facts)
    (hu : h.unpacked m)
    (_hr : (memberReading (some .message) .string 0 fs).nonNull = some .string) :
    ∃ s, h.str m f = some s :=
  hw.string_ m f hu

/-- Card OTEL-NULL-STRING-BYTES-FACTS: a marked message's oneof string member
under its tested case is non-NULL (`otp_string_nonnull`). -/
theorem selected_string_reading_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (m f : Nat) (k : Key) (n : Int) (hu : h.unpacked m) (hk : w.val k = h.caseOf m f)
    (hn : n = h.number f) (hs : sat w fs)
    (hr : (memberReading (some .message) (.stringMember k n) 0 fs).nonNull = some .string) :
    ∃ s, h.strMember m f = some s := by
  have hc : holds fs (.case_ k n) = true := by
    unfold memberReading at hr
    by_cases hh : holds fs (.case_ k n) = true
    · exact hh
    · simp [hh] at hr
  have hsat := holds_sound w fs _ hs hc
  simp only [Fact.sat] at hsat
  exact hw.selected_string m f hu (by rw [← hk, hsat, hn])

/-- Card OTEL-NULL-STRING-BYTES-FACTS: a marked message's singular bytes
member is marked with its `len` place. -/
theorem bytes_reading_sound (h : Heap) (w : World) (m f : Nat) (l : Key)
    (hu : h.unpacked m) (hlen : w.val l = h.bytesLen m f) :
    (Mark.bytes l).sat h w (h.bytesData m f) :=
  Or.inl ⟨m, f, hu, rfl, hlen⟩

/-- Card OTEL-NULL-STRING-BYTES-FACTS: a marked message's oneof bytes member
under its tested case is marked with its `len` place. -/
theorem selected_bytes_reading_sound (h : Heap) (w : World) (fs : Facts)
    (m f : Nat) (k l : Key) (n : Int) (hu : h.unpacked m)
    (hk : w.val k = h.caseOf m f) (hn : n = h.number f)
    (hlen : w.val l = h.bytesMemberLen m f) (hs : sat w fs)
    (hr : (memberReading (some .message) (.bytesMember k n l) 0 fs).mark = some (.bytes l)) :
    (Mark.bytes l).sat h w (h.bytesMemberData m f) := by
  have hc : holds fs (.case_ k n) = true := by
    unfold memberReading at hr
    by_cases hh : holds fs (.case_ k n) = true
    · exact hh
    · simp [hh] at hr
  have hsat := holds_sound w fs _ hs hc
  simp only [Fact.sat] at hsat
  exact Or.inr ⟨m, f, hu, by rw [← hk, hsat, hn], rfl, hlen⟩

/-- Card OTEL-NULL-STRING-BYTES-FACTS: a marked bytes member's `data` under a
positive `len` is non-NULL (`otp_bytes_data_iff_length`). -/
theorem bytes_data_reading_sound (h : Heap) (hw : WellFormed h) (w : World) (fs : Facts)
    (v : Option Nat) (l : Key) (hm : (Mark.bytes l).sat h w v) (hs : sat w fs)
    (hr : (bytesDataReading (some (.bytes l)) fs).nonNull = some .bytesData) :
    ∃ d, v = some d := by
  have hp : positive l fs = true := by
    unfold bytesDataReading at hr
    by_cases hh : positive l fs = true
    · exact hh
    · simp [hh] at hr
  have hpos := positive_sound w fs l hs hp
  rcases hm with ⟨m, f, hu, hv, hlen⟩ | ⟨m, f, hu, hcase, hv, hlen⟩
  · obtain ⟨d, hd⟩ := hw.bytes_data m f hu (by rw [← hlen]; exact hpos)
    exact ⟨d, by rw [hv, hd]⟩
  · obtain ⟨d, hd⟩ := hw.selected_bytes_data m f hu hcase (by rw [← hlen]; exact hpos)
    exact ⟨d, by rw [hv, hd]⟩

/-- Card OTEL-NULL-STRING-BYTES-FACTS (fail-closed): without a positive `len`
fact, `bytesDataReading` proves nothing. -/
theorem bytes_data_requires_positive_len (l : Key) (fs : Facts) (hp : positive l fs = false) :
    bytesDataReading (some (.bytes l)) fs = ⟨none, none⟩ := by
  simp [bytesDataReading, hp]

/-- A discharged precondition establishes the callee's entry mark: the
actual's mark (or NULL), and for an array the count formal's value is the
mark's count. -/
theorem discharged_sound (h : Heap) (w : World) (v : Option Nat) :
    (∀ mk, discharged .message mk false none = true → mk = some .message) ∧
    (∀ (c c' : Key) (n : Nat), discharged (.array n) (some (.array c)) false (some c') = true →
      (Mark.array c).sat h w v → (Mark.array c').sat h w v) := by
  constructor
  · intro mk hd
    cases mk with
    | none => simp [discharged] at hd
    | some mk' => cases mk' <;> simp_all [discharged]
  · intro c c' _ hd hm
    have : c = c' := by simpa [discharged] using hd
    subst this; exact hm

/-- A signed index converted to a 64-bit unsigned type and found below a
count under half the range is nonnegative and below it. -/
def toUnsigned (i : Int) : Int := if 0 ≤ i then i else i + 2 ^ 64

theorem converted_index_nonnegative (i c : Int) (hlo : -(2 ^ 63) ≤ i) (hc : c < 2 ^ 63)
    (h : toUnsigned i < c) : 0 ≤ i ∧ i < c := by
  unfold toUnsigned at h
  by_cases hi : 0 ≤ i
  · simp [hi] at h; exact ⟨hi, h⟩
  · simp [hi] at h; omega

/-! ## The NCR formulas

One definition per term of the NCR block (`ncrTerms`) and one theorem per
formula of `docs/reports/otel-proto-null-conditional-reading/formulas.json`
(`formula_<id>`, stated as written in `formulaTable`). A value is a pointer
(`Option Nat`), a place a key. `Layout` says what each member place is and
which message member it denotes (the walk's keying, a premise of the binding);
a `Step` is the walk step after a fact; a `Call` is a `quant wellformed`
site, and the unit's fixpoint keeps a clause only where it was discharged
(`FixpointSound`). -/

/-- The member places of the walk: the message member each denotes (its
base non-NULL and marked), and its layout. -/
structure Layout where
  member : Key → Option (Nat × Nat)
  kind : Key → Field

/-- The walk's keys denote the heap: a singular place holds the sub-message,
a repeated place the array (its count place the count), a oneof place the
member (its discriminant place the discriminant, its number the field's). -/
structure Denotes (h : Heap) (w : World) (l : Layout) : Prop where
  singular : ∀ k m f, l.member k = some (m, f) → l.kind k = .singular → w.ptr k = h.sub m f
  repeated : ∀ k m f c, l.member k = some (m, f) → l.kind k = .repeated c →
    w.ptr k = h.arr m f ∧ w.val c = h.count m f
  oneof : ∀ k m f c n, l.member k = some (m, f) → l.kind k = .member c n →
    w.ptr k = h.member m f ∧ w.val c = h.caseOf m f ∧ n = h.number f

section Formulas

variable (h : Heap) (w : World) (l : Layout)

def ncrMarked (v : Option Nat) : Prop := Mark.message.sat h w v
def ncrArrayMarked (v : Option Nat) (c : Key) : Prop := (Mark.array c).sat h w v
def ncrNonnull (v : Option Nat) : Prop := v.isSome
def ncrVal (k : Key) : Int := w.val k
def ncrElement (v : Option Nat) (i : Key) : Option Nat :=
  match v with
  | some a => h.elem a (w.val i)
  | none => none
def ncrAt (k : Key) : Option Nat := w.ptr k
def ncrInMarked (k : Key) : Prop := ∃ m f, l.member k = some (m, f) ∧ h.unpacked m
def ncrSingular (k : Key) : Prop := l.kind k = .singular
def ncrRepeated (k : Key) : Prop := ∃ c, l.kind k = .repeated c
def ncrMember (k : Key) : Prop := ∃ c n, l.kind k = .member c n
def ncrCountOf (k : Key) : Key :=
  match l.kind k with
  | .repeated c => c
  | _ => k
def ncrCaseOf (k : Key) : Key :=
  match l.kind k with
  | .member c _ => c
  | _ => k
def ncrNumber (k : Key) : Int :=
  match l.kind k with
  | .member _ n => n
  | _ => 0
def ncrPresent (k : Key) : Prop := (w.ptr k).isSome

/-- The mark the walk reads a member place's base with. -/
def baseMark (marked : Key → Bool) (k : Key) : Option Mark :=
  if marked k then some .message else none

/-- A conditional reading gives the value at `k` a proof or a mark; `marked`
is the walk's judgement of the place's base. -/
def ncrReads (marked : Key → Bool) (fs : Facts) (k : Key) : Prop :=
  memberReading (baseMark marked k) (l.kind k) k fs ≠ ⟨none, none⟩

theorem formula_ncr_element_nonnull (hw : WellFormed h) :
    ∀ v i c, (ncrArrayMarked h w v c ∧ (0 ≤ ncrVal w i ∧ ncrVal w i < ncrVal w c)) →
      (ncrNonnull (ncrElement h w v i) ∧ ncrMarked h w (ncrElement h w v i)) := by
  intro v i c ⟨⟨m, f, hu, hv, hc⟩, h0, hlt⟩
  simp only [ncrVal] at h0 hlt
  obtain ⟨a, e, ha, he, hue⟩ := hw.elements m f (w.val i) hu h0 (by rw [← hc]; exact hlt)
  have hv' : v = some a := by rw [hv, ha]
  subst hv'
  simp only [ncrElement, he, ncrNonnull, ncrMarked, Mark.sat]
  exact ⟨rfl, Or.inr ⟨e, rfl, hue⟩⟩

theorem formula_ncr_array_nonnull (hw : WellFormed h) :
    ∀ v c, (ncrArrayMarked h w v c ∧ 0 < ncrVal w c) → ncrNonnull v := by
  intro v c ⟨⟨m, f, hu, hv, hc⟩, hp⟩
  simp only [ncrVal] at hp
  obtain ⟨a, ha⟩ := hw.array m f hu (by rw [← hc]; exact hp)
  simp [ncrNonnull, hv, ha]

theorem formula_ncr_singular_marked (hw : WellFormed h) (hd : Denotes h w l) :
    ∀ k, (ncrInMarked h l k ∧ ncrSingular l k) → ncrMarked h w (ncrAt w k) := by
  intro k ⟨⟨m, f, hm, hu⟩, hs⟩
  have hp := hd.singular k m f hm hs
  simp only [ncrMarked, ncrAt, hp, Mark.sat]
  cases hsub : h.sub m f with
  | none => exact Or.inl rfl
  | some s => exact Or.inr ⟨s, rfl, hw.singular m f s hu hsub⟩

theorem formula_ncr_present_nonnull :
    ∀ k, ((ncrInMarked h l k ∧ ncrSingular l k) ∧ ncrPresent w k) → ncrNonnull (ncrAt w k) := by
  intro k ⟨_, hp⟩
  exact hp

theorem formula_ncr_repeated_array_marked (hd : Denotes h w l) :
    ∀ k, (ncrInMarked h l k ∧ ncrRepeated l k) → ncrArrayMarked h w (ncrAt w k) (ncrCountOf l k) := by
  intro k ⟨⟨m, f, hm, hu⟩, ⟨c, hc⟩⟩
  obtain ⟨hp, hcount⟩ := hd.repeated k m f c hm hc
  simp only [ncrArrayMarked, ncrAt, ncrCountOf, hc, Mark.sat]
  exact ⟨m, f, hu, hp, hcount⟩

theorem formula_ncr_selected_nonnull (hw : WellFormed h) (hd : Denotes h w l) :
    ∀ k, (ncrInMarked h l k ∧ ncrMember l k) →
      (ncrVal w (ncrCaseOf l k) = ncrNumber l k →
        (ncrNonnull (ncrAt w k) ∧ ncrMarked h w (ncrAt w k))) := by
  intro k ⟨⟨m, f, hm, hu⟩, ⟨c, n, hk⟩⟩ heq
  obtain ⟨hp, hcase, hn⟩ := hd.oneof k m f c n hm hk
  simp only [ncrVal, ncrCaseOf, ncrNumber, hk] at heq
  obtain ⟨v, hv, huv⟩ := hw.selected m f hu (by rw [← hcase, heq, hn])
  simp only [ncrNonnull, ncrMarked, ncrAt, hp, hv, Mark.sat]
  exact ⟨rfl, Or.inr ⟨v, rfl, huv⟩⟩

/-- The walk marks a member place's base exactly when the base is marked. -/
theorem formula_ncr_unmarked_reads_nothing (marked : Key → Bool) (fs : Facts)
    (hmark : ∀ k, marked k = true → ncrInMarked h l k) :
    ∀ k, ¬ ncrInMarked h l k → ¬ ncrReads l marked fs k := by
  intro k hk hr
  apply hr
  have hb : marked k = false := by
    cases hm : marked k with
    | false => rfl
    | true => exact absurd (hmark k hm) hk
  simp [baseMark, hb, memberReading]

/-- The walk step after a fact. -/
inductive Step where
  | variable (names : Key → Bool)
  | memory
  | protocol
  | head (entry back : Facts)

def after (isVar : Key → Bool) (before : Facts) : Step → Facts
  | .variable n => writeVariable n before
  | .memory => writeMemory isVar before
  | .protocol => forgetProtocol isVar before
  | .head e b => join e b

variable (namesKey : Key → Key → Bool) (isVar : Key → Bool) (before : Facts) (step : Step)

def ncrNames (f : Fact) (x : Key) : Prop := f.places.any (fun p => namesKey p x) = true
def ncrWritten (x : Key) : Prop := step = .variable (fun p => namesKey p x)
def ncrKept (f : Fact) : Prop := holds (after isVar before step) f = true
def ncrPersistent (f : Fact) : Prop := (f, true) ∈ before
def ncrOnVariables (f : Fact) : Prop := f.places.all isVar = true
def ncrMemoryWrite (_f : Fact) : Prop := step = .memory
def ncrProtocolWrite (_f : Fact) : Prop := step = .protocol
def ncrAtHead (f : Fact) : Prop := (∃ e b, step = .head e b) ∧ ncrKept isVar before step f
def ncrOnEntry (f : Fact) : Prop := ∃ e b, step = .head e b ∧ holds e f = true
def ncrOnBackEdge (f : Fact) : Prop := ∃ e b, step = .head e b ∧ holds b f = true

theorem formula_ncr_write_forgets :
    ∀ f x, (ncrNames namesKey f x ∧ ncrWritten namesKey step x) → ¬ ncrKept isVar before step f := by
  intro f x ⟨hn, hw⟩ hk
  simp only [ncrWritten] at hw
  subst hw
  obtain ⟨b, hb⟩ := holds_mem hk
  simp only [after, writeVariable] at hb
  have := (List.mem_filter.mp hb).2
  simp only [ncrNames] at hn
  simp_all
  obtain ⟨p, hp, hnp⟩ := hn
  have := this p hp
  simp_all

theorem formula_ncr_memory_write_keeps :
    ∀ f, (ncrMemoryWrite step f ∧ ncrKept isVar before step f) →
      (ncrPersistent before f ∨ ncrOnVariables isVar f) := by
  intro f ⟨hm, hk⟩
  simp only [ncrMemoryWrite] at hm
  subst hm
  obtain ⟨b, hb⟩ := holds_mem hk
  simp only [after, writeMemory] at hb
  obtain ⟨hmem, hkeep⟩ := List.mem_filter.mp hb
  rcases Bool.or_eq_true_iff.mp hkeep with hp | hv
  · left; simp at hp; subst hp; exact hmem
  · right; exact hv

theorem formula_ncr_protocol_write_keeps :
    ∀ f, (ncrProtocolWrite step f ∧ ncrKept isVar before step f) → ncrOnVariables isVar f := by
  intro f ⟨hp, hk⟩
  simp only [ncrProtocolWrite] at hp
  subst hp
  obtain ⟨b, hb⟩ := holds_mem hk
  simp only [after, forgetProtocol] at hb
  exact (List.mem_filter.mp hb).2

theorem holds_of_mem {fs : Facts} {f : Fact} {b : Bool} (h : (f, b) ∈ fs) : holds fs f = true := by
  unfold holds
  exact List.any_eq_true.mpr ⟨(f, b), h, by simp⟩

theorem formula_ncr_head_needs_both :
    ∀ f, ncrAtHead isVar before step f → (ncrOnEntry step f ∧ ncrOnBackEdge step f) := by
  intro f ⟨⟨e, b, hs⟩, hk⟩
  simp only [ncrKept, hs, after] at hk
  obtain ⟨x, hx⟩ := holds_mem hk
  obtain ⟨⟨y, hy⟩, ⟨z, hz⟩⟩ := join_mem hx
  exact ⟨⟨e, b, hs, holds_of_mem hy⟩, ⟨e, b, hs, holds_of_mem hz⟩⟩

end Formulas

/-- A `quant wellformed` site: the clause's form, the actual's mark and
NULL-ness, the count actual's place, and whether the unit's fixpoint kept
the clause. -/
structure Call where
  requires : Bool
  form : Form
  actual : Option Mark
  actualNull : Bool
  countActual : Option Key
  kept : Bool

def ncrRequires (s : Call) : Prop := s.requires = true
def ncrDischarges (s : Call) : Prop := discharged s.form s.actual s.actualNull s.countActual = true
def ncrReliedOn (s : Call) : Prop := s.requires = true ∧ s.kept = true
/-- The callee's formal is marked at entry as the clause says. -/
def ncrEntryMarked (s : Call) : Prop :=
  match s.form with
  | .message => s.actual = some .message ∨ s.actualNull = true
  | .array _ => ∃ c, s.actual = some (.array c) ∧ s.countActual = some c

/-- The unit's fixpoint keeps a clause only where every site discharged it. -/
def FixpointSound (sites : List Call) : Prop :=
  ∀ s ∈ sites, s.requires = true → s.kept = true → ncrDischarges s

theorem formula_ncr_undischarged_not_relied_on (sites : List Call) (hf : FixpointSound sites) :
    ∀ s ∈ sites, (ncrRequires s ∧ ¬ ncrDischarges s) → ¬ ncrReliedOn s := by
  intro s hs ⟨hr, hd⟩ ⟨_, hk⟩
  exact hd (hf s hs hr hk)

theorem formula_ncr_discharge_marks_entry :
    ∀ s, (ncrRequires s ∧ ncrDischarges s) → ncrEntryMarked s := by
  intro s ⟨_, hd⟩
  simp only [ncrDischarges] at hd
  simp only [ncrEntryMarked]
  cases hf : s.form with
  | message =>
    rw [hf] at hd
    simp only [discharged] at hd
    cases ha : s.actual with
    | none => rw [ha] at hd; simp at hd; exact Or.inr hd
    | some mk =>
      rw [ha] at hd
      cases mk with
      | message => exact Or.inl rfl
      | array _ => simp at hd; exact Or.inr hd
      | bytes _ => simp at hd; exact Or.inr hd
  | array n =>
    rw [hf] at hd
    simp only [discharged] at hd
    cases ha : s.actual with
    | none => rw [ha] at hd; simp at hd
    | some mk =>
      rw [ha] at hd
      cases mk with
      | message => simp at hd
      | array c =>
        cases hc : s.countActual with
        | none => rw [hc] at hd; simp at hd
        | some c' =>
          rw [hc] at hd
          simp at hd
          exact ⟨c, rfl, by rw [hd]⟩
      | bytes _ => simp at hd

/-! ## The term and formula tables -/

def ncrSorts : List String := ["ncr_value", "ncr_place", "ncr_fact", "ncr_call"]

/-- The Lean definition each term is modelled by. -/
def ncrTerms : List (String × String) := [
  ("ncr_marked", "ncrMarked"),
  ("ncr_array_marked", "ncrArrayMarked"),
  ("ncr_nonnull", "ncrNonnull"),
  ("ncr_val", "ncrVal"),
  ("ncr_element", "ncrElement"),
  ("ncr_at", "ncrAt"),
  ("ncr_in_marked", "ncrInMarked"),
  ("ncr_singular", "ncrSingular"),
  ("ncr_repeated", "ncrRepeated"),
  ("ncr_member", "ncrMember"),
  ("ncr_count_of", "ncrCountOf"),
  ("ncr_case_of", "ncrCaseOf"),
  ("ncr_number", "ncrNumber"),
  ("ncr_present", "ncrPresent"),
  ("ncr_reads", "ncrReads"),
  ("ncr_names", "ncrNames"),
  ("ncr_written", "ncrWritten"),
  ("ncr_kept", "ncrKept"),
  ("ncr_persistent", "ncrPersistent"),
  ("ncr_on_variables", "ncrOnVariables"),
  ("ncr_memory_write", "ncrMemoryWrite"),
  ("ncr_protocol_write", "ncrProtocolWrite"),
  ("ncr_at_head", "ncrAtHead"),
  ("ncr_on_entry", "ncrOnEntry"),
  ("ncr_on_back_edge", "ncrOnBackEdge"),
  ("ncr_requires", "ncrRequires"),
  ("ncr_discharges", "ncrDischarges"),
  ("ncr_relied_on", "ncrReliedOn"),
  ("ncr_entry_marked", "ncrEntryMarked")]

def formulaTable : List (String × String) := [
  ("ncr_element_nonnull", "forall (#v: ncr_value) { forall (#i: ncr_place) { forall (#c: ncr_place) { ((#ncr_array_marked(#v,#c) && (0 <= #ncr_val(#i) && #ncr_val(#i) < #ncr_val(#c))) => (#ncr_nonnull(#ncr_element(#v,#i)) && #ncr_marked(#ncr_element(#v,#i)))) } } }"),
  ("ncr_array_nonnull", "forall (#v: ncr_value) { forall (#c: ncr_place) { ((#ncr_array_marked(#v,#c) && 0 < #ncr_val(#c)) => #ncr_nonnull(#v)) } }"),
  ("ncr_singular_marked", "forall (#k: ncr_place) { ((#ncr_in_marked(#k) && #ncr_singular(#k)) => #ncr_marked(#ncr_at(#k))) }"),
  ("ncr_present_nonnull", "forall (#k: ncr_place) { (((#ncr_in_marked(#k) && #ncr_singular(#k)) && #ncr_present(#k)) => #ncr_nonnull(#ncr_at(#k))) }"),
  ("ncr_repeated_array_marked", "forall (#k: ncr_place) { ((#ncr_in_marked(#k) && #ncr_repeated(#k)) => #ncr_array_marked(#ncr_at(#k),#ncr_count_of(#k))) }"),
  ("ncr_selected_nonnull", "forall (#k: ncr_place) { ((#ncr_in_marked(#k) && #ncr_member(#k)) => (#ncr_val(#ncr_case_of(#k)) == #ncr_number(#k) => (#ncr_nonnull(#ncr_at(#k)) && #ncr_marked(#ncr_at(#k))))) }"),
  ("ncr_unmarked_reads_nothing", "forall (#k: ncr_place) { (!#ncr_in_marked(#k) => !#ncr_reads(#k)) }"),
  ("ncr_write_forgets", "forall (#f: ncr_fact) { forall (#x: ncr_place) { ((#ncr_names(#f,#x) && #ncr_written(#x)) => !#ncr_kept(#f)) } }"),
  ("ncr_memory_write_keeps", "forall (#f: ncr_fact) { ((#ncr_memory_write(#f) && #ncr_kept(#f)) => (#ncr_persistent(#f) || #ncr_on_variables(#f))) }"),
  ("ncr_protocol_write_keeps", "forall (#f: ncr_fact) { ((#ncr_protocol_write(#f) && #ncr_kept(#f)) => #ncr_on_variables(#f)) }"),
  ("ncr_head_needs_both", "forall (#f: ncr_fact) { (#ncr_at_head(#f) => (#ncr_on_entry(#f) && #ncr_on_back_edge(#f))) }"),
  ("ncr_undischarged_not_relied_on", "forall (#s: ncr_call) { ((#ncr_requires(#s) && !#ncr_discharges(#s)) => !#ncr_relied_on(#s)) }"),
  ("ncr_discharge_marks_entry", "forall (#s: ncr_call) { ((#ncr_requires(#s) && #ncr_discharges(#s)) => #ncr_entry_marked(#s)) }")]

theorem the_tables_are_counted :
    formulaTable.length = 13 ∧ ncrTerms.length = 29 ∧ ncrSorts.length = 4 := by
  decide

/-! ## Shared vectors (read by `crates/qcore-core/tests/null_conditional.rs`)

A key `n` is the Rust key `kN`. -/

/-- `(base mark: 0 none, 1 message, 2 array k9; field: 0 singular, 1 repeated
k1, 2 member k2 = 7, 3 other, 4 string, 5 stringMember k2 = 7, 6 bytes k1,
7 bytesMember k2 = 7 len k1; facts: 0 none, 1 present k5, 2 positive k1,
3 case k2 = 7, 4 case k2 = 8) -> (non-null kind, mark: 0 none, 1 message,
2 array k1, 3 bytes k1)` for the member keyed k5. -/
def memberVectors : List (Nat × Nat × Nat × Option Why × Nat) := [
  (0, 0, 1, none, 0),
  (2, 1, 2, none, 0),
  (1, 0, 0, none, 1),
  (1, 0, 1, some .present, 1),
  (1, 1, 0, none, 2),
  (1, 1, 2, some .array, 2),
  (1, 2, 3, some .selected, 1),
  (1, 2, 4, none, 0),
  (1, 3, 1, none, 0),
  (0, 4, 0, none, 0),
  (1, 4, 0, some .string, 0),
  (1, 5, 3, some .string, 0),
  (1, 5, 4, none, 0),
  (0, 6, 2, none, 0),
  (1, 6, 0, none, 3),
  (1, 7, 3, none, 3),
  (1, 7, 4, none, 0)
]

def markOf : Nat → Option Mark
  | 1 => some .message
  | 2 => some (.array 9)
  | _ => none

def fieldOf : Nat → Field
  | 0 => .singular
  | 1 => .repeated 1
  | 2 => .member 2 7
  | 4 => .string
  | 5 => .stringMember 2 7
  | 6 => .bytes 1
  | 7 => .bytesMember 2 7 1
  | _ => .other

def factsOf : Nat → Facts
  | 1 => [(.present 5, true)]
  | 2 => [(.positive 1, false)]
  | 3 => [(.case_ 2 7, true)]
  | 4 => [(.case_ 2 8, true)]
  | _ => []

def resultMark : Nat → Option Mark
  | 1 => some .message
  | 2 => some (.array 1)
  | 3 => some (.bytes 1)
  | _ => none

theorem member_vectors_hold :
    memberVectors.all (fun (b, f, fs, why, m) =>
      memberReading (markOf b) (fieldOf f) 5 (factsOf fs) == ⟨why, resultMark m⟩) = true := by
  decide

/-- `(bytes mark: 0 none, 1 message, 2 array k1, 3 bytes k1; facts: 0 none,
1 positive k1, 2 below k3 k1, 3 positive k2) -> bytes data non-null`. -/
def bytesDataVectors : List (Nat × Nat × Bool) := [
  (0, 1, false),
  (1, 1, false),
  (2, 1, false),
  (3, 0, false),
  (3, 1, true),
  (3, 2, true),
  (3, 3, false)
]

def bytesMarkOf : Nat → Option Mark
  | 1 => some .message
  | 2 => some (.array 1)
  | 3 => some (.bytes 1)
  | _ => none

def bytesFactsOf : Nat → Facts
  | 1 => [(.positive 1, true)]
  | 2 => [(.below 3 1, false)]
  | 3 => [(.positive 2, true)]
  | _ => []

theorem bytes_data_vectors_hold :
    bytesDataVectors.all (fun (m, fs, ok) =>
      ((bytesDataReading (bytesMarkOf m) (bytesFactsOf fs)).nonNull == some .bytesData) == ok) = true := by
  decide

/-- `(array mark: 0 none, 1 message, 2 array k1; facts: 0 none, 1 below k3 k1,
2 below k4 k1, 3 positive k1) -> (element non-null, array base non-null)` for
the index k3. -/
def elementVectors : List (Nat × Nat × Bool × Bool) := [
  (0, 1, false, false),
  (1, 1, false, false),
  (2, 0, false, false),
  (2, 1, true, true),
  (2, 2, false, true),
  (2, 3, false, true)
]

def arrayOf : Nat → Option Mark
  | 1 => some .message
  | 2 => some (.array 1)
  | _ => none

def elementFactsOf : Nat → Facts
  | 1 => [(.below 3 1, false)]
  | 2 => [(.below 4 1, false)]
  | 3 => [(.positive 1, false)]
  | _ => []

theorem element_vectors_hold :
    elementVectors.all (fun (a, fs, e, b) =>
      ((elementReading (arrayOf a) 3 (elementFactsOf fs)).nonNull == some .element) == e &&
        arrayBase (arrayOf a) (elementFactsOf fs) == b) = true := by
  decide

/-- `(form: 0 message, 1 array; actual mark: 0 none, 1 message, 2 array k1;
actual NULL; count actual: 0 none, 1 k1, 2 k2) -> discharged`. -/
def dischargeVectors : List (Nat × Nat × Bool × Nat × Bool) := [
  (0, 1, false, 0, true),
  (0, 0, true, 0, true),
  (0, 0, false, 0, false),
  (0, 2, false, 0, false),
  (1, 2, false, 1, true),
  (1, 2, false, 2, false),
  (1, 2, false, 0, false),
  (1, 1, false, 1, false),
  (1, 0, true, 1, false)
]

def formOf : Nat → Form
  | 1 => .array 1
  | _ => .message

def countOf : Nat → Option Key
  | 1 => some 1
  | 2 => some 2
  | _ => none

theorem discharge_vectors_hold :
    dischargeVectors.all (fun (f, a, n, c, d) =>
      discharged (formOf f) (arrayOf a) n (countOf c) == d) = true := by
  decide

end QCore.NullConditional
