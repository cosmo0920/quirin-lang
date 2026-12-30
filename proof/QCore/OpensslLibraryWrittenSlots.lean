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

import QCore.OpensslHandshakeSlots
import QCore.PremiseFormula

/-!
# A stated slot the library also writes itself (card FQ-32, OPENSSL-CT-VALIDATION-LIBRARY-WRITER)

Gateway rule 12n and contract specification C04.19.3 (the opaque slot),
C04.18 (named premises) and C04.18.9 (`#library`). Beside
`QCore.OpensslHandshakeSlots`. Abstract rule theorems over the checker
`providers/quirin-provider-openssl/src/check.rs` (`slot_writers_declared`,
`library_writers`, `library_written_covered`) and the crate's tables
(`SLOTS`, `LIBRARY_WRITTEN`), not an extraction of them.

The certificate transparency validation slot has two kinds of writer: the
function pointer setters (`SSL_CTX_set_ct_validation_callback`,
`SSL_set_ct_validation_callback`), declared as registrations, and the
library's own (`SSL_CTX_enable_ct`, `SSL_enable_ct`), which set a built-in
callback through no function pointer formal. A slot's run set is what its
declared setters are handed, so it never holds the library's value.

* **A library writer is never a listed writer.** Its entry registers nothing,
  so listing it refuses the slot
  (`a_library_writer_listed_as_a_writer_refuses`, by
  `QCore.OpensslHandshakeSlots.a_library_written_slot_is_never_accepted`).
  The page's NAME list must still be exactly the writers, the not-writers and
  the library writers (`a_named_function_is_accounted_for`,
  `an_unaccounted_name_refuses`).
* **The premise stands exactly beside a library-written slot.** A
  declaration stating the invocation of a slot with a library writer passes
  only when it names `openssl_builtin_slot_callbacks`
  (`a_library_written_invocation_needs_the_premise`,
  `dropping_the_premise_refuses`), and a declaration naming the premise
  states such a slot (`the_premise_needs_a_library_written_invocation`).
* **What the premise states** (`eval_builtinSlot`): every callback in a slot
  of the call's SSL objects and contexts that the library defines itself
  takes, releases or retains nothing the caller holds. With the run's
  candidates and the library's values exhausting what the slot can hold,
  every value of the slot is a candidate the run decides, or inert
  (`a_slot_value_is_a_candidate_or_inert`).
* **Stating the slot never improves a verdict**
  (`stating_the_library_written_slot_never_improves_a_verdict`).

## What this is not

That the page's NAME section is the library's complete writer list, that the
library's built-in CT callbacks are members of `#library`, that the
handshake and I/O calls run the slot, and that the Rust checker computes
`covered` and `accounted`, are premises pinned by the crate's checker test
`a_drifted_library_written_slot_reading_is_refused` and
`crates/qcore-c-gateway/tests/openssl_undeclared_handshake_callbacks.rs`.
The premises are metadata: no verdict-deciding consumer reads them (card SP1).
-/

namespace QCore.OpensslLibraryWrittenSlots

open QCore.OpensslHandshakeSlots (Entry registers registeredSlots writersAccepted libraryWriter)
open QCore.CallbackContracts (Decision)
open QCore.OpensslUnstatedSlots (Premise rowVerdict)
open QCore.PremiseFormula
open QCore.VerdictSemigroup

/-! ## A library writer is accounted for, never a listed writer -/

theorem a_library_writer_listed_as_a_writer_refuses {entries : List Entry} {slot : String}
    {writers : List String} {w : String} (hw : w ∈ writers) (hl : libraryWriter entries w) :
    writersAccepted entries slot writers = false :=
  QCore.OpensslHandshakeSlots.a_library_written_slot_is_never_accepted hw hl

/-- `slot_writers_declared`'s accounting: the slot's writers, not-writers and
library writers. -/
def accounted (writers notWriters libraryWriters : List String) : List String :=
  writers ++ notWriters ++ libraryWriters

