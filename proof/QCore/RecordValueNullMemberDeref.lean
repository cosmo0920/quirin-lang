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

import QCore.BorrowedActualNullRoot

/-!
# Dereferencing a pointer member of a record value or null intermediate link (card RECORD-VALUE-NULL-MEMBER-DEREF)

FQ-05 (rule 74va) measured three soundness gaps where a dereference through a
null pointer member of a record value (`struct s r = {0};`) was reported
`Safe`:

1. `return k_read(r.q->n, 0, 0);` (C02-P borrowed call actual in return position)
2. `k_read(r.q->n, 0, 0); return 0;` (C02-P borrowed call actual in statement position)
3. `return r.q->n + 1;` (family S scalar return)

In addition, an intermediate link of a `p->q->n` chain could be stored NULL
(`p->q = 0;`) and subsequently dereferenced without any nullness obligation.

This card closes all three paths fail-closed:

* **C02-P borrowed actuals (`borrowed_actual::borrowed_actual_base`)**: only
  exact `RECORD . FIELD` is `Value` and only exact `ROOT - > FIELD` is
  `Root(ROOT)`. Both `RECORD . PTR - > FIELD` and `ROOT - > PTR - > FIELD`
  decline so the typed chain route or lexical gate governs.
* **Family S (`legacy_return_family::scalar_read`)**: any member selection
  (`. M` or `-> M`) followed by `->` (directly or through closing parentheses)
  outside an untaken conditional arm refuses (`None`).
* **Typed chain obligation (`indirect_chain_access::chain_owner` +
  `legacy_pointer_store`)**: a record-value root (`dereferencedRoot = false`)
  with any dereferenced link (`r.q->n`) refuses fail-closed; an untracked
  pointer root (`dereferencedRoot = true`) with an intermediate link (`p->q->n`)
  stored NULL or possibly-null on any reaching path refuses fail-closed.

Every change is refusing only (`family_s_only_refuses_more`,
`chain_only_refuses_more`, and `BorrowedActualNullRoot.the_fix_only_refuses_more`).
-/

namespace QCore.RecordValueNullMemberDeref

/-- Token class after a member identifier in family S's `scalar_read`. -/
inductive MemberTailTok where
  | minus
  | gt
  | rparen
  | other
  deriving DecidableEq, Repr

/-- Skip closing parentheses immediately after a member name. -/
def skipRparens : List MemberTailTok → List MemberTailTok
  | .rparen :: rest => skipRparens rest
  | ts => ts

/-- Whether the remaining tokens start with `- >`. -/
def startsWithArrow : List MemberTailTok → Bool
  | .minus :: .gt :: _ => true
  | _ => false

/-- Family S's `member_dereferenced_by_arrow`: true when a member selection is
dereferenced by a subsequent `->` outside an untaken conditional arm. -/
def memberDereferencedByArrow (afterMember : List MemberTailTok) (untaken : Bool) : Bool :=
  if untaken then false else startsWithArrow (skipRparens afterMember)

/-- Base family S admitted the member selection regardless of a following `->`. -/
def familySBaseAdmits (otherOk : Bool) : Bool := otherOk

/-- Tip family S refuses whenever `memberDereferencedByArrow` holds. -/
def familySTipAdmits (otherOk : Bool) (afterMember : List MemberTailTok) (untaken : Bool) : Bool :=
  otherOk && !memberDereferencedByArrow afterMember untaken

/-- Obligation shape for an untracked root in `indirect_chain_access::chain_owner`. -/
structure UntrackedChain where
  dereferencedRoot : Bool
  rootNeverBound : Bool
  hasLinks : Bool
  linkMayBeNull : Bool
  deriving DecidableEq, Repr

/-- Base `chain_owner` admitted every untracked chain over a never-bound root. -/
def chainBaseAdmits (c : UntrackedChain) : Bool :=
  c.rootNeverBound

/-- Tip `chain_owner` refuses record-value pointer-member dereferences
(`!dereferencedRoot ∧ hasLinks`) and intermediate links stored null
(`hasLinks ∧ linkMayBeNull`). -/
def chainTipAdmits (c : UntrackedChain) : Bool :=
  if !c.rootNeverBound then false
  else if !c.hasLinks then true
  else if !c.dereferencedRoot then false
  else !c.linkMayBeNull

