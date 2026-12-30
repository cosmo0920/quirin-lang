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
# Token step adjacency (card TOKENIZER-NEGATIVE-OPERAND-DECREMENT)

The lexical gateway's tokenizer (`crates/qcore-c-gateway/src/legacy_tokens.rs`)
emits one byte per punctuator, so `x--` and `x - -1` both read `-`, `-`. The
classifier's step gate (`classify_simple_base`'s `has_increment`) and the
scalar write reader (`may_write_token_names`) read a same-sign pair as a
`++`/`--` step, which named the wrong cause for `llabs(offset - -2000)`.

The tokenizer now flags a `+`/`-` it emitted right after the same sign with
white space or a comment between them (`separated_sign`). C11 6.4p1 makes
white space separate preprocessing tokens and phase 2 deletes a line splice
before phase 3 forms them, so a splice never separates. `Token::is_step_pair`
reads a pair as a step unless its second sign is flagged; every synthetic or
rewritten token carries `false`, so its pair stays a step.

This module models the tokenizer's fold and the pair reader and proves:

* the token reader **refines** the old text reader: it only ever removes a
  step, and only for a flagged second sign (`step_pair_implies_text_step`,
  `an_unflagged_pair_reads_as_the_text_pair` — the fail-closed default);
* a **splice never separates**: two signs with only splices between them form
  a step (`adjacent_signs_form_a_step`);
* a **blank or a comment separates**: `- -` and a `-`, comment, `-` run are
  not a step
  (`a_blank_separates_the_signs`, `a_comment_separates_the_signs`);
* only a sign right after the **same** sign, across a gap, is ever flagged
  (`a_flag_needs_the_same_sign_and_a_gap`).

The Rust binding is `crates/qcore-c-gateway/tests/vectors/
token_step_adjacency.vectors.json`, read by the unit test
`token_step_adjacency_vectors_hold`, which runs the real tokenizer and
`Token::is_step_pair` on every row. The model-to-Rust correspondence is a
premise maintained by review (constraint 28), not a theorem.
-/

namespace QCore.TokenStepAdjacency

/-- The two signs that can form a step. -/
inductive Sign where
  | plus
  | minus
  deriving DecidableEq, Repr

/-- The source characters the tokenizer distinguishes here. -/
inductive Ch where
  | sign (s : Sign)
  | blank
  | comment
  | splice
  | other
  deriving DecidableEq, Repr

/-- A token's spelling, as far as the step reader cares. -/
inductive Text where
  | sign (s : Sign)
  | other
  deriving DecidableEq, Repr

/-- A token: its spelling and the tokenizer's `separated_sign` flag. -/
structure Tok where
  text : Text
  separated : Bool
  deriving DecidableEq, Repr

/-- The tokenizer's state: the tokens emitted so far (newest first) and
whether a gap (white space, comment, directive) was passed since the last. -/
structure LexState where
  rev : List Tok
  gap : Bool
  deriving DecidableEq, Repr

/-- Whether the newest emitted token is the sign `s`. -/
def lastIs (st : LexState) (s : Sign) : Bool :=
  match st.rev with
  | t :: _ => t.text == .sign s
  | [] => false

/-- One step of the tokenizer: a gap sets the flag, a splice changes nothing,
and an emitted token clears it. A sign is flagged only across a gap after the
same sign. -/
def lexStep (st : LexState) : Ch → LexState
  | .blank => { st with gap := true }
  | .comment => { st with gap := true }
  | .splice => st
  | .other => { rev := ⟨.other, false⟩ :: st.rev, gap := false }
  | .sign s => { rev := ⟨.sign s, st.gap && lastIs st s⟩ :: st.rev, gap := false }

/-- The tokenizer over a whole source. -/
def lex (cs : List Ch) : List Tok :=
  (cs.foldl lexStep ⟨[], false⟩).rev.reverse

/-- The old text-only reader: any same-sign pair is a step. -/
def textStep (a b : Tok) : Bool :=
  match a.text, b.text with
  | .sign s, .sign t => s == t
  | _, _ => false

/-- `Token::is_step_pair`: a same-sign pair whose second sign is not flagged. -/
def isStepPair (a b : Tok) : Bool :=
  textStep a b && !b.separated