/-- The page's NAME list is exactly the accounted set. -/
def nameAccounted (named writers notWriters libraryWriters : List String) : Bool :=
  named.all (fun n => (accounted writers notWriters libraryWriters).contains n) &&
    (accounted writers notWriters libraryWriters).all (fun n => named.contains n)

theorem a_named_function_is_accounted_for {named writers notWriters libraryWriters : List String}
    (h : nameAccounted named writers notWriters libraryWriters = true) {n : String}
    (hn : n ∈ named) : n ∈ writers ∨ n ∈ notWriters ∨ n ∈ libraryWriters := by
  simp only [nameAccounted, Bool.and_eq_true, List.all_eq_true] at h
  have := h.1 n hn
  simpa [accounted, List.contains_iff_mem, or_assoc] using this

theorem an_unaccounted_name_refuses {named writers notWriters libraryWriters : List String}
    {n : String} (hn : n ∈ named) (hw : n ∉ writers) (hnw : n ∉ notWriters)
    (hl : n ∉ libraryWriters) : nameAccounted named writers notWriters libraryWriters = false := by
  cases h : nameAccounted named writers notWriters libraryWriters
  · rfl
  · rcases a_named_function_is_accounted_for h hn with h1 | h1 | h1
    · exact absurd h1 hw
    · exact absurd h1 hnw
    · exact absurd h1 hl

theorem a_library_writer_no_longer_named_refuses
    {named writers notWriters libraryWriters : List String} {n : String}
    (hn : n ∈ libraryWriters) (hu : n ∉ named) :
    nameAccounted named writers notWriters libraryWriters = false := by
  cases h : nameAccounted named writers notWriters libraryWriters
  · rfl
  · simp only [nameAccounted, Bool.and_eq_true, List.all_eq_true] at h
    have := h.2 n (by simp [accounted, hn])
    simp [hu] at this

/-! ## The premise stands exactly beside a library-written slot -/

/-- A declaration as `library_written_covered` reads it: the slots whose
invocation it states, and whether it names `openssl_builtin_slot_callbacks`. -/
structure Decl where
  invoked : List String
  namesBuiltin : Bool
  deriving DecidableEq, Repr

/-- Whether `slot` has a library writer (`LIBRARY_WRITTEN`). -/
def libraryWritten (table : List (String × List String)) (slot : String) : Bool :=
  table.any fun p => p.1 == slot && !p.2.isEmpty

/-- Whether the declaration states some library-written slot. -/
def needsPremise (table : List (String × List String)) (d : Decl) : Bool :=
  d.invoked.any (libraryWritten table)

/-- `library_written_covered`: the premise is named exactly when a
library-written slot is stated. -/
def covered (table : List (String × List String)) (d : Decl) : Bool :=
  needsPremise table d == d.namesBuiltin

theorem a_library_written_invocation_needs_the_premise {table : List (String × List String)}
    {d : Decl} (h : covered table d = true) {slot : String} (hs : slot ∈ d.invoked)
    (hl : libraryWritten table slot = true) : d.namesBuiltin = true := by
  have hn : needsPremise table d = true := List.any_eq_true.2 ⟨slot, hs, hl⟩
  simp only [covered, hn, beq_iff_eq] at h
  exact h.symm

theorem the_premise_needs_a_library_written_invocation {table : List (String × List String)}
    {d : Decl} (h : covered table d = true) (hb : d.namesBuiltin = true) :
    ∃ slot ∈ d.invoked, libraryWritten table slot = true := by
  simp only [covered, hb, beq_iff_eq] at h
  exact List.any_eq_true.1 h

