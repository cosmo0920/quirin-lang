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

import QCore.SubObjectStore

/-!
# Formal-pointer value refusal in sub-object stores (card W45-SUB-OBJECT-STORE-FORMAL-VALUE)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_sub_object_store.rs`
(`read_destination`, `read_value`, `strip_pointer_cast`, `read_pointer_value_shape`,
`bases_resolve`, `stores_no_identity`, `transfer`) and
`Parser::sub_object_store_statement` in `crates/qcore-c-gateway/src/legacy_classify.rs`.

Admitting a formal parameter's pointer stored into a record member
(`next->prev = new`, `r->p = arg`, `s.p = arg`, `r->p = (void *)arg`,
`r->p = arg + len`, or through a local alias `tmp = arg; r->p = tmp`) would
allow helper functions such as `mk_list_add` / `cfl_list_add` to validate as
ordinary W4 summaries with the stored formal marked `Borrowed`, hiding escapes
and causing unsound caller verdicts (false `Safe` on a freed linked node or
false leak claims).

This module formalizes the complete fail-closed refusal across all destination
and value forms, together with the W4-summary and caller-soundness theorems
showing that refusing formal-pointer stores prevents unsound `Borrowed` W4
summary inference and prevents callers from hiding escapes.
-/

namespace QCore.SubObjectStoreFormalValue

open QCore.IndirectScalarAccess (State Binding Flags resolves)
open QCore.SubObjectStore (Destination Value Outcome baseOk storesNoIdentity forget store tracked)

/-- Destination forms for a pointer-member store into a record. -/
inductive DestForm where
  /-- Direct single-selection store through a record pointer (`r->p`). -/
  | directBase (base place : Nat)
  /-- Store through a tracked/owned record pointer (`r->p` where `r` is tracked). -/
  | trackedBase (base place : Nat)
  /-- Store into a function-local record object (`s.p`, `(&s)->p`, `a[i].p`). -/
  | localStruct (place : Nat)
  /-- Multi-hop chain destination (`r->next->prev`, `depth > 0`), which
  `read_destination` only ever admits for scalar leaves, never pointer members. -/
  | chainMember (base place : Nat) (depth : Nat)
  deriving DecidableEq, Repr

/-- Lower a destination form to `SubObjectStore.Destination` for a pointer member. -/
def DestForm.toDestination : DestForm → Destination
  | .directBase base place => ⟨some base, place, true⟩
  | .trackedBase base place => ⟨some base, place, true⟩
  | .localStruct place => ⟨none, place, true⟩
  | .chainMember base place _ => ⟨some base, place, true⟩

/-- Syntactic RHS forms for a pointer-member store. -/
inductive ValueExpr where
  /-- Null pointer constant (`0`, `NULL`, `(void *)0`). -/
  | nullConst
  /-- String literal (`"ok"`). -/
  | stringLit
  /-- Bare variable name (`arg` or local `tmp`). -/
  | bareName (n : Nat)
  /-- Qualified pointer-cast wrapped name (`(void *)arg`, `(char *)(void *)arg`). -/
  | castName (casts : Nat) (n : Nat)
  /-- Pointer + scalar offset (`arg + len`, `(char *)arg + len`). -/
  | offsetName (n : Nat)
  deriving DecidableEq, Repr

/-- `strip_pointer_cast`: peel any number of qualified pointer casts around a name. -/
def peelPointerCasts : ValueExpr → ValueExpr
  | .castName _ n => .bareName n
  | other => other

/-- Classifier decision (`read_destination` + `read_value` +
`read_pointer_value_shape` + `sub_object_store_statement` formal check) for a
store into a record pointer member (non-`local_array`). -/
def classifyPointerStore (formal : Nat → Bool) (dest : DestForm) (expr : ValueExpr) :
    Option Value :=
  match dest with
  | .chainMember _ _ depth =>
      if depth > 0 then none
      else
        match peelPointerCasts expr with
        | .nullConst | .stringLit => some .untracked
        | .bareName n | .offsetName n => if formal n then none else some (.name n)
        | .castName _ _ => none
  | _ =>
      match peelPointerCasts expr with
      | .nullConst | .stringLit => some .untracked
      | .bareName n | .offsetName n => if formal n then none else some (.name n)
      | .castName _ _ => none

/-- Full W45 sub-object pointer-member store evaluation: classifier followed by
`SubObjectStore.store`. -/
def evalFormalValueStore (formal : Nat → Bool) (s : State) (dest : DestForm)
    (expr : ValueExpr) : Outcome :=
  match classifyPointerStore formal dest expr with
  | none => .refused
  | some v => store s dest.toDestination v

