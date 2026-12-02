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

import QCore.UncontractedAccessAttribution

/-!
# A member-invocation call's refusal names the leaf (card W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS, gateway rule 12k amended)

The abstract rule implemented by
`crates/qcore-c-gateway/src/callback_member_attribution.rs` (`member_only`,
`member_refusal_of`, `attributes`, `ATTRIBUTION_VECTORS`) and its hooks:
rule 12k's reading in `legacy_uncontracted_access.rs` (the statement and
whole-call return forms) and `Parser::callback_condition_refusal` in
`legacy_callback_member_attribution.rs` (the branch form).

A borrowed-only declaration whose only other clauses are member invocations
(rule 12n) is withheld from the function map. Where its call's actual is a
member path, the lexical gate refused the statement (`indirect memory access
is outside the resource projection`); in a branch condition the condition
routes refused it (`unmodeled call, aggregate or indirect access in branch
condition`). Read again with its actuals at `Borrowed` positions, the call is
refused by rule 12n itself (`callback-member-open` and its siblings). The
rule names that refusal, with the older refusal's writes.

Proved here, over `QCore.UncontractedAccessAttribution`'s nodes and verdicts:
the rule changes at most the description of the older refusal, never its
writes, never another node, never the verdict of any node, hence never the
status of a function; each premise left out keeps the older text; the
decision table, entry for entry with the Rust vectors.

## What this is not

A model of the classifier. Whether a declaration is borrowed-only with member
invocations only, and whether the reading's answer is rule 12n's refusal of
the same callee, are the Rust's (`member_only`, `member_refusal_of`), bound
by tests; that the reading leaves no state behind is reviewed and bound by
tests; faithful token extraction is trust boundary 28.
-/

namespace QCore.CallbackMemberAttribution

open QCore.UncontractedAccessAttribution (Verdict Description Node verdict status)

/-- What the rule knows about one refused call. -/
structure Site where
  /-- The callee has a contract or summary in force. -/
  contracted : Bool
  /-- A review or pin hold withholds the callee. -/
  heldCallee : Bool
  /-- The statement reads a tracked descriptor. -/
  readsDescriptor : Bool
  /-- The withheld declaration is borrowed-only with member invocations only. -/
  memberOnly : Bool
  /-- The reading is rule 12n's refusal of the same callee. -/
  memberRefused : Bool
  deriving DecidableEq, Repr

/-- `attributes`. -/
def attributes (s : Site) : Bool :=
  !s.contracted && !s.heldCallee && !s.readsDescriptor && s.memberOnly && s.memberRefused

/-- The rule: the older refusal `old` (the gate's, or the generic branch
refusal) takes the member refusal's text `member` when `attributes` holds. -/
def reattribute (s : Site) (old : Description) (member : String) : Node → Node
  | .refusal d w => if d = old ∧ attributes s = true then .refusal (.other member) w
      else .refusal d w
  | n => n

/-- The two older refusals the rule reads are never a held call's. -/
def readable : Description → Prop
  | .held _ => False
  | _ => True

theorem only_the_older_refusal_is_read (s : Site) (old : Description) (m : String) (n : Node)
    (h : ∀ w, n ≠ .refusal old w) : reattribute s old m n = n := by
  cases n with
  | refusal d w =>
      simp only [reattribute]
      split
      · rename_i hd; exact absurd (hd.1 ▸ rfl) (h w)
      · rfl
  | admitted _ => rfl

theorem the_writes_are_kept (s : Site) (old d : Description) (m : String) (w : List String) :
    ∃ d', reattribute s old m (.refusal d w) = .refusal d' w := by
  simp only [reattribute]
  split
  · exact ⟨_, rfl⟩
  · exact ⟨_, rfl⟩

theorem the_result_is_the_older_refusal_or_the_member_refusal (s : Site) (old : Description)
    (m : String) (w : List String) :
    reattribute s old m (.refusal old w) = .refusal old w ∨
      reattribute s old m (.refusal old w) = .refusal (.other m) w := by
  simp only [reattribute]
  split
  · exact Or.inr rfl
  · exact Or.inl rfl

theorem the_verdict_of_every_node_is_unchanged (s : Site) (old : Description) (m : String)
    (hold : readable old) (n : Node) :
    verdict (reattribute s old m n) = verdict n := by
  cases n with
  | admitted _ => rfl
  | refusal d w =>
      simp only [reattribute]
      split
      · rename_i hd
        rw [hd.1]
        cases old with
        | held _ => exact absurd hold id
        | gate => rfl
        | uncontracted _ => rfl
        | other _ => rfl
      · rfl

