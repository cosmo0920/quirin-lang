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

import QCore.AtomicSourceRoute

/-!
# Standard C11 `memory_order` enumerator evaluation in Routes G and T

Lean 4 parity for card `CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T`.
Rust counterpart: `decode_enumerator_order` and
`standard_memory_order_enumerator` in
`crates/qcore-c-gateway/src/atomic_source_route.rs`, wired into Route G
(`crates/qcore-c-gateway/src/legacy_atomic_route.rs`) and Route T
(`atomic_source_route::typed_source_refusal`).

What is proved here:

* The six standard C11 `memory_order_*` enumerators evaluate to Clang's
  canonical numbering (`0..=5`) and decode to valid `SourceOrder` values.
* Valid explicit load/store enumerator orders (`relaxed`, `acquire` for loads;
  `release`, `seq_cst` for stores) route to the same `ModelOrder` as their
  integer-literal counterparts.
* `memory_order_consume` stays refused fail-closed on loads (`.consumeLoad`),
  read-modify-writes (`.consumeOrder`), and stores (`.invalidOrder`).
* Invalid operation/order combinations (release load, acquire store) stay
  refused fail-closed as `.invalidOrder`.
* Non-constant runtime orders and unknown enumerator names stay refused
  fail-closed as `.unevaluatedOrder`.
* Every routed enumerator order satisfies `modelRepresents`.
-/

namespace QCore.AtomicEnumeratorOrder

open QCore.AtomicSourceRoute

/-- Rust `decode_enumerator_order`: canonical C11/Clang numbering of the six
standard `memory_order` enumerators; `none` for any other name (fail-closed). -/
def evalEnumeratorOrder : String → Option Int
  | "memory_order_relaxed" => some 0
  | "memory_order_consume" => some 1
  | "memory_order_acquire" => some 2
  | "memory_order_release" => some 3
  | "memory_order_acq_rel" => some 4
  | "memory_order_seq_cst" => some 5
  | _ => none

/-- Shape of the memory-order operand seen in one function's AST. -/
inductive OrderOperand where
  | intLiteral (v : Int)
  | enumConstant (name : String)
  | runtimeExpr
deriving DecidableEq, Repr

/-- Evaluate a memory-order operand under Routes G and T. -/
def evalOrderOperand : OrderOperand → Option Int
  | .intLiteral v => some v
  | .enumConstant name => evalEnumeratorOrder name
  | .runtimeExpr => none

/-- Route a builtin with an AST memory-order operand. -/
def routeWithOperand (builtin : String) (operand : OrderOperand) :
    Except Refusal (Operation × Option ModelOrder) :=
  route builtin (evalOrderOperand operand)

theorem evalEnumeratorOrder_decodes_valid (s : String) (v : Int)
    (h : evalEnumeratorOrder s = some v) :
    (decodeOrder v).isSome = true := by
  unfold evalEnumeratorOrder at h
  split at h <;> cases h <;> rfl

theorem enumerator_matches_literal (builtin s : String) (v : Int)
    (h : evalEnumeratorOrder s = some v) :
    routeWithOperand builtin (.enumConstant s) = routeWithOperand builtin (.intLiteral v) := by
  simp [routeWithOperand, evalOrderOperand, h]

theorem relaxed_load_admitted :
    routeWithOperand "__c11_atomic_load" (.enumConstant "memory_order_relaxed") =
      .ok (.load, some .relaxed) := rfl

theorem acquire_load_admitted :
    routeWithOperand "__c11_atomic_load" (.enumConstant "memory_order_acquire") =
      .ok (.load, some .acquire) := rfl

theorem release_store_admitted :
    routeWithOperand "__c11_atomic_store" (.enumConstant "memory_order_release") =
      .ok (.store, some .release) := rfl

theorem seq_cst_store_admitted :
    routeWithOperand "__c11_atomic_store" (.enumConstant "memory_order_seq_cst") =
      .ok (.store, some .seqCst) := rfl

theorem consume_load_refused :
    routeWithOperand "__c11_atomic_load" (.enumConstant "memory_order_consume") =
      .error .consumeLoad := rfl

theorem consume_rmw_refused :
    routeWithOperand "__c11_atomic_fetch_add" (.enumConstant "memory_order_consume") =
      .error .consumeOrder := rfl

theorem consume_store_refused :
    routeWithOperand "__c11_atomic_store" (.enumConstant "memory_order_consume") =
      .error .invalidOrder := rfl

theorem release_load_refused :
    routeWithOperand "__c11_atomic_load" (.enumConstant "memory_order_release") =
      .error .invalidOrder := rfl

theorem acquire_store_refused :
    routeWithOperand "__c11_atomic_store" (.enumConstant "memory_order_acquire") =
      .error .invalidOrder := rfl

theorem runtime_order_refused (builtin : String) (c : FormClass) (op : Operation)
    (hlook : lookup builtin = some c)
    (hop : classOperation c = .ok op)
    (hnotinit : op ≠ .init) :
    routeWithOperand builtin .runtimeExpr = .error .unevaluatedOrder := by
  cases op <;> simp [routeWithOperand, evalOrderOperand, route, hlook, hop] at hnotinit ⊢

theorem unknown_enumerator_refused (builtin enumName : String) (c : FormClass) (op : Operation)
    (hlook : lookup builtin = some c)
    (hop : classOperation c = .ok op)
    (hnotinit : op ≠ .init)
    (hunknown : evalEnumeratorOrder enumName = none) :
    routeWithOperand builtin (.enumConstant enumName) = .error .unevaluatedOrder := by
  cases op <;> simp [routeWithOperand, evalOrderOperand, route, hlook, hop, hunknown] at hnotinit ⊢

theorem routed_order_represented (builtin : String) (operand : OrderOperand)
    (op : Operation) (m : ModelOrder)
    (h : routeWithOperand builtin operand = .ok (op, some m)) :
    modelRepresents op m = true := by
  unfold routeWithOperand route at h
  cases hlook : lookup builtin with
  | none => simp [hlook] at h
  | some c =>
    simp [hlook] at h
    cases hclass : classOperation c with
    | error r => simp [hclass] at h
    | ok op' =>
      simp [hclass] at h
      cases op' with
      | init => simp at h
      | load | store | readModifyWrite | compareExchange | threadFence | signalFence =>
        cases heval : evalOrderOperand operand with
        | none => simp [heval] at h
        | some v =>
          simp [heval] at h
          cases hdec : decodeOrder v with
          | none => simp [hdec] at h
          | some o =>
            simp [hdec] at h
            cases o <;> simp [routeOrder] at h <;> rcases h with ⟨rfl, rfl⟩ <;> rfl

end QCore.AtomicEnumeratorOrder