theorem dropping_the_premise_refuses {table : List (String × List String)} {d : Decl}
    {slot : String} (hs : slot ∈ d.invoked) (hl : libraryWritten table slot = true) :
    covered table { d with namesBuiltin := false } = false := by
  have hn : needsPremise table d = true := List.any_eq_true.2 ⟨slot, hs, hl⟩
  simp [covered, needsPremise] at hn ⊢
  exact hn

theorem a_premise_without_a_library_written_slot_refuses {table : List (String × List String)}
    {d : Decl} (hn : ∀ slot ∈ d.invoked, libraryWritten table slot = false) :
    covered table { d with namesBuiltin := true } = false := by
  have : needsPremise table d = false := by
    simp only [needsPremise, List.any_eq_false]
    intro slot hs
    simp [hn slot hs]
  simp [covered, needsPremise] at this ⊢
  exact this

/-! ## What the premise states -/

/-- The objects whose slots the premise reads: the call's SSL objects, their
SSL_CTXs and its SSL_CTX arguments. -/
def callSslObjects (M : Model) : M.U → Prop := fun u =>
  ((M.args u ∧ M.cls u = M.const "SSL") ∨ M.ctx (fun o => M.args o ∧ M.cls o = M.const "SSL") u) ∨
    (M.args u ∧ M.cls u = M.const "SSL_CTX")

/-- What `openssl_builtin_slot_callbacks` states. -/
theorem eval_builtinSlot (M : Model) :
    (eval M [] builtinSlotFormula).holds ↔
      ∀ f, M.slots (callSslObjects M) f → M.library f → ∀ r, M.runs f r → inertEff M r := by
  unfold callSslObjects
  simp [eval, builtinSlotFormula, lk, prim0, prim1, prim2, binVal, Val.holds]

/-- With the premise, every value a slot of the call's objects can hold is a
candidate the run decides (what a declared setter is handed) or inert, when
the candidates and the library's own values exhaust what the slot holds. -/
theorem a_slot_value_is_a_candidate_or_inert (M : Model)
    (h : (eval M [] builtinSlotFormula).holds) (candidate : M.U → Prop)
    (hvals : ∀ f, M.slots (callSslObjects M) f → candidate f ∨ M.library f) :
    ∀ f, M.slots (callSslObjects M) f → candidate f ∨ ∀ r, M.runs f r → inertEff M r := by
  intro f hf
  rcases hvals f hf with hc | hl
  · exact Or.inl hc
  · exact Or.inr ((eval_builtinSlot M).1 h f hf hl)

/-! ## Declared library writers (card OPENSSL-CT-ENABLE-DECLARATIONS) -/

/-- Whether `fn` is a library writer of some slot in `table`
(`library_written_slot(fn).is_some()`). -/
def isLibraryWriter (table : List (String × List String)) (fn : String) : Bool :=
  table.any fun p => p.2.contains fn

/-- A declaration as `library_written_covered` and `slot_writers_declared`
read it once library writers (`SSL_CTX_enable_ct`, `SSL_enable_ct`) are
declared: its name, the slots whose invocation it states, the slots it
registers, and whether it names `openssl_builtin_slot_callbacks`. -/
structure WriterDecl where
  name : String
  invoked : List String
  registered : List String
  namesBuiltin : Bool
  deriving DecidableEq, Repr

/-- Whether the declaration needs `openssl_builtin_slot_callbacks`: either it
states a library-written slot's invocation or it is a library writer. -/
def declNeedsPremise (table : List (String × List String)) (d : WriterDecl) : Bool :=
  d.invoked.any (libraryWritten table) || isLibraryWriter table d.name

/-- Combined checker acceptance for a declaration: the premise is named
exactly when needed, and a library writer registers no callback slot. -/
def writerCovered (table : List (String × List String)) (d : WriterDecl) : Bool :=
  (declNeedsPremise table d == d.namesBuiltin) &&
    (!isLibraryWriter table d.name || d.registered.isEmpty)

