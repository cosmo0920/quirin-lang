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
# The W43 descriptor guard at a retaining call's minted name
(card RETAINING-CALL-DESCRIPTOR-BORROW)

The abstract rule implemented by `descriptor_arguments_borrowed` and
`guard_callee_name` in `crates/qcore-c-gateway/src/retention_descriptor.rs`,
applied by `Parser::classify_simple_descriptors` in
`crates/qcore-c-gateway/src/legacy_classify.rs`.

Rule 12t classifies a retaining call under a minted callee name
(`qcore_retained__<declared>`), which is never in `declared_callees`. The W43
descriptor guard (`classify_simple_descriptors`) checks that every callee of a
`ContractCall` reading a tracked descriptor is in `declared_callees`. Before
this card, card FQ-34 resolved the minted name only when the retaining
declaration itself retained a descriptor (`r.descriptor`), so a tracked
descriptor passed to a `Borrowed` `i32` position of any other retaining
declaration (e.g. `mk_event_add` or `flb_input_set_collector_event`) was
refused as undeclared.

This card resolves a minted retaining name `qcore_retained__<declared>` to
`<declared>` for the W43 descriptor guard **only** when:

1. `<declared>` has a retaining contract in force;
2. `<declared>` is in `declared_callees` (never an inferred/derived summary);
3. every tracked descriptor passed directly as an argument of the call sits at
   a declared `Borrowed` parameter position (never `Consumed`, `Released`,
   `ReleasedIfHeap`, `Owned`, `Out`, `Stored`, `Removed`, or a variadic tail).

Otherwise the minted name is kept, which is never in `declared_callees`, so the
guard refuses fail-closed.

## What this is not

This models the W43 descriptor guard's callee-name resolution decision, not C
parsing or CFG construction. Review premises (trust boundary 28):

* faithful extraction of `arguments`, `parameters`, and `descriptor_names`;
* that rule 12t's reserved prefix `qcore_retained__` is escaped in source, so a
  plain callee name is never a minted one (`CalleeName` has two constructors);
* that `declared_callees` contains only declared names (never minted names);
* the correspondence with the compiled Rust.
-/

namespace QCore.RetainingCallDescriptorBorrow

/-- A callee name at the W43 descriptor guard: either a plain source name or a
minted retaining name (`qcore_retained__<id>`). -/
inductive CalleeName where
  | plain (id : Nat)
  | minted (id : Nat)
  deriving DecidableEq, Repr

/-- The parameter custody modes of `qcore_schemas::contract::ResourceParameterMode`. -/
inductive ParamMode where
  | borrowed
  | owned
  | consumed
  | released
  | releasedIfHeap
  | out
  | stored
  | removed
  deriving DecidableEq, Repr

/-- Whether `arguments` (plain identifier names at each argument index) places
every tracked descriptor at a declared `Borrowed` parameter position
(`retention_descriptor::descriptor_arguments_borrowed`). -/
def descriptorArgsBorrowedAux : Nat → List (Option Nat) → List ParamMode → (Nat → Bool) → Bool
  | _, [], _, _ => true
  | i, none :: rest, params, isDesc =>
      descriptorArgsBorrowedAux (i + 1) rest params isDesc
  | i, some v :: rest, params, isDesc =>
      (!isDesc v || params[i]? == some .borrowed) &&
        descriptorArgsBorrowedAux (i + 1) rest params isDesc

def descriptorArgsBorrowed (args : List (Option Nat)) (params : List ParamMode)
    (isDesc : Nat → Bool) : Bool :=
  descriptorArgsBorrowedAux 0 args params isDesc

/-- `retention_descriptor::guard_callee_name`: resolve a minted retaining name
only when every tracked descriptor argument is `Borrowed`, the callee has a
retaining contract, and the callee is declared. -/
def guardCalleeName (callee : CalleeName) (hasRetaining isDeclared : Nat → Bool)
    (allBorrowed : Bool) : CalleeName :=
  match callee with
  | .plain id => .plain id
  | .minted id =>
      if allBorrowed && hasRetaining id && isDeclared id then .plain id else .minted id

/-- Whether a resolved callee name is in `declared_callees`: a minted name is
never in `declared_callees`. -/
def inDeclaredCallees (isDeclared : Nat → Bool) : CalleeName → Bool
  | .plain id => isDeclared id
  | .minted _ => false

/-- The W43 descriptor guard's admission predicate for one call. -/
def guardAdmits (callee : CalleeName) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool) : Bool :=
  inDeclaredCallees isDeclared
    (guardCalleeName callee hasRetaining isDeclared (descriptorArgsBorrowed args params isDesc))

