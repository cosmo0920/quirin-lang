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
# Unparenthesised logical/bitwise AND before an identifier is not its address (card CG10-UNPARENTHESISED-LOGICAL-AND-SEED)

`borrowed_actual::seed_addresses_and_writes` seeds an identifier `p` as
address-taken when the `&` run before `p` ends in a unary `&` operator:
`ampersand_runs::ends_in_address(body, index) && !logical_and_operand::binary_and_before(body, index)`
(bound to `logical_and_operand::SEED_DECISION_VECTORS`).

The model keeps the source's tokens (`STok`) and the unfused character tokens
the reader sees (`CTok`), both as the prefix immediately before the identifier,
most recent token first. It proves:

* **no real unary address is missed** (`a_unary_address_is_seeded`): when the
  source prefix begins with a unary `&` (it does not follow a non-cast operand
  end, and the preceding `&` run respects maximal munch / C11 6.5.10p2), the
  seed answers `true` — including `x && &p`, `(T *)&p`, `f(&p)`, `a = &p`,
  `c ? &p : &q`, `!&p`, `return &p`, and `&p`;
* **a logical AND is not seeded** (`a_logical_and_is_not_seeded`): `x && p`
  (any even maximal-munch run) answers `false`;
* **a bitwise AND is not seeded** (`a_bitwise_and_is_not_seeded`): `x & p`
  (a single `&` after a non-cast operand end) answers `false`;
* **a cast before unary `&` stays seeded** (`a_cast_before_address_is_seeded`):
  `(T *)&p` and undecided `(a)&p` answer `true` (fail-closed);
* **only a non-address is dropped** (`only_non_address_is_dropped`);
* the decision vectors (`decision_vectors_hold`).
-/

namespace QCore.UnparenthesisedLogicalAndSeed

/-- A source token before the identifier: `&`, `&&`, a non-cast operand end
(a non-keyword name, number, `]`, or non-cast `)`), a `)` that may close a
cast, or anything else (`(`, `,`, `=`, `?`, `:`, `!`, `;`, `{`, `return`, ...). -/
inductive STok where
  | amp
  | andand
  | opEnd
  | castClose
  | other
  deriving DecidableEq, Repr

/-- An unfused character token the reader sees, most recent first. -/
inductive CTok where
  | amp
  | opEnd
  | castClose
  | other
  deriving DecidableEq, Repr

/-- One source token's unfused characters, most recent first. -/
def piece : STok → List CTok
  | .amp => [.amp]
  | .andand => [.amp, .amp]
  | .opEnd => [.opEnd]
  | .castClose => [.castClose]
  | .other => [.other]

/-- The reader's view of a source prefix (both most recent first). -/
def split : List STok → List CTok
  | [] => []
  | t :: ts => piece t ++ split ts

/-- Number of consecutive `&` tokens at the head of the prefix (`run_before`). -/
def runBefore : List CTok → Nat
  | .amp :: rest => 1 + runBefore rest
  | _ => 0

/-- Rule 74e: the `&` run ends in a single `&` operator (`ends_in_address`). -/
def endsInAddress (cs : List CTok) : Bool :=
  runBefore cs % 2 == 1

/-- Card CG10-UNPARENTHESISED-LOGICAL-AND-SEED: a single `&` immediately after
a non-cast operand end is a binary bitwise AND (`binary_and_before`). -/
def binaryAndBefore : List CTok → Bool
  | .amp :: .opEnd :: _ => true
  | _ => false

/-- The seed's address decision for an identifier (`ends_in_address && !binary_and_before`). -/
def seedAddress (cs : List CTok) : Bool :=
  endsInAddress cs && !binaryAndBefore cs

/-- Maximal-munch / C11 6.5.10p2 premise on the prefix before an `&` or `&&`:
no single `.amp` immediately precedes another `&`/`&&` in a conforming lexed
source stream. -/
def validRun : List STok → Prop
  | [] => True
  | .andand :: rest => validRun rest
  | .amp :: _ => False
  | .opEnd :: _ => True
  | .castClose :: _ => True
  | .other :: _ => True

private theorem runBefore_split_even (pre : List STok) (h : validRun pre) :
    runBefore (split pre) % 2 = 0 := by
  induction pre with
  | nil => rfl
  | cons t ts ih =>
    cases t with
    | amp => exact False.elim h
    | andand =>
      have hts : runBefore (split ts) % 2 = 0 := ih h
      simp only [split, piece, List.cons_append, List.nil_append, runBefore]
      omega
    | opEnd => rfl
    | castClose => rfl
    | other => rfl

