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
# Unread atomic operand shapes boundary (card CG28-UNREAD-ATOMIC-OPERAND-SHAPES)

Gateway rule 11t. Route G (`crates/qcore-c-gateway/src/legacy_atomic_route.rs`
and `crates/qcore-c-gateway/src/atomic_source_route.rs`) lowers a routed atomic
only through a direct scalar pointer object (`p`, pointee possibly `_Atomic(T)`)
or `&x`, with literal, enumerator, or non-pointer named scalar operand values.

Five atomic operand shapes that Route G does not read stay refused fail-closed
(`Unknown`, never `Safe`):

1. `namedAtomicRmw` — compound assignment or increment on a named `_Atomic`
   object (`_Atomic int counter = 0; counter++;`, `counter += 1;`);
2. `testAndSet` — `__atomic_test_and_set` (implicit written value and byte-flag
   operand; refused in Route G even when the argument is already `char *` and
   Clang emits no `BitCast`);
3. `effectfulOperand` — operand values with side effects
   (`__atomic_fetch_add(p, ext_val(), __ATOMIC_RELAXED)`);
4. `byPointerGeneric` — generic `ByPointer` builtins
   (`__atomic_load`, `__atomic_store`, `__atomic_exchange`);
5. `pointerValuedAtomic` — pointer-valued atomics
   (`__atomic_exchange_n(pp, q, __ATOMIC_ACQ_REL)`).

Direct scalar pointer atomics with pure scalar operands (such as
`__atomic_fetch_add(p, 1, __ATOMIC_RELAXED)`) remain routed and certify `Safe`
in Route G when custody discharges.
-/

namespace QCore.UnreadAtomicOperandShapes

open QCore.AtomicSourceRoute

/-- The five unread atomic operand shapes that Route G refuses fail-closed. -/
inductive UnreadOperandShape where
  | namedAtomicRmw
  | testAndSet
  | effectfulOperand
  | byPointerGeneric
  | pointerValuedAtomic
deriving DecidableEq, Repr

/-- Operand shape presented to Route G's atomic lowering. -/
inductive OperandShape where
  | directScalarPointer
  | unread (u : UnreadOperandShape)
deriving DecidableEq, Repr

/-- Route G's verdict for an atomic statement or return. -/
inductive RouteGVerdict where
  | safe
  | unknown (r : Refusal)
deriving DecidableEq, Repr

/-- The named refusal assigned to each unread atomic operand shape. -/
def refusalOfUnread : UnreadOperandShape → Refusal
  | .namedAtomicRmw => .unsupportedShape
  | .testAndSet => .unsupportedShape
  | .effectfulOperand => .unsupportedShape
  | .byPointerGeneric => .byPointer
  | .pointerValuedAtomic => .nonScalarValue

/-- The three generic `ByPointer` builtins in `ATOMIC_FORM_TABLE`. -/
def byPointerBuiltins : List String := [
  "__atomic_load",
  "__atomic_store",
  "__atomic_exchange"
]

/-- Route G's decision on an atomic operation given its builtin name, optional
evaluated memory order, operand shape, and custody discharge status.
Matches `classify_builtin_with` + `lower_routed` / `lower_qualified_store` in
`atomic_source_route.rs` and `legacy_atomic_route.rs`:
- Every `UnreadOperandShape` refuses fail-closed as `.unknown`.
- `__atomic_test_and_set` is unconditionally refused by Route G even if its
  pointer argument is already `char *` (no Clang `BitCast`).
- A `directScalarPointer` atomic with a routed order certifies `.safe` when
  custody discharges. -/
def routeGDecision (name : String) (order : Option Int)
    (shape : OperandShape) (custodyOk : Bool) : RouteGVerdict :=
  match shape with
  | .unread u => .unknown (refusalOfUnread u)
  | .directScalarPointer =>
    if name == "__atomic_test_and_set" then
      .unknown .unsupportedShape
    else
      match route name order with
      | .error r => .unknown r
      | .ok _ => if custodyOk then .safe else .unknown .unsupportedShape

/-! ## Table-level facts from `QCore.AtomicSourceRoute` -/

