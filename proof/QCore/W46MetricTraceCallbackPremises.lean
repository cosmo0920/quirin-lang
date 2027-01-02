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

import QCore.CallbackContracts

/-!
# Metric-logging and trace-mpack callback premise soundness (card `W46-METRIC-TRACE-CALLBACK-PREMISES`)

Formalizes the fail-closed conformance boundary for
`W46-METRIC-TRACE-CALLBACK-PREMISES`, covering both:
1. **Callback-table dispatch (`resource_callback_table`, rule 13v)** for
   trace-mpack helper patterns (`ctr_mpack_consume_*`): a table dispatch is
   admitted as custody-neutral (`Decision.identity` / `AnalysisStatus.safe`)
   **only** when:
   - the callee carries an explicit, non-withdrawn callback-table contract;
   - the table actual is a local automatic array with a braced initializer
     (`TableStorage.automaticArray`, `hasBracedInit = true`);
   - the table is never mutated or referenced outside declared table-dispatcher
     positions (`mutatedOrEscaped = false`);
   - every initializer entry is either a scalar/null filler or a direct
     function designator (no open expressions); and
   - the resulting handler set is non-empty and every handler is contracted and
     custody-neutral (`CandidateClass.identity`).
2. **Synchronous callback invocation (`resource_callback_invoked` /
   `resource_callback_invoked_or_default`, rules 13u, 13y, 57)** for
   metric-logging helper patterns (`cmt_log_print`): an invocation is admitted
   **only** when:
   - the callee carries an explicit callback contract not withdrawn by its
     defining body (`declaredContract = true`, `bodyWithdrawn = false`); and
   - either the clause declares a null default and the actual is a null pointer
     constant, or the actual resolves to a closed, non-empty set of contracted,
     custody-neutral candidates.

Whenever **any** requirement fails — missing callback premise, withdrawn body,
non-automatic (`static` / global / non-array) or uninitialized or mutated/escaped
table, open table entry, empty handler table, open synchronous callback, null
without `or_default`, or any uncontracted (`missing`), effectful (`effectful`),
or element-releasing (`releasesElement`) handler — the call is refused
(`Decision.refused`), contributes `AnalysisStatus.unknown`, and no enclosing
caller can certify `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_callback_route.rs`
  (`Parser::callback_candidates`, `Parser::table_candidates`,
   `table_designators`, `CallbackClause::Invoked`, `CallbackClause::Table`,
   `settle`)
* `crates/qcore-c-gateway/src/callback_contracts.rs`
  (`classify`, `decide`, `CandidateClass`, `Decision`)
* `crates/qcore-c-gateway/tests/w46_metric_trace_callback_premises.rs`
-/

namespace QCore.W46MetricTraceCallbackPremises

open QCore.CallbackContracts

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## 2. Callback-table premise checking (`resource_callback_table`) -/

/-- Storage and type classification of a table actual
    (`Parser::table_candidates` in `legacy_callback_route.rs`). -/
inductive TableStorage where
  /-- Automatic local array declared in the calling function. -/
  | automaticArray
  /-- Local `static` (or `extern`) array (`!decl["storageClass"].is_null()`). -/
  | staticArray
  /-- File-scope/global array (`find_var(function, id) == None`). -/
  | fileScopeGlobal
  /-- Pointer or non-array variable (`!ty.contains('[')`). -/
  | nonArrayPointer
  deriving DecidableEq, Repr

/-- Classification of one initializer leaf in a callback table
    (`table_designators` in `legacy_callback_route.rs`). -/
inductive TableEntry where
  /-- A direct function designator (`FunctionToPointerDecay` -> `FunctionDecl`),
      classified against the clause's actuals. -/
  | designator (cls : CandidateClass)
  /-- A string/scalar literal or null pointer constant (`null_leaf`), never
      invoked as a handler. -/
  | scalarOrNull
  /-- Any other expression (variable, cast, call result, unary op): open. -/
  | openExpr
  deriving DecidableEq, Repr

/-- Model of `table_designators` in `legacy_callback_route.rs`: extracts the
    list of handler candidate classes when every entry is a designator or
    non-callable scalar/null, and fails closed (`none`) on any open entry. -/
def extractDesignators : List TableEntry → Option (List CandidateClass)
  | [] => some []
  | .openExpr :: _ => none
  | .scalarOrNull :: rest => extractDesignators rest
  | .designator c :: rest =>
    match extractDesignators rest with
    | none => none
    | some cs => some (c :: cs)