theorem a_declared_library_writer_needs_the_premise {table : List (String × List String)}
    {d : WriterDecl} (h : writerCovered table d = true)
    (hw : isLibraryWriter table d.name = true) : d.namesBuiltin = true := by
  simp only [writerCovered, declNeedsPremise, hw, Bool.or_true, Bool.and_eq_true, beq_iff_eq] at h
  exact h.1.symm

theorem a_declared_library_writer_registers_nothing {table : List (String × List String)}
    {d : WriterDecl} (h : writerCovered table d = true)
    (hw : isLibraryWriter table d.name = true) : d.registered = [] := by
  simp only [writerCovered, hw, Bool.not_true, Bool.false_or, Bool.and_eq_true,
    List.isEmpty_iff] at h
  exact h.2

theorem dropping_the_premise_from_a_library_writer_refuses {table : List (String × List String)}
    {d : WriterDecl} (hw : isLibraryWriter table d.name = true) :
    writerCovered table { d with namesBuiltin := false } = false := by
  simp [writerCovered, declNeedsPremise, hw]

theorem a_library_writer_registering_a_slot_refuses {table : List (String × List String)}
    {d : WriterDecl} {s : String} (hw : isLibraryWriter table d.name = true)
    (hs : s ∈ d.registered) : writerCovered table d = false := by
  have hne : d.registered.isEmpty = false := by
    cases hr : d.registered with
    | nil => simp [hr] at hs
    | cons _ _ => rfl
  simp [writerCovered, hw, hne]

theorem the_premise_needs_an_invocation_or_library_writer {table : List (String × List String)}
    {d : WriterDecl} (h : writerCovered table d = true) (hb : d.namesBuiltin = true) :
    (∃ slot ∈ d.invoked, libraryWritten table slot = true) ∨
      isLibraryWriter table d.name = true := by
  simp only [writerCovered, declNeedsPremise, hb, Bool.and_eq_true, beq_iff_eq,
    Bool.or_eq_true, List.any_eq_true] at h
  exact h.1

theorem a_premise_without_invocation_or_library_writer_refuses
    {table : List (String × List String)} {d : WriterDecl}
    (hn : ∀ slot ∈ d.invoked, libraryWritten table slot = false)
    (hw : isLibraryWriter table d.name = false) :
    writerCovered table { d with namesBuiltin := true } = false := by
  have ha : d.invoked.any (libraryWritten table) = false := by
    simp only [List.any_eq_false]
    intro slot hs
    simp [hn slot hs]
  simp [writerCovered, declNeedsPremise, ha, hw]

/-- A declared library writer adds no candidate to the run's set and writes
only values in `#library`, so under `openssl_builtin_slot_callbacks` every
value the slot can hold after the write is still either a candidate the run
decides or inert. -/
theorem a_library_writer_preserves_slot_safety (M : Model)
    (h : (eval M [] builtinSlotFormula).holds) (candidate : M.U → Prop)
    (written : M.U → Prop)
    (hlib : ∀ f, written f → M.library f)
    (hvals : ∀ f, M.slots (callSslObjects M) f → candidate f ∨ M.library f ∨ written f) :
    ∀ f, M.slots (callSslObjects M) f → candidate f ∨ ∀ r, M.runs f r → inertEff M r := by
  apply a_slot_value_is_a_candidate_or_inert M h candidate
  intro f hf
  rcases hvals f hf with hc | hl | hw
  · exact Or.inl hc
  · exact Or.inr hl
  · exact Or.inr (hlib f hw)

/-! ## Stating the slot never improves a verdict -/

theorem stating_the_library_written_slot_never_improves_a_verdict (own : V) (ds : List Decision)
    (d : Decision) (p : Premise) (h : rowVerdict own (ds ++ [d]) p = .safe) :
    rowVerdict own ds p = .safe :=
  QCore.OpensslHandshakeSlots.stating_more_invocations_never_improves_a_verdict own ds [d] p h

end QCore.OpensslLibraryWrittenSlots
