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
# Refused hand-ons (card W44-LEAK-PIN-AUDIT)

The card audited every one of the 271 baseline `leak` leaves and repaired two
class (b) mechanisms in the C gateway: the cast return (`QCore.CastReturnEscape`)
and the refused hand-on (`crates/qcore-c-gateway/src/legacy_refused_operands.rs`),
which this module models.

## The refused hand-on

A statement the projection refuses reports `Unsupported` and never touched a
resource status. When it names a tracked identity — stores or returns it
(`map->parent = (void *) counter;`, `return (const char **) arr;`), passes it
or its interior address to a call (`destroy_metric(metric);`,
`cfl_list_add(&sample->_head, …)`), or uses it as an operand — the refused
statement may have stored, released or published it, yet it stayed live and was
accused at the next exit. A leak claimed after the identity reached a
statement of unknown effect is not a validated reachable violation. The rule
marks the identities a refused statement hands on as carrying an **unresolved
effect**, the projection's existing reading of "an unmodelled action may have
discharged it" (the reading W43-LIBC-RESULT-ALIAS uses for a refused exact-alias
release).

## What is proved

* The rule only **adds** unresolved effects and changes no status and no
  exemption; it is the identity where the node was not refused.
* It only **withdraws**: a leak reported after it was reported before, and a
  site the statement did not hand on keeps its report exactly (non-vacuity of
  the precision claim), while a live, handed-on site is withdrawn.
* It composes with the union join.
* **No `Safe`**: the rule fires only where the node reported `Unsupported`, so
  a function whose every accusation it withdraws is `Unknown`.
* **Union collateral, stated rather than hidden**: the unresolved effect joins
  by union, so a live obligation reaching one exit both along a refused hand-on
  and along a clean path is withdrawn too (`the_union_join_withdraws_a_clean_path`);
  the card measures that collateral per leaf.

## What this is not

A proof about the Rust (trust boundary 28), or about the reader that computes
`handed` from a statement's tokens (the value side, the call arguments and the
operands the classifier's tokens show; a member read or written through the
identity does not name it); that the reader extracts what C hands on is an
extraction premise. Every remaining leak is a provisional candidate, never a
validated upstream defect.
-/

namespace QCore.RefusedHandOnCustody

abbrev Site := Nat

/-- The part of an abstract state a leak report reads. -/
structure State where
  live : Site → Bool
  unresolved : Site → Bool
  exempt : Site → Bool

/-- `report_leaks` at one exit. -/
def reported (s : State) (x : Site) : Bool :=
  s.live x && !s.exempt x && !s.unresolved x

/-- The refused hand-on rule after one node's transfer. `refused` is whether the
    node's own transfer reported `Unsupported`; `handed x` whether its value
    side handed on a place bound to `x` before it ran. -/
def apply (refused : Bool) (handed : Site → Bool) (s : State) : State :=
  if refused then
    { s with unresolved := fun x => s.unresolved x || (handed x && s.live x) }
  else s

/-- The union join of two paths. -/
def join (a b : State) : State where
  live x := a.live x || b.live x
  unresolved x := a.unresolved x || b.unresolved x
  exempt x := a.exempt x || b.exempt x

/-! ## The rule only adds unresolved effects -/

theorem the_rule_only_grows_unresolved (r : Bool) (h : Site → Bool) (s : State) (x : Site)
    (hx : s.unresolved x = true) : (apply r h s).unresolved x = true := by
  unfold apply; cases r <;> simp [hx]

theorem the_rule_changes_no_status (r : Bool) (h : Site → Bool) (s : State) :
    (apply r h s).live = s.live ∧ (apply r h s).exempt = s.exempt := by
  unfold apply; cases r <;> simp

theorem an_admitted_node_is_untouched (h : Site → Bool) (s : State) :
    apply false h s = s := by
  simp [apply]

/-! ## The rule only withdraws -/

theorem the_rule_only_withdraws (r : Bool) (h : Site → Bool) (s : State) (x : Site)
    (hr : reported (apply r h s) x = true) : reported s x = true := by
  unfold apply at hr; cases r <;> simp_all [reported]

/-- Precision: a site the refused statement did not hand on keeps its report. -/
theorem an_unhanded_site_keeps_its_report (r : Bool) (h : Site → Bool) (s : State) (x : Site)
    (hx : h x = false) : reported (apply r h s) x = reported s x := by
  unfold apply; cases r <;> simp [reported, hx]

/-- The repair: a live identity a refused statement's value side handed on is
    no longer reported. -/
