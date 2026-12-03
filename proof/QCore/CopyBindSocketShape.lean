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

/-! The copy bind and `source.socket.v1`'s creation form told apart by a
**token** (card `COPY-BIND-SOCKET-SHAPE-COLLISION`).

`let NAME = NAME;` is the copy bind (and the task and scalar-call routes'
value bind); `let NAME = tcp;` / `let NAME = udp;` is the socket route's
creation form. Before the card the only thing that told them apart was the
route a module reached, and a module that **bound** a transport word had one
statement read as a creation by the import gate and as a copy of the binding
by three other routes.

The card's guard has two halves, both modelled here:

* **The reader half** (`crates/qcore-frontend/src/source_std_buffer.rs`'s copy
  arm, `copy_bind_shape::is_creation_word`): the buffer route's copy bind
  reads a source only when it is not a transport word, so the socket reader
  and the copy reader claim **disjoint** sets of sources
  (`the_readers_claim_disjoint_sources`) that together cover every word
  (`every_source_is_claimed_by_exactly_one_reader`).
* **The module half** (`copy_bind_shape::created_word_spelled_elsewhere`, run
  by the driver before any route lowers the module): a module that spells
  the creation form for a word and spells that word anywhere else is refused.
  In an admitted module a created word is therefore bound nowhere
  (`a_created_word_is_never_bound`), so **every** reader that reads a copy by
  looking its source up in the module's bindings fails to resolve it
  (`no_reader_resolves_a_created_word`) — a statement about all readers at
  once, which is what makes the guarantee independent of dispatch order
  (`whatever_the_route_a_creation_is_never_an_admitted_copy`).

**Premises (trust boundary 28), named rather than proved.** The Rust guard
scans every retained word token of the module, so every binder (a `let`, a
parameter, a declaration name, a capture) is an occurrence at a non-creation
position (`Module.binders_are_occurrences`); a copy reader resolves its source
only through bindings whose keys are binders (`Reader.resolves_through`). Both
are tested Rust boundaries (`copy_bind_shape`'s unit tests and the end-to-end
family in `compiler/tests/owned_field_route_reach.rs`). -/

namespace QCore.CopyBindSocketShape

/-- A word at a statement's source position: one of the two transport words,
or any other word. -/
inductive Word where
  | tcp
  | udp
  | other (spelling : String)
  deriving DecidableEq, Repr

/-- `copy_bind_shape::is_creation_word`: the socket route's token set. -/
def isCreationWord : Word → Bool
  | .tcp => true
  | .udp => true
  | .other _ => false

