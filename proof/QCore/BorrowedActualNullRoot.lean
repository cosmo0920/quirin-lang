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
# A C02-P borrowed call actual through an untracked root keeps family S's base (card FQ-05, rule 74va)

C02-P's borrowed actual (`borrowed_actual::borrowed_actual_spans` and
`variadic_nested::tail_access_spans` in `legacy_classify.rs`) exempts a
`ROOT -> FIELD` (or multi-hop `ROOT -> F1 -> F2`) actual over a never-bound
root (`UntrackedBases::never_bound`, premise 4) at a `Borrowed` (or variadic
data-tail) position from the lexical indirect-access gate. That premise says
nothing about nullness, and the resulting `ContractCall` carried **no base
obligation** for `ROOT`: `k_read(p->n, 0, 0); return 0;` and
`return k_read(p->n, 0, 0);` through a null local `p` were both `Safe`
(`old_misses_the_base`).

Rule 74va classifies each C02-P admitted span with `borrowedActualBase`.
`ROOT - > FIELD ...` records `ROOT` in `ContractCall::borrowed_actual_bases`,
which `transfer` checks with family S's base obligation (`base_resolves`,
including rule 14n's named premise and rule 83's null-join refusal).
`RECORD . FIELD ...` reads a record value's member and dereferences no root
pointer. Any other spelling declines (fail-closed) and is not exempted.

* Before the change, every C02-P span was exempted with no base obligation.
  So whatever the tip admits, the base admitted (`the_fix_only_refuses_more`).
  Actuals outside C02-P are untouched (`outside_c02p_unchanged`).
* A record-value read is unchanged (`a_value_read_is_unchanged`). A
  pointer-rooted read (single-hop or multi-hop) is admitted exactly when
  family S's base obligation discharges (`a_root_read_needs_its_base`,
  `a_single_arrow_actual_gets_family_s_verdict`,
  `a_chained_arrow_actual_gets_family_s_verdict`). A discharged root keeps its
  admission (`a_discharged_root_keeps_its_admission`).
* A root read names the leading identifier before `- >`
  (`the_root_is_the_dereferenced_name`), and a value read starts with
  `RECORD . FIELD` (`a_value_read_starts_with_dot`).

## What this is not

This is not a model of the classifier or of the flow check. Each token's
class is the Rust reader's output (trust boundary 28), bound by
`readVectors`. The base obligation is abstracted as a predicate `ok` that the
flow check decides. On the derived-return CFG (rule 119) the flow check reads
the bases through family S's own view, so `ok` is family S's predicate there
too (`a_root_read_needs_its_base`, `a_single_arrow_actual_gets_family_s_verdict`).
-/

namespace QCore.BorrowedActualNullRoot

/-- One token of an admitted borrowed-actual span, as the Rust reader classes it. -/
inductive Tok where
  /-- An identifier (`is_name`). -/
  | ident (name : String)
  /-- `-`. -/
  | minus
  /-- `>`. -/
  | gt
  /-- `.`. -/
  | dot
  /-- Anything else (punctuation, literal, …). -/
  | other
  deriving DecidableEq, Repr

/-- What the C02-P borrowed actual dereferences at its root. -/
inductive Read where
  /-- Record-value member access: no root pointer is dereferenced. -/
  | value
  /-- Pointer-rooted access: `name` carries family S's base obligation. -/
  | root (name : String)
  /-- Declined: not exempted from the lexical gate (fail-closed). -/
  | declined
  deriving DecidableEq, Repr

/-- Rule 74va + card RECORD-VALUE-NULL-MEMBER-DEREF's `borrowed_actual_base`.
Only exact single-hop `ROOT - > FIELD` (`root`) and exact direct record-value
`RECORD . FIELD` (`value`) are admitted here; a record-value pointer member
dereference (`RECORD . PTR - > FIELD`) and a multi-hop chain
(`ROOT - > L1 - > FIELD`) decline fail-closed so the typed chain obligation or
lexical gate governs. -/
def borrowedActualBase : List Tok → Read
  | [.ident r, .minus, .gt, .ident _] => .root r
  | [.ident _, .dot, .ident _] => .value
  | _ => .declined

/-- The base: C02-P exempted whatever it read, with no base obligation. -/
def baseAdmits (c02p later : Bool) : Bool :=
  if c02p then true else later

/-- The tip. `ok` is family S's base obligation discharge, and `later` is the
verdict when C02-P does not exempt the span. -/
def tipAdmits (c02p : Bool) (ts : List Tok) (ok : String → Bool) (later : Bool) : Bool :=
  if c02p then
    match borrowedActualBase ts with
    | .value => true
    | .root r => ok r
    | .declined => later
  else later

/-- Family S's verdict for a read whose dereferenced root is `r`. -/
def familySAdmits (r : String) (ok : String → Bool) : Bool := ok r

theorem the_fix_only_refuses_more (c02p later : Bool) (ts : List Tok) (ok : String → Bool)
    (h : tipAdmits c02p ts ok later = true) : baseAdmits c02p later = true := by
  cases c02p <;> simp_all [tipAdmits, baseAdmits]