theorem a_refused_hand_on_is_withdrawn (h : Site → Bool) (s : State) (x : Site)
    (hx : h x = true) : reported (apply true h s) x = false := by
  simp [apply, reported, hx]
  cases s.live x <;> simp

/-- The rule commutes with the union join when both paths hand on the same
    places, so marking before or after a join agrees. -/
theorem the_rule_distributes_over_the_join (r : Bool) (h : Site → Bool) (a b : State) :
    apply r h (join a b) = join (apply r h a) (apply r h b) := by
  unfold apply join
  cases r
  · rfl
  · simp only [ite_true]
    congr 1
    funext x
    cases a.unresolved x <;> cases b.unresolved x <;> cases h x <;>
      cases a.live x <;> cases b.live x <;> rfl

/-! ## No `Safe` -/

/-- The three verdicts `classify_diagnostics` publishes. -/
inductive Verdict where
  | safe
  | provisionalUnsafe
  | unknown
  deriving DecidableEq, Repr

def classify (violation refusal : Bool) : Verdict :=
  if violation then .provisionalUnsafe else if refusal then .unknown else .safe

/-- The rule fires only at a node that reported `Unsupported`, so the function
    has a refusal: whatever it withdraws, the verdict is never `Safe`. -/
theorem a_withdrawal_by_the_rule_is_never_safe (violation : Bool) :
    classify violation true ≠ .safe := by
  unfold classify; cases violation <;> simp

/-- Withdrawing every accusation of a function with a refusal leaves it
    `Unknown`, the fail-closed answer. -/
theorem a_fully_withdrawn_function_is_unknown : classify false true = .unknown := by
  rfl

/-- The union join's collateral: a path where the site stays live and clean,
    joined with a path where a refused hand-on marked it, reports nothing. The
    card measures how many corpus leaves this costs; it never costs a `Safe`. -/
theorem the_union_join_withdraws_a_clean_path :
    ∃ clean escaped : State, ∃ x : Site,
      reported clean x = true ∧ reported (join clean escaped) x = false := by
  refine ⟨⟨fun _ => true, fun _ => false, fun _ => false⟩,
    ⟨fun _ => false, fun _ => true, fun _ => false⟩, 0, ?_, ?_⟩ <;> rfl

/-! ## Card REFUSED-HAND-ON-WIDENED-BINDING: widened (`unknown`) bindings

`refused_operands::handed_sites` (and `withdraw_refused_call`) previously read
only a handed place's `targets`. The state join widens a binding past
`MAX_ALIAS_TARGETS` (eight) sites to `unknown` with its `targets` cleared, so a
refused call, return, member store or other statement outside rule 74q's store
that handed on a widened binding withdrew nothing and the next exit accused
every live site the binding may have denoted.

Extending `handed_sites` (and `withdraw_refused_call`) with rule 74q's reading
— an `unknown` binding hands on every live identity of the state — closes that
gap while preserving every invariant above: it only withdraws, never changes
status or exemptions, keeps unhanded sites' reports whenever no handed binding
is `unknown`, and never produces `Safe`. -/

/-- A handed place's abstract pointer binding: unbound, known (its tracked
    targets), or `unknown` (for instance, widened past `MAX_ALIAS_TARGETS` with
    its targets cleared). -/
inductive HandedBinding where
  | unbound
  | known (targets : List Site)
  | unknown
  deriving DecidableEq, Repr