/-- The Rust `SEED_DECISION_VECTORS`, most recent token first. -/
def decisionVectors : List (List CTok × Bool) :=
  [ ([.amp, .amp, .opEnd], false),                 -- `x & & p`
    ([.amp, .opEnd], false),                       -- `x & p`
    ([.amp, .opEnd], false),                       -- `0 & p`
    ([.amp, .opEnd, .opEnd], false),               -- `a ] & p`
    ([.amp, .opEnd, .opEnd, .other, .opEnd], false), -- `f ( x ) & p`
    ([.amp, .opEnd, .opEnd, .other, .opEnd, .other], false), -- `( a + 1 ) & p`
    ([.amp, .amp, .amp, .opEnd], true),            -- `x & & & p`
    ([.amp, .castClose, .other, .opEnd, .other], true), -- `( T * ) & p`
    ([.amp, .castClose, .opEnd, .other], true),    -- `( a ) & p`
    ([.amp, .other, .opEnd], true),                -- `f ( & p )`
    ([.amp, .other, .opEnd, .other, .opEnd], true), -- `g ( a , & p )`
    ([.amp, .other, .opEnd], true),                -- `a = & p`
    ([.amp, .other, .opEnd], true),                -- `c ? & p : & q` (`& p`)
    ([.amp, .other, .opEnd, .amp, .other, .opEnd], true), -- `c ? & p : & q` (`& q`)
    ([.amp, .other], true),                        -- `! & p`
    ([.amp, .other], true),                        -- `return & p`
    ([.amp], true),                                -- `& p`
    ([.amp, .amp, .amp, .amp, .opEnd], false) ]    -- `x & & & & p`

theorem decision_vectors_hold :
    decisionVectors.all (fun (p, r) => seedAddress p == r) = true := by
  decide

/-- **No real unary address is missed.** A unary `&` (following no non-cast
operand end, with a valid maximal-munch preceding run) is always seeded. -/
theorem a_unary_address_is_seeded (pre : List STok)
    (unary : ∀ rest, pre ≠ .opEnd :: rest)
    (hRun : validRun pre) :
    seedAddress (split (.amp :: pre)) = true := by
  have heven : runBefore (split pre) % 2 = 0 := runBefore_split_even pre hRun
  have hodd : endsInAddress (split (.amp :: pre)) = true := by
    simp only [endsInAddress, split, piece, List.cons_append, List.nil_append, runBefore,
      beq_iff_eq]
    omega
  have hnotbin : binaryAndBefore (split (.amp :: pre)) = false := by
    cases pre with
    | nil => rfl
    | cons t ts =>
      cases t with
      | amp => exact False.elim hRun
      | andand => rfl
      | opEnd => exact absurd rfl (unary ts)
      | castClose => rfl
      | other => rfl
  simp [seedAddress, hodd, hnotbin]

/-- **A logical AND is not seeded.** `x && p` (and any even maximal-munch run)
is not treated as taking the address of `p`. -/
theorem a_logical_and_is_not_seeded (pre : List STok) (hRun : validRun pre) :
    seedAddress (split (.andand :: pre)) = false := by
  have heven : runBefore (split pre) % 2 = 0 := runBefore_split_even pre hRun
  have hnotodd : endsInAddress (split (.andand :: pre)) = false := by
    simp only [endsInAddress, split, piece, List.cons_append, List.nil_append, runBefore,
      beq_eq_false_iff_ne]
    omega
  simp [seedAddress, hnotodd]

/-- **A bitwise AND is not seeded.** A single `&` immediately after a non-cast
operand end (`x & p`, `0 & p`, `a[0] & p`, `f(x) & p`) is not treated as taking
the address of `p`. -/
theorem a_bitwise_and_is_not_seeded (rest : List STok) :
    seedAddress (split (.amp :: .opEnd :: rest)) = false := by
  rfl

/-- **A cast before unary `&` stays seeded (fail-closed).** `(T *)&p` and
undecided `(a)&p` are always treated as taking the address of `p`. -/
theorem a_cast_before_address_is_seeded (rest : List STok) :
    seedAddress (split (.amp :: .castClose :: rest)) = true := by
  rfl

/-- **Only a non-address is dropped.** Whenever the token immediately before
`p` is `&` and `seedAddress` answers `false`, either the `&` run is even
(logical AND) or it is a single `&` after a non-cast operand end (bitwise AND). -/
theorem only_non_address_is_dropped (cs : List CTok)
    (h : cs.head? = some .amp) (hn : seedAddress cs = false) :
    endsInAddress cs = false ∨ binaryAndBefore cs = true := by
  cases cs with
  | nil => simp at h
  | cons c rest =>
    cases c with
    | amp =>
      simp only [seedAddress, Bool.and_eq_false_iff, Bool.not_eq_false'] at hn
      exact hn
    | opEnd | castClose | other => simp at h

end QCore.UnparenthesisedLogicalAndSeed
