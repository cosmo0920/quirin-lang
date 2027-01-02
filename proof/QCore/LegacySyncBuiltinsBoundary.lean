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

import QCore.AtomicSourceRoute

/-!
# Legacy `__sync` builtins boundary (card CG28-LEGACY-SYNC-BUILTINS)

Formalizes the fail-closed soundness boundary for gateway rule 11t
(`CG28-WEAK-MEMORY-EVENTS`): GCC's legacy `__sync_*` builtins carry full-barrier
(or acquire-only for `__sync_lock_test_and_set`) semantics rather than C11
memory orders. Therefore:

* Every listed unsized legacy `__sync` builtin (full-barrier fetch/op,
  compare-and-swap, acquire-only `__sync_lock_test_and_set`, and
  `__sync_synchronize`) is classified as `FormClass.legacySync` and refused
  fail-closed by name (`Refusal.legacySync`).
* Every sized spelling (`_1`, `_2`, `_4`, `_8`, as Clang emits when lowering
  polymorphic `__sync_*` calls) and any other unlisted `__sync_*` builtin is
  recognized by `namesAtomicBuiltin` (`__sync_` prefix) and refused fail-closed
  as unlisted (`Refusal.unlisted`).
* Neither Route G nor Route T ever certifies `Safe` or admits a `__sync_*`
  builtin as a plain call.
* Standard C11/GNU `__atomic_fetch_add` and `__atomic_load_n` with valid C11
  memory orders remain routed (and custody-`Safe` in Route G when custody
  obligations discharge).
-/

namespace QCore.LegacySyncBuiltinsBoundary

open QCore.AtomicSourceRoute

/-- Pure kernel-reducible string prefix predicate (`pref` is a prefix of `s`). -/
def hasPrefix (s pref : String) : Bool :=
  pref.toList.isPrefixOf s.toList

/-- Mirrors `atomic_source_route::names_atomic_builtin`: true for any listed
builtin or any name in the `__atomic_`, `__c11_atomic_`, or `__sync_` family. -/
def namesAtomicBuiltin (name : String) : Bool :=
  (lookup name).isSome ||
    hasPrefix name "__atomic_" ||
    hasPrefix name "__c11_atomic_" ||
    hasPrefix name "__sync_"

/-! ## Legacy `__sync` builtin families -/

/-- Unsized full-barrier legacy `__sync` builtins listed in `formTable`. -/
def unsizedFullBarrierBuiltins : List String := [
  "__sync_fetch_and_add",
  "__sync_fetch_and_sub",
  "__sync_add_and_fetch",
  "__sync_sub_and_fetch",
  "__sync_bool_compare_and_swap",
  "__sync_val_compare_and_swap"
]

/-- Acquire-only legacy `__sync` builtin listed in `formTable`. -/
def acquireOnlySyncBuiltins : List String := [
  "__sync_lock_test_and_set"
]

/-- Full-barrier fence legacy `__sync` builtin listed in `formTable`. -/
def syncFenceBuiltins : List String := [
  "__sync_synchronize"
]

/-- All 8 listed unsized legacy `__sync` builtins. -/
def listedLegacySyncBuiltins : List String :=
  unsizedFullBarrierBuiltins ++ acquireOnlySyncBuiltins ++ syncFenceBuiltins

/-- Polymorphic value-bearing `__sync` bases that Clang lowers to sized
`_1`/`_2`/`_4`/`_8` builtin calls. -/
def sizedSyncBaseNames : List String :=
  unsizedFullBarrierBuiltins ++ acquireOnlySyncBuiltins

/-- Clang's byte-width suffixes for sized `__sync` builtins. -/
def sizedSuffixes : List String := ["_1", "_2", "_4", "_8"]

/-- All 28 sized `_1`/`_2`/`_4`/`_8` legacy `__sync` spellings. -/
def sizedLegacySyncBuiltins : List String :=
  sizedSyncBaseNames.flatMap (fun base => sizedSuffixes.map (fun suf => base ++ suf))

/-! ## Route G and Route T decision models -/

/-- Route G verdict for an atomic builtin site given whether its custody
obligations discharge (`custodyOk`). -/
inductive RouteGVerdict where
  | safe
  | unknown (r : Refusal)
  deriving DecidableEq, Repr

