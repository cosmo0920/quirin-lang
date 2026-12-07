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

import QCore.RetainedBy

/-!
# Custody traits (card R130-INSTANCE-TRAIT, contract specification §C04.23)

The abstract rule implemented by `crates/qcore-contract/src/contract_trait.rs`
(`check_trait`, `resolve_items`, `registration_obligations`,
`lower_registration`) and `contract_registration.rs`.

USER DECISIONS 2026-12-06: an explicit impl per function ("A: impl per
function"), impls may live in the declaring module, a trait may give items
defaults and an impl may override them, **only** an item the trait marks
`quant #overwritable` may be overridden, and an impl that leaves out an item
with no default makes the contract invalid.

## The model

* An `Item` is a trait item over its capability's schema: its kind, whether
  the capability admits `none`, its default (or none: a required item) and
  whether it is marked `quant #overwritable`.
* An `Impl` is the list of `(name, value)` an impl writes.
* `resolve` is the loader's resolution: unknown or repeated names refuse;
  each item takes the impl's value or its default (`pick`), where a value for
  a sealed default refuses (`sealed`) and a missing required item refuses
  (`missing`); each value must be well kinded; the result must meet the
  capability's obligations (`Lawful`).
* `lower` is the `resource_registration` capability's lowering: the kept
  parameter becomes a retention by the owner, the owner is retained by
  nothing (its own instance keeping it is an owner slot), the result is an
  interior of the owner.

## The theorems

* `resolve_ok_sound`: every item of a resolved impl took either the impl's
  value, admitted only for a required or a marked item, or its default; every
  value is well kinded; the whole is `Lawful`.
* `override_admitted_only_for_marked`, `sealed_override_refused`: the
  attribute is what admits an override.
* `required_item_supplied`, `missing_required_item_invalidates`: a
  well-formed impl supplies every required item, and soundness is stated only
  over well-formed impls (a `resolve` that returned `.ok`).
* `marked_default_applies`: a marked item the impl does not write keeps its
  default.
* `every_resolved_impl_is_lawful`: overrides meet the same obligations as
  defaults.
* `soundness_for_every_lawful_impl`: for every lawful assignment, built from
  defaults or overrides, the kept parameter is a retention by the owner and
  nothing retains the owner, so no kept pointer is read as a plain borrow;
  `a_safe_path_never_releases_kept_data` composes it with
  `RetainedBy.a_safe_path_never_releases_a_held_identity`.
* `instance_registry_defaults_are_lawful`,
  `instance_registry_impls_resolve`, `instance_registry_sealed_override_refused`,
  `instance_registry_missing_item_refused`: the shipped trait and its four
  impls (two since R130-INSTANCE-TRAIT; `flb_input_new` and `flb_custom_new`
  since R131-INSTANCE-CONSTRUCTORS).

## What this is not

A model of resolution over abstract values. That the loader scans the forms
as written, resolves the trait and the single impl on the load path, and
that the gateway reads the lowered clauses through rule 12t, are review
premises (trust boundary 28), pinned by `crates/qcore-contract/tests/
contract_inherit.rs` and `crates/qcore-c-gateway/tests/retention_guard.rs`.
-/

namespace QCore.CustodyTrait

/-- What an item's value denotes. -/
inductive Kind where
  | formal
  | field
  | function
  deriving DecidableEq, Repr

/-- One trait item over its capability's schema. -/
structure Item where
  name : String
  kind : Kind
  noneOk : Bool
  default : Option String
  overwritable : Bool
  deriving DecidableEq, Repr

/-- The `(name, value)` pairs an impl writes. -/
abbrev Impl := List (String × String)

/-- A resolved assignment: every item's value. -/
abbrev Assignment := List (String × String)

inductive Refusal where
  | unknownItem
  | repeatedItem
  | sealed (name : String)
  | missing (name : String)
  | illKinded (name : String)
  | obligation
  deriving DecidableEq, Repr

/-- The value the impl writes for `n`, if any. -/
def supplied (impl : Impl) (n : String) : Option String :=
  (impl.find? (fun p => p.1 == n)).map (·.2)

/-- The word that states nothing. -/
def none' : String := "none"

/-- A value is well kinded: `none` only where admitted, a formal only a
parameter of the bound function. -/
def wellKinded (params : List String) (i : Item) (v : String) : Bool :=
  if v = none' then i.noneOk else (i.kind != .formal || params.contains v)

/-- The impl's value or the default; an override of a sealed default and a
missing required item refuse. -/
def pick (impl : Impl) (i : Item) : Except Refusal String :=
  match supplied impl i.name, i.default with
  | some v, some _ => if i.overwritable then .ok v else .error (.sealed i.name)
  | some v, none => .ok v
  | none, some d => .ok d
  | none, none => .error (.missing i.name)

def resolveItem (params : List String) (impl : Impl) (i : Item) : Except Refusal String :=
  match pick impl i with
  | .error e => .error e
  | .ok v => if wellKinded params i v then .ok v else .error (.illKinded i.name)

def resolveAll (params : List String) (impl : Impl) : List Item → Except Refusal Assignment
  | [] => .ok []
  | i :: is =>
    match resolveItem params impl i with
    | .error e => .error e
    | .ok v =>
      match resolveAll params impl is with
      | .error e => .error e
      | .ok rest => .ok ((i.name, v) :: rest)

/-- The value an assignment gives `n` (`none` when absent). -/
def lookup (a : Assignment) (n : String) : String :=
  ((a.find? (fun p => p.1 == n)).map (·.2)).getD none'

/-- The `resource_registration` obligations (`registration_obligations`). -/
def Lawful (a : Assignment) : Prop :=
  lookup a "owner" ≠ lookup a "retained" ∧
    (lookup a "retained" = none' ↔ lookup a "retained_slot" = none')

instance (a : Assignment) : Decidable (Lawful a) := by
  unfold Lawful; infer_instance

def namesKnown (items : List Item) (impl : Impl) : Bool :=
  impl.all fun p => items.any fun i => i.name == p.1

def resolve (params : List String) (items : List Item) (impl : Impl) :
    Except Refusal Assignment :=
  if !namesKnown items impl then .error .unknownItem
  else if !decide (impl.map Prod.fst).Nodup then .error .repeatedItem
  else
    match resolveAll params impl items with
    | .error e => .error e
    | .ok a => if decide (Lawful a) then .ok a else .error .obligation

/-! ## Resolution -/

/-- What `pick` returns: the impl's value for a required or marked item, or
the default when the impl writes none. -/
theorem pick_ok_cases (impl : Impl) (i : Item) (v : String) (h : pick impl i = .ok v) :
    (supplied impl i.name = some v ∧ (i.default = none ∨ i.overwritable = true)) ∨
      (supplied impl i.name = none ∧ i.default = some v) := by
  unfold pick at h
  split at h
  · rename_i w d hs hd
    by_cases ho : i.overwritable = true
    · simp [ho] at h; subst h; exact .inl ⟨hs, .inr ho⟩
    · simp [ho] at h
  · rename_i w hs hd
    simp at h; subst h; exact .inl ⟨hs, .inl hd⟩
  · rename_i d hs hd
    simp at h; subst h; exact .inr ⟨hs, hd⟩
  · simp at h

theorem resolveItem_ok (params : List String) (impl : Impl) (i : Item) (v : String)
    (h : resolveItem params impl i = .ok v) :
    pick impl i = .ok v ∧ wellKinded params i v = true := by
  unfold resolveItem at h
  split at h
  · simp at h
  · rename_i w hw
    by_cases hk : wellKinded params i w = true
    · simp [hk] at h; subst h; exact ⟨hw, hk⟩
    · simp [hk] at h

theorem resolveAll_ok (params : List String) (impl : Impl) :
    ∀ (items : List Item) (a : Assignment), resolveAll params impl items = .ok a →
      ∀ i ∈ items, ∃ v, (i.name, v) ∈ a ∧ pick impl i = .ok v ∧ wellKinded params i v = true
  | [], _, _, i, hi => by simp at hi
  | j :: js, a, h, i, hi => by
    unfold resolveAll at h
    split at h
    · simp at h
    · rename_i v hv
      split at h
      · simp at h
      · rename_i rest hrest
        simp at h; subst h
        rcases List.mem_cons.mp hi with rfl | hi
        · exact ⟨v, by simp, resolveItem_ok params impl _ v hv⟩
        · obtain ⟨w, hw, hp⟩ := resolveAll_ok params impl js rest hrest i hi
          exact ⟨w, List.mem_cons_of_mem _ hw, hp⟩

/-- **A resolved impl is well formed**: every item took the impl's value
(admitted only for a required or a marked item) or its default, every value
is well kinded, every name the impl wrote is an item, and the assignment
meets the capability's obligations. -/
theorem resolve_ok_sound (params : List String) (items : List Item) (impl : Impl)
    (a : Assignment) (h : resolve params items impl = .ok a) :
    namesKnown items impl = true ∧ Lawful a ∧
      ∀ i ∈ items, ∃ v, (i.name, v) ∈ a ∧ wellKinded params i v = true ∧
        ((supplied impl i.name = some v ∧ (i.default = none ∨ i.overwritable = true)) ∨
          (supplied impl i.name = none ∧ i.default = some v)) := by
  unfold resolve at h
  by_cases hn : namesKnown items impl = true
  · by_cases hd : (impl.map Prod.fst).Nodup
    · simp only [hn, hd, Bool.not_true, decide_true, Bool.false_eq_true, ite_false] at h
      split at h
      · simp at h
      · rename_i b hb
        by_cases hl : Lawful b
        · simp [hl] at h; subst h
          refine ⟨hn, hl, fun i hi => ?_⟩
          obtain ⟨v, hv, hp, hk⟩ := resolveAll_ok params impl items _ hb i hi
          exact ⟨v, hv, hk, pick_ok_cases impl i v hp⟩
        · simp [hl] at h
    · simp [hn, hd] at h
  · simp [hn] at h

/-- **Only a marked item may be overridden.** -/
theorem override_admitted_only_for_marked (params : List String) (items : List Item)
    (impl : Impl) (a : Assignment) (h : resolve params items impl = .ok a)
    (i : Item) (hi : i ∈ items) (d v : String) (hd : i.default = some d)
    (hs : supplied impl i.name = some v) : i.overwritable = true := by
  obtain ⟨_, _, hall⟩ := resolve_ok_sound params items impl a h
  obtain ⟨w, _, _, hcase⟩ := hall i hi
  rcases hcase with ⟨hs', hor⟩ | ⟨hs', _⟩
  · rcases hor with hnone | ho
    · rw [hd] at hnone; cases hnone
    · exact ho
  · rw [hs] at hs'; cases hs'

/-- **An override of a sealed item refuses the whole resolution.** -/
theorem sealed_override_refused (params : List String) (items : List Item) (impl : Impl)
    (i : Item) (hi : i ∈ items) (d v : String) (hd : i.default = some d)
    (hs : supplied impl i.name = some v) (hsealed : i.overwritable = false) :
    ∀ a, resolve params items impl ≠ .ok a := by
  intro a h
  have := override_admitted_only_for_marked params items impl a h i hi d v hd hs
  rw [hsealed] at this; cases this

/-- **A well-formed impl supplies every required item.** -/
theorem required_item_supplied (params : List String) (items : List Item) (impl : Impl)
    (a : Assignment) (h : resolve params items impl = .ok a) (i : Item) (hi : i ∈ items)
    (hd : i.default = none) : (supplied impl i.name).isSome = true := by
  obtain ⟨_, _, hall⟩ := resolve_ok_sound params items impl a h
  obtain ⟨v, _, _, hcase⟩ := hall i hi
  rcases hcase with ⟨hs, _⟩ | ⟨_, hd'⟩
  · simp [hs]
  · rw [hd] at hd'; cases hd'

/-- **A missing required item invalidates the contract**: no assignment. -/
theorem missing_required_item_invalidates (params : List String) (items : List Item)
    (impl : Impl) (i : Item) (hi : i ∈ items) (hd : i.default = none)
    (hs : supplied impl i.name = none) : ∀ a, resolve params items impl ≠ .ok a := by
  intro a h
  have := required_item_supplied params items impl a h i hi hd
  rw [hs] at this; cases this

/-- **A marked default applies when the impl writes no value for it.** -/
theorem marked_default_applies (params : List String) (items : List Item) (impl : Impl)
    (a : Assignment) (h : resolve params items impl = .ok a) (i : Item) (hi : i ∈ items)
    (d : String) (hd : i.default = some d) (hs : supplied impl i.name = none) :
    (i.name, d) ∈ a := by
  obtain ⟨_, _, hall⟩ := resolve_ok_sound params items impl a h
  obtain ⟨v, hv, _, hcase⟩ := hall i hi
  rcases hcase with ⟨hs', _⟩ | ⟨_, hd'⟩
  · rw [hs] at hs'; cases hs'
  · rw [hd] at hd'; cases hd'; exact hv

/-- **Overrides meet the same obligations as defaults.** -/
theorem every_resolved_impl_is_lawful (params : List String) (items : List Item)
    (impl : Impl) (a : Assignment) (h : resolve params items impl = .ok a) : Lawful a :=
  (resolve_ok_sound params items impl a h).2.1

/-! ## The registration capability's lowering -/

/-- The clauses a registration lowers to, abstractly: the retentions
`(retained, holder)`, the parameters retained by nothing, the result's base. -/
structure Lowered where
  retentions : List (String × String)
  resultInteriorOf : String
  deriving DecidableEq, Repr

def lower (a : Assignment) : Lowered :=
  { retentions := if lookup a "retained" = none' then []
      else [(lookup a "retained", lookup a "owner")]
    resultInteriorOf := lookup a "owner" }

/-- **Soundness for every lawful impl**: a kept parameter is a retention by
the owner (never a plain borrow), every retention is by the owner of a
parameter other than the owner, and the result is an interior of the owner. -/
theorem soundness_for_every_lawful_impl (a : Assignment) (hl : Lawful a) :
    (lookup a "retained" ≠ none' →
        (lookup a "retained", lookup a "owner") ∈ (lower a).retentions) ∧
      (∀ p q, (p, q) ∈ (lower a).retentions → q = lookup a "owner" ∧ p ≠ lookup a "owner") ∧
      (lower a).resultInteriorOf = lookup a "owner" := by
  refine ⟨fun hr => ?_, fun p q hm => ?_, rfl⟩
  · simp [lower, hr]
  · unfold lower at hm
    by_cases hr : lookup a "retained" = none'
    · simp [hr] at hm
    · simp [hr] at hm
      obtain ⟨rfl, rfl⟩ := hm
      exact ⟨rfl, fun he => hl.1 he.symm⟩

/-- The same over a resolved impl, defaults and overrides alike. -/
theorem resolved_kept_parameter_is_retained (params : List String) (items : List Item)
    (impl : Impl) (a : Assignment) (h : resolve params items impl = .ok a)
    (hr : lookup a "retained" ≠ none') :
    (lookup a "retained", lookup a "owner") ∈ (lower a).retentions :=
  (soundness_for_every_lawful_impl a (every_resolved_impl_is_lawful params items impl a h)).1 hr

/-- **Composed with rule 12t**: once the kept parameter's tracked identity is
recorded on the tracked owner (the retention `lower` states, decided by
`RetainedBy.decide`), a path published `Safe` never releases it while the
record lives. -/
theorem a_safe_path_never_releases_kept_data (s h : Nat) (post : List RetainedBy.Event)
    (rs : RetainedBy.Records)
    (hpre : RetainedBy.run [] [.retain (RetainedBy.decide (.tracked s) (.tracked h))] = some rs)
    (hsafe : RetainedBy.replay
      ([.retain (RetainedBy.decide (.tracked s) (.tracked h))] ++ .release s :: post) = true) :
    RetainedBy.holds rs s = false :=
  RetainedBy.a_safe_path_never_releases_a_held_identity _ post s hsafe rs hpre

/-- The controls: kept data released before its owner is refused, after it
is `Safe`; NULL or static data records nothing. -/
theorem registration_controls :
    RetainedBy.replay [.retain (RetainedBy.decide (.tracked 1) (.tracked 2)), .release 1,
      .release 2] = false ∧
    RetainedBy.replay [.retain (RetainedBy.decide (.tracked 1) (.tracked 2)), .release 2,
      .release 1] = true ∧
    RetainedBy.replay [.retain (RetainedBy.decide .static (.tracked 2)), .release 2] = true := by
  decide

/-! ## The shipped `InstanceRegistry` trait -/

/-- `fluent_bit/instance_registry.qv`: four sealed defaults, three marked. -/
def instanceRegistry : List Item :=
  [ ⟨"owner", .formal, false, some "config", false⟩,
    ⟨"list", .field, false, some "inputs", true⟩,
    ⟨"owner_slot", .field, true, some "config", false⟩,
    ⟨"owner_keeper", .field, true, some "none", true⟩,
    ⟨"retained", .formal, true, some "data", false⟩,
    ⟨"retained_slot", .field, true, some "data", false⟩,
    ⟨"teardown", .function, false, some "flb_input_exit_all", true⟩ ]

def outputParams : List String := ["config", "output", "data", "public_only"]
def filterParams : List String := ["config", "filter", "data"]
/-- Card R131-INSTANCE-CONSTRUCTORS: the other two constructors' formals. -/
def inputParams : List String := ["config", "input", "data", "public_only"]
def customParams : List String := ["config", "custom", "data"]

/-- **The defaults are lawful**: an empty impl resolves to the defaults. -/
theorem instance_registry_defaults_are_lawful :
    resolve filterParams instanceRegistry [] =
      .ok [("owner", "config"), ("list", "inputs"), ("owner_slot", "config"),
        ("owner_keeper", "none"), ("retained", "data"), ("retained_slot", "data"),
        ("teardown", "flb_input_exit_all")] := by
  rfl

/-- The four shipped impls resolve, overriding only marked items
(`flb_output_new`, `flb_filter_new`; card R131-INSTANCE-CONSTRUCTORS adds
`flb_input_new { owner_keeper = processor; }` and
`flb_custom_new { list = customs; teardown = flb_custom_exit; }`). -/
theorem instance_registry_impls_resolve :
    resolve outputParams instanceRegistry
        [("list", "outputs"), ("owner_keeper", "processor"), ("teardown", "flb_output_exit")] =
      .ok [("owner", "config"), ("list", "outputs"), ("owner_slot", "config"),
        ("owner_keeper", "processor"), ("retained", "data"), ("retained_slot", "data"),
        ("teardown", "flb_output_exit")] ∧
    resolve filterParams instanceRegistry [("list", "filters"), ("teardown", "flb_filter_exit")] =
      .ok [("owner", "config"), ("list", "filters"), ("owner_slot", "config"),
        ("owner_keeper", "none"), ("retained", "data"), ("retained_slot", "data"),
        ("teardown", "flb_filter_exit")] ∧
    resolve inputParams instanceRegistry [("owner_keeper", "processor")] =
      .ok [("owner", "config"), ("list", "inputs"), ("owner_slot", "config"),
        ("owner_keeper", "processor"), ("retained", "data"), ("retained_slot", "data"),
        ("teardown", "flb_input_exit_all")] ∧
    resolve customParams instanceRegistry [("list", "customs"), ("teardown", "flb_custom_exit")] =
      .ok [("owner", "config"), ("list", "customs"), ("owner_slot", "config"),
        ("owner_keeper", "none"), ("retained", "data"), ("retained_slot", "data"),
        ("teardown", "flb_custom_exit")] := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- Overriding a sealed item of the shipped trait refuses. -/
theorem instance_registry_sealed_override_refused :
    resolve filterParams instanceRegistry [("retained_slot", "payload")] =
      .error (.sealed "retained_slot") := by
  rfl

/-- With `teardown` required (no default), an impl that leaves it out
refuses. -/
theorem instance_registry_missing_item_refused :
    resolve filterParams
        (instanceRegistry.map fun i =>
          if i.name = "teardown" then { i with default := none, overwritable := false } else i)
        [("list", "filters")] = .error (.missing "teardown") := by
  rfl

/-! ## Layers, `#sealed` re-closing, and injections

USER DECISIONS 2026-12-06: overriding is closed by default, `#overwritable`
opens an item, and `#sealed` re-closes an override so that no later layer
overrides it again. `#sealed` with nothing open to close is malformed. A
binding's layers run most general first; this card's bindings have one, the
function impl, and a type-impl layer before it is the designed extension
point. An injected clause is appended verbatim and loads like a declared
clause; a note is inert. -/

/-- One impl item as written: `[quant #sealed;] NAME = VALUE;`. -/
structure ImplItem where
  name : String
  value : String
  sealed : Bool
  deriving DecidableEq, Repr

/-- An item while the layers apply. -/
structure ItemState where
  value : Option String
  open_ : Bool
  sealed : Bool
  deriving DecidableEq, Repr

inductive LayerRefusal where
  | closesNothing (name : String)
  | sealedOverride (name : String)
  | unopened (name : String)
  deriving DecidableEq, Repr

/-- Before any layer: the default, open only when marked and defaulted. -/
def initialState (i : Item) : ItemState :=
  ⟨i.default, i.overwritable && i.default.isSome, false⟩

/-- One layer writing the item (`resolve_layers`). A required item not yet
supplied takes the value and cannot be sealed; otherwise an item an earlier
override sealed refuses, an unopened item refuses, and a `#sealed` override
closes it. -/
def applyItem (st : ItemState) (w : ImplItem) : Except LayerRefusal ItemState :=
  if st.value = none then
    if w.sealed then .error (.closesNothing w.name) else .ok { st with value := some w.value }
  else if st.sealed then .error (.sealedOverride w.name)
  else if !st.open_ then .error (.unopened w.name)
  else .ok ⟨some w.value, !w.sealed, w.sealed⟩

/-- Every layer that writes the item, most general first. -/
def applyLayers : ItemState → List ImplItem → Except LayerRefusal ItemState
  | st, [] => .ok st
  | st, w :: ws =>
    match applyItem st w with
    | .error e => .error e
    | .ok st' => applyLayers st' ws

/-- **No override of an unopened item.** -/
theorem override_needs_an_opening (st : ItemState) (w : ImplItem) (st' : ItemState)
    (hv : st.value ≠ none) (h : applyItem st w = .ok st') : st.open_ = true ∧ st.sealed = false := by
  unfold applyItem at h
  simp only [hv, ite_false] at h
  by_cases hs : st.sealed = true
  · simp [hs] at h
  · by_cases ho : st.open_ = true
    · exact ⟨ho, by simpa using hs⟩
    · simp [hs, ho] at h

/-- **`#sealed` with nothing to close is malformed**: on the supply of a
required item nothing was opened. -/
theorem sealed_supply_closes_nothing (st : ItemState) (w : ImplItem) (hv : st.value = none)
    (hw : w.sealed = true) : applyItem st w = .error (.closesNothing w.name) := by
  simp [applyItem, hv, hw]

/-- A `#sealed` override leaves the item sealed and closed. -/
theorem sealed_override_closes (st : ItemState) (w : ImplItem) (st' : ItemState)
    (hv : st.value ≠ none) (hw : w.sealed = true) (h : applyItem st w = .ok st') :
    st'.sealed = true ∧ st'.open_ = false := by
  have ⟨ho, hs⟩ := override_needs_an_opening st w st' hv h
  simp [applyItem, hv, hs, ho] at h
  subst h; simp [hw]

/-- An override sets the item's value. -/
theorem override_sets_the_value (st : ItemState) (w : ImplItem) (st' : ItemState)
    (hv : st.value ≠ none) (h : applyItem st w = .ok st') : st'.value = some w.value := by
  have ⟨ho, hs⟩ := override_needs_an_opening st w st' hv h
  simp [applyItem, hv, hs, ho] at h
  subst h; rfl

/-- **No override of a sealed item**: every later layer that writes it is
refused. -/
theorem no_override_of_a_sealed_item (st : ItemState) (w : ImplItem) (hv : st.value ≠ none)
    (hs : st.sealed = true) : applyItem st w = .error (.sealedOverride w.name) := by
  simp [applyItem, hv, hs]

/-- Composed over two layers: an override sealed by the first layer cannot
be overridden by the second, which is refused. -/
theorem sealed_then_overridden_is_refused (i : Item) (w₁ w₂ : ImplItem)
    (hd : i.default.isSome = true) (hw : w₁.sealed = true) :
    ∀ st, applyLayers (initialState i) [w₁, w₂] ≠ .ok st := by
  intro st h
  have hv : (initialState i).value ≠ none := by
    simp [initialState]; cases hdd : i.default with
    | none => simp [hdd] at hd
    | some _ => simp
  unfold applyLayers at h
  split at h
  · cases h
  · rename_i st₁ h₁
    have ⟨hs₁, _⟩ := sealed_override_closes _ w₁ st₁ hv hw h₁
    have hv₁ : st₁.value ≠ none := by
      rw [override_sets_the_value _ w₁ st₁ hv h₁]; simp
    simp only [applyLayers, no_override_of_a_sealed_item st₁ w₂ hv₁ hs₁] at h
    cases h

/-- Unsealed, the later layer wins when the item is open. -/
theorem the_later_open_layer_wins (i : Item) (v₁ v₂ n : String)
    (hd : i.default.isSome = true) (ho : i.overwritable = true) :
    applyLayers (initialState i) [⟨n, v₁, false⟩, ⟨n, v₂, false⟩] = .ok ⟨some v₂, true, false⟩ := by
  cases hdd : i.default with
  | none => simp [hdd] at hd
  | some d => simp [applyLayers, applyItem, initialState, hdd, ho]

/-- A trait item marked `#sealed`: nothing is open before the trait, so the
attribute closes nothing and the trait is ill formed (`QT014`). -/
def traitItemAttribute (sealed : Bool) : Except LayerRefusal Unit :=
  if sealed then .error (.closesNothing "trait item") else .ok ()

theorem a_sealed_trait_item_is_refused : traitItemAttribute true ≠ .ok () := by
  simp [traitItemAttribute]

/-- What a trait or impl injects. -/
inductive Injection where
  | note (text : String)
  | clause (text : String)
  deriving DecidableEq, Repr

def injectedClauses : List Injection → List String
  | [] => []
  | .note _ :: is => injectedClauses is
  | .clause c :: is => c :: injectedClauses is

/-- The elaborated contract: the lowering, then the injected clauses. -/
def elaborated (lowered : List String) (injections : List Injection) : List String :=
  lowered ++ injectedClauses injections

def dropNotes : List Injection → List Injection
  | [] => []
  | .note _ :: is => dropNotes is
  | i :: is => i :: dropNotes is

theorem injectedClauses_dropNotes (is : List Injection) :
    injectedClauses (dropNotes is) = injectedClauses is := by
  induction is with
  | nil => rfl
  | cons i is ih => cases i <;> simp [dropNotes, injectedClauses, ih]

/-- **A note is inert**: removing every note changes no clause. -/
theorem notes_are_inert (lowered : List String) (is : List Injection) :
    elaborated lowered (dropNotes is) = elaborated lowered is := by
  simp [elaborated, injectedClauses_dropNotes]

/-- **An injection never removes a lowered clause**: the lowering is a prefix,
so `soundness_for_every_lawful_impl` still holds of what loads. -/
theorem injections_keep_the_lowering (lowered : List String) (is : List Injection) :
    lowered <+: elaborated lowered is :=
  ⟨injectedClauses is, rfl⟩

/-- **An injected clause is in the contract verbatim**, where the loader reads
and checks it like a declared one. -/
theorem injected_clause_is_loaded (lowered : List String) (is : List Injection) (c : String)
    (h : Injection.clause c ∈ is) : c ∈ elaborated lowered is := by
  induction is with
  | nil => simp at h
  | cons i is ih =>
    rcases List.mem_cons.mp h with rfl | h
    · simp [elaborated, injectedClauses]
    · have := ih h
      simp only [elaborated, List.mem_append] at this ⊢
      rcases this with hl | hr
      · exact .inl hl
      · right; cases i <;> simp [injectedClauses, hr]

end QCore.CustodyTrait