theorem the_status_of_a_function_is_unchanged (s : Node → Site) (old : Description)
    (m : Node → String) (hold : readable old) (nodes : List Node) :
    status (nodes.map fun n => reattribute (s n) old (m n) n) = status nodes := by
  unfold status
  suffices ∀ v : Verdict, List.foldl (fun (v : Verdict) n => v.join (verdict n)) v
      (nodes.map fun n => reattribute (s n) old (m n) n) =
      List.foldl (fun (v : Verdict) n => v.join (verdict n)) v nodes from this _
  induction nodes with
  | nil => intro v; rfl
  | cons n rest ih =>
      intro v
      simp only [List.map_cons, List.foldl_cons,
        the_verdict_of_every_node_is_unchanged _ old _ hold]
      exact ih _

theorem keeps (s : Site) (old : Description) (m : String) (w : List String)
    (h : attributes s = false) : reattribute s old m (.refusal old w) = .refusal old w := by
  simp [reattribute, h]

theorem a_wider_declaration_keeps_the_older_refusal (s : Site) (old : Description) (m : String)
    (w : List String) (h : s.memberOnly = false) :
    reattribute s old m (.refusal old w) = .refusal old w :=
  keeps s old m w (by simp [attributes, h])

theorem another_reading_keeps_the_older_refusal (s : Site) (old : Description) (m : String)
    (w : List String) (h : s.memberRefused = false) :
    reattribute s old m (.refusal old w) = .refusal old w :=
  keeps s old m w (by simp [attributes, h])

theorem a_contracted_callee_keeps_the_older_refusal (s : Site) (old : Description) (m : String)
    (w : List String) (h : s.contracted = true) :
    reattribute s old m (.refusal old w) = .refusal old w :=
  keeps s old m w (by simp [attributes, h])

theorem a_held_callee_keeps_the_older_refusal (s : Site) (old : Description) (m : String)
    (w : List String) (h : s.heldCallee = true) :
    reattribute s old m (.refusal old w) = .refusal old w :=
  keeps s old m w (by simp [attributes, h])

theorem a_descriptor_read_keeps_the_older_refusal (s : Site) (old : Description) (m : String)
    (w : List String) (h : s.readsDescriptor = true) :
    reattribute s old m (.refusal old w) = .refusal old w :=
  keeps s old m w (by simp [attributes, h])

theorem an_attributed_leaf_is_unknown (s : Site) (old : Description) (m : String)
    (w : List String) (h : attributes s = true) :
    verdict (reattribute s old m (.refusal old w)) = .unknown := by
  simp [reattribute, h, verdict]

theorem the_attribution_is_idempotent (s : Site) (m : String) (n : Node) :
    reattribute s .gate m (reattribute s .gate m n) = reattribute s .gate m n := by
  cases n with
  | admitted _ => rfl
  | refusal d w =>
      by_cases hd : d = .gate ∧ attributes s = true
      · simp [reattribute, hd]
      · simp [reattribute, hd]

/-- `ATTRIBUTION_VECTORS`: `(contracted, held, reads_descriptor, member_only,
member_refused, attributed)`, entry for entry with the Rust. -/
def attributionVectors : List (Bool × Bool × Bool × Bool × Bool × Bool) :=
  [ (false, false, false, true, true, true),
    (false, false, false, false, true, false),
    (false, false, false, true, false, false),
    (true, false, false, true, true, false),
    (false, true, false, true, true, false),
    (false, false, true, true, true, false),
    (false, false, false, false, false, false) ]

theorem attribution_vectors_hold :
    attributionVectors.all (fun (c, h, r, mo, mr, a) => attributes ⟨c, h, r, mo, mr⟩ == a) =
      true := by decide

/-- `flb_input_chunk_down`'s `return cio_chunk_down(ic->chunk);` over an open
`cio_options.log_cb`: the gate's refusal names the open member, still
`Unknown`, with its writes. -/
example :
    reattribute ⟨false, false, false, true, true⟩ .gate "call to `cio_chunk_down`: (callback-member-open)"
        (.refusal .gate ["ic"]) =
      .refusal (.other "call to `cio_chunk_down`: (callback-member-open)") ["ic"] := by decide

/-- A custody-effecting declaration (a retention beside the invocation) keeps
the gate's refusal. -/
example :
    reattribute ⟨false, false, false, false, true⟩ .gate "m" (.refusal .gate ["ic"]) =
      .refusal .gate ["ic"] := by decide

end QCore.CallbackMemberAttribution
