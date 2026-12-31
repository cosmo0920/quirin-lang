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
# Call in a subscript index in a scalar `return` (card K7-CALL-IN-SUBSCRIPT-INDEX)

The abstract rule implemented by
`crates/qcore-c-gateway/src/call_in_subscript_index.rs` and
`crates/qcore-c-gateway/src/legacy_call_in_subscript_index.rs`, hooked last in
`Parser::parse_statement`'s `return` arm after every older route and return
fallback refused (`return_refused`).

## Shape and admission

For a refused `return E;` in a function whose declared result is a scalar value
(e.g., `return hdr->counts[rd_hdr_countsIndex(hdr, bucketIdx, subBucketIdx)];`):

* `E` contains **exactly one** `CallExpr` with a plain direct callee and a
  scalar C return type, strictly inside the index operand (`pair[1]`) of an
  `ArraySubscriptExpr` (never in the base operand, never nested, never a second
  call, never an indirect call);
* the typed access-path reader admits `E` as a scalar read with that call held
  opaque (keeping every base and per-hop obligation of the subscript and any
  surrounding scalar expression, refusing pointers, stores, connectives, `?:`,
  assignments, commas, and unary `&`);
* the callee's contract in force (an external contract or a `Safe` same-unit
  summary, with no review/pin/refutation/caller-frame/conflict hold) has
  `ResourceReturnMode::None`, every parameter `Borrowed`, and no custody,
  container, retaining, relational, counted-user, interior-limited, or
  quant-variant effect;
* the call lowers to identity instructions (any W44 actual-access reads and the
  contracted `ContractCall` with `destination: None` and no produced sites or
  aggregate custody effects), executed **once before** the subscript read,
  followed by the scalar `return` which escapes nothing.

## Ordering soundness (rule 63 argument)

C11 6.5p2 / 6.5.2.2p10 leaves the evaluation order of the subscript base and
the subscript index call unspecified. Because every lowered call instruction is
the identity on the abstract custody state, lowering the call sequence before
the subscript read reaches the same state as any other order and checks the
subscript read's obligations against the same state, while executing every
call-argument custody and nullness check before the subscript read.

## What this is not

Faithful Clang AST extraction, token slicing, contract-environment resolution,
and the Rust-to-Lean correspondence are premises (trust boundary 28), not
proved here.
-/

namespace QCore.CallInSubscriptIndex

/-! ## The admission decision -/

inductive Decision where
  | admit
  | decline
  deriving DecidableEq, Repr

/-- `call_in_subscript_index::decide`:
    * `scalarReturn`: enclosing function declares a scalar value result;
    * `singleDirectSubscriptCall`: `E` holds exactly one direct `CallExpr`,
      strictly inside an `ArraySubscriptExpr`'s index operand;
    * `scalarCall`: the call's C return type is scalar;
    * `readAdmitted`: the typed access-path reader admits `E` (with the call
      opaque) as a non-empty scalar read with no pointer store or readback;
    * `returnNone`: the callee's contract/summary in force has `ReturnMode::None`;
    * `allBorrowed`: every formal of the callee is `Borrowed`;
    * `custodyNeutral`: no container/retaining/relational/held/effectful clause. -/
def decide (scalarReturn singleDirectSubscriptCall scalarCall readAdmitted
    returnNone allBorrowed custodyNeutral : Bool) : Decision :=
  if scalarReturn && singleDirectSubscriptCall && scalarCall && readAdmitted &&
     returnNone && allBorrowed && custodyNeutral then
    .admit
  else
    .decline

/-- The decision vectors, row for row with `call_in_subscript_index::DECISION_VECTORS`. -/
def decisionVectors :
    List (Bool × Bool × Bool × Bool × Bool × Bool × Bool × Decision) :=
  [ (true,  true,  true,  true,  true,  true,  true,  .admit)
  , (false, true,  true,  true,  true,  true,  true,  .decline)
  , (true,  false, true,  true,  true,  true,  true,  .decline)
  , (true,  true,  false, true,  true,  true,  true,  .decline)
  , (true,  true,  true,  false, true,  true,  true,  .decline)
  , (true,  true,  true,  true,  false, true,  true,  .decline)
  , (true,  true,  true,  true,  true,  false, true,  .decline)
  , (true,  true,  true,  true,  true,  true,  false, .decline) ]

theorem decision_vectors_hold :
    decisionVectors.all
      (fun (sr, sc, st, ra, rn, ab, cn, r) => decide sr sc st ra rn ab cn == r) = true := by
  decide

theorem admitted_iff_all_premises (sr sc st ra rn ab cn : Bool) :
    decide sr sc st ra rn ab cn = .admit ↔
      sr = true ∧ sc = true ∧ st = true ∧ ra = true ∧
      rn = true ∧ ab = true ∧ cn = true := by
  cases sr <;> cases sc <;> cases st <;> cases ra <;>
    cases rn <;> cases ab <;> cases cn <;> simp [decide]

/-- A non-scalar (pointer-valued or aggregate) enclosing return is refused. -/
theorem non_scalar_return_is_refused (sc st ra rn ab cn : Bool) :
    decide false sc st ra rn ab cn = .decline := by
  simp [decide]

/-- Zero calls, multiple calls, nested calls, indirect calls, or a call in the
    subscript base rather than index are refused. -/
theorem non_single_direct_subscript_call_is_refused (sr st ra rn ab cn : Bool) :
    decide sr false st ra rn ab cn = .decline := by
  simp [decide]

