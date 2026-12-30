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
# A dereference through a null pointer member of a record value or intermediate chain link is never `Safe` (card `RECORD-VALUE-NULL-MEMBER-DEREF`)

FQ-05 (rule 74va) measured three admitting gaps on a zero-initialised local
record `struct s r = {0};`:

1. `return k_read(r.q->n, 0, 0);` (return-position C02-P borrowed call actual),
2. `k_read(r.q->n, 0, 0); return 0;` (statement-position C02-P borrowed call actual),
3. `return r.q->n + 1;` (family S scalar return).

In C02-P, `borrowed_actual_base` classified `RECORD . FIELD ...` as `.value`,
so `r.q->n` kept the obligation-free exemption even though it dereferences
`r.q`. In family S, `scalar_read` skipped `.q` and `->n` without checking
whether the `.` member was dereferenced (`->`, `[`, or unary `*`). In addition,
both C02-P and family S checked only the root `p` of a multi-hop chain
`p->q->n`, ignoring an intermediate link `p->q` stored null (`p->q = 0`).

This card closes both gaps in the refusing-only direction:

* In C02-P, `.value` requires exact `RECORD . FIELD` (no trailing `->`);
  `RECORD . PTR -> FIELD` is `.declined` and left to the lexical gate
  (`c02p_record_ptr_member_declined`, `c02p_value_is_exact_dot_field`), while
  plain `RECORD . FIELD` stays `.value` (`c02p_plain_record_member_stays_value`).
  A `ROOT -> F1 -> ...` chain records every dereferenced prefix
  (`c02p_chain_checks_intermediate_link`), so a null intermediate link refuses
  (`c02p_null_intermediate_link_refuses`). Whatever C02-P admits now, rule 74va
  already admitted (`c02p_tip_only_refuses_more`).
* In family S, any `.` member whose result is dereferenced (`->`, `[`, closing
  parens then `->`/`[`, or unary `*`) is refused (`family_s_refuses_dot_arrow`,
  `family_s_refuses_paren_dot_arrow`, `family_s_refuses_dot_subscript`), while
  plain `.` members stay admitted (`family_s_keeps_plain_dot`). Intermediate
  chain links of `p->q->n` carry their own base obligation
  (`family_s_null_intermediate_link_refuses`). Whatever family S admits now,
  the base already admitted (`family_s_only_refuses_more`).
-/

namespace QCore.RecordValueNullMemberDeref

/-- Token classes read by C02-P and family S (trust boundary 28). -/
inductive Tok where
  | ident (name : String)
  | minus
  | gt
  | dot
  | lbracket
  | rbracket
  | rparen
  | other
  deriving DecidableEq, Repr

/-- C02-P borrowed-actual classification with dereferenced chain prefixes. -/
inductive C02PRead where
  | value
  | root (name : String) (prefixes : List String)
  | declined
  deriving DecidableEq, Repr

/-- Collect intermediate dereferenced prefixes after the leading `ROOT ->`. -/
def derefPrefixesAux (acc : String) : List Tok → List String
  | .ident field :: .minus :: .gt :: .ident next :: rest =>
      let nextAcc := acc ++ "->" ++ field
      nextAcc :: derefPrefixesAux nextAcc (.ident next :: rest)
  | _ => []

/-- Base (rule 74va) C02-P reading: `RECORD . FIELD ...` was `.value`,
and `ROOT -> FIELD ...` checked only `ROOT`. -/
def c02pBaseAdmits (c02p : Bool) (ts : List Tok) (ok : String → Bool) (later : Bool) : Bool :=
  if c02p then
    match ts with
    | .ident r :: .minus :: .gt :: .ident _ :: _ => ok r
    | .ident _ :: .dot :: .ident _ :: _ => true
    | _ => later
  else later

/-- Tip C02-P reading: only exact `RECORD . FIELD` is `.value`;
`ROOT -> F1 -> ...` records `ROOT` and every intermediate dereferenced prefix;
`RECORD . PTR -> FIELD` declines fail-closed. -/
def c02pRead : List Tok → C02PRead
  | .ident r :: .minus :: .gt :: .ident f :: rest =>
      .root r (r :: derefPrefixesAux r (.ident f :: rest))
  | [.ident _, .dot, .ident _] => .value
  | _ => .declined

/-- Tip C02-P admission predicate. -/
def c02pTipAdmits (c02p : Bool) (ts : List Tok) (ok : String → Bool) (later : Bool) : Bool :=
  if c02p then
    match c02pRead ts with
    | .value => true
    | .root _ prefixes => prefixes.all ok
    | .declined => later
  else later

theorem c02p_tip_only_refuses_more (c02p later : Bool) (ts : List Tok) (ok : String → Bool)
    (h : c02pTipAdmits c02p ts ok later = true) :
    c02pBaseAdmits c02p ts ok later = true := by
  cases c02p
  · simp_all [c02pTipAdmits, c02pBaseAdmits]
  · simp only [c02pTipAdmits, c02pBaseAdmits, ↓reduceIte] at h ⊢
    cases ts with
    | nil => exact h
    | cons t0 ts1 =>
      cases t0 with
      | ident r =>
        cases ts1 with
        | nil => exact h
        | cons t1 ts2 =>
          cases t1 with
          | minus =>
            cases ts2 with
            | nil => exact h
            | cons t2 ts3 =>
              cases t2 with
              | gt =>
                cases ts3 with
                | nil => exact h
                | cons t3 ts4 =>
                  cases t3 with
                  | ident f =>
                    simp only [c02pRead, List.all_cons, Bool.and_eq_true] at h
                    exact h.1
                  | _ => exact h
              | _ => exact h
          | dot =>
            cases ts2 with
            | nil => exact h
            | cons t2 ts3 =>
              cases t2 with
              | ident f => rfl
              | _ => exact h
          | _ => exact h
      | _ => exact h

