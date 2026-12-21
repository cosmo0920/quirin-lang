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
# An offset `return` of a live tracked base refuses (rule 124, da68f6e89)

The abstract rule implemented by `LegacyInstruction::OffsetReturn` in
`crates/qcore-c-gateway/src/legacy_c.rs` (`offset_return_bases`) and its
per-path decision `offset_return_instruction` in `legacy_transfer.rs`.

An admitted `return` expression whose binary `+` or `-` has a plain name the
body may bind as an operand (`return header + 1;` in a header-prefixed
allocator), or that is a typedef cast of one such name (`return (flb_sds_t)
encoded;`, card 803126990, `cast_return_binding`), was the `NoOp` exit at
704dff641: the offset escapes the base's
identity unmodeled, and the exit then accused the base as a `Leak`. The rule
decides the exit per path: where some base binds a live tracked identity, the
exit is the `return` position's refusal (`Unknown`; the refused hand-on
withdraws the base, so it is never accused); otherwise it is the `NoOp` it was.

## What is proved

* the exit refuses exactly when some base is live (`refuses_iff_a_live_base`);
* with no live base the answer is the old `NoOp` (`no_live_base_keeps_the_noop`),
  so outside its case the rule changes nothing;
* the rule only replaces a `NoOp` by a refusal and never discharges
  (`the_rule_never_discharges`);
* a live base is never `Safe` and never accused at the exit
  (`a_live_base_is_withdrawn_not_accused`), where the old exit accused it
  (`the_old_exit_accused_the_live_base`).

## What this is not

That `offset_return_bases` names every operand that can carry the returned
pointer's identity, and that the transfer's live bit is the flow's, are review
premises (trust boundary 28). A base the reader misses keeps the old answer.
-/

namespace QCore.OffsetReturnRefusal

/-- The exit instruction of an admitted `return`. -/
inductive Exit where
  | noop
  | refuse
  deriving DecidableEq, Repr

/-- `offset_return_instruction`: each base's flag is whether it binds a live
tracked identity on this path. -/
def decide (bases : List Bool) : Exit := if bases.any id then .refuse else .noop

/-- The answer at 704dff641: the admitted expression's `NoOp`. -/
def old (_ : List Bool) : Exit := .noop

theorem refuses_iff_a_live_base (bases : List Bool) :
    decide bases = .refuse ↔ true ∈ bases := by
  unfold decide
  cases h : bases.any id <;> simp_all

theorem no_live_base_keeps_the_noop (bases : List Bool) (h : true ∉ bases) :
    decide bases = old bases := by
  have : bases.any id = false := by
    cases hb : bases.any id with
    | false => rfl
    | true => exact absurd (by simpa using hb) h
  simp [decide, old, this]

theorem the_rule_never_discharges (bases : List Bool) :
    decide bases = old bases ∨ decide bases = .refuse := by
  unfold decide old
  cases bases.any id <;> simp

inductive Verdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- The exit's verdict for the base: a refusal withdraws it (`Unknown`); a
`NoOp` leaves a live base to the leak report. -/
def verdict (e : Exit) (live : Bool) : Verdict :=
  match e with
  | .refuse => .unknown
  | .noop => if live then .«unsafe» else .safe

theorem a_live_base_is_withdrawn_not_accused (bases : List Bool) (h : true ∈ bases) :
    verdict (decide bases) true = .unknown := by
  rw [(refuses_iff_a_live_base bases).2 h]
  rfl

theorem the_old_exit_accused_the_live_base (bases : List Bool) :
    verdict (old bases) true = .«unsafe» := rfl

/-- `return h + 1;` with `h` live, and `return p + i;` with neither live. -/
theorem the_pinned_rows :
    decide [true] = .refuse ∧ decide [false, false] = .noop := by
  constructor <;> rfl

end QCore.OffsetReturnRefusal