/-! ## Helper lemmas on `descriptorArgsBorrowedAux` -/

private theorem descriptorArgsBorrowedAux_eq_true_iff (k : Nat) (args : List (Option Nat))
    (params : List ParamMode) (isDesc : Nat → Bool) :
    descriptorArgsBorrowedAux k args params isDesc = true ↔
      ∀ j v, args[j]? = some (some v) → isDesc v = true → params[k + j]? = some .borrowed := by
  induction args generalizing k with
  | nil =>
    simp [descriptorArgsBorrowedAux]
  | cons a rest ih =>
    cases a with
    | none =>
      simp only [descriptorArgsBorrowedAux, ih]
      constructor
      · intro h j v hj hd
        cases j with
        | zero => simp at hj
        | succ j' =>
          have h' := h j' v hj hd
          rwa [Nat.add_right_comm, Nat.add_assoc] at h'
      · intro h j v hj hd
        have h' := h (j + 1) v hj hd
        rwa [← Nat.add_assoc, Nat.add_right_comm] at h'
    | some v0 =>
      simp only [descriptorArgsBorrowedAux, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
        beq_iff_eq, ih]
      constructor
      · rintro ⟨h0, hrest⟩ j v hj hd
        cases j with
        | zero =>
          simp only [List.getElem?_cons_zero, Option.some.injEq] at hj
          subst hj
          cases h0 with
          | inl hfalse => exact absurd hd (by simp [hfalse])
          | inr hbor => simpa using hbor
        | succ j' =>
          have h' := hrest j' v hj hd
          rwa [Nat.add_right_comm, Nat.add_assoc] at h'
      · intro h
        constructor
        · by_cases hd : isDesc v0 = true
          · exact Or.inr (by simpa using h 0 v0 rfl hd)
          · exact Or.inl (Bool.eq_false_iff.mpr hd)
        · intro j v hj hd
          have h' := h (j + 1) v hj hd
          rwa [← Nat.add_assoc, Nat.add_right_comm] at h'

theorem descriptorArgsBorrowed_iff (args : List (Option Nat)) (params : List ParamMode)
    (isDesc : Nat → Bool) :
    descriptorArgsBorrowed args params isDesc = true ↔
      ∀ (j v : Nat), args[j]? = some (some v) → isDesc v = true →
        params[j]? = some ParamMode.borrowed := by
  simpa [descriptorArgsBorrowed] using descriptorArgsBorrowedAux_eq_true_iff 0 args params isDesc

/-! ## Core soundness and fail-closed theorems -/

/-- A plain (non-minted) callee is read unchanged: admitted iff declared. -/
theorem plain_callee_unchanged (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool) :
    guardAdmits (.plain id) hasRetaining isDeclared args params isDesc = isDeclared id := rfl