/-- Outcome of W4 summary derivation for a callee body containing a sub-object
pointer store. `validatedBorrowed` represents publishing an ordinary W4 summary
marking the stored formal `Borrowed`; `withheld` represents keeping the body
non-`Safe` / publishing no ordinary W4 summary. -/
inductive W4SummaryOutcome where
  | validatedBorrowed
  | withheld
  deriving DecidableEq, Repr

/-- W4 summary derivation publishes a `Borrowed` summary only when the body's
store is admitted; any refusal keeps the summary withheld. -/
def deriveW4Summary (formal : Nat → Bool) (s : State) (dest : DestForm)
    (expr : ValueExpr) : W4SummaryOutcome :=
  match evalFormalValueStore formal s dest expr with
  | .admitted _ => .validatedBorrowed
  | .refused => .withheld

/-- Whether a caller that allocates an object and passes it to the callee can
unsoundly certify `Safe` (e.g., freeing the linked object after the call) under
the callee's W4 summary. -/
def callerCertifiesSafe (summary : W4SummaryOutcome) (callerFreesArg : Bool) : Bool :=
  (summary == .validatedBorrowed) && callerFreesArg

/-- Whether the callee's W4 summary hides the escape of the caller's object into
a record member. -/
def callerHidesEscape (summary : W4SummaryOutcome) : Bool :=
  summary == .validatedBorrowed

/-! ## Formal-pointer value refusals (direct, cast, local struct, tracked base, chain, offset) -/

/-- Any bare formal pointer stored into any record destination is refused by
the classifier. -/
theorem classify_bare_formal_refused (formal : Nat → Bool) (dest : DestForm) (arg : Nat)
    (hf : formal arg = true) :
    classifyPointerStore formal dest (.bareName arg) = none := by
  cases dest with
  | directBase _ _ => simp [classifyPointerStore, peelPointerCasts, hf]
  | trackedBase _ _ => simp [classifyPointerStore, peelPointerCasts, hf]
  | localStruct _ => simp [classifyPointerStore, peelPointerCasts, hf]
  | chainMember _ _ depth =>
      by_cases hd : depth > 0 <;> simp [classifyPointerStore, peelPointerCasts, hd, hf]

/-- Direct formal pointer stored into a record member (`r->p = arg`) refuses. -/
theorem direct_formal_store_refused (formal : Nat → Bool) (s : State) (base place arg : Nat)
    (hf : formal arg = true) :
    evalFormalValueStore formal s (.directBase base place) (.bareName arg) = .refused := by
  simp [evalFormalValueStore, classify_bare_formal_refused, hf]

/-- Cast formal pointer stored into any record destination (`r->p = (void *)arg`,
`r->p = (char *)(void *)arg`) refuses after `strip_pointer_cast`. -/
theorem cast_formal_store_refused (formal : Nat → Bool) (s : State) (dest : DestForm)
    (casts arg : Nat) (hf : formal arg = true) :
    evalFormalValueStore formal s dest (.castName casts arg) = .refused := by
  cases dest with
  | directBase _ _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | trackedBase _ _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | localStruct _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | chainMember _ _ depth =>
      by_cases hd : depth > 0 <;>
        simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hd, hf]

/-- Formal pointer stored into a function-local struct (`s.p = arg`) refuses. -/
theorem local_struct_formal_store_refused (formal : Nat → Bool) (s : State) (place arg : Nat)
    (hf : formal arg = true) :
    evalFormalValueStore formal s (.localStruct place) (.bareName arg) = .refused := by
  simp [evalFormalValueStore, classify_bare_formal_refused, hf]

/-- Formal pointer stored into a tracked record (`r->p = arg`) refuses. -/
theorem tracked_base_formal_store_refused (formal : Nat → Bool) (s : State)
    (base place arg : Nat) (hf : formal arg = true) :
    evalFormalValueStore formal s (.trackedBase base place) (.bareName arg) = .refused := by
  simp [evalFormalValueStore, classify_bare_formal_refused, hf]

/-- Storing ANY pointer expression into a tracked record base refuses at
transfer time (`baseOk = false`), even if the value is not a formal. -/
theorem tracked_base_any_pointer_store_refused (formal : Nat → Bool) (s : State)
    (base place : Nat) (expr : ValueExpr) (ht : tracked s base = true) :
    evalFormalValueStore formal s (.trackedBase base place) expr = .refused := by
  unfold evalFormalValueStore
  cases hc : classifyPointerStore formal (.trackedBase base place) expr with
  | none => rfl
  | some v =>
      exact SubObjectStore.a_pointer_store_through_a_tracked_base_refuses
        s (DestForm.trackedBase base place).toDestination v base rfl rfl ht