/-- Whether one handed place's binding may denote `x` under the extended
    reading (rule 74q's reading): an `unknown` binding may denote any site
    (intersected with `s.live` by `apply`). -/
def bindingHandsOn (b : HandedBinding) (x : Site) : Bool :=
  match b with
  | .unbound => false
  | .known targets => targets.contains x
  | .unknown => true

/-- The pre-card reading of one handed place's binding: targets only, so an
    `unknown` binding hands on nothing. -/
def oldBindingHandsOn (b : HandedBinding) (x : Site) : Bool :=
  match b with
  | .unbound => false
  | .known targets => targets.contains x
  | .unknown => false

/-- The site predicate induced by the list of bindings handed on at a node. -/
def handedByBindings (bs : List HandedBinding) (x : Site) : Bool :=
  bs.any (fun b => bindingHandsOn b x)

/-- The pre-card site predicate induced by the same bindings. -/
def oldHandedByBindings (bs : List HandedBinding) (x : Site) : Bool :=
  bs.any (fun b => oldBindingHandsOn b x)

/-- Agreement on known and unbound bindings: whenever no handed binding is
    `unknown`, the extended reading is identical to the pre-card reading. -/
theorem handed_by_known_agrees_with_old (bs : List HandedBinding) (x : Site)
    (h : .unknown ∉ bs) :
    handedByBindings bs x = oldHandedByBindings bs x := by
  induction bs with
  | nil => rfl
  | cons b rest ih =>
    have hb : b ≠ .unknown := fun heq => h (by simp [heq])
    have hrest : .unknown ∉ rest := fun hmem => h (List.mem_cons_of_mem b hmem)
    have hih := ih hrest
    simp only [handedByBindings, oldHandedByBindings] at hih ⊢
    cases b with
    | unbound => simp only [List.any_cons]; rw [hih]; rfl
    | known ts => simp only [List.any_cons]; rw [hih]; rfl
    | unknown => exact absurd rfl hb

/-- A widened (`unknown`) handed binding hands on every site (intersected with
    liveness by `apply`). -/
theorem widened_binding_hands_on_every_site (bs : List HandedBinding) (x : Site)
    (h : .unknown ∈ bs) :
    handedByBindings bs x = true := by
  simp only [handedByBindings, List.any_eq_true]
  exact ⟨.unknown, h, rfl⟩

/-- The repair: a refused statement that hands on a widened (`unknown`) binding
    withdraws every live site's leak accusation. -/
theorem widened_refused_hand_on_is_withdrawn (bs : List HandedBinding) (s : State) (x : Site)
    (h : .unknown ∈ bs) :
    reported (apply true (handedByBindings bs) s) x = false :=
  a_refused_hand_on_is_withdrawn (handedByBindings bs) s x
    (widened_binding_hands_on_every_site bs x h)

/-- The pre-card defect: reading targets only withdrew nothing for a widened
    binding. -/
theorem old_reading_widened_hands_on_nothing (x : Site) :
    oldHandedByBindings [.unknown] x = false := rfl

/-- So a live, unexempt, clean site reached by a refused hand-on of a widened
    binding was still accused. -/
theorem old_reading_widened_accuses (s : State) (x : Site)
    (hl : s.live x = true) (he : s.exempt x = false) (hu : s.unresolved x = false) :
    reported (apply true (oldHandedByBindings [.unknown]) s) x = true := by
  simp [apply, reported, oldHandedByBindings, oldBindingHandsOn, hl, he, hu]

/-- The extended reading only withdraws accusations and never creates one. -/
theorem handed_by_bindings_only_withdraws (r : Bool) (bs : List HandedBinding)
    (s : State) (x : Site)
    (hr : reported (apply r (handedByBindings bs) s) x = true) :
    reported s x = true :=
  the_rule_only_withdraws r (handedByBindings bs) s x hr

/-- The extended reading changes no resource status and no exemption. -/
theorem handed_by_bindings_changes_no_status (r : Bool) (bs : List HandedBinding) (s : State) :
    (apply r (handedByBindings bs) s).live = s.live ∧
    (apply r (handedByBindings bs) s).exempt = s.exempt :=
  the_rule_changes_no_status r (handedByBindings bs) s

/-- Precision: when no handed binding is `unknown` and none of the handed
    bindings targets `x`, `x` keeps its report unchanged. -/
theorem unhanded_site_keeps_report_without_widening (r : Bool) (bs : List HandedBinding)
    (s : State) (x : Site)
    (hno : ∀ b ∈ bs, bindingHandsOn b x = false) :
    reported (apply r (handedByBindings bs) s) x = reported s x := by
  have hfalse : handedByBindings bs x = false := by
    induction bs with
    | nil => rfl
    | cons b rest ih =>
      simp only [handedByBindings, List.any_cons, Bool.or_eq_false_iff]
      exact ⟨hno b (List.mem_cons_self ..), ih (fun b' hb' => hno b' (List.mem_cons_of_mem b hb'))⟩
  exact an_unhanded_site_keeps_its_report r (handedByBindings bs) s x hfalse

/-- Stated collateral: an `unknown` handed binding may denote any live site,
    so another live site reaching the refused statement is withdrawn too; it
    costs a leaf, never a `Safe`. -/
theorem widened_hand_on_collateral :
    ∃ s : State, ∃ x : Site,
      reported s x = true ∧
      reported (apply true (handedByBindings [.unknown]) s) x = false := by
  refine ⟨⟨fun _ => true, fun _ => false, fun _ => false⟩, 0, ?_, ?_⟩ <;> rfl

/-- No `Safe`: the refused hand-on of a widened binding fires only beside the
    statement's refusal, so the function is never `Safe`. -/
theorem widened_hand_on_is_never_safe (violation : Bool) :
    classify violation true ≠ .safe :=
  a_withdrawal_by_the_rule_is_never_safe violation

end QCore.RefusedHandOnCustody