theorem step_pair_implies_text_step (a b : Tok) (h : isStepPair a b = true) :
    textStep a b = true := by
  unfold isStepPair at h
  simp only [Bool.and_eq_true] at h
  exact h.1

/-- Fail-closed default: an unflagged pair (every synthetic token) reads exactly
as the old text reader read it. -/
theorem an_unflagged_pair_reads_as_the_text_pair (a b : Tok) (h : b.separated = false) :
    isStepPair a b = textStep a b := by
  simp [isStepPair, h]

/-- A flagged second sign is never a step. -/
theorem a_flagged_pair_is_never_a_step (a b : Tok) (h : b.separated = true) :
    isStepPair a b = false := by
  simp [isStepPair, h]

theorem a_splice_changes_nothing (st : LexState) : lexStep st .splice = st := rfl

theorem splices_change_nothing (st : LexState) (sp : List Ch)
    (h : ∀ c ∈ sp, c = .splice) : sp.foldl lexStep st = st := by
  induction sp generalizing st with
  | nil => rfl
  | cons c rest ih =>
    have hc : c = .splice := h c (List.mem_cons_self ..)
    subst hc
    simp only [List.foldl_cons, a_splice_changes_nothing]
    exact ih st (fun c hm => h c (List.mem_cons_of_mem _ hm))

/-- Two signs with nothing but line splices between them form a step, whatever
came before: phase 2 joins `-\<new-line>-` into `--`. -/
theorem adjacent_signs_form_a_step (st : LexState) (s : Sign) (sp : List Ch)
    (h : ∀ c ∈ sp, c = .splice) :
    ((Ch.sign s :: sp ++ [Ch.sign s] : List Ch).foldl lexStep st).rev =
      ⟨.sign s, false⟩ :: ⟨.sign s, st.gap && lastIs st s⟩ :: st.rev ∧
    isStepPair ⟨.sign s, st.gap && lastIs st s⟩ ⟨.sign s, false⟩ = true := by
  refine ⟨?_, ?_⟩
  · rw [List.cons_append, List.foldl_cons, List.foldl_append,
      splices_change_nothing _ sp h]
    simp [lexStep, lastIs]
  · cases s <;> simp [isStepPair, textStep]

/-- `x - -1`: a blank between the signs flags the second, so no step. -/
theorem a_blank_separates_the_signs (st : LexState) (s : Sign) :
    ((([.sign s, .blank, .sign s] : List Ch).foldl lexStep st).rev =
      ⟨.sign s, true⟩ :: ⟨.sign s, st.gap && lastIs st s⟩ :: st.rev) ∧
    isStepPair ⟨.sign s, st.gap && lastIs st s⟩ ⟨.sign s, true⟩ = false := by
  refine ⟨?_, a_flagged_pair_is_never_a_step _ _ rfl⟩
  simp [lexStep, lastIs]

/-- A comment between the signs is white space too. -/
theorem a_comment_separates_the_signs (st : LexState) (s : Sign) :
    ((([.sign s, .comment, .sign s] : List Ch).foldl lexStep st).rev =
      ⟨.sign s, true⟩ :: ⟨.sign s, st.gap && lastIs st s⟩ :: st.rev) ∧
    isStepPair ⟨.sign s, st.gap && lastIs st s⟩ ⟨.sign s, true⟩ = false := by
  refine ⟨?_, a_flagged_pair_is_never_a_step _ _ rfl⟩
  simp [lexStep, lastIs]

/-- Only a sign emitted across a gap right after the same sign is flagged:
every other emitted token, an operand or a different sign, keeps `false`. A
gap or splice emits nothing. -/
theorem a_flag_needs_the_same_sign_and_a_gap (st : LexState) (c : Ch) (t : Tok)
    (h : (lexStep st c).rev = t :: st.rev) (hf : t.separated = true) :
    ∃ s, c = .sign s ∧ t.text = .sign s ∧ st.gap = true ∧ lastIs st s = true := by
  cases c with
  | sign s =>
    simp only [lexStep, List.cons.injEq] at h
    obtain ⟨ht, -⟩ := h
    subst ht
    simp only [Bool.and_eq_true] at hf
    exact ⟨s, rfl, rfl, hf.1, hf.2⟩
  | blank => exact absurd h.symm (List.cons_ne_self t st.rev)
  | comment => exact absurd h.symm (List.cons_ne_self t st.rev)
  | splice => exact absurd h.symm (List.cons_ne_self t st.rev)
  | other =>
    simp only [lexStep, List.cons.injEq] at h
    obtain ⟨ht, -⟩ := h
    subst ht
    simp at hf

