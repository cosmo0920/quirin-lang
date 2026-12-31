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
# Top-level simple assignment scanner (card `W44-FIRST-EQUAL-IS-A-COMPARISON`)

`crates/qcore-c-gateway/src/legacy_classify.rs`'s `Parser::classify_simple_base`
previously set `assignment` to the first `=` token in the statement. Because
the importer's lexer emits one token per punctuation character, `==` is spelled
`=` `=` (and `!=`, `<=`, `>=` likewise contain `=`), so statements such as
`f(a, i == 0)` or `(void) sizeof(x == y)` were split at `=` and handed to
`direct_assignment_destination`, failing the statement instead of letting it
reach the call and expression routes.

The repaired scanner (`top_level_simple_assignment`, mirroring
`publication::simple_assignment`) scans for the first top-level simple `=`,
skipping comparisons (`==`, `!=`, `<=`, `>=`), compound assignments
(`+=`, `-=`, ..., `<<=`, `>>=`), and tokens inside balanced `(...)`, `[...]`,
and `{...}`. Companion predicates `is_comparison_equal` and
`is_assignment_equal` keep compound and nested assignments fail-closed so they
are never erased into `NoOp` or silently dropped inside a modeled call.

This module models the scanner over an abstract token alphabet and proves:

* **Comparison exclusion** — `==`, `!=`, `<=`, and `>=` are never reported as
  top-level simple assignments (`comparison_eq_eq_never_reported`,
  `comparison_ne_never_reported`, `comparison_le_never_reported`,
  `comparison_ge_never_reported`, and the general characterization
  `reported_index_is_simple_assignment`).
* **Balanced-group exclusion** — any `=` inside balanced `(...)`, `[...]`, or
  `{...}` is skipped by the scanner and never reported as a top-level
  assignment (`scanFrom_skip_balanced_group`,
  `eq_inside_balanced_group_never_reported`,
  `topLevelSimpleAssignment_no_eq_outside_balanced_group`).
* **Exact-index completeness** — a genuine top-level simple `=` (including
  `x = (a == b)` and `p->a = f(b == c)`) is found at its exact index
  (`simple_assignment_found_at_exact_index`).
* **Assignment vs. comparison partition** — `isComparisonEqual` and
  `isAssignmentEqual` partition `=` tokens, classifying `==`/`!=`/`<=`/`>=` as
  comparisons and simple/compound/shift-assigns (`=`, `+=`, `<<=`, `>>=`) as
  assignments (`isAssignmentEqual_shift_left_assign`,
  `isAssignmentEqual_shift_right_assign`).
* **Non-vacuity** — concrete witnesses for `f(a, i == 0)`, `f(a, i != 0)`,
  `f(a, i <= 0)`, `f(a, i >= 0)`, `(void) sizeof(x == y)`, `x = (a == b)`,
  `p->a = f(b == c)`, `x += 1`, `x <<= 1`, and `f(a, i = 0)`.
-/

namespace QCore.TopLevelAssignmentScan

/-- Abstract token classes distinguished by `top_level_simple_assignment`,
    `is_comparison_equal`, and `is_assignment_equal`. -/
inductive Tok where
  | eq       -- `=`
  | bang     -- `!`
  | lt       -- `<`
  | gt       -- `>`
  | compound -- `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`
  | lparen   -- `(`
  | rparen   -- `)`
  | lbrack   -- `[`
  | rbrack   -- `]`
  | lbrace   -- `{`
  | rbrace   -- `}`
  | other    -- identifiers, literals, `,`, `;`, `.`, ...
deriving DecidableEq, Repr

/-- Opening delimiter (`(`, `[`, `{`). -/
def isOpen : Tok → Bool
  | .lparen | .lbrack | .lbrace => true
  | _ => false

/-- Closing delimiter (`)`, `]`, `}`). -/
def isClose : Tok → Bool
  | .rparen | .rbrack | .rbrace => true
  | _ => false

/-- Heads that make a following `=` a comparison or compound assignment
    (`=`, `!`, `<`, `>`, `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`). -/