/-- Everything `Parser::table_candidates` and `CallbackClause::Table` check at
    one call site. -/
structure TablePremise where
  /-- Whether the callee has a non-withdrawn `resource_callback_table` contract
      in force. -/
  declaredContract : Bool
  /-- Storage/type class of the table actual. -/
  storage : TableStorage
  /-- Whether the array declaration carries a braced `InitListExpr`. -/
  hasBracedInit : Bool
  /-- Whether the array is referenced anywhere outside declared table-dispatcher
      actuals (e.g. mutated `tbl[0].cb = ...` or escaped to another call). -/
  mutatedOrEscaped : Bool
  /-- Flattened initializer leaves of the braced initializer. -/
  entries : List TableEntry
  deriving DecidableEq, Repr

/-- Model of `Parser::table_candidates`: returns `some cs` only for a closed,
    non-empty handler set of an unmutated automatic local array with a braced
    initializer under a declared table contract; `none` otherwise. -/
def resolveTable (t : TablePremise) : Option (List CandidateClass) :=
  if t.declaredContract &&
      decide (t.storage = .automaticArray) &&
      t.hasBracedInit &&
      !t.mutatedOrEscaped then
    match extractDesignators t.entries with
    | some (c :: cs) => some (c :: cs)
    | _ => none
  else
    none

/-- Model of `CallbackClause::Table` decision (`decide(..., false)`). -/
def decideTable (t : TablePremise) : Decision :=
  match resolveTable t with
  | none => .refused
  | some cs => decide false cs false

/-- Verdict contribution of a callback-table dispatch site. -/
def tableCallStatus (t : TablePremise) : AnalysisStatus :=
  match decideTable t with
  | .identity => .safe
  | .releasesElements => .unknown
  | .refused => .unknown

/-- Verdict of an enclosing caller function with local body status
    `bodyStatus` executing a table dispatch `t`. -/
def tableCallerVerdict (bodyStatus : AnalysisStatus) (t : TablePremise) : AnalysisStatus :=
  joinStatus bodyStatus (tableCallStatus t)

/-! ## 3. Helper lemmas for `extractDesignators` -/

theorem extractDesignators_openExpr_none (es : List TableEntry)
    (h : TableEntry.openExpr ∈ es) : extractDesignators es = none := by
  induction es with
  | nil => cases h
  | cons e rest ih =>
    cases e with
    | openExpr => rfl
    | scalarOrNull =>
      cases h with
      | tail _ h' => exact ih h'
    | designator c =>
      cases h with
      | tail _ h' => simp [extractDesignators, ih h']

theorem extractDesignators_designator_mem {es : List TableEntry} {cs : List CandidateClass}
    {c : CandidateClass} (he : extractDesignators es = some cs)
    (hm : TableEntry.designator c ∈ es) : c ∈ cs := by
  induction es generalizing cs with
  | nil => cases hm
  | cons e rest ih =>
    cases e with
    | openExpr => simp [extractDesignators] at he
    | scalarOrNull =>
      simp only [extractDesignators] at he
      cases hm with
      | tail _ hm' => exact ih he hm'
    | designator c' =>
      simp only [extractDesignators] at he
      cases hrest : extractDesignators rest with
      | none => simp [hrest] at he
      | some cs' =>
        simp only [hrest, Option.some.injEq] at he
        subst he
        cases hm with
        | head => exact List.mem_cons_self ..
        | tail _ hm' => exact List.mem_cons_of_mem _ (ih hrest hm')

theorem decide_all_identity {cs : List CandidateClass} (hne : cs ≠ [])
    (hall : ∀ c ∈ cs, c = .identity) :
    CallbackContracts.decide false cs false = .identity := by
  cases cs with
  | nil => exact absurd rfl hne
  | cons c rest =>
    unfold CallbackContracts.decide
    have hc : c = .identity := hall c (List.mem_cons_self ..)
    have hrest : ∀ x ∈ rest, x = .identity := fun x hx => hall x (List.mem_cons_of_mem _ hx)
    have h1 : CandidateClass.missing ∉ rest := by
      intro hm; exact nomatch hrest _ hm
    have h2 : ¬∃ x ∈ rest, x = CandidateClass.effectful ∨ x = CandidateClass.releasesElement := by
      rintro ⟨x, hx, he | hr⟩
      · rw [hrest x hx] at he; cases he
      · rw [hrest x hx] at hr; cases hr
    simp [hc, h1, h2]
    exact hrest