/-! ## The decision tables the Rust binding reads -/

/-- The pair reader as a table over its three inputs: both tokens signs, the
same spelling, and the second's flag. -/
def stepDecision (bothSigns sameSpelling separated : Bool) : Bool :=
  bothSigns && sameSpelling && !separated

theorem stepDecision_matches_isStepPair (s t : Sign) (sep : Bool) :
    isStepPair ⟨.sign s, false⟩ ⟨.sign t, sep⟩ = stepDecision true (s == t) sep := by
  cases s <;> cases t <;> cases sep <;> rfl

/-- The lexed pair `-`, optional blank, optional splice, `-`, read by the model
tokenizer and the pair reader. -/
def lexedPairIsStep (blankBetween spliceBetween : Bool) : Bool :=
  let gap : List Ch := (if blankBetween then [.blank] else []) ++
    (if spliceBetween then [.splice] else [])
  match lex (.sign .minus :: gap ++ [.sign .minus]) with
  | [a, b] => isStepPair a b
  | _ => false

theorem a_lexed_pair_is_a_step_iff_no_blank (blankBetween spliceBetween : Bool) :
    lexedPairIsStep blankBetween spliceBetween = !blankBetween := by
  cases blankBetween <;> cases spliceBetween <;> decide

/-! ## Sequence step scan (`Token::contains_step`, card TOKENIZER-STEP-ADJACENCY-OTHER-READERS) -/

/-- The old text-only window scan (`texts.windows(2).any(...)`). -/
def hasTextStep : List Tok → Bool
  | a :: b :: rest => textStep a b || hasTextStep (b :: rest)
  | _ => false

/-- `Token::contains_step`: whether any adjacent pair is a step pair. -/
def hasStepPair : List Tok → Bool
  | a :: b :: rest => isStepPair a b || hasStepPair (b :: rest)
  | _ => false

/-- Every reader using `Token::contains_step` refines the text-only window:
it only ever removes steps, never invents one. -/
theorem hasStepPair_implies_hasTextStep :
    ∀ ts : List Tok, hasStepPair ts = true → hasTextStep ts = true
  | [], h => by simp [hasStepPair] at h
  | [_], h => by simp [hasStepPair] at h
  | a :: b :: rest, h => by
    simp only [hasStepPair, Bool.or_eq_true] at h
    simp only [hasTextStep, Bool.or_eq_true]
    cases h with
    | inl hab => exact Or.inl (step_pair_implies_text_step a b hab)
    | inr hrest => exact Or.inr (hasStepPair_implies_hasTextStep (b :: rest) hrest)

/-- Fail-closed default for sequences: when every token is unflagged (e.g.
synthetic tokens), `Token::contains_step` agrees identically with the text
window. -/
theorem unflagged_hasStepPair_eq_hasTextStep :
    ∀ ts : List Tok, (∀ t ∈ ts, t.separated = false) → hasStepPair ts = hasTextStep ts
  | [], _ => rfl
  | [_], _ => rfl
  | a :: b :: rest, h => by
    have hb : b.separated = false := h b (List.mem_cons_of_mem _ (List.mem_cons_self ..))
    have hrest : ∀ t ∈ b :: rest, t.separated = false :=
      fun t ht => h t (List.mem_cons_of_mem _ ht)
    simp only [hasStepPair, hasTextStep, an_unflagged_pair_reads_as_the_text_pair a b hb,
      unflagged_hasStepPair_eq_hasTextStep (b :: rest) hrest]

/-- `a - -1` and `a + +1` carry no step pair in any sequence reader. -/
theorem separated_operand_has_no_step (s : Sign) :
    hasStepPair (lex [.other, .sign s, .blank, .sign s, .other]) = false := by
  cases s <;> decide

/-- `a--` and `a++` remain a step pair in every sequence reader. -/
theorem adjacent_operand_has_step (s : Sign) :
    hasStepPair (lex [.other, .sign s, .sign s, .other]) = true := by
  cases s <;> decide

end QCore.TokenStepAdjacency
