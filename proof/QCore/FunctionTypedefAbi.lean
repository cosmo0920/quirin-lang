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
# Function-type typedef ABI projection (gateway rule 12p)

The abstract rule for the declared-ABI reader decision in
`crates/qcore-c-gateway/src/legacy_declared_abi.rs` (`read_function_typedef`
and `TypedefTarget::Function` / `TypedefTarget::FunctionPointer` pointer-depth
projection, card `CG22-OP-CALLBACKS-AND-SERVED-QUEUES`).

## What is proved

* **Parameter ABI projection (`projectParamAbi`).** Exactly one pointer to a
  function-type typedef (`stars = 1`) and a bare function-pointer typedef
  (`stars = 0`) project to `fnptr` (`one_ptr_to_function_is_fnptr`,
  `bare_function_pointer_is_fnptr`). A bare function-type typedef (`stars = 0`),
  any deeper pointer to a function-type typedef (`stars ≥ 2`), and any pointer
  to a function-pointer typedef (`stars ≥ 1`, `ABI-FNPTR-DEPTH1`) stay unread
  (`bare_function_type_is_unread`, `deep_ptr_to_function_is_unread`,
  `ptr_to_function_pointer_is_unread`).
* **Typedef-alias resolution (`resolveAlias`).** Aliasing a function-type
  typedef with `0` stars stays `.function`, with `1` star becomes
  `.functionPointer`, and with `≥ 2` stars refuses (`alias_deep_ptr_refused`);
  aliasing a function-pointer typedef with `≥ 1` star refuses
  (`alias_ptr_to_fnptr_refused`). Resolving an alias and projecting at `0`
  stars agrees with direct parameter projection (`alias_then_project_matches_direct`).
* **Function-typedef syntax recognition (`recognizeFunctionTypedef`).** Fails
  closed whenever the parameter list, identifier name, or return-type head
  violates the admitted shape (`function_typedef_refuses_dirty_head`,
  `function_typedef_refuses_bad_name`, `function_typedef_refuses_empty_head`).

## What this is not

A model of the ABI-reader decision, not an extraction of the Rust token
scanner or the librdkafka contract declarations of rule 12p (trust boundary
28). Single-source decision vectors in
`crates/qcore-c-gateway/tests/vectors/function_typedef_abi.vectors.json` bind
each table to `declared_abi_census` in `crates/qcore-c-gateway/tests/loader_abi.rs`.
-/

namespace QCore.FunctionTypedefAbi

/-- Function-related typedef target recognised by `legacy_declared_abi.rs`. -/
inductive FnTypedefKind where
  | function
  | functionPointer
  deriving DecidableEq, Repr

/-- Parameter ABI projection result for a function-related typedef. -/
inductive AbiProjection where
  | fnptr
  | unread
  deriving DecidableEq, Repr

/-- Alias-chain resolution result (`legacy_declared_abi.rs`). -/
inductive AliasResolution where
  | function
  | functionPointer
  | refused
  deriving DecidableEq, Repr

/-- `legacy_declared_abi.rs`: ABI projection of a parameter declared with
    `stars` pointer levels on `target`. -/
def projectParamAbi (target : FnTypedefKind) (stars : Nat) : AbiProjection :=
  match target, stars with
  | .function, 1 => .fnptr
  | .functionPointer, 0 => .fnptr
  | _, _ => .unread

/-- `legacy_declared_abi.rs`: resolving `typedef TARGET *^stars ALIAS;`. -/
def resolveAlias (target : FnTypedefKind) (stars : Nat) : AliasResolution :=
  match target, stars with
  | .function, 0 => .function
  | .function, 1 => .functionPointer
  | .functionPointer, 0 => .functionPointer
  | _, _ => .refused

/-- Projecting a resolved alias at `0` stars. -/
def projectResolvedAlias : AliasResolution → AbiProjection
  | .functionPointer => .fnptr
  | .function | .refused => .unread

/-- `read_function_typedef`: positive syntax recognition of
    `typedef RET (NAME)(PARAMS)` or `typedef RET NAME(PARAMS)` after stripping
    trailing `__attribute__((...))`. -/
def recognizeFunctionTypedef
    (endsWithParamList validIdentName headNonEmpty headHasDeclaratorPunct : Bool) : Bool :=
  endsWithParamList && validIdentName && headNonEmpty && !headHasDeclaratorPunct

/-! ## Parameter ABI projection theorems -/

theorem one_ptr_to_function_is_fnptr :
    projectParamAbi .function 1 = .fnptr := rfl

theorem bare_function_type_is_unread :
    projectParamAbi .function 0 = .unread := rfl

theorem deep_ptr_to_function_is_unread (k : Nat) (h : 2 ≤ k) :
    projectParamAbi .function k = .unread := by
  match k, h with
  | n + 2, _ => rfl

theorem bare_function_pointer_is_fnptr :
    projectParamAbi .functionPointer 0 = .fnptr := rfl

theorem ptr_to_function_pointer_is_unread (k : Nat) (h : 1 ≤ k) :
    projectParamAbi .functionPointer k = .unread := by
  match k, h with
  | n + 1, _ => rfl

/-! ## Alias resolution theorems -/

theorem alias_deep_ptr_refused (k : Nat) (h : 2 ≤ k) :
    resolveAlias .function k = .refused := by
  match k, h with
  | n + 2, _ => rfl

theorem alias_ptr_to_fnptr_refused (k : Nat) (h : 1 ≤ k) :
    resolveAlias .functionPointer k = .refused := by
  match k, h with
  | n + 1, _ => rfl

theorem alias_then_project_matches_direct (target : FnTypedefKind) (stars : Nat) :
    projectResolvedAlias (resolveAlias target stars) = projectParamAbi target stars := by
  cases target <;> cases stars with
  | zero => rfl
  | succ n =>
    cases n <;> rfl

/-! ## Syntax recognition fail-closed theorems -/

theorem function_typedef_refuses_dirty_head (e v h : Bool) :
    recognizeFunctionTypedef e v h true = false := by
  cases e <;> cases v <;> cases h <;> rfl

theorem function_typedef_refuses_bad_name (e h p : Bool) :
    recognizeFunctionTypedef e false h p = false := by
  cases e <;> cases h <;> cases p <;> rfl

theorem function_typedef_refuses_empty_head (e v p : Bool) :
    recognizeFunctionTypedef e v false p = false := by
  cases e <;> cases v <;> cases p <;> rfl

end QCore.FunctionTypedefAbi