theorem decide_refuses_releases_outside_registry {cs : List CandidateClass}
    (hm : CandidateClass.releasesElement ∈ cs) :
    CallbackContracts.decide false cs false = .refused := by
  cases cs with
  | nil => cases hm
  | cons c rest =>
    unfold CallbackContracts.decide
    cases hm with
    | head => simp
    | tail _ htail =>
      have hne : ¬∀ x ∈ rest, ¬x = CandidateClass.effectful ∧ ¬x = CandidateClass.releasesElement := by
        intro hall
        exact (hall .releasesElement htail).2 rfl
      simp [hne]

/-! ## 4. Soundness and fail-closed theorems for `resource_callback_table` -/

/-- Exact characterization of when a callback-table dispatch is admitted as
    `Decision.identity`. -/
theorem decideTable_identity_iff (t : TablePremise) :
    decideTable t = .identity ↔
      t.declaredContract = true ∧
      t.storage = .automaticArray ∧
      t.hasBracedInit = true ∧
      t.mutatedOrEscaped = false ∧
      ∃ cs : List CandidateClass,
        extractDesignators t.entries = some cs ∧
        cs ≠ [] ∧
        ∀ c ∈ cs, c = .identity := by
  unfold decideTable
  constructor
  · intro h
    cases hres : resolveTable t with
    | none => simp [hres] at h
    | some cs =>
      simp only [hres] at h
      unfold resolveTable at hres
      split at hres
      · rename_i hcond
        simp only [Bool.and_eq_true, decide_eq_true_eq, Bool.not_eq_true'] at hcond
        rcases hcond with ⟨⟨⟨hdecl, hstor⟩, hinit⟩, hmut⟩
        cases hex : extractDesignators t.entries with
        | none => simp [hex] at hres
        | some cs' =>
          cases cs' with
          | nil => simp [hex] at hres
          | cons c rest =>
            simp only [hex, Option.some.injEq] at hres
            subst hres
            have hid := decide_identity_needs_identities h
            exact ⟨hdecl, hstor, hinit, hmut, c :: rest, rfl, hid.2.1, hid.2.2⟩
      · simp at hres
  · rintro ⟨hdecl, hstor, hinit, hmut, cs, hex, hne, hall⟩
    have hcond :
        (t.declaredContract && Decidable.decide (t.storage = .automaticArray) &&
          t.hasBracedInit && !t.mutatedOrEscaped) = true := by
      simp [hdecl, hstor, hinit, hmut]
    cases cs with
    | nil => exact absurd rfl hne
    | cons c rest =>
      have hres : resolveTable t = some (c :: rest) := by
        simp [resolveTable, hcond, hex]
      simp only [hres]
      exact decide_all_identity hne hall

/-- **Soundness of `resource_callback_table`**: whenever `decideTable t = .identity`,
    every handler invocation sequence drawn from the table's resolved handlers
    preserves the caller's resource state unchanged. -/
theorem table_soundness_preserves_state {σ : Type} (t : TablePremise)
    (effect : CandidateClass → σ → σ)
    (sound : ∀ s, effect .identity s = s)
    (h : decideTable t = .identity) :
    ∃ cs : List CandidateClass,
      resolveTable t = some cs ∧
      ∀ (picks : List CandidateClass), (∀ p ∈ picks, p ∈ cs) →
        ∀ s : σ, run s (picks.map effect) = s := by
  have ⟨hdecl, hstor, hinit, hmut, cs, hex, hne, hall⟩ := (decideTable_identity_iff t).mp h
  cases cs with
  | nil => exact absurd rfl hne
  | cons c rest =>
    refine ⟨c :: rest, ?_, ?_⟩
    · simp [resolveTable, hdecl, hstor, hinit, hmut, hex]
    · intro picks within s
      apply invocations_of_identities_are_identity
      intro f mf s'
      obtain ⟨p, mp, rfl⟩ := List.mem_map.mp mf
      rw [hall p (within p mp)]
      exact sound s'

/-- Helper: whenever `decideTable t = .refused`, the call status is `.unknown`
    and no enclosing caller can certify `.safe`. -/
theorem refused_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : decideTable t = .refused) :
    tableCallStatus t = .unknown ∧ tableCallerVerdict bodyStatus t ≠ .safe := by
  have hst : tableCallStatus t = .unknown := by simp [tableCallStatus, h]
  refine ⟨hst, ?_⟩
  simp only [tableCallerVerdict, hst]
  exact joinStatus_unknown_never_safe bodyStatus