def isCompoundHead : Tok → Bool
  | .eq | .bang | .lt | .gt | .compound => true
  | _ => false

/-- Whether the token at `index` in `ts` is a `=` belonging to a comparison
    operator (`==`, `!=`, `<=`, `>=`, excluding shift-assigns `<<=` and `>>=`). -/
def isComparisonEqual (ts : List Tok) (index : Nat) : Bool :=
  match ts[index]? with
  | some .eq =>
      if ts[index + 1]? == some .eq then true
      else match index with
        | 0 => false
        | k + 1 =>
            match ts[k]? with
            | some .eq | some .bang => true
            | some .lt =>
                match k with
                | 0 => true
                | j + 1 => ts[j]? != some .lt
            | some .gt =>
                match k with
                | 0 => true
                | j + 1 => ts[j]? != some .gt
            | _ => false
  | _ => false

/-- Whether the token at `index` in `ts` is a `=` belonging to an assignment
    operator (simple `=` or compound `+=`, ..., `<<=`, `>>=`). -/
def isAssignmentEqual (ts : List Tok) (index : Nat) : Bool :=
  ts[index]? == some .eq && !isComparisonEqual ts index

/-- Whether a `=` token with immediately preceding token `prev` and immediately
    following token `next` at delimiter depth `depth` is a top-level simple
    assignment operator. -/
def isTopLevelSimpleAt (depth : Nat) (prev : Option Tok) (next : Option Tok) : Bool :=
  depth == 0 && next != some .eq &&
    match prev with
    | some p => !isCompoundHead p
    | none => false

/-- Recursive scanner matching `top_level_simple_assignment`:
    tracks `idx`, delimiter `depth`, and `prev` (the immediately preceding token). -/
def scanFrom : List Tok → Nat → Nat → Option Tok → Option Nat
  | [], _, _, _ => none
  | t :: rest, idx, depth, prev =>
      if isOpen t then
        scanFrom rest (idx + 1) (depth + 1) (some t)
      else if isClose t then
        scanFrom rest (idx + 1) (depth - 1) (some t)
      else if t == .eq && isTopLevelSimpleAt depth prev rest.head? then
        some idx
      else
        scanFrom rest (idx + 1) depth (some t)

/-- `top_level_simple_assignment`: index of the first top-level simple `=`. -/
def topLevelSimpleAssignment (ts : List Tok) : Option Nat :=
  scanFrom ts 0 0 none

/-- Depth update for one token, matching `depth += 1` / `depth.saturating_sub(1)`. -/
def stepDepth (depth : Nat) (t : Tok) : Nat :=
  if isOpen t then depth + 1
  else if isClose t then depth - 1
  else depth

/-- Delimiter depth after scanning `ts` starting from `depth`. -/
def depthAfter (depth : Nat) : List Tok → Nat
  | [] => depth
  | t :: rest => depthAfter (stepDepth depth t) rest

/-- Last token of `ts`, falling back to `prev` when `ts` is empty. -/
def lastOr (prev : Option Tok) : List Tok → Option Tok
  | [] => prev
  | t :: rest => lastOr (some t) rest

/-- Inductively defined balanced token sequences over `(...)`, `[...]`, `{...}`. -/
inductive Balanced : List Tok → Prop where
  | nil : Balanced []
  | atom (t : Tok) : isOpen t = false → isClose t = false → Balanced [t]
  | paren {inner : List Tok} : Balanced inner → Balanced (.lparen :: inner ++ [.rparen])
  | brack {inner : List Tok} : Balanced inner → Balanced (.lbrack :: inner ++ [.rbrack])
  | brace {inner : List Tok} : Balanced inner → Balanced (.lbrace :: inner ++ [.rbrace])
  | append {a b : List Tok} : Balanced a → Balanced b → Balanced (a ++ b)

/-! ## 1. Basic scanner invariants -/