/-- Route G decision: routes through `QCore.AtomicSourceRoute.route`; any
refusal yields `unknown r` regardless of `custodyOk`. -/
def routeGDecision (name : String) (order : Option Int) (custodyOk : Bool) : RouteGVerdict :=
  match route name order with
  | .ok _ => if custodyOk then .safe else .unknown .unsupportedShape
  | .error r => .unknown r

/-- Route T outcome for a `CallExpr` / `AtomicExpr` node. -/
inductive RouteTOutcome where
  | admitted
  | refusedRouted
  | refused (r : Refusal)
  deriving DecidableEq, Repr

/-- Route T decision (`atomic_source_route::typed_source_refusal` invoked on
both `AtomicExpr` and `CallExpr`): every name matched by `namesAtomicBuiltin`
is refused, either with its named `Refusal` or as `refusedRouted`. -/
def routeTDecision (name : String) (order : Option Int) : RouteTOutcome :=
  if namesAtomicBuiltin name then
    match route name order with
    | .ok _ => .refusedRouted
    | .error r => .refused r
  else
    .admitted

/-! ## Core table invariants for `__sync_` -/

/-- Every entry in `formTable` whose name starts with `"__sync_"` has class
`FormClass.legacySync`. -/
theorem formTable_sync_prefix_all_legacy :
    formTable.all (fun entry => !hasPrefix entry.1 "__sync_" || entry.2 == .legacySync) = true := by
  decide

private theorem find_sync_prefix_is_legacy (l : List (String × FormClass)) (name : String)
    (c : FormClass)
    (hall : l.all (fun entry => !hasPrefix entry.1 "__sync_" || entry.2 == .legacySync) = true)
    (hpref : hasPrefix name "__sync_" = true)
    (hfind : l.find? (·.1 == name) = some (name, c)) :
    c = .legacySync := by
  induction l with
  | nil => simp [List.find?] at hfind
  | cons hd tl ih =>
      simp only [List.all_cons, Bool.and_eq_true] at hall
      simp only [List.find?] at hfind
      cases heq : (hd.1 == name)
      · simp [heq] at hfind
        exact ih hall.2 hfind
      · simp [heq] at hfind
        have hname : hd.1 = name := beq_iff_eq.mp heq
        have hc : hd.2 = c := by
          cases hfind
          rfl
        have h1 := hall.1
        rw [hname, hpref] at h1
        simp only [Bool.not_true, Bool.false_or, beq_iff_eq] at h1
        exact hc ▸ h1

private theorem lookup_sync_prefix_none_or_legacy (name : String)
    (hpref : hasPrefix name "__sync_" = true) :
    lookup name = none ∨ lookup name = some .legacySync := by
  unfold lookup
  cases hf : formTable.find? (·.1 == name) with
  | none => left; rfl
  | some entry =>
      right
      have heq : (entry.1 == name) = true :=
        List.find?_some (p := fun (x : String × FormClass) => x.1 == name) hf
      have hname : entry.1 = name := beq_iff_eq.mp heq
      have hf' : formTable.find? (·.1 == name) = some (name, entry.2) := by
        cases entry
        simp only at hname
        subst hname
        exact hf
      have hc := find_sync_prefix_is_legacy formTable name entry.2
        formTable_sync_prefix_all_legacy hpref hf'
      simp [hc]

/-- Any builtin whose name starts with `"__sync_"` is recognized by
`namesAtomicBuiltin`. -/
theorem sync_prefix_names_atomic_builtin (name : String)
    (hpref : hasPrefix name "__sync_" = true) :
    namesAtomicBuiltin name = true := by
  simp [namesAtomicBuiltin, hpref]

/-- No builtin whose name starts with `"__sync_"` is ever routed by
`QCore.AtomicSourceRoute.route` (it is either `.legacySync` or `.unlisted`). -/
theorem any_sync_prefix_refused (name : String) (order : Option Int)
    (hpref : hasPrefix name "__sync_" = true) :
    route name order = .error .legacySync ∨ route name order = .error .unlisted := by
  rcases lookup_sync_prefix_none_or_legacy name hpref with hnone | hleg
  · right
    exact unlisted_refused name order hnone
  · left
    exact legacy_sync_refused name order hleg