/-- A retaining declaration whose tracked descriptor arguments are all at
`Borrowed` positions is admitted under its minted name. -/
theorem retaining_declared_borrowed_admitted (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (hRet : hasRetaining id = true) (hDecl : isDeclared id = true)
    (hBor : ∀ (j v : Nat), args[j]? = some (some v) → isDesc v = true →
      params[j]? = some ParamMode.borrowed) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = true := by
  have hall : descriptorArgsBorrowed args params isDesc = true :=
    (descriptorArgsBorrowed_iff args params isDesc).mpr hBor
  simp [guardAdmits, guardCalleeName, inDeclaredCallees, hall, hRet, hDecl]

/-- A minted call whose callee is not declared (e.g. an inferred/derived
retaining summary) is refused fail-closed. -/
theorem undeclared_retaining_refused (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (hUndecl : isDeclared id = false) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = false := by
  simp [guardAdmits, guardCalleeName, inDeclaredCallees, hUndecl]

/-- A minted call with no retaining contract in force is refused fail-closed. -/
theorem without_retaining_contract_refused (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (hNoRet : hasRetaining id = false) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = false := by
  simp [guardAdmits, guardCalleeName, inDeclaredCallees, hNoRet]

/-- Any tracked descriptor argument at a non-borrowed position (or past the
declared parameter list) causes `descriptorArgsBorrowed` to return `false` and
the W43 guard to refuse the retaining call fail-closed. -/
theorem non_borrowed_descriptor_arg_refused (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (j v : Nat) (hArg : args[j]? = some (some v)) (hDesc : isDesc v = true)
    (hNotBor : params[j]? ≠ some .borrowed) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = false := by
  have hFalse : descriptorArgsBorrowed args params isDesc = false := by
    cases h : descriptorArgsBorrowed args params isDesc with
    | false => rfl
    | true =>
      have := (descriptorArgsBorrowed_iff args params isDesc).mp h j v hArg hDesc
      exact absurd this hNotBor
  simp [guardAdmits, guardCalleeName, inDeclaredCallees, hFalse]

/-- Concrete corollary: a tracked descriptor at a `Consumed` position of a
retaining declaration is refused fail-closed. -/
theorem consuming_descriptor_arg_refused (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (j v : Nat) (hArg : args[j]? = some (some v)) (hDesc : isDesc v = true)
    (hCons : params[j]? = some .consumed) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = false :=
  non_borrowed_descriptor_arg_refused id hasRetaining isDeclared args params isDesc j v hArg hDesc
    (by simp [hCons])

/-- Concrete corollary: a tracked descriptor in a variadic tail (past the
declared parameters) of a retaining declaration is refused fail-closed. -/
theorem variadic_tail_descriptor_arg_refused (id : Nat) (hasRetaining isDeclared : Nat → Bool)
    (args : List (Option Nat)) (params : List ParamMode) (isDesc : Nat → Bool)
    (j v : Nat) (hArg : args[j]? = some (some v)) (hDesc : isDesc v = true)
    (hTail : params[j]? = none) :
    guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = false :=
  non_borrowed_descriptor_arg_refused id hasRetaining isDeclared args params isDesc j v hArg hDesc
    (by simp [hTail])

/-- Soundness converse: if the guard admits a minted retaining call, then its
callee is declared, has a retaining contract, and every tracked descriptor
argument sits at a `Borrowed` parameter position. -/
theorem admitted_minted_call_is_declared_retaining_and_borrowed (id : Nat)
    (hasRetaining isDeclared : Nat → Bool) (args : List (Option Nat)) (params : List ParamMode)
    (isDesc : Nat → Bool)
    (hAdmit : guardAdmits (.minted id) hasRetaining isDeclared args params isDesc = true) :
    isDeclared id = true ∧ hasRetaining id = true ∧
      ∀ (j v : Nat), args[j]? = some (some v) → isDesc v = true →
        params[j]? = some ParamMode.borrowed := by
  simp only [guardAdmits, guardCalleeName] at hAdmit
  split at hAdmit
  · rename_i hcond
    simp only [Bool.and_eq_true] at hcond
    exact ⟨hcond.2, hcond.1.2, (descriptorArgsBorrowed_iff args params isDesc).mp hcond.1.1⟩
  · simp [inDeclaredCallees] at hAdmit

/-- For any callee (plain or minted), the guard never admits an undeclared
callee. -/
theorem guard_never_admits_undeclared (callee : CalleeName)
    (hasRetaining isDeclared : Nat → Bool) (args : List (Option Nat)) (params : List ParamMode)
    (isDesc : Nat → Bool)
    (hAdmit : guardAdmits callee hasRetaining isDeclared args params isDesc = true) :
    match callee with
    | .plain id => isDeclared id = true
    | .minted id => isDeclared id = true := by
  cases callee with
  | plain id => exact hAdmit
  | minted id =>
    exact (admitted_minted_call_is_declared_retaining_and_borrowed id hasRetaining isDeclared
      args params isDesc hAdmit).1

/-! ## Non-vacuity witnesses -/

/-- `mk_event_add(loop, fd, 0, 1, &ev)`: retaining declaration with borrowed `fd`
at index 1 is admitted. -/
theorem mk_event_add_borrowed_fd_admitted :
    guardAdmits (.minted 1) (fun id => id == 1) (fun id => id == 1)
      [some 10, some 20, none, none, none]
      [.borrowed, .borrowed, .borrowed, .borrowed, .borrowed]
      (fun v => v == 20) = true := by
  decide

/-- A retaining declaration taking `fd` at a `Consumed` position is refused. -/
theorem retaining_consumed_fd_refused :
    guardAdmits (.minted 2) (fun id => id == 2) (fun id => id == 2)
      [some 10, some 20, none]
      [.borrowed, .consumed, .borrowed]
      (fun v => v == 20) = false := by
  decide

/-- A derived/inferred retaining summary (not in `declared_callees`) is refused. -/
theorem derived_retaining_summary_refused :
    guardAdmits (.minted 3) (fun id => id == 3) (fun _ => false)
      [some 10, some 20]
      [.borrowed, .borrowed]
      (fun v => v == 20) = false := by
  decide

end QCore.RetainingCallDescriptorBorrow