/-- A non-scalar call result (pointer, void, aggregate) is refused. -/
theorem non_scalar_call_is_refused (sr sc ra rn ab cn : Bool) :
    decide sr sc false ra rn ab cn = .decline := by
  simp [decide]

/-- A refused typed read (e.g. pointer return, conditional, store, no access)
    keeps its refusal. -/
theorem refused_read_is_refused (sr sc st rn ab cn : Bool) :
    decide sr sc st false rn ab cn = .decline := by
  simp [decide]

/-- A callee whose contract/summary returns `Owned`, `Derived`, or
    `Reallocated` custody is refused. -/
theorem non_none_return_mode_is_refused (sr sc st ra ab cn : Bool) :
    decide sr sc st ra false ab cn = .decline := by
  simp [decide]

/-- A callee with any non-`Borrowed` formal (releasing or consuming custody)
    is refused. -/
theorem non_borrowed_formal_is_refused (sr sc st ra rn cn : Bool) :
    decide sr sc st ra rn false cn = .decline := by
  simp [decide]

/-- A callee with any container, retaining, relational, or held effect is
    refused. -/
theorem effectful_or_held_callee_is_refused (sr sc st ra rn ab : Bool) :
    decide sr sc st ra rn ab false = .decline := by
  simp [decide]

/-! ## Ordering soundness (rule 63 argument) -/

/-- One lowered instruction over an abstract custody state `σ`: its state
    transfer and the custody/nullness obligation it checks in the state it
    executes in. -/
structure Instr (σ : Type) where
  transfer : σ → σ
  check : σ → Bool

/-- An instruction that leaves the abstract custody state unchanged (an
    identity `ContractCall` or an actual-access read with no destination). -/
def Instr.identity {σ : Type} (i : Instr σ) : Prop := ∀ s, i.transfer s = s

def run {σ : Type} : List (Instr σ) → σ → σ
  | [], s => s
  | i :: is, s => run is (i.transfer s)

def checks {σ : Type} : List (Instr σ) → σ → List Bool
  | [], _ => []
  | i :: is, s => i.check s :: checks is (i.transfer s)

theorem run_identities {σ : Type} (is : List (Instr σ))
    (h : ∀ i ∈ is, i.identity) (s : σ) : run is s = s := by
  induction is generalizing s with
  | nil => rfl
  | cons i rest ih =>
    simp only [run]
    rw [h i (by simp) s]
    exact ih (fun j hj => h j (by simp [hj])) s

theorem checks_identities {σ : Type} (is : List (Instr σ))
    (h : ∀ i ∈ is, i.identity) (s : σ) : checks is s = is.map (fun i => i.check s) := by
  induction is generalizing s with
  | nil => rfl
  | cons i rest ih =>
    simp only [checks, List.map]
    rw [h i (by simp) s]
    rw [ih (fun j hj => h j (by simp [hj])) s]

/-- Lowering the call sequence once before the subscript read reaches the same
    state as evaluating the read first, and the read checks its obligation
    against the exact same entry state, whenever every call instruction is an
    identity. -/
theorem call_before_read_preserves_state_and_read_check {σ : Type}
    (callSeq : List (Instr σ)) (read : Instr σ)
    (hCall : ∀ i ∈ callSeq, i.identity) (hRead : read.identity) (s : σ) :
    run (callSeq ++ [read]) s = s ∧
    run (read :: callSeq) s = s ∧
    read.check (run callSeq s) = read.check s := by
  have hRunCall : run callSeq s = s := run_identities callSeq hCall s
  have hAll : ∀ i ∈ callSeq ++ [read], i.identity := by
    intro i hi
    rcases List.mem_append.mp hi with h1 | h2
    · exact hCall i h1
    · simp at h2; subst h2; exact hRead
  have hAll2 : ∀ i ∈ read :: callSeq, i.identity := by
    intro i hi
    rcases List.mem_cons.mp hi with rfl | h2
    · exact hRead
    · exact hCall i h2
  exact ⟨run_identities _ hAll s, run_identities _ hAll2 s, by rw [hRunCall]⟩

/-- Every call-argument check in `callSeq` executes before the subscript read's
    check in the lowered sequence `callSeq ++ [read]`, and every check sees the
    entry state `s`. -/
theorem call_checks_execute_before_read {σ : Type}
    (callSeq : List (Instr σ)) (read : Instr σ)
    (hCall : ∀ i ∈ callSeq, i.identity) (s : σ) :
    checks (callSeq ++ [read]) s =
      callSeq.map (fun i => i.check s) ++ [read.check s] := by
  induction callSeq generalizing s with
  | nil => simp [checks]
  | cons i rest ih =>
    simp only [List.cons_append, checks, List.map]
    rw [hCall i (by simp) s]
    rw [ih (fun j hj => hCall j (by simp [hj])) s]

/-- Witness that a releasing call does NOT commute with a read of the same
    pointer: `true` = live, `false` = released. A read after a release sees
    `false` (UAF), whereas a read before the release sees `true`. Thus
    releasing callees must be refused (`non_borrowed_formal_is_refused`). -/
theorem releasing_call_does_not_commute :
    let release : Instr Bool := { transfer := fun _ => false, check := fun s => s }
    let read : Instr Bool := { transfer := fun s => s, check := fun s => s }
    read.check (run [release] true) ≠ read.check true := by
  decide

/-- The lowered scalar return escapes no custody (`returned_evaluation_escapes = false`). -/
def escapesCustody : Bool := false

theorem scalar_return_escapes_nothing : escapesCustody = false := rfl

end QCore.CallInSubscriptIndex