/-- Every generic `ByPointer` builtin is listed with `FormClass.byPointer`. -/
theorem by_pointer_builtins_lookup_all :
    byPointerBuiltins.all (fun n => lookup n == some .byPointer) = true := by
  decide

/-- Every generic `ByPointer` builtin is refused by `route` as `.byPointer`
regardless of memory order. -/
theorem by_pointer_builtins_route_refused (name : String) (order : Option Int)
    (hmem : name ∈ byPointerBuiltins) :
    route name order = .error .byPointer := by
  have hlook : lookup name = some .byPointer :=
    beq_iff_eq.mp (List.all_eq_true.mp by_pointer_builtins_lookup_all name hmem)
  simp [route, hlook, classOperation]

/-- `__atomic_test_and_set` is listed as `.readModifyWrite` in `formTable`
(the Route G refusal happens in `lower_routed`, preserving `formTable` parity). -/
theorem test_and_set_listed_as_rmw :
    lookup "__atomic_test_and_set" = some .readModifyWrite := by
  decide

/-! ## Fail-closed refusal of all 5 unread operand shapes -/

/-- Shape 1: compound assignment / increment on a named `_Atomic` object
refuses fail-closed as `unknown .unsupportedShape` (never `safe`). -/
theorem named_atomic_rmw_refused (name : String) (order : Option Int) (custodyOk : Bool) :
    routeGDecision name order (.unread .namedAtomicRmw) custodyOk = .unknown .unsupportedShape ∧
    routeGDecision name order (.unread .namedAtomicRmw) custodyOk ≠ .safe :=
  ⟨rfl, by simp [routeGDecision, refusalOfUnread]⟩

/-- Shape 2: `__atomic_test_and_set` refuses fail-closed as
`unknown .unsupportedShape` (never `safe`), both as `.unread .testAndSet` and
even if passed a direct `char *` pointer with no `BitCast`. -/
theorem test_and_set_refused (name : String) (order : Option Int) (custodyOk : Bool) :
    routeGDecision name order (.unread .testAndSet) custodyOk = .unknown .unsupportedShape ∧
    routeGDecision name order (.unread .testAndSet) custodyOk ≠ .safe :=
  ⟨rfl, by simp [routeGDecision, refusalOfUnread]⟩

/-- `__atomic_test_and_set` never certifies `safe` in Route G under any operand
shape, memory order, or custody state. -/
theorem test_and_set_never_safe_any_shape (order : Option Int)
    (shape : OperandShape) (custodyOk : Bool) :
    routeGDecision "__atomic_test_and_set" order shape custodyOk ≠ .safe := by
  cases shape with
  | unread u => simp [routeGDecision]
  | directScalarPointer => simp [routeGDecision]

/-- Shape 3: operand values with side effects refuse fail-closed as
`unknown .unsupportedShape` (never `safe`). -/
theorem effectful_operand_refused (name : String) (order : Option Int) (custodyOk : Bool) :
    routeGDecision name order (.unread .effectfulOperand) custodyOk = .unknown .unsupportedShape ∧
    routeGDecision name order (.unread .effectfulOperand) custodyOk ≠ .safe :=
  ⟨rfl, by simp [routeGDecision, refusalOfUnread]⟩

/-- Shape 4: generic `ByPointer` `__atomic_load` / `__atomic_store` /
`__atomic_exchange` refuse fail-closed as `unknown .byPointer` (never `safe`). -/
theorem by_pointer_generic_refused (name : String) (order : Option Int) (custodyOk : Bool) :
    routeGDecision name order (.unread .byPointerGeneric) custodyOk = .unknown .byPointer ∧
    routeGDecision name order (.unread .byPointerGeneric) custodyOk ≠ .safe :=
  ⟨rfl, by simp [routeGDecision, refusalOfUnread]⟩