/-- Multi-hop chain destination (`head->next->prev = item`, `depth > 0`) refuses
for any pointer value expression. -/
theorem chain_pointer_store_refused (formal : Nat → Bool) (s : State)
    (base place depth : Nat) (expr : ValueExpr) (hd : depth > 0) :
    evalFormalValueStore formal s (.chainMember base place depth) expr = .refused := by
  simp [evalFormalValueStore, classifyPointerStore, hd]

/-- Formal pointer + scalar offset (`r->p = arg + len`) refuses. -/
theorem offset_formal_store_refused (formal : Nat → Bool) (s : State) (dest : DestForm)
    (arg : Nat) (hf : formal arg = true) :
    evalFormalValueStore formal s dest (.offsetName arg) = .refused := by
  cases dest with
  | directBase _ _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | trackedBase _ _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | localStruct _ => simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hf]
  | chainMember _ _ depth =>
      by_cases hd : depth > 0 <;>
        simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, hd, hf]

/-! ## Local alias of a formal (`char *tmp = arg; r->p = tmp;`) -/

/-- When a local alias `tmp = arg` copies an unbound formal, the transfer
marks `tmp` unknown (`b.unknown = true`), so storing `tmp` into any record
member refuses fail-closed (`storesNoIdentity = false`). -/
theorem local_alias_of_formal_unknown_refused (formal : Nat → Bool) (s : State)
    (dest : DestForm) (tmp : Nat) (b : Binding)
    (hb : s.binding tmp = some b) (hu : b.unknown = true) :
    evalFormalValueStore formal s dest (.bareName tmp) = .refused := by
  unfold evalFormalValueStore
  cases hc : classifyPointerStore formal dest (.bareName tmp) with
  | none => rfl
  | some v =>
      have hv : v = .name tmp := by
        cases dest with
        | directBase _ _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | trackedBase _ _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | localStruct _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | chainMember _ _ depth =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc
            · simp at hc
            · split at hc <;> simp_all
      subst hv
      exact SubObjectStore.an_unknown_value_refuses s dest.toDestination tmp b hb hu

/-- When W4 summary derivation binds the formal to a caller site and a local
alias `tmp = arg` inherits that target (`site ∈ b.targets`), storing `tmp` into
any record member refuses fail-closed (`storesNoIdentity = false`). -/
theorem local_alias_of_formal_tracked_refused (formal : Nat → Bool) (s : State)
    (dest : DestForm) (tmp site : Nat) (b : Binding)
    (hb : s.binding tmp = some b) (hmem : site ∈ b.targets) :
    evalFormalValueStore formal s dest (.bareName tmp) = .refused := by
  unfold evalFormalValueStore
  cases hc : classifyPointerStore formal dest (.bareName tmp) with
  | none => rfl
  | some v =>
      have hv : v = .name tmp := by
        cases dest with
        | directBase _ _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | trackedBase _ _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | localStruct _ =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc <;> simp_all
        | chainMember _ _ depth =>
            simp only [classifyPointerStore, peelPointerCasts] at hc
            split at hc
            · simp at hc
            · split at hc <;> simp_all
      subst hv
      exact SubObjectStore.a_stored_identity_keeps_the_refusal s dest.toDestination tmp site b hb hmem

/-! ## W4 summary and caller-soundness theorems -/

/-- Refusing a formal-pointer store guarantees that W4 summary derivation
withholds any `Borrowed` summary for the callee. -/
theorem formal_store_withholds_w4_summary (formal : Nat → Bool) (s : State)
    (dest : DestForm) (arg : Nat) (hf : formal arg = true) :
    deriveW4Summary formal s dest (.bareName arg) = .withheld := by
  simp [deriveW4Summary, evalFormalValueStore, classify_bare_formal_refused, hf]

/-- Cast formal-pointer stores also withhold any `Borrowed` W4 summary. -/
theorem cast_formal_store_withholds_w4_summary (formal : Nat → Bool) (s : State)
    (dest : DestForm) (casts arg : Nat) (hf : formal arg = true) :
    deriveW4Summary formal s dest (.castName casts arg) = .withheld := by
  simp [deriveW4Summary, cast_formal_store_refused, hf]

/-- A local alias of a formal (whether unknown or bound to a formal site) also
withholds any `Borrowed` W4 summary. -/
theorem local_alias_of_formal_withholds_w4_summary (formal : Nat → Bool) (s : State)
    (dest : DestForm) (tmp : Nat) (b : Binding)
    (hb : s.binding tmp = some b)
    (hformalAlias : b.unknown = true ∨ ∃ site, site ∈ b.targets) :
    deriveW4Summary formal s dest (.bareName tmp) = .withheld := by
  rcases hformalAlias with hu | ⟨site, hmem⟩
  · simp [deriveW4Summary, local_alias_of_formal_unknown_refused formal s dest tmp b hb hu]
  · simp [deriveW4Summary, local_alias_of_formal_tracked_refused formal s dest tmp site b hb hmem]