theorem outside_c02p_unchanged (ts : List Tok) (ok : String → Bool) (later : Bool) :
    tipAdmits false ts ok later = baseAdmits false later := by
  simp [tipAdmits, baseAdmits]

theorem a_value_read_is_unchanged (ts : List Tok) (ok : String → Bool) (later : Bool)
    (h : borrowedActualBase ts = .value) : tipAdmits true ts ok later = baseAdmits true later := by
  simp [tipAdmits, baseAdmits, h]

theorem a_root_read_needs_its_base (ts : List Tok) (r : String) (ok : String → Bool)
    (later : Bool) (h : borrowedActualBase ts = .root r) :
    tipAdmits true ts ok later = ok r := by
  simp [tipAdmits, h]

theorem a_declined_read_defers (ts : List Tok) (ok : String → Bool) (later : Bool)
    (h : borrowedActualBase ts = .declined) : tipAdmits true ts ok later = later := by
  simp [tipAdmits, h]

theorem a_single_arrow_actual_gets_family_s_verdict (r f : String) (ok : String → Bool)
    (later : Bool) :
    tipAdmits true [.ident r, .minus, .gt, .ident f] ok later = familySAdmits r ok := by
  simp [tipAdmits, borrowedActualBase, familySAdmits]

theorem a_chained_arrow_actual_declines (r f : String) (t : Tok) (rest : List Tok)
    (ok : String → Bool) (later : Bool) :
    tipAdmits true (.ident r :: .minus :: .gt :: .ident f :: t :: rest) ok later = later := by
  simp [tipAdmits, borrowedActualBase]

theorem a_record_value_member_deref_declines (r f : String) (t : Tok) (rest : List Tok)
    (ok : String → Bool) (later : Bool) :
    tipAdmits true (.ident r :: .dot :: .ident f :: t :: rest) ok later = later := by
  simp [tipAdmits, borrowedActualBase]

theorem a_discharged_root_keeps_its_admission (r f : String)
    (ok : String → Bool) (later : Bool) (h : ok r = true) :
    tipAdmits true [.ident r, .minus, .gt, .ident f] ok later = true := by
  simp [tipAdmits, borrowedActualBase, h]

theorem the_root_is_the_dereferenced_name (ts : List Tok) (r : String)
    (h : borrowedActualBase ts = .root r) :
    ∃ f, ts = [.ident r, .minus, .gt, .ident f] := by
  unfold borrowedActualBase at h
  split at h
  · cases h
    exact ⟨_, rfl⟩
  · cases h
  · cases h

theorem a_value_read_starts_with_dot (ts : List Tok)
    (h : borrowedActualBase ts = .value) :
    ∃ r f, ts = [.ident r, .dot, .ident f] := by
  unfold borrowedActualBase at h
  split at h
  · cases h
  · cases h
    exact ⟨_, _, rfl⟩
  · cases h

/-- `k_read(p->n, 0, 0)` through a null `p`: admitted at the base, refused at the tip. -/
theorem old_misses_the_base :
    baseAdmits true false = true ∧
      tipAdmits true [.ident "p", .minus, .gt, .ident "n"] (fun _ => false) false = false := by
  decide

/-- The rows the Rust reader is pinned to: a spelling, its tokens and its
reading. The spelling is what the unit test hands `borrowed_actual_base`. -/
def readVectors : List (String × List Tok × Read) := [
  ("p - > n", [.ident "p", .minus, .gt, .ident "n"], .root "p"),
  ("ctx - > buf", [.ident "ctx", .minus, .gt, .ident "buf"], .root "ctx"),
  ("p - > q - > n", [.ident "p", .minus, .gt, .ident "q", .minus, .gt, .ident "n"], .declined),
  ("a - > b - > c - > d",
    [.ident "a", .minus, .gt, .ident "b", .minus, .gt, .ident "c", .minus, .gt, .ident "d"],
    .declined),
  ("s . n", [.ident "s", .dot, .ident "n"], .value),
  ("s . ptr - > n", [.ident "s", .dot, .ident "ptr", .minus, .gt, .ident "n"], .declined),
  ("( p ) - > n", [.other, .ident "p", .other, .minus, .gt, .ident "n"], .declined),
  ("p [ 0 ]", [.ident "p", .other, .other, .other], .declined),
  ("* p", [.other, .ident "p"], .declined),
  ("& p - > n", [.other, .ident "p", .minus, .gt, .ident "n"], .declined),
  ("1 - > n", [.other, .minus, .gt, .ident "n"], .declined),
  ("p - >", [.ident "p", .minus, .gt], .declined),
  ("s .", [.ident "s", .dot], .declined)
]

def readVectorsAgree : Bool :=
  readVectors.all (fun (_, ts, expected) => borrowedActualBase ts == expected)

theorem read_vectors_hold : readVectorsAgree = true := by decide

end QCore.BorrowedActualNullRoot