/-- The socket reader claims `let NAME = W;` as a creation exactly at a
transport word (`source_socket::socket_use`'s `Create` arm). -/
def socketClaims (w : Word) : Bool := isCreationWord w

/-- The buffer route's copy bind, after the card, claims a source exactly when
it is not a transport word. -/
def copyClaims (w : Word) : Bool := !isCreationWord w

theorem the_readers_claim_disjoint_sources (w : Word) :
    ¬ (socketClaims w = true ∧ copyClaims w = true) := by
  cases w <;> simp [socketClaims, copyClaims, isCreationWord]

theorem every_source_is_claimed_by_exactly_one_reader (w : Word) :
    (socketClaims w = true ∨ copyClaims w = true) ∧
      ¬ (socketClaims w = true ∧ copyClaims w = true) := by
  cases w <;> simp [socketClaims, copyClaims, isCreationWord]

theorem a_transport_word_is_never_a_copy_source (w : Word) (h : isCreationWord w = true) :
    copyClaims w = false := by
  simp [copyClaims, h]

/-- Where a word token stands: the source of a creation-form statement, or
anywhere else (a binder, a declaration name, a use, a clause). -/
inductive Position where
  | creationSource
  | elsewhere
  deriving DecidableEq, Repr

structure Occurrence where
  word : Word
  position : Position
  deriving DecidableEq, Repr

/-- A module: its retained word tokens, and the words it binds. -/
structure Module where
  tokens : List Occurrence
  binders : List Word
  /-- Premise: every binder is a token of the module at a non-creation
  position (the Rust guard scans the whole retained token stream). -/
  binders_are_occurrences :
    ∀ b ∈ binders, ⟨b, .elsewhere⟩ ∈ tokens

/-- The words the module creates: the sources of its creation statements. -/
def created (m : Module) : List Word :=
  (m.tokens.filter (fun t => t.position == .creationSource)).map (·.word)

/-- `created_word_spelled_elsewhere` returns `None`: no token at a
non-creation position spells a created word. -/
def guardAdmits (m : Module) : Prop :=
  ∀ t ∈ m.tokens, t.position = .elsewhere → t.word ∉ created m

theorem a_created_word_is_never_bound (m : Module) (hg : guardAdmits m)
    (w : Word) (hw : w ∈ created m) : w ∉ m.binders := by
  intro hb
  exact hg ⟨w, .elsewhere⟩ (m.binders_are_occurrences w hb) rfl hw

/-- A copy reader on some route: it admits a copy of `w` only with a value
found under a binder of the module. -/
structure Reader (V : Type) where
  env : Module → List (Word × V)
  /-- Premise: every key the reader looks a copy source up under is a binder
  of the module. -/
  resolves_through : ∀ m k v, (k, v) ∈ env m → k ∈ m.binders

/-- The reader's lookup of a copy source. -/
def Reader.resolve {V : Type} (r : Reader V) (m : Module) (w : Word) : Option V :=
  ((r.env m).find? (fun kv => kv.1 == w)).map (·.2)

theorem no_reader_resolves_a_created_word {V : Type} (r : Reader V) (m : Module)
    (hg : guardAdmits m) (w : Word) (hw : w ∈ created m) : r.resolve m w = none := by
  unfold Reader.resolve
  cases hfind : (r.env m).find? (fun kv => kv.1 == w) with
  | none => rfl
  | some kv =>
    exfalso
    have hmem := List.mem_of_find?_eq_some hfind
    have hkey : kv.1 = w := by
      have := List.find?_some hfind
      simpa using this
    have hbinder := r.resolves_through m kv.1 kv.2 hmem
    rw [hkey] at hbinder
    exact a_created_word_is_never_bound m hg w hw hbinder

/-- What a route makes of one creation-form statement. -/
inductive Meaning (V : Type) where
  | creation
  | copy (value : V)
  | refused

/-- Any route, in any position of the table: the socket route reads a
creation; every other route either reads a copy through its reader, or
refuses. -/
def routeMeaning {V : Type} (isSocketRoute : Bool) (r : Reader V) (m : Module) (w : Word) :
    Meaning V :=
  if isSocketRoute then .creation
  else match r.resolve m w with
    | some v => .copy v
    | none => .refused

theorem whatever_the_route_a_creation_is_never_an_admitted_copy {V : Type}
    (isSocketRoute : Bool) (r : Reader V) (m : Module) (hg : guardAdmits m)
    (w : Word) (hw : w ∈ created m) (v : V) :
    routeMeaning isSocketRoute r m w ≠ .copy v := by
  unfold routeMeaning
  cases isSocketRoute with
  | true => simp
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    rw [no_reader_resolves_a_created_word r m hg w hw]
    simp

/-- The collision the card measured at its base, refused: a module that binds
`tcp` and creates with it does not pass the guard. -/
theorem binding_a_created_word_is_refused (m : Module)
    (hc : ⟨.tcp, .creationSource⟩ ∈ m.tokens) (hb : Word.tcp ∈ m.binders) :
    ¬ guardAdmits m := by
  intro hg
  have hw : Word.tcp ∈ created m := by
    unfold created
    exact List.mem_map.mpr ⟨⟨.tcp, .creationSource⟩, List.mem_filter.mpr ⟨hc, rfl⟩, rfl⟩
  exact a_created_word_is_never_bound m hg .tcp hw hb

/-- Non-vacuity: a socket program (two creations, no other spelling) passes. -/
theorem a_socket_program_passes :
    guardAdmits
      { tokens := [⟨.tcp, .creationSource⟩, ⟨.tcp, .creationSource⟩,
                   ⟨.other "listener", .elsewhere⟩]
        binders := [.other "listener"]
        binders_are_occurrences := by decide } := by
  unfold guardAdmits created
  decide

end QCore.CopyBindSocketShape
