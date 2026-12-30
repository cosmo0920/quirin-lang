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
# Read-only `<ctype.h>` table classification reads (card K7-CTYPE-TABLE-READS)

The abstract rule implemented by `crates/qcore-c-gateway/src/ctype_table_read.rs`
and its hooks in `typed_access_path.rs`, `legacy_typed_positions.rs`,
`legacy_condition_desugar.rs`, `legacy_classify.rs`, and `value_connective.rs`.

## The rule

On glibc Linux, `<ctype.h>` macros expand to `(*__ctype_b_loc())[expr]` (and
`(*__ctype_tolower_loc())[expr]`, `(*__ctype_toupper_loc())[expr]`). Each
accessor takes no arguments and returns a pointer to a pointer to a `const`
static locale table; reading a scalar element is custody-neutral.

Admission requires every fact in `eligible`:
1. The callee is one of the three glibc `<ctype.h>` table accessors.
2. It has no local definition in the translation unit (`external = true`).
3. Its declaration is a zero-argument prototype (`(void)`).
4. The call site passes zero actuals.
5. Its return type is a two-level pointer to a `const`, non-`volatile`,
   non-`_Atomic` scalar matching the accessor.
6. The expression stands in a read-only scalar subscript position
   (`Position.scalarRead`), never a store, address-of, or pointer read/escape.
7. Both the subscript element and index have scalar types.

Every obligation of the index expression `expr` (such as dereferencing `*p`
inside `(*__ctype_b_loc())[(unsigned char)*p]`) is preserved unchanged
(`index_obligations_preserved`), and any refusal inside `expr` (such as an
uncontracted call) refuses the whole table read (`refused_index_refuses_table_read`).

Faithful Clang AST extraction and Rust/Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.CtypeTableRead

inductive AccessorKind where
  | ctypeB
  | ctypeTolower
  | ctypeToupper
  | other
  deriving DecidableEq, Repr

inductive Position where
  | scalarRead
  | store
  | address
  | pointerRead
  deriving DecidableEq, Repr

def isKnownAccessor : AccessorKind → Bool
  | .other => false
  | _ => true

def eligible (accessor : AccessorKind) (external zeroArgProto zeroActuals constTablePtr : Bool)
    (pos : Position) (scalarElem scalarIndex : Bool) : Bool :=
  isKnownAccessor accessor &&
    external &&
    zeroArgProto &&
    zeroActuals &&
    constTablePtr &&
    (pos == .scalarRead) &&
    scalarElem &&
    scalarIndex

/-- Exhaustive vector check over all 64 flag combinations for a known accessor
    in `Position.scalarRead` (only all-true admits). -/
def vectors : List Bool :=
  List.replicate 63 false ++ [true]

def evaluatedVectors : List Bool :=
  [false, true].flatMap fun a =>
  [false, true].flatMap fun b =>
  [false, true].flatMap fun c =>
  [false, true].flatMap fun d =>
  [false, true].flatMap fun e =>
  [false, true].map fun f =>
    eligible .ctypeB a b c d .scalarRead e f

theorem vectors_match : evaluatedVectors = vectors := by decide

theorem admission_needs_every_fact
    (k : AccessorKind) (ext proto args cptr : Bool) (pos : Position) (se si : Bool)
    (h : eligible k ext proto args cptr pos se si = true) :
    k ≠ .other ∧ ext = true ∧ proto = true ∧ args = true ∧ cptr = true ∧
      pos = .scalarRead ∧ se = true ∧ si = true := by
  cases k <;> cases pos <;> simp_all [eligible, isKnownAccessor]

theorem store_is_refused
    (k : AccessorKind) (ext proto args cptr se si : Bool) :
    eligible k ext proto args cptr .store se si = false := by
  cases k <;> simp [eligible, isKnownAccessor]

theorem address_is_refused
    (k : AccessorKind) (ext proto args cptr se si : Bool) :
    eligible k ext proto args cptr .address se si = false := by
  cases k <;> simp [eligible, isKnownAccessor]

theorem pointer_read_is_refused
    (k : AccessorKind) (ext proto args cptr se si : Bool) :
    eligible k ext proto args cptr .pointerRead se si = false := by
  cases k <;> simp [eligible, isKnownAccessor]

theorem local_definition_is_refused
    (k : AccessorKind) (proto args cptr : Bool) (pos : Position) (se si : Bool) :
    eligible k false proto args cptr pos se si = false := by
  cases k <;> cases pos <;> simp [eligible, isKnownAccessor]

theorem non_const_table_is_refused
    (k : AccessorKind) (ext proto args : Bool) (pos : Position) (se si : Bool) :
    eligible k ext proto args false pos se si = false := by
  cases k <;> cases pos <;> simp [eligible, isKnownAccessor]

theorem non_zero_actuals_is_refused
    (k : AccessorKind) (ext proto cptr : Bool) (pos : Position) (se si : Bool) :
    eligible k ext proto false cptr pos se si = false := by
  cases k <;> cases pos <;> simp [eligible, isKnownAccessor]

theorem unknown_accessor_is_refused
    (ext proto args cptr : Bool) (pos : Position) (se si : Bool) :
    eligible .other ext proto args cptr pos se si = false := by
  simp [eligible, isKnownAccessor]

/-! ## Obligation preservation through the index expression -/

/-- The result of reading the subscript's index expression: either refused
    (e.g. an uncontracted call inside the index) or admitted with the list of
    dereferenced pointer bases whose obligations transfer must check. -/
inductive IndexReading (β : Type) where
  | refused
  | admitted (bases : List β)
  deriving DecidableEq, Repr

/-- Reading `(*F())[index]` adds no custody root and preserves the index's
    obligations verbatim when `admit = true`, refusing otherwise. -/
def readTable {β : Type} (admit : Bool) (index : IndexReading β) : IndexReading β :=
  if admit then index else .refused

theorem index_obligations_preserved {β : Type} (bases : List β) :
    readTable true (.admitted bases) = .admitted bases := rfl

theorem refused_index_refuses_table_read {β : Type} (admit : Bool) :
    readTable admit (.refused : IndexReading β) = .refused := by
  cases admit <;> rfl

theorem ineligible_table_refuses {β : Type} (index : IndexReading β) :
    readTable false index = .refused := rfl

theorem custody_neutral_on_pure_index {β : Type} :
    readTable true (.admitted ([] : List β)) = .admitted [] := rfl

end QCore.CtypeTableRead