theorem family_s_only_refuses_more (otherOk : Bool) (afterMember : List MemberTailTok)
    (untaken : Bool) (h : familySTipAdmits otherOk afterMember untaken = true) :
    familySBaseAdmits otherOk = true := by
  cases otherOk <;> simp_all [familySTipAdmits, familySBaseAdmits]

theorem family_s_refuses_record_member_arrow :
    familySTipAdmits true [.minus, .gt, .other] false = false := by
  decide

theorem family_s_refuses_parenthesised_record_member_arrow :
    familySTipAdmits true [.rparen, .minus, .gt, .other] false = false := by
  decide

theorem family_s_keeps_direct_record_member :
    familySTipAdmits true [.other] false = true := by
  decide

theorem family_s_keeps_untaken_arm (otherOk : Bool) (afterMember : List MemberTailTok) :
    familySTipAdmits otherOk afterMember true = otherOk := by
  simp [familySTipAdmits, memberDereferencedByArrow]

theorem chain_only_refuses_more (c : UntrackedChain) (h : chainTipAdmits c = true) :
    chainBaseAdmits c = true := by
  cases c with
  | mk dr rnb hl lmn =>
    cases rnb <;> simp_all [chainTipAdmits, chainBaseAdmits]

theorem record_value_member_deref_always_refuses (c : UntrackedChain)
    (hd : c.dereferencedRoot = false) (hl : c.hasLinks = true) :
    chainTipAdmits c = false := by
  cases c with
  | mk dr rnb hl' lmn =>
    cases rnb <;> simp_all [chainTipAdmits]

theorem record_value_direct_member_keeps_admission (c : UntrackedChain)
    (hd : c.dereferencedRoot = false) (hl : c.hasLinks = false) (hn : c.rootNeverBound = true) :
    chainTipAdmits c = true := by
  simp [chainTipAdmits, hd, hl, hn]

theorem null_intermediate_link_always_refuses (c : UntrackedChain)
    (hl : c.hasLinks = true) (hnull : c.linkMayBeNull = true) :
    chainTipAdmits c = false := by
  cases c with
  | mk dr rnb hl' lmn =>
    cases dr <;> cases rnb <;> simp_all [chainTipAdmits]

theorem non_null_formal_chain_keeps_admission (c : UntrackedChain)
    (hd : c.dereferencedRoot = true) (hn : c.rootNeverBound = true)
    (hl : c.hasLinks = true) (hnull : c.linkMayBeNull = false) :
    chainTipAdmits c = true := by
  simp [chainTipAdmits, hd, hn, hl, hnull]

/-- Base admitted `r.q->n` on a never-bound record value; tip refuses it. -/
theorem old_admitted_record_value_null_member_deref :
    let c : UntrackedChain := {
      dereferencedRoot := false,
      rootNeverBound := true,
      hasLinks := true,
      linkMayBeNull := true
    }
    chainBaseAdmits c = true ∧ chainTipAdmits c = false := by
  decide

/-- All three card spellings and the null intermediate-link chain are refused
across C02-P, family S, and the fallback typed chain obligation. -/
theorem tip_refuses_all_three_spellings :
    let recordChain : UntrackedChain := {
      dereferencedRoot := false,
      rootNeverBound := true,
      hasLinks := true,
      linkMayBeNull := true
    }
    let nullLinkChain : UntrackedChain := {
      dereferencedRoot := true,
      rootNeverBound := true,
      hasLinks := true,
      linkMayBeNull := true
    }
    QCore.BorrowedActualNullRoot.borrowedActualBase
        [.ident "r", .dot, .ident "q", .minus, .gt, .ident "n"] = .declined ∧
    QCore.BorrowedActualNullRoot.borrowedActualBase
        [.ident "p", .minus, .gt, .ident "q", .minus, .gt, .ident "n"] = .declined ∧
    familySTipAdmits true [.minus, .gt, .other] false = false ∧
    chainTipAdmits recordChain = false ∧
    chainTipAdmits nullLinkChain = false := by
  decide

end QCore.RecordValueNullMemberDeref