/-- Missing table contract (`declaredContract = false`) fails closed. -/
theorem missing_table_contract_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.declaredContract = false) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Non-automatic `static` table fails closed. -/
theorem static_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.storage = .staticArray) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- File-scope/global table fails closed. -/
theorem global_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.storage = .fileScopeGlobal) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Non-array pointer table actual fails closed. -/
theorem non_array_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.storage = .nonArrayPointer) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table without a braced initializer fails closed. -/
theorem uninitialized_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.hasBracedInit = false) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Mutated or escaped table (`mutatedOrEscaped = true`) fails closed. -/
theorem mutated_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : t.mutatedOrEscaped = true) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by simp [decideTable, resolveTable, h]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table containing any open initializer entry fails closed. -/
theorem open_entry_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : TableEntry.openExpr ∈ t.entries) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have hnone := extractDesignators_openExpr_none t.entries h
  have hres : resolveTable t = none := by
    unfold resolveTable
    split <;> simp [hnone]
  have href : decideTable t = .refused := by simp [decideTable, hres]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table with no function designators (all null/scalar) fails closed. -/
theorem empty_handlers_table_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : extractDesignators t.entries = some []) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have hres : resolveTable t = none := by
    unfold resolveTable
    split <;> simp [h]
  have href : decideTable t = .refused := by simp [decideTable, hres]
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table containing any uncontracted (`missing`) handler fails closed. -/
theorem uncontracted_table_handler_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : TableEntry.designator .missing ∈ t.entries) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by
    unfold decideTable
    cases hres : resolveTable t with
    | none => rfl
    | some cs =>
      unfold resolveTable at hres
      split at hres
      · cases hex : extractDesignators t.entries with
        | none => simp [hex] at hres
        | some cs' =>
          cases cs' with
          | nil => simp [hex] at hres
          | cons c rest =>
            simp only [hex, Option.some.injEq] at hres
            subst hres
            have hmem : CandidateClass.missing ∈ c :: rest :=
              extractDesignators_designator_mem hex h
            exact decide_refuses_a_missing_contract false (c :: rest) false hmem
      · simp at hres
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table containing any effectful handler fails closed. -/
theorem effectful_table_handler_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : TableEntry.designator .effectful ∈ t.entries) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by
    unfold decideTable
    cases hres : resolveTable t with
    | none => rfl
    | some cs =>
      unfold resolveTable at hres
      split at hres
      · cases hex : extractDesignators t.entries with
        | none => simp [hex] at hres
        | some cs' =>
          cases cs' with
          | nil => simp [hex] at hres
          | cons c rest =>
            simp only [hex, Option.some.injEq] at hres
            subst hres
            have hmem : CandidateClass.effectful ∈ c :: rest :=
              extractDesignators_designator_mem hex h
            exact decide_refuses_an_effectful_candidate false (c :: rest) false hmem
      · simp at hres
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-- Table containing an element-releasing handler fails closed (table dispatch
    is not a registry invocation). -/
theorem releasing_table_handler_fails_closed (t : TablePremise) (bodyStatus : AnalysisStatus)
    (h : TableEntry.designator .releasesElement ∈ t.entries) :
    decideTable t = .refused ∧
    tableCallStatus t = .unknown ∧
    tableCallerVerdict bodyStatus t ≠ .safe := by
  have href : decideTable t = .refused := by
    unfold decideTable
    cases hres : resolveTable t with
    | none => rfl
    | some cs =>
      unfold resolveTable at hres
      split at hres
      · cases hex : extractDesignators t.entries with
        | none => simp [hex] at hres
        | some cs' =>
          cases cs' with
          | nil => simp [hex] at hres
          | cons c rest =>
            simp only [hex, Option.some.injEq] at hres
            subst hres
            have hmem : CandidateClass.releasesElement ∈ c :: rest :=
              extractDesignators_designator_mem hex h
            exact decide_refuses_releases_outside_registry hmem
      · simp at hres
  exact ⟨href, refused_table_fails_closed t bodyStatus href⟩

/-! ## 5. Synchronous callback premise checking (`resource_callback_invoked`) -/

/-- Resolution of the callback actual at a `resource_callback_invoked` or
    `resource_callback_invoked_or_default` call site. -/