/-- No builtin whose name starts with `"__sync_"` ever returns `.ok`. -/
theorem any_sync_prefix_never_routed (name : String) (order : Option Int)
    (hpref : hasPrefix name "__sync_" = true)
    (res : Operation × Option ModelOrder) :
    route name order ≠ .ok res := by
  rcases any_sync_prefix_refused name order hpref with h | h <;> simp [h]

/-! ## Specific family refusal theorems -/

theorem listed_legacy_sync_lookup_all :
    listedLegacySyncBuiltins.all (fun name => lookup name == some .legacySync) = true := by
  decide

theorem sized_legacy_sync_lookup_all_none :
    sizedLegacySyncBuiltins.all (fun name => lookup name == none) = true := by
  decide

theorem sized_legacy_sync_all_sync_prefix :
    sizedLegacySyncBuiltins.all (fun name => hasPrefix name "__sync_") = true := by
  decide

/-- Every listed unsized legacy `__sync` builtin refuses by name as
`.legacySync`. -/
theorem listed_legacy_sync_refused_by_name (name : String) (order : Option Int)
    (hmem : name ∈ listedLegacySyncBuiltins) :
    route name order = .error .legacySync := by
  have hall := List.all_eq_true.mp listed_legacy_sync_lookup_all name hmem
  exact legacy_sync_refused name order (beq_iff_eq.mp hall)

/-- Every unsized full-barrier `__sync` builtin refuses by name as
`.legacySync`. -/
theorem unsized_full_barrier_refused_by_name (name : String) (order : Option Int)
    (hmem : name ∈ unsizedFullBarrierBuiltins) :
    route name order = .error .legacySync := by
  apply listed_legacy_sync_refused_by_name name order
  simp [listedLegacySyncBuiltins, hmem]

/-- Acquire-only `__sync_lock_test_and_set` refuses by name as `.legacySync`. -/
theorem sync_lock_test_and_set_refused_by_name (order : Option Int) :
    route "__sync_lock_test_and_set" order = .error .legacySync := by
  apply listed_legacy_sync_refused_by_name
  decide

/-- Full-barrier `__sync_synchronize` refuses by name as `.legacySync`. -/
theorem sync_synchronize_refused_by_name (order : Option Int) :
    route "__sync_synchronize" order = .error .legacySync := by
  apply listed_legacy_sync_refused_by_name
  decide

/-- Every sized `_1`/`_2`/`_4`/`_8` spelling of a legacy `__sync` builtin is
refused fail-closed as `.unlisted`. -/
theorem sized_legacy_sync_refused_as_unlisted (name : String) (order : Option Int)
    (hmem : name ∈ sizedLegacySyncBuiltins) :
    route name order = .error .unlisted := by
  have hall := List.all_eq_true.mp sized_legacy_sync_lookup_all_none name hmem
  exact unlisted_refused name order (beq_iff_eq.mp hall)

/-! ## Route G and Route T fail-closed boundary theorems -/

/-- Route G refuses every listed unsized legacy `__sync` builtin as
`unknown .legacySync` (never `safe`). -/
theorem route_g_listed_legacy_sync_unknown (name : String) (order : Option Int)
    (custodyOk : Bool) (hmem : name ∈ listedLegacySyncBuiltins) :
    routeGDecision name order custodyOk = .unknown .legacySync := by
  simp [routeGDecision, listed_legacy_sync_refused_by_name name order hmem]

/-- Route G refuses every sized `_1`/`_2`/`_4`/`_8` legacy `__sync` spelling
as `unknown .unlisted` (never `safe`). -/
theorem route_g_sized_legacy_sync_unknown (name : String) (order : Option Int)
    (custodyOk : Bool) (hmem : name ∈ sizedLegacySyncBuiltins) :
    routeGDecision name order custodyOk = .unknown .unlisted := by
  simp [routeGDecision, sized_legacy_sync_refused_as_unlisted name order hmem]

/-- Route G never certifies `safe` for any `__sync_*` builtin, listed or
unlisted, regardless of order or custody state. -/
theorem route_g_any_sync_prefix_never_safe (name : String) (order : Option Int)
    (custodyOk : Bool) (hpref : hasPrefix name "__sync_" = true) :
    routeGDecision name order custodyOk ≠ .safe := by
  rcases any_sync_prefix_refused name order hpref with h | h <;>
    simp [routeGDecision, h]