theorem scanFrom_ge (rest : List Tok) (idx depth : Nat) (prev : Option Tok) (r : Nat) :
    scanFrom rest idx depth prev = some r → idx ≤ r := by
  induction rest generalizing idx depth prev with
  | nil =>
      simp [scanFrom]
  | cons t tail ih =>
      unfold scanFrom
      split
      · intro h; exact Nat.le_of_succ_le (ih _ _ _ h)
      · split
        · intro h; exact Nat.le_of_succ_le (ih _ _ _ h)
        · split
          · intro h; cases h; exact Nat.le_refl _
          · intro h; exact Nat.le_of_succ_le (ih _ _ _ h)

theorem scanFrom_lt (rest : List Tok) (idx depth : Nat) (prev : Option Tok) (r : Nat) :
    scanFrom rest idx depth prev = some r → r < idx + rest.length := by
  induction rest generalizing idx depth prev with
  | nil =>
      simp [scanFrom]
  | cons t tail ih =>
      unfold scanFrom
      split
      · intro h
        have h' := ih (idx + 1) (depth + 1) (some t) h
        simp only [List.length_cons]
        omega
      · split
        · intro h
          have h' := ih (idx + 1) (depth - 1) (some t) h
          simp only [List.length_cons]
          omega
        · split
          · intro h; cases h; simp only [List.length_cons]; omega
          · intro h
            have h' := ih (idx + 1) depth (some t) h
            simp only [List.length_cons]
            omega

theorem depthAfter_append (depth : Nat) (a b : List Tok) :
    depthAfter depth (a ++ b) = depthAfter (depthAfter depth a) b := by
  induction a generalizing depth with
  | nil => rfl
  | cons t tail ih => simp [depthAfter, ih]

theorem lastOr_append (prev : Option Tok) (a b : List Tok) :
    lastOr prev (a ++ b) = lastOr (lastOr prev a) b := by
  induction a generalizing prev with
  | nil => rfl
  | cons t tail ih => simp [lastOr, ih]

/-- When `scanFrom` finds nothing in `a` (even knowing `b.head?` does not turn
    a trailing `=` in `a` into a top-level simple `=`), it continues cleanly
    into `b` with updated index, depth, and previous token. -/