inductive CallbackActualResolution where
  /-- Open candidate set (formal without forwarding, struct member, cast, etc.). -/
  | openActual
  /-- Null pointer constant (`null_leaf`). -/
  | nullPointer
  /-- Closed set of resolved function designators with their candidate classes. -/
  | closed (cs : List CandidateClass)
  deriving DecidableEq, Repr

/-- Everything `CallbackClause::Invoked` checks at one call site. -/
structure SyncCallbackPremise where
  /-- Whether the callee has a `resource_callback_invoked(_or_default)` contract. -/
  declaredContract : Bool
  /-- Whether the unit's defining body withdrew the callback clause (rule 13y). -/
  bodyWithdrawn : Bool
  /-- Whether the clause is `resource_callback_invoked_or_default` (rule 57). -/
  nullDefault : Bool
  /-- Resolution of the callback actual at this call site. -/
  resolution : CallbackActualResolution
  deriving DecidableEq, Repr

/-- Model of `CallbackClause::Invoked` decision in `legacy_callback_route.rs`. -/
def decideSync (p : SyncCallbackPremise) : Decision :=
  if !p.declaredContract || p.bodyWithdrawn then
    .refused
  else
    match p.resolution with
    | .openActual => .refused
    | .nullPointer => if p.nullDefault then .identity else .refused
    | .closed cs => CallbackContracts.decide false cs false

/-- Verdict contribution of a synchronous callback invocation site. -/
def syncCallStatus (p : SyncCallbackPremise) : AnalysisStatus :=
  match decideSync p with
  | .identity => .safe
  | .releasesElements => .unknown
  | .refused => .unknown

/-- Verdict of an enclosing caller function with local body status
    `bodyStatus` executing a synchronous callback call `p`. -/
def syncCallerVerdict (bodyStatus : AnalysisStatus) (p : SyncCallbackPremise) : AnalysisStatus :=
  joinStatus bodyStatus (syncCallStatus p)

/-- Exact characterization of when a synchronous callback invocation is
    admitted as `Decision.identity`. -/
