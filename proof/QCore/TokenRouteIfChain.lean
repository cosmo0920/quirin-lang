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
# The token route's `if` / `else if` chain, read in a loop (card FQ-55, rule 13za)

The abstract rule implemented by `Parser::parse_if_chain` and
`CfgBuilder::compile_if_chain`
(`crates/qcore-c-gateway/src/legacy_c.rs`,
`crates/qcore-c-gateway/src/legacy_cfg_builder.rs`) and tested by
`crates/qcore-c-gateway/src/token_route_nesting.rs`.

* **The tree.** The recursion read arm `a` and then, for an `else if`, the
  rest of the chain as `a`'s else-body. The loop reads every arm first and
  folds them from the innermost out. Both build the same tree
  (`the_loop_builds_the_recursive_tree`).
* **The node order.** The recursion compiled arm `a`'s then-body, then its
  else-body (the rest of the chain, in full), then `a`'s own nodes. The loop
  compiles every then-body in chain order, the last else-body, then every
  arm's own nodes from the last arm back. The two orders are the same list
  (`the_loop_pushes_the_recursive_order`), so every node keeps its index.
* **The bound.** A chain of at most `armBound` arms is read as before
  (`within_the_bound_the_chain_is_read`); a longer one is refused by name
  (`beyond_the_bound_the_chain_is_refused`), and a refused body is never
  `Safe` (`a_refused_chain_is_never_safe`).

## What this is not

A proof that the Rust readers are these functions (they are bound by the
differential test over generated chains and by
`lean_arm_bound_is_the_rust_bound`), or that the measured stack figures hold
for every input (they are measurements, recorded in the card's report).
-/

namespace QCore.TokenRouteIfChain

/-- The most arms a chain the token route reads may have; shared with
`legacy_c::IF_CHAIN_ARM_BOUND`. -/
def armBound : Nat := 1024

/-- A chain as the parser builds it: the last arm holds the final else-body,
every other arm holds the next arm as its else-body. -/
inductive Chain (α β : Type) where
  | last : α → β → Chain α β
  | arm : α → Chain α β → Chain α β
  deriving DecidableEq, Repr

/-- The recursive reading: arm `a`, then the rest of the chain as its
else-body. -/
def recursiveRead {α β : Type} : α → List α → β → Chain α β
  | a, [], tail => .last a tail
  | a, b :: rest, tail => .arm a (recursiveRead b rest tail)

/-- The loop's fold: the arms still to wrap, innermost first, around the
chain built so far. -/
def wrap {α β : Type} : List α → Chain α β → Chain α β
  | [], built => built
  | a :: outer, built => wrap outer (.arm a built)

/-- The loop's reading: every arm read in order, then folded from the last. -/
def loopRead {α β : Type} (first : α) (rest : List α) (tail : β) : Chain α β :=
  match (first :: rest).reverse with
  | [] => .last first tail
  | innermost :: outer => wrap outer (.last innermost tail)

theorem wrap_append {α β : Type} (xs ys : List α) (built : Chain α β) :
    wrap (xs ++ ys) built = wrap ys (wrap xs built) := by
  induction xs generalizing built with
  | nil => rfl
  | cons x xs ih => exact ih (.arm x built)

theorem loop_step {α β : Type} (a b : α) (rest : List α) (tail : β) :
    loopRead a (b :: rest) tail = .arm a (loopRead b rest tail) := by
  unfold loopRead
  have h : (a :: b :: rest).reverse = (b :: rest).reverse ++ [a] := by simp
  rw [h]
  cases hr : (b :: rest).reverse with
  | nil => simp at hr
  | cons innermost outer =>
    simp only [List.cons_append]
    rw [wrap_append]
    rfl

/-- **The loop builds the recursive tree.** -/
theorem the_loop_builds_the_recursive_tree {α β : Type} (first : α) (rest : List α) (tail : β) :
    loopRead first rest tail = recursiveRead first rest tail := by
  induction rest generalizing first with
  | nil => rfl
  | cons b rest ih =>
    rw [loop_step, ih]
    rfl

/-- One compile step: a then-body, the final else-body, or an arm's node. -/
inductive Push (α : Type) where
  | thenBody : α → Push α
  | elseBody : Push α
  | node : α → Push α
  deriving DecidableEq, Repr

/-- The recursion's push order. -/
def recursiveOrder {α : Type} : α → List α → List (Push α)
  | a, [] => [.thenBody a, .elseBody, .node a]
  | a, b :: rest => [.thenBody a] ++ recursiveOrder b rest ++ [.node a]

/-- The loop's push order: every then-body, the last else-body, then every
arm's node from the last arm back. -/
def loopOrder {α : Type} (first : α) (rest : List α) : List (Push α) :=
  (first :: rest).map .thenBody ++ [.elseBody] ++ ((first :: rest).reverse.map .node)

/-- **The loop pushes the recursive order.** -/
theorem the_loop_pushes_the_recursive_order {α : Type} (first : α) (rest : List α) :
    loopOrder first rest = recursiveOrder first rest := by
  induction rest generalizing first with
  | nil => rfl
  | cons b rest ih =>
    simp only [recursiveOrder, ← ih, loopOrder, List.map_cons, List.reverse_cons,
      List.map_append, List.map_nil, List.cons_append, List.nil_append, List.append_assoc]

/-- What the token route does with a chain of `n` arms. -/
inductive Reading where
  | read
  | refused
  deriving DecidableEq, Repr

def chainReading (n : Nat) : Reading :=
  if n ≤ armBound then .read else .refused

theorem within_the_bound_the_chain_is_read (n : Nat) (h : n ≤ armBound) :
    chainReading n = .read := by
  simp [chainReading, h]

theorem beyond_the_bound_the_chain_is_refused (n : Nat) (h : armBound < n) :
    chainReading n = .refused := by
  simp [chainReading, Nat.not_le.mpr h]

/-- The verdict a body's reading can reach: a refused body is an
unprojected body, whose unit is `Unknown`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  /-- `Unsafe` (a keyword in Lean). -/
  | violation
  deriving DecidableEq, Repr

/-- The verdicts a reading admits: a read body any (its analysis decides),
a refused body only `unknown`. -/
def admits : Reading → Verdict → Bool
  | .read, _ => true
  | .refused, v => v == .unknown

/-- **A refused chain is never `Safe`.** -/
theorem a_refused_chain_is_never_safe (n : Nat) (h : armBound < n) :
    admits (chainReading n) .safe = false := by
  rw [beyond_the_bound_the_chain_is_refused n h]
  rfl

/-- The bound lies above the deepest chain the recursion survived on a
2 MiB release worker (386 arms, measured): nothing it read is refused. -/
theorem the_bound_keeps_every_recursive_release_reading (n : Nat) (h : n ≤ 386) :
    chainReading n = .read :=
  within_the_bound_the_chain_is_read n (Nat.le_trans h (by decide))

end QCore.TokenRouteIfChain