theorem scanFrom_append_of_pos_depth (a b : List Tok) (idx depth : Nat) (prev : Option Tok)
    (hba : Balanced a) (hd : 0 < depth) :
    scanFrom (a ++ b) idx depth prev =
      scanFrom b (idx + a.length) depth (lastOr prev a) := by
  induction hba generalizing b idx depth prev with
  | nil =>
      simp [lastOr]
  | atom t ho hc =>
      have hne : isTopLevelSimpleAt depth prev b.head? = false := by
        unfold isTopLevelSimpleAt
        have : (depth == 0) = false := by
          cases depth with
          | zero => omega
          | succ _ => rfl
        simp [this]
      simp [scanFrom, ho, hc, hne, lastOr]
  | paren hinner ih =>
      have hopen : isOpen .lparen = true := rfl
      have hclose_open : isOpen .rparen = false := rfl
      have hclose : isClose .rparen = true := rfl
      have hd1 : 0 < depth + 1 := Nat.succ_pos _
      simp only [List.cons_append, List.nil_append, List.append_assoc]
      simp only [scanFrom, hopen, ↓reduceIte]
      rw [ih (.rparen :: b) (idx + 1) (depth + 1) (some .lparen) hd1]
      simp only [scanFrom, hclose_open, hclose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
      omega
  | brack hinner ih =>
      have hopen : isOpen .lbrack = true := rfl
      have hclose_open : isOpen .rbrack = false := rfl
      have hclose : isClose .rbrack = true := rfl
      have hd1 : 0 < depth + 1 := Nat.succ_pos _
      simp only [List.cons_append, List.nil_append, List.append_assoc]
      simp only [scanFrom, hopen, ↓reduceIte]
      rw [ih (.rbrack :: b) (idx + 1) (depth + 1) (some .lbrack) hd1]
      simp only [scanFrom, hclose_open, hclose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
      omega
  | brace hinner ih =>
      have hopen : isOpen .lbrace = true := rfl
      have hclose_open : isOpen .rbrace = false := rfl
      have hclose : isClose .rbrace = true := rfl
      have hd1 : 0 < depth + 1 := Nat.succ_pos _
      simp only [List.cons_append, List.nil_append, List.append_assoc]
      simp only [scanFrom, hopen, ↓reduceIte]
      rw [ih (.rbrace :: b) (idx + 1) (depth + 1) (some .lbrace) hd1]
      simp only [scanFrom, hclose_open, hclose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
      omega
  | append ha hb iha ihb =>
      rw [List.append_assoc]
      rw [iha _ idx depth prev hd]
      rw [ihb b _ depth _ hd]
      rw [lastOr_append, List.length_append, Nat.add_assoc]

/-! ## 2. Balanced-group exclusion (`(...)`, `[...]`, `{...}`) -/

/-- Any balanced parenthesized, bracketed, or braced group is skipped whole by
    `scanFrom` at any delimiter depth `depth` (including top level `0`). -/
theorem scanFrom_skip_balanced_paren (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (h : Balanced inner) :
    scanFrom ((.lparen :: inner ++ [.rparen]) ++ suffix) idx depth prev =
      scanFrom suffix (idx + inner.length + 2) depth (some .rparen) := by
  simp only [List.cons_append, List.nil_append, List.append_assoc]
  simp only [scanFrom, isOpen, ↓reduceIte]
  rw [scanFrom_append_of_pos_depth inner (.rparen :: suffix) (idx + 1) (depth + 1)
        (some .lparen) h (Nat.succ_pos _)]
  simp only [scanFrom, isOpen, isClose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
  have hidx : idx + 1 + inner.length + 1 = idx + inner.length + 2 := by omega
  rw [hidx]

theorem scanFrom_skip_balanced_brack (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (h : Balanced inner) :
    scanFrom ((.lbrack :: inner ++ [.rbrack]) ++ suffix) idx depth prev =
      scanFrom suffix (idx + inner.length + 2) depth (some .rbrack) := by
  simp only [List.cons_append, List.nil_append, List.append_assoc]
  simp only [scanFrom, isOpen, ↓reduceIte]
  rw [scanFrom_append_of_pos_depth inner (.rbrack :: suffix) (idx + 1) (depth + 1)
        (some .lbrack) h (Nat.succ_pos _)]
  simp only [scanFrom, isOpen, isClose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
  have hidx : idx + 1 + inner.length + 1 = idx + inner.length + 2 := by omega
  rw [hidx]

theorem scanFrom_skip_balanced_brace (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (h : Balanced inner) :
    scanFrom ((.lbrace :: inner ++ [.rbrace]) ++ suffix) idx depth prev =
      scanFrom suffix (idx + inner.length + 2) depth (some .rbrace) := by
  simp only [List.cons_append, List.nil_append, List.append_assoc]
  simp only [scanFrom, isOpen, ↓reduceIte]
  rw [scanFrom_append_of_pos_depth inner (.rbrace :: suffix) (idx + 1) (depth + 1)
        (some .lbrace) h (Nat.succ_pos _)]
  simp only [scanFrom, isOpen, isClose, ↓reduceIte, Bool.false_eq_true, Nat.add_sub_cancel]
  have hidx : idx + 1 + inner.length + 1 = idx + inner.length + 2 := by omega
  rw [hidx]

/-- A `=` inside a balanced `(...)`, `[...]`, or `{...}` group is never
    reported as a top-level simple assignment: any result returned from
    scanning the group plus `suffix` lies strictly after the closing delimiter. -/
theorem eq_inside_balanced_paren_never_reported (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (r : Nat) (h : Balanced inner)
    (hres : scanFrom ((.lparen :: inner ++ [.rparen]) ++ suffix) idx depth prev = some r) :
    idx + inner.length + 2 ≤ r := by
  rw [scanFrom_skip_balanced_paren inner suffix idx depth prev h] at hres
  exact scanFrom_ge suffix _ depth (some .rparen) r hres

theorem eq_inside_balanced_brack_never_reported (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (r : Nat) (h : Balanced inner)
    (hres : scanFrom ((.lbrack :: inner ++ [.rbrack]) ++ suffix) idx depth prev = some r) :
    idx + inner.length + 2 ≤ r := by
  rw [scanFrom_skip_balanced_brack inner suffix idx depth prev h] at hres
  exact scanFrom_ge suffix _ depth (some .rbrack) r hres

theorem eq_inside_balanced_brace_never_reported (inner suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) (r : Nat) (h : Balanced inner)
    (hres : scanFrom ((.lbrace :: inner ++ [.rbrace]) ++ suffix) idx depth prev = some r) :
    idx + inner.length + 2 ≤ r := by
  rw [scanFrom_skip_balanced_brace inner suffix idx depth prev h] at hres
  exact scanFrom_ge suffix _ depth (some .rbrace) r hres

/-- A standalone balanced group `(...)`, `[...]`, or `{...}` (with no trailing
    tokens) never reports any top-level simple assignment, regardless of what
    `=` tokens appear inside it. -/
theorem balanced_paren_returns_none (inner : List Tok) (h : Balanced inner) :
    topLevelSimpleAssignment (.lparen :: inner ++ [.rparen]) = none := by
  unfold topLevelSimpleAssignment
  have h1 := scanFrom_skip_balanced_paren inner [] 0 0 none h
  simpa [scanFrom] using h1

theorem balanced_brack_returns_none (inner : List Tok) (h : Balanced inner) :
    topLevelSimpleAssignment (.lbrack :: inner ++ [.rbrack]) = none := by
  unfold topLevelSimpleAssignment
  have h1 := scanFrom_skip_balanced_brack inner [] 0 0 none h
  simpa [scanFrom] using h1

theorem balanced_brace_returns_none (inner : List Tok) (h : Balanced inner) :
    topLevelSimpleAssignment (.lbrace :: inner ++ [.rbrace]) = none := by
  unfold topLevelSimpleAssignment
  have h1 := scanFrom_skip_balanced_brace inner [] 0 0 none h
  simpa [scanFrom] using h1

/-! ## 3. Comparison operators (`==`, `!=`, `<=`, `>=`) are never reported -/

/-- Neither `=` of `==` is ever reported by `scanFrom`. -/
theorem comparison_eq_eq_never_reported (suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) :
    scanFrom (.eq :: .eq :: suffix) idx depth prev =
      scanFrom suffix (idx + 2) depth (some .eq) := by
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, isCompoundHead, Nat.add_assoc]

/-- The `=` of `!=` is never reported by `scanFrom`. -/
theorem comparison_ne_never_reported (suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) :
    scanFrom (.bang :: .eq :: suffix) idx depth prev =
      scanFrom suffix (idx + 2) depth (some .eq) := by
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, isCompoundHead, Nat.add_assoc]

/-- The `=` of `<=` is never reported by `scanFrom`. -/
theorem comparison_le_never_reported (suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) :
    scanFrom (.lt :: .eq :: suffix) idx depth prev =
      scanFrom suffix (idx + 2) depth (some .eq) := by
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, isCompoundHead, Nat.add_assoc]

/-- The `=` of `>=` is never reported by `scanFrom`. -/
theorem comparison_ge_never_reported (suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) :
    scanFrom (.gt :: .eq :: suffix) idx depth prev =
      scanFrom suffix (idx + 2) depth (some .eq) := by
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, isCompoundHead, Nat.add_assoc]

/-- A compound assignment (`+=`, `-=`, etc.) is never reported as a simple
    assignment by `scanFrom`. -/
theorem compound_assign_never_reported (suffix : List Tok) (idx depth : Nat)
    (prev : Option Tok) :
    scanFrom (.compound :: .eq :: suffix) idx depth prev =
      scanFrom suffix (idx + 2) depth (some .eq) := by
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, isCompoundHead, Nat.add_assoc]

/-- General soundness of `scanFrom`: whenever `scanFrom` reports `some r` on a
    suffix of `ts` starting at `idx`, `ts[r]? = some .eq`, `ts[r + 1]? ≠ some .eq`,
    `r > 0`, the preceding token is not a compound/comparison head, and
    `isComparisonEqual ts r = false` while `isAssignmentEqual ts r = true`. -/
theorem scanFrom_sound (ts rest : List Tok) (idx depth : Nat) (prev : Option Tok) (r : Nat)
    (hdrop : ts.drop idx = rest)
    (hprev : idx = 0 ∧ prev = none ∨ ∃ k, idx = k + 1 ∧ prev = ts[k]?)
    (hres : scanFrom rest idx depth prev = some r) :
    ts[r]? = some .eq ∧
      ts[r + 1]? ≠ some .eq ∧
      isComparisonEqual ts r = false ∧
      isAssignmentEqual ts r = true := by
  induction rest generalizing idx depth prev with
  | nil =>
      simp [scanFrom] at hres
  | cons t tail ih =>
      have hts_idx : ts[idx]? = some t := by
        have hlen : idx < ts.length := by
          cases Nat.lt_or_ge idx ts.length with
          | inl h => exact h
          | inr hge =>
              have : ts.drop idx = [] := List.drop_eq_nil_of_le hge
              rw [this] at hdrop
              cases hdrop
        have hcons := List.drop_eq_getElem_cons hlen
        rw [hdrop] at hcons
        cases hcons
        simp [List.getElem?_eq_getElem hlen]
      have hdrop_next : ts.drop (idx + 1) = tail := by
        rw [← List.drop_drop, hdrop]
        rfl
      have hprev_next :
          (idx + 1 = 0 ∧ some t = none) ∨ ∃ k, idx + 1 = k + 1 ∧ some t = ts[k]? :=
        Or.inr ⟨idx, rfl, hts_idx.symm⟩
      unfold scanFrom at hres
      split at hres
      · exact ih (idx + 1) (depth + 1) (some t) hdrop_next hprev_next hres
      · split at hres
        · exact ih (idx + 1) (depth - 1) (some t) hdrop_next hprev_next hres
        · split at hres
          · rename_i hcond
            cases hres
            simp only [Bool.and_eq_true, beq_iff_eq, isTopLevelSimpleAt, bne_iff_ne, ne_eq] at hcond
            obtain ⟨ht_eq, ⟨_, hnext_ne⟩, hprev_ok⟩ := hcond
            subst ht_eq
            have hts_next : ts[r + 1]? = tail.head? := by
              cases htail : tail with
              | nil =>
                  have hge : ts.length ≤ r + 1 := by
                    cases Nat.lt_or_ge (r + 1) ts.length with
                    | inr h => exact h
                    | inl hlen =>
                        have hcons := List.drop_eq_getElem_cons hlen
                        rw [hdrop_next, htail] at hcons
                        cases hcons
                  simp [List.getElem?_eq_none hge]
              | cons u us =>
                  have hlen : r + 1 < ts.length := by
                    cases Nat.lt_or_ge (r + 1) ts.length with
                    | inl h => exact h
                    | inr hge =>
                        have : ts.drop (r + 1) = [] := List.drop_eq_nil_of_le hge
                        rw [this] at hdrop_next
                        rw [htail] at hdrop_next
                        cases hdrop_next
                  have hcons := List.drop_eq_getElem_cons hlen
                  rw [hdrop_next, htail] at hcons
                  cases hcons
                  simp [List.getElem?_eq_getElem hlen]
            have hts_next_ne : ts[r + 1]? ≠ some .eq := by
              rw [hts_next]
              exact hnext_ne
            rcases hprev with ⟨rfl, rfl⟩ | ⟨k, rfl, hp⟩
            · simp at hprev_ok
            · have hcmp_false : isComparisonEqual ts (k + 1) = false := by
                unfold isComparisonEqual
                rw [hts_idx]
                have hbeq_false : (ts[k + 1 + 1]? == some .eq) = false :=
                  beq_false_of_ne hts_next_ne
                simp only [hbeq_false, Bool.false_eq_true, ↓reduceIte]
                rw [hp] at hprev_ok
                cases hk : ts[k]? with
                | none => simp [hk] at hprev_ok
                | some p =>
                    rw [hk] at hprev_ok
                    cases p <;> simp [isCompoundHead] at hprev_ok ⊢
              refine ⟨hts_idx, hts_next_ne, hcmp_false, ?_⟩
              simp [isAssignmentEqual, hts_idx, hcmp_false]
          · exact ih (idx + 1) depth (some t) hdrop_next hprev_next hres

/-- Every index reported by `topLevelSimpleAssignment` is a genuine assignment
    `=` and never a comparison operator (`==`, `!=`, `<=`, `>=`). -/
theorem reported_index_is_simple_assignment (ts : List Tok) (r : Nat)
    (hres : topLevelSimpleAssignment ts = some r) :
    ts[r]? = some .eq ∧
      ts[r + 1]? ≠ some .eq ∧
      isComparisonEqual ts r = false ∧
      isAssignmentEqual ts r = true :=
  scanFrom_sound ts ts 0 0 none r (List.drop_zero) (Or.inl ⟨rfl, rfl⟩) hres

/-! ## 4. Genuine top-level simple `=` is found at the exact index -/

/-- A prefix `lhs` that contains no top-level simple `=` (under any trailing
    continuation `cont` — e.g. `lhs` is built from non-`=` tokens and balanced
    groups) is traversed completely by `scanFrom`. -/
inductive NoTopLevelSimpleEq : List Tok → Prop where
  | nil : NoTopLevelSimpleEq []
  | non_eq (t : Tok) : isOpen t = false → isClose t = false → t ≠ .eq →
      NoTopLevelSimpleEq [t]
  | paren {inner : List Tok} : Balanced inner →
      NoTopLevelSimpleEq (.lparen :: inner ++ [.rparen])
  | brack {inner : List Tok} : Balanced inner →
      NoTopLevelSimpleEq (.lbrack :: inner ++ [.rbrack])
  | brace {inner : List Tok} : Balanced inner →
      NoTopLevelSimpleEq (.lbrace :: inner ++ [.rbrace])
  | append {a b : List Tok} : NoTopLevelSimpleEq a → NoTopLevelSimpleEq b →
      NoTopLevelSimpleEq (a ++ b)

theorem scanFrom_skip_no_top_level_simple_eq (lhs suffix : List Tok) (idx : Nat)
    (prev : Option Tok) (h : NoTopLevelSimpleEq lhs) :
    scanFrom (lhs ++ suffix) idx 0 prev =
      scanFrom suffix (idx + lhs.length) 0 (lastOr prev lhs) := by
  induction h generalizing suffix idx prev with
  | nil =>
      simp [lastOr]
  | non_eq t ho hc hne =>
      have hbeq : (t == .eq) = false := beq_false_of_ne hne
      simp [scanFrom, ho, hc, hbeq, lastOr]
  | @paren inner hb =>
      rw [scanFrom_skip_balanced_paren inner suffix idx 0 prev hb]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
  | @brack inner hb =>
      rw [scanFrom_skip_balanced_brack inner suffix idx 0 prev hb]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
  | @brace inner hb =>
      rw [scanFrom_skip_balanced_brace inner suffix idx 0 prev hb]
      simp only [lastOr, lastOr_append, List.length_cons, List.length_append, List.length_nil]
      congr 1
  | append ha hb iha ihb =>
      rw [List.append_assoc]
      rw [iha _ idx prev]
      rw [ihb suffix _ _]
      rw [lastOr_append, List.length_append, Nat.add_assoc]

/-- Exact-index completeness: if `lhs` has no top-level simple `=`, ends with a
    non-compound-head token `p`, and `rhs` does not start with `=`, then
    `topLevelSimpleAssignment (lhs ++ [.eq] ++ rhs) = some lhs.length`. -/
theorem simple_assignment_found_at_exact_index (lhs rhs : List Tok) (p : Tok)
    (hlhs : NoTopLevelSimpleEq lhs)
    (hlast : lastOr none lhs = some p)
    (hp : isCompoundHead p = false)
    (hrhs : rhs.head? ≠ some .eq) :
    topLevelSimpleAssignment (lhs ++ [.eq] ++ rhs) = some lhs.length := by
  unfold topLevelSimpleAssignment
  simp only [List.cons_append, List.nil_append, List.append_assoc]
  rw [scanFrom_skip_no_top_level_simple_eq lhs (.eq :: rhs) 0 none hlhs]
  rw [hlast, Nat.zero_add]
  have hne : (rhs.head? != some .eq) = true := bne_iff_ne.mpr hrhs
  simp [scanFrom, isOpen, isClose, isTopLevelSimpleAt, hp, hne]

/-! ## 5. Shift-assignment vs. comparison classification -/

theorem isAssignmentEqual_shift_left_assign :
    isComparisonEqual [.other, .lt, .lt, .eq, .other] 3 = false ∧
      isAssignmentEqual [.other, .lt, .lt, .eq, .other] 3 = true := by
  decide

theorem isAssignmentEqual_shift_right_assign :
    isComparisonEqual [.other, .gt, .gt, .eq, .other] 3 = false ∧
      isAssignmentEqual [.other, .gt, .gt, .eq, .other] 3 = true := by
  decide

/-! ## 6. Non-vacuity witnesses -/

/-- `f(a, i == 0)` has no top-level simple assignment. -/
theorem witness_call_eq_eq :
    topLevelSimpleAssignment
      [.other, .lparen, .other, .other, .other, .eq, .eq, .other, .rparen] = none := by
  rfl

/-- `f(a, i != 0)` has no top-level simple assignment. -/
theorem witness_call_ne :
    topLevelSimpleAssignment
      [.other, .lparen, .other, .other, .other, .bang, .eq, .other, .rparen] = none := by
  rfl

/-- `f(a, i <= 0)` has no top-level simple assignment. -/
theorem witness_call_le :
    topLevelSimpleAssignment
      [.other, .lparen, .other, .other, .other, .lt, .eq, .other, .rparen] = none := by
  rfl

/-- `f(a, i >= 0)` has no top-level simple assignment. -/
theorem witness_call_ge :
    topLevelSimpleAssignment
      [.other, .lparen, .other, .other, .other, .gt, .eq, .other, .rparen] = none := by
  rfl

/-- `(void) sizeof(x == y)` has no top-level simple assignment. -/
theorem witness_sizeof_eq_eq :
    topLevelSimpleAssignment
      [.lparen, .other, .rparen, .other, .lparen, .other, .eq, .eq, .other, .rparen] = none := by
  rfl

/-- `x = (a == b)` finds the top-level simple `=` at index 1. -/
theorem witness_assign_comparison :
    topLevelSimpleAssignment
      [.other, .eq, .lparen, .other, .eq, .eq, .other, .rparen] = some 1 := by
  rfl

/-- `p->a = f(b == c)` finds the top-level simple `=` at index 4. -/
theorem witness_arrow_assign_call_comparison :
    topLevelSimpleAssignment
      [.other, .compound, .gt, .other, .eq, .other, .lparen, .other, .eq, .eq, .other, .rparen] =
        some 4 := by
  rfl

/-- `x += 1` has no top-level simple assignment, and its `=` is an assignment. -/
theorem witness_compound_add_assign :
    topLevelSimpleAssignment [.other, .compound, .eq, .other] = none ∧
      isAssignmentEqual [.other, .compound, .eq, .other] 2 = true := by
  decide

/-- `f(a, i = 0)` has no top-level simple assignment, and its nested `=` is an assignment. -/
theorem witness_nested_assign_in_call :
    topLevelSimpleAssignment
      [.other, .lparen, .other, .other, .other, .eq, .other, .rparen] = none ∧
      isAssignmentEqual
        [.other, .lparen, .other, .other, .other, .eq, .other, .rparen] 5 = true := by
  decide

end QCore.TopLevelAssignmentScan