theorem c02p_record_ptr_member_declined (r q n : String) :
    c02pRead [.ident r, .dot, .ident q, .minus, .gt, .ident n] = .declined := rfl

theorem c02p_plain_record_member_stays_value (r n : String) :
    c02pRead [.ident r, .dot, .ident n] = .value := rfl

theorem c02p_value_is_exact_dot_field (ts : List Tok) (h : c02pRead ts = .value) :
    ∃ r f, ts = [.ident r, .dot, .ident f] := by
  unfold c02pRead at h
  split at h
  · cases h
  · exact ⟨_, _, rfl⟩
  · cases h

theorem c02p_chain_checks_intermediate_link (p q n : String) (ok : String → Bool) (later : Bool) :
    c02pTipAdmits true [.ident p, .minus, .gt, .ident q, .minus, .gt, .ident n] ok later =
      (ok p && ok (p ++ "->" ++ q)) := by
  simp [c02pTipAdmits, c02pRead, derefPrefixesAux]

theorem c02p_null_intermediate_link_refuses :
    let ok : String → Bool := fun s => s == "p"
    let ts := [.ident "p", .minus, .gt, .ident "q", .minus, .gt, .ident "n"]
    c02pBaseAdmits true ts ok false = true ∧ c02pTipAdmits true ts ok false = false := by
  decide

/-- Family S: whether the tokens immediately following a `.` member name
dereference it (`->`, `[`, or closing parens then `->` / `[`). -/
def dotMemberDereferencedAfter : List Tok → Bool
  | .rparen :: rest => dotMemberDereferencedAfter rest
  | .minus :: .gt :: _ => true
  | .lbracket :: _ => true
  | _ => false

/-- Family S base admission (checked only root `r`, ignored `.` member derefs
and intermediate chain links). -/
def familySBaseAdmits (rootOk : Bool) : Bool := rootOk

/-- Family S tip admission: refuses if any `.` member is dereferenced, and
checks every dereferenced prefix (root plus intermediate links). -/
def familySTipAdmits (dotDeref : Bool) (prefixes : List String) (ok : String → Bool) : Bool :=
  !dotDeref && prefixes.all ok

theorem family_s_only_refuses_more (dotDeref : Bool) (r : String) (rest : List String)
    (ok : String → Bool) (h : familySTipAdmits dotDeref (r :: rest) ok = true) :
    familySBaseAdmits (ok r) = true := by
  simp only [familySTipAdmits, familySBaseAdmits, List.all_cons, Bool.and_eq_true] at h ⊢
  exact h.2.1

theorem family_s_refuses_dot_arrow (n : String) :
    dotMemberDereferencedAfter [.minus, .gt, .ident n] = true := rfl

theorem family_s_refuses_paren_dot_arrow (n : String) :
    dotMemberDereferencedAfter [.rparen, .minus, .gt, .ident n] = true := rfl

theorem family_s_refuses_dot_subscript :
    dotMemberDereferencedAfter [.lbracket, .other, .rbracket] = true := rfl

theorem family_s_keeps_plain_dot :
    dotMemberDereferencedAfter [.other, .other] = false := rfl

theorem family_s_null_intermediate_link_refuses :
    let ok : String → Bool := fun s => s == "p"
    familySBaseAdmits (ok "p") = true ∧ familySTipAdmits false ["p", "p->q"] ok = false := by
  decide

/-- Concrete witness for all three measured spellings (`r.q->n` in return/statement
C02-P actuals and `r.q->n + 1` in family S): base admitted all three, tip refuses
all three. -/
theorem old_admits_all_three_spellings_new_refuses :
    let rqActual := [.ident "r", .dot, .ident "q", .minus, .gt, .ident "n"]
    let ok : String → Bool := fun _ => true
    c02pBaseAdmits true rqActual ok false = true ∧
    c02pTipAdmits true rqActual ok false = false ∧
    familySBaseAdmits true = true ∧
    familySTipAdmits (dotMemberDereferencedAfter [.minus, .gt, .ident "n"]) [] ok = false := by
  decide

/-- Prefix vectors pinned to Rust's `borrowed_actual_deref_prefixes`. -/
def prefixVectors : List (String × List Tok × List String) := [
  ("p - > n", [.ident "p", .minus, .gt, .ident "n"], ["p"]),
  ("p - > q - > n", [.ident "p", .minus, .gt, .ident "q", .minus, .gt, .ident "n"], ["p", "p->q"]),
  ("a - > b - > c - > d",
    [.ident "a", .minus, .gt, .ident "b", .minus, .gt, .ident "c", .minus, .gt, .ident "d"],
    ["a", "a->b", "a->b->c"]),
  ("s . n", [.ident "s", .dot, .ident "n"], []),
  ("s . ptr - > n", [.ident "s", .dot, .ident "ptr", .minus, .gt, .ident "n"], []),
  ("( p ) - > n", [.other, .ident "p", .rparen, .minus, .gt, .ident "n"], [])
]

def prefixVectorsAgree : Bool :=
  prefixVectors.all fun (_, ts, expected) =>
    let actual := match c02pRead ts with
      | .root _ prefixes => prefixes
      | _ => []
    actual == expected

theorem prefix_vectors_hold : prefixVectorsAgree = true := by decide

end QCore.RecordValueNullMemberDeref