theorem decideSync_identity_iff (p : SyncCallbackPremise) :
    decideSync p = .identity ↔
      p.declaredContract = true ∧
      p.bodyWithdrawn = false ∧
      ((p.nullDefault = true ∧ p.resolution = .nullPointer) ∨
       ∃ cs : List CandidateClass,
         p.resolution = .closed cs ∧ cs ≠ [] ∧ ∀ c ∈ cs, c = .identity) := by
  unfold decideSync
  cases hd : p.declaredContract <;> cases hw : p.bodyWithdrawn
  · simp
  · simp
  · simp only [Bool.not_true, Bool.false_or, true_and]
    cases hr : p.resolution with
    | openActual => simp
    | nullPointer =>
      cases hnd : p.nullDefault <;> simp
    | closed cs =>
      simp only [reduceCtorEq, and_false, false_or, CallbackActualResolution.closed.injEq,
        exists_eq_left']
      constructor
      · intro h
        have hid := decide_identity_needs_identities h
        exact ⟨hid.2.1, hid.2.2⟩
      · rintro ⟨hne, hall⟩
        exact decide_all_identity hne hall
  · simp

/-- **Soundness of `resource_callback_invoked`**: whenever `decideSync p = .identity`,
    every invocation sequence permitted by `p` (zero calls for null default,
    or any sequence of resolved candidates) leaves the caller's resource state
    unchanged. -/
theorem sync_soundness_preserves_state {σ : Type} (p : SyncCallbackPremise)
    (effect : CandidateClass → σ → σ)
    (sound : ∀ s, effect .identity s = s)
    (h : decideSync p = .identity) :
    match p.resolution with
    | .nullPointer => p.nullDefault = true ∧ ∀ s : σ, run s [] = s
    | .closed cs =>
      ∀ (picks : List CandidateClass), (∀ q ∈ picks, q ∈ cs) →
        ∀ s : σ, run s (picks.map effect) = s
    | .openActual => False := by
  have ⟨_, _, hcase⟩ := (decideSync_identity_iff p).mp h
  rcases hcase with ⟨hnd, hnull⟩ | ⟨cs, hcl, _, hall⟩
  · simp only [hnull]
    exact ⟨hnd, fun _ => rfl⟩
  · simp only [hcl]
    intro picks within s
    apply invocations_of_identities_are_identity
    intro f mf s'
    obtain ⟨q, mq, rfl⟩ := List.mem_map.mp mf
    rw [hall q (within q mq)]
    exact sound s'

/-- Helper: whenever `decideSync p = .refused`, the call status is `.unknown`
    and no enclosing caller can certify `.safe`. -/
theorem refused_sync_fails_closed (p : SyncCallbackPremise) (bodyStatus : AnalysisStatus)
    (h : decideSync p = .refused) :
    syncCallStatus p = .unknown ∧ syncCallerVerdict bodyStatus p ≠ .safe := by
  have hst : syncCallStatus p = .unknown := by simp [syncCallStatus, h]
  refine ⟨hst, ?_⟩
  simp only [syncCallerVerdict, hst]
  exact joinStatus_unknown_never_safe bodyStatus

/-- Missing synchronous callback contract fails closed. -/
theorem missing_sync_contract_fails_closed (p : SyncCallbackPremise) (bodyStatus : AnalysisStatus)
    (h : p.declaredContract = false) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by simp [decideSync, h]
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Withdrawn callback contract (rule 13y) fails closed. -/
theorem withdrawn_sync_contract_fails_closed (p : SyncCallbackPremise) (bodyStatus : AnalysisStatus)
    (h : p.bodyWithdrawn = true) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by simp [decideSync, h]
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Open synchronous callback actual fails closed. -/
theorem open_sync_callback_fails_closed (p : SyncCallbackPremise) (bodyStatus : AnalysisStatus)
    (h : p.resolution = .openActual) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by
    unfold decideSync
    split <;> simp [h]
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Null synchronous callback without `or_default` fails closed. -/
theorem null_sync_without_default_fails_closed (p : SyncCallbackPremise)
    (bodyStatus : AnalysisStatus)
    (hnd : p.nullDefault = false) (hnull : p.resolution = .nullPointer) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by
    unfold decideSync
    split <;> simp [hnd, hnull]
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Uncontracted synchronous callback candidate fails closed. -/
theorem uncontracted_sync_callback_fails_closed (p : SyncCallbackPremise)
    (bodyStatus : AnalysisStatus) {cs : List CandidateClass}
    (hcl : p.resolution = .closed cs) (hm : CandidateClass.missing ∈ cs) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by
    unfold decideSync
    split
    · rfl
    · simp only [hcl]
      exact decide_refuses_a_missing_contract false cs false hm
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Effectful synchronous callback candidate fails closed. -/
theorem effectful_sync_callback_fails_closed (p : SyncCallbackPremise)
    (bodyStatus : AnalysisStatus) {cs : List CandidateClass}
    (hcl : p.resolution = .closed cs) (hm : CandidateClass.effectful ∈ cs) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by
    unfold decideSync
    split
    · rfl
    · simp only [hcl]
      exact decide_refuses_an_effectful_candidate false cs false hm
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-- Element-releasing synchronous callback candidate fails closed outside a
    registry invocation. -/
theorem releasing_sync_callback_fails_closed (p : SyncCallbackPremise)
    (bodyStatus : AnalysisStatus) {cs : List CandidateClass}
    (hcl : p.resolution = .closed cs) (hm : CandidateClass.releasesElement ∈ cs) :
    decideSync p = .refused ∧
    syncCallStatus p = .unknown ∧
    syncCallerVerdict bodyStatus p ≠ .safe := by
  have href : decideSync p = .refused := by
    unfold decideSync
    split
    · rfl
    · simp only [hcl]
      exact decide_refuses_releases_outside_registry hm
  exact ⟨href, refused_sync_fails_closed p bodyStatus href⟩

/-! ## 6. Positive controls and concrete conformance witness -/

/-- A clean automatic callback table with all-identity handlers certifies `.safe`. -/
theorem valid_table_certifies_safe (t : TablePremise)
    (hdecl : t.declaredContract = true)
    (hstor : t.storage = .automaticArray)
    (hinit : t.hasBracedInit = true)
    (hmut : t.mutatedOrEscaped = false)
    {cs : List CandidateClass}
    (hex : extractDesignators t.entries = some cs)
    (hne : cs ≠ [])
    (hall : ∀ c ∈ cs, c = .identity) :
    decideTable t = .identity ∧
    tableCallStatus t = .safe ∧
    tableCallerVerdict .safe t = .safe := by
  have hid : decideTable t = .identity :=
    (decideTable_identity_iff t).mpr ⟨hdecl, hstor, hinit, hmut, cs, hex, hne, hall⟩
  refine ⟨hid, by simp [tableCallStatus, hid], by simp [tableCallerVerdict, tableCallStatus, hid, joinStatus]⟩

/-- A clean synchronous callback invocation with all-identity candidates certifies `.safe`. -/
theorem valid_sync_callback_certifies_safe (p : SyncCallbackPremise)
    (hdecl : p.declaredContract = true)
    (hw : p.bodyWithdrawn = false)
    {cs : List CandidateClass}
    (hcl : p.resolution = .closed cs)
    (hne : cs ≠ [])
    (hall : ∀ c ∈ cs, c = .identity) :
    decideSync p = .identity ∧
    syncCallStatus p = .safe ∧
    syncCallerVerdict .safe p = .safe := by
  have hid : decideSync p = .identity :=
    (decideSync_identity_iff p).mpr ⟨hdecl, hw, Or.inr ⟨cs, hcl, hne, hall⟩⟩
  refine ⟨hid, by simp [syncCallStatus, hid], by simp [syncCallerVerdict, syncCallStatus, hid, joinStatus]⟩

/-- A null actual under `resource_callback_invoked_or_default` certifies `.safe`. -/
theorem valid_null_default_sync_certifies_safe (p : SyncCallbackPremise)
    (hdecl : p.declaredContract = true)
    (hw : p.bodyWithdrawn = false)
    (hnd : p.nullDefault = true)
    (hnull : p.resolution = .nullPointer) :
    decideSync p = .identity ∧
    syncCallStatus p = .safe ∧
    syncCallerVerdict .safe p = .safe := by
  have hid : decideSync p = .identity :=
    (decideSync_identity_iff p).mpr ⟨hdecl, hw, Or.inl ⟨hnd, hnull⟩⟩
  refine ⟨hid, by simp [syncCallStatus, hid], by simp [syncCallerVerdict, syncCallStatus, hid, joinStatus]⟩

/-- Concrete conformance witness exercising the trace-mpack table and
    metric-logging synchronous callback positive and negative controls. -/
theorem concrete_w46_metric_trace_callback_premises_witness :
    let mpackOk : TablePremise := {
      declaredContract := true
      storage := .automaticArray
      hasBracedInit := true
      mutatedOrEscaped := false
      entries := [.scalarOrNull, .designator .identity, .designator .identity, .scalarOrNull]
    }
    let mpackStatic : TablePremise := { mpackOk with storage := .staticArray }
    let mpackMutated : TablePremise := { mpackOk with mutatedOrEscaped := true }
    let mpackUncontracted : TablePremise := {
      mpackOk with entries := [.designator .identity, .designator .missing]
    }
    let mpackEffectful : TablePremise := {
      mpackOk with entries := [.designator .identity, .designator .effectful]
    }
    let mpackOpen : TablePremise := {
      mpackOk with entries := [.designator .identity, .openExpr]
    }
    let metricOk : SyncCallbackPremise := {
      declaredContract := true
      bodyWithdrawn := false
      nullDefault := false
      resolution := .closed [.identity]
    }
    let metricNullDefault : SyncCallbackPremise := {
      declaredContract := true
      bodyWithdrawn := false
      nullDefault := true
      resolution := .nullPointer
    }
    let metricMissingPremise : SyncCallbackPremise := { metricOk with declaredContract := false }
    let metricOpen : SyncCallbackPremise := { metricOk with resolution := .openActual }
    let metricEffectful : SyncCallbackPremise := {
      metricOk with resolution := .closed [.effectful]
    }
    tableCallerVerdict .safe mpackOk = .safe ∧
    tableCallerVerdict .safe mpackStatic = .unknown ∧
    tableCallerVerdict .safe mpackMutated = .unknown ∧
    tableCallerVerdict .safe mpackUncontracted = .unknown ∧
    tableCallerVerdict .safe mpackEffectful = .unknown ∧
    tableCallerVerdict .safe mpackOpen = .unknown ∧
    syncCallerVerdict .safe metricOk = .safe ∧
    syncCallerVerdict .safe metricNullDefault = .safe ∧
    syncCallerVerdict .safe metricMissingPremise = .unknown ∧
    syncCallerVerdict .safe metricOpen = .unknown ∧
    syncCallerVerdict .safe metricEffectful = .unknown := by
  decide

end QCore.W46MetricTraceCallbackPremises