/-- Even if classified with `.directScalarPointer`, every `ByPointer` builtin
still refuses fail-closed as `unknown .byPointer` (never `safe`). -/
theorem by_pointer_builtin_never_safe_any_shape (name : String) (order : Option Int)
    (shape : OperandShape) (custodyOk : Bool) (hmem : name ∈ byPointerBuiltins) :
    routeGDecision name order shape custodyOk ≠ .safe := by
  cases shape with
  | unread u => simp [routeGDecision]
  | directScalarPointer =>
    have hnot : (name == "__atomic_test_and_set") = false := by
      rcases List.mem_cons.mp hmem with rfl | hmem
      · decide
      · rcases List.mem_cons.mp hmem with rfl | hmem
        · decide
        · rcases List.mem_cons.mp hmem with rfl | hmem
          · decide
          · cases hmem
    simp [routeGDecision, hnot, by_pointer_builtins_route_refused name order hmem]

/-- Shape 5: pointer-valued atomics refuse fail-closed as
`unknown .nonScalarValue` (never `safe`). -/
theorem pointer_valued_atomic_refused (name : String) (order : Option Int) (custodyOk : Bool) :
    routeGDecision name order (.unread .pointerValuedAtomic) custodyOk = .unknown .nonScalarValue ∧
    routeGDecision name order (.unread .pointerValuedAtomic) custodyOk ≠ .safe :=
  ⟨rfl, by simp [routeGDecision, refusalOfUnread]⟩

/-- Unified fail-closed theorem: no unread atomic operand shape ever certifies
`safe` in Route G, regardless of builtin name, memory order, or custody state. -/
theorem any_unread_shape_never_safe (name : String) (order : Option Int)
    (u : UnreadOperandShape) (custodyOk : Bool) :
    routeGDecision name order (.unread u) custodyOk ≠ .safe := by
  cases u <;> simp [routeGDecision]

/-- Every unread atomic operand shape maps to a named `unknown` refusal. -/
theorem any_unread_shape_is_unknown (name : String) (order : Option Int)
    (u : UnreadOperandShape) (custodyOk : Bool) :
    ∃ r, routeGDecision name order (.unread u) custodyOk = .unknown r :=
  ⟨refusalOfUnread u, rfl⟩

/-! ## Positive controls: direct scalar pointer atomics with pure scalar operands -/

/-- Positive control: `__atomic_fetch_add(p, 1, __ATOMIC_RELAXED)` with a direct
scalar pointer and pure scalar operand routes and certifies `safe` when custody
discharges. -/
theorem direct_scalar_fetch_add_relaxed_safe :
    route "__atomic_fetch_add" (some 0) = .ok (.readModifyWrite, some .relaxed) ∧
    routeGDecision "__atomic_fetch_add" (some 0) .directScalarPointer true = .safe :=
  ⟨rfl, rfl⟩

/-- `__atomic_fetch_add` with a direct scalar pointer and pure scalar operand
certifies `safe` for every valid C11 non-consume memory order when custody
discharges. -/
theorem direct_scalar_fetch_add_valid_orders_safe (o : SourceOrder) (v : Int)
    (hv : decodeOrder v = some o) (hc : o ≠ .consume) :
    ∃ m, route "__atomic_fetch_add" (some v) = .ok (.readModifyWrite, some m) ∧
      routeGDecision "__atomic_fetch_add" (some v) .directScalarPointer true = .safe := by
  have hlook : lookup "__atomic_fetch_add" = some .readModifyWrite := by decide
  obtain ⟨m, hm⟩ := read_modify_write_routed "__atomic_fetch_add" o v hlook hv hc
  exact ⟨m, hm, by simp [routeGDecision, hm]⟩

/-- Any non-`__atomic_test_and_set` routed atomic with a direct scalar pointer
and pure scalar operand certifies `safe` when custody discharges. -/
theorem direct_scalar_routed_safe (name : String) (order : Option Int)
    (op : Operation) (m : Option ModelOrder)
    (hnot : name ≠ "__atomic_test_and_set")
    (hroute : route name order = .ok (op, m)) :
    routeGDecision name order .directScalarPointer true = .safe := by
  have hbeq : (name == "__atomic_test_and_set") = false := beq_false_of_ne hnot
  simp [routeGDecision, hbeq, hroute]

end QCore.UnreadAtomicOperandShapes