/-- Route T refuses every listed unsized legacy `__sync` builtin as
`refused .legacySync` (never `admitted`). -/
theorem route_t_listed_legacy_sync_refused (name : String) (order : Option Int)
    (hmem : name ∈ listedLegacySyncBuiltins) :
    routeTDecision name order = .refused .legacySync := by
  have hlook := beq_iff_eq.mp (List.all_eq_true.mp listed_legacy_sync_lookup_all name hmem)
  have hnames : namesAtomicBuiltin name = true := by
    simp [namesAtomicBuiltin, hlook]
  simp [routeTDecision, hnames, listed_legacy_sync_refused_by_name name order hmem]

/-- Route T refuses every sized `_1`/`_2`/`_4`/`_8` legacy `__sync` spelling
as `refused .unlisted` (never `admitted`). -/
theorem route_t_sized_legacy_sync_refused (name : String) (order : Option Int)
    (hmem : name ∈ sizedLegacySyncBuiltins) :
    routeTDecision name order = .refused .unlisted := by
  have hpref := List.all_eq_true.mp sized_legacy_sync_all_sync_prefix name hmem
  have hnames := sync_prefix_names_atomic_builtin name hpref
  simp [routeTDecision, hnames, sized_legacy_sync_refused_as_unlisted name order hmem]

/-- Route T never admits any `__sync_*` builtin as a plain call. -/
theorem route_t_any_sync_prefix_never_admitted (name : String) (order : Option Int)
    (hpref : hasPrefix name "__sync_" = true) :
    routeTDecision name order ≠ .admitted := by
  have hnames := sync_prefix_names_atomic_builtin name hpref
  rcases any_sync_prefix_refused name order hpref with h | h <;>
    simp [routeTDecision, hnames, h]

/-! ## Positive controls: standard C11/GNU `__atomic_*` remain routed -/

/-- `__atomic_fetch_add` with `__ATOMIC_RELAXED` (0) routes to a relaxed
read-modify-write and certifies `safe` in Route G when custody discharges. -/
theorem atomic_fetch_add_relaxed_routed :
    route "__atomic_fetch_add" (some 0) = .ok (.readModifyWrite, some .relaxed) ∧
      routeGDecision "__atomic_fetch_add" (some 0) true = .safe :=
  ⟨rfl, rfl⟩

/-- `__atomic_fetch_add` remains routed for every valid C11 non-consume order
(`0` relaxed, `2` acquire, `3` release, `4` acq_rel, `5` seq_cst). -/
theorem atomic_fetch_add_valid_orders_routed (o : SourceOrder) (v : Int)
    (hv : decodeOrder v = some o) (hc : o ≠ .consume) :
    ∃ m, route "__atomic_fetch_add" (some v) = .ok (.readModifyWrite, some m) ∧
      routeGDecision "__atomic_fetch_add" (some v) true = .safe := by
  have hlook : lookup "__atomic_fetch_add" = some .readModifyWrite := by decide
  obtain ⟨m, hm⟩ := read_modify_write_routed "__atomic_fetch_add" o v hlook hv hc
  exact ⟨m, hm, by simp [routeGDecision, hm]⟩

/-- `__atomic_load_n` remains routed for every valid C11 load order
(`0` relaxed, `2` acquire, `5` seq_cst) and certifies `safe` in Route G when
custody discharges. -/
theorem atomic_load_n_valid_orders_routed :
    route "__atomic_load_n" (some 0) = .ok (.load, some .relaxed) ∧
    route "__atomic_load_n" (some 2) = .ok (.load, some .acquire) ∧
    route "__atomic_load_n" (some 5) = .ok (.load, some .seqCst) ∧
    routeGDecision "__atomic_load_n" (some 0) true = .safe ∧
    routeGDecision "__atomic_load_n" (some 2) true = .safe ∧
    routeGDecision "__atomic_load_n" (some 5) true = .safe :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- In Route T, standard C11 `__atomic_fetch_add` with a valid order is
refused as `refusedRouted` (routed to the weak-memory model, not admitted as a
plain call). -/
theorem atomic_fetch_add_route_t_refused_as_routed :
    routeTDecision "__atomic_fetch_add" (some 0) = .refusedRouted := rfl

end QCore.LegacySyncBuiltinsBoundary