/-- Caller soundness: whenever the callee's W4 summary is withheld, an
allocating caller can neither unsoundly certify `Safe` nor hide the escape of
its allocated object into the record. -/
theorem refusal_prevents_unsound_caller_safe (summary : W4SummaryOutcome)
    (callerFreesArg : Bool) (hw : summary = .withheld) :
    callerCertifiesSafe summary callerFreesArg = false ∧
    callerHidesEscape summary = false := by
  subst hw
  simp [callerCertifiesSafe, callerHidesEscape]

/-- End-to-end caller soundness for a formal-pointer store: storing a formal
pointer into a record member prevents an allocating caller from certifying
`Safe` or hiding the escape via a `Borrowed` W4 summary. -/
theorem formal_store_caller_soundness (formal : Nat → Bool) (s : State)
    (dest : DestForm) (arg : Nat) (callerFreesArg : Bool) (hf : formal arg = true) :
    callerCertifiesSafe (deriveW4Summary formal s dest (.bareName arg)) callerFreesArg = false ∧
    callerHidesEscape (deriveW4Summary formal s dest (.bareName arg)) = false :=
  refusal_prevents_unsound_caller_safe _ callerFreesArg
    (formal_store_withholds_w4_summary formal s dest arg hf)

/-! ## Positive controls: null and string literals remain admitted -/

/-- Storing `NULL` / `0` into an untracked resolved record pointer member is
admitted and custody-neutral. -/
theorem positive_null_into_direct_base_admitted (formal : Nat → Bool) (s : State)
    (base place : Nat) (hbase : baseOk s (DestForm.directBase base place).toDestination = true) :
    evalFormalValueStore formal s (.directBase base place) .nullConst =
      .admitted (forget s place) := by
  simp only [DestForm.toDestination] at hbase
  simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, store,
    DestForm.toDestination, hbase]

/-- Storing a string literal into a local struct pointer member is admitted and
custody-neutral. -/
theorem positive_string_literal_into_local_struct_admitted (formal : Nat → Bool) (s : State)
    (place : Nat) :
    evalFormalValueStore formal s (.localStruct place) .stringLit =
      .admitted (forget s place) := by
  simp [evalFormalValueStore, classifyPointerStore, peelPointerCasts, store,
    DestForm.toDestination, baseOk]

/-! ## Non-vacuity witnesses -/

/-- Formal 0 is `head` (unbound), formal 1 is `item` (unbound), local 2 is
`tmp = item` (marked unknown by formal-copy transfer), local 3 is `tracked_rec`
holding live site 9. -/
def witnessFormal : Nat → Bool
  | 0 | 1 => true
  | _ => false

def witnessState : State :=
  { binding := fun n =>
      if n = 2 then some ⟨[], true, false, .identity⟩
      else if n = 3 then some ⟨[9], false, false, .identity⟩
      else none
    status := fun site => if site = 9 then some ⟨true, false, false⟩ else none
    nullable := fun _ => false
    unresolved := fun _ => false
    rest := ⟨0, 0, 0⟩ }

theorem witness_direct_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.directBase 0 10) (.bareName 1) =
      .refused := rfl

theorem witness_cast_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.directBase 0 10) (.castName 1 1) =
      .refused := rfl

theorem witness_local_struct_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.localStruct 20) (.bareName 1) =
      .refused := rfl

theorem witness_tracked_base_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.trackedBase 3 30) (.bareName 1) =
      .refused := rfl

theorem witness_chain_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.chainMember 0 40 1) (.bareName 1) =
      .refused := rfl

theorem witness_local_alias_formal_refused :
    evalFormalValueStore witnessFormal witnessState (.directBase 0 10) (.bareName 2) =
      .refused := rfl

theorem witness_caller_escape_not_hidden :
    callerCertifiesSafe
      (deriveW4Summary witnessFormal witnessState (.directBase 0 10) (.bareName 1)) true = false ∧
    callerHidesEscape
      (deriveW4Summary witnessFormal witnessState (.directBase 0 10) (.bareName 1)) = false := by
  decide

theorem witness_null_store_admitted :
    ∃ s', evalFormalValueStore witnessFormal witnessState (.directBase 0 10) .nullConst =
      .admitted s' := ⟨_, rfl⟩

theorem witness_string_literal_admitted :
    ∃ s', evalFormalValueStore witnessFormal witnessState (.localStruct 20) .stringLit =
      .admitted s' := ⟨_, rfl⟩

end QCore.SubObjectStoreFormalValue
