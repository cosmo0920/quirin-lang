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
# Fail-closed refusal of possibly-null fresh sites in out slots (card `OUT-PARAMETER-NULLABLE-SITE`)

Formalizes the fail-closed conformance boundary for card
`OUT-PARAMETER-NULLABLE-SITE`:

When a local helper body stores an unchecked nullable allocation (e.g.
`q_alloc_nullable()`, whose contract is `resource_return_owned(nullable)`) into
an out-parameter slot `*out`, the exit observation records
`OutSlotObs.freshSite true .live .heap` (a possibly-null fresh heap site).
`outMode` (mirroring `crates/qcore-c-gateway/src/legacy_summary.rs::out_mode`)
refuses to publish any out-parameter summary (`none` — neither `Out(nonnull)`
nor `Out(nullable)`).

Consequently:
1. A helper storing an unchecked possibly-null fresh site into `*out` publishes
   no out-slot summary (`nullable_fresh_site_refuses_out_mode`), and its caller
   cannot certify `Safe` (`unchecked_nullable_caller_never_safe`).
2. `Out(nullable)` is published by `outMode` **only** when at least one exit
   stores a determinate null constant (`*out = 0;`) and every other exit stores
   a non-null, live, heap fresh site (`published_out_nullable_requires_null_const`).
3. `Out(nonnull)` is published **only** when every exit stores a non-null,
   live, heap fresh site (`published_out_nonnull_implies_all_nonnull_fresh`),
   such as a non-null allocator (`q_alloc()`) or a null-checked nullable
   allocator in a success return-code class.
4. In per-value relational summary inference (`classMode`, mirroring
   `legacy_unwritten_class.rs` and `legacy_summary.rs::ordinary_contract_with`),
   a class whose exit holds a possibly-null fresh site yields `none`, whereas a
   null-checked success class (`[.freshSite false .live .heap]`) alongside an
   unwritten failure class (`[.unwritten]`) publishes `some (.out false)` and
   `some .unwritten` respectively.
5. The contract validation gate (`outSlotMatchesContract`, mirroring
   `legacy_summary.rs::out_slots_match`) rejects a possibly-null fresh site
   against any non-null `Out` contract (`nonnull_contract_rejects_nullable_site`).

## What this is not

A model of the C semantics, Clang AST extraction, or abstract transfer
function. That exit observations faithfully reflect the body's paths is a
gateway trust boundary (trust boundary 28).
-/

namespace QCore.OutParameterNullableSite

/-! ## 1. Exit observations and out-parameter summary modes -/

inductive Disposition where
  | live
  | released
  | escaped
  | contained
  | absent
  | mixed
  deriving DecidableEq, Repr

inductive ResourceKind where
  | heap
  | descriptor
  deriving DecidableEq, Repr

/-- Observation of one out-parameter slot at one reachable exit of a callee
(`crates/qcore-c-gateway/src/legacy_transfer.rs::observe_out_slot`). -/
inductive OutSlotObs where
  | unwritten
  | nullConst
  | freshSite (nullable : Bool) (disposition : Disposition) (kind : ResourceKind)
  | ambiguous
  deriving DecidableEq, Repr

/-- Published out-parameter summary mode (`ResourceParameterMode::Out`). -/
inductive OutSummaryMode where
  | outNonNull
  | outNullable
  deriving DecidableEq, Repr

/-- Helper mirroring `crates/qcore-c-gateway/src/legacy_summary.rs::out_mode`.
Accumulates `sawNull` (determinate null-constant exit) and `delivered`
(non-null live heap fresh site exit). Any possibly-null site, non-live site,
non-heap site, unwritten slot, or ambiguous slot refuses the entire summary. -/
def outModeFrom : List OutSlotObs → Bool → Bool → Option OutSummaryMode
  | [], sawNull, delivered =>
    if delivered then
      some (if sawNull then .outNullable else .outNonNull)
    else
      none
  | .freshSite siteNullable disposition kind :: rest, sawNull, _ =>
    if siteNullable || disposition != .live || kind != .heap then
      none
    else
      outModeFrom rest sawNull true
  | .nullConst :: rest, _, delivered =>
    outModeFrom rest true delivered
  | .unwritten :: _, _, _ => none
  | .ambiguous :: _, _, _ => none

/-- Entry point mirroring `legacy_summary::out_mode(index, observations)`. -/
def outMode (exits : List OutSlotObs) : Option OutSummaryMode :=
  outModeFrom exits false false

/-! ## 2. Fail-closed refusal theorems for `outMode` -/

/-- Any single refusing exit forces `outModeFrom` to `none` regardless of
accumulated flags or surrounding exits. -/
theorem refusing_exit_forces_none (bad : OutSlotObs)
    (hbad : ∀ rest sawNull delivered, outModeFrom (bad :: rest) sawNull delivered = none) :
    ∀ (exits : List OutSlotObs) (sawNull delivered : Bool),
      bad ∈ exits → outModeFrom exits sawNull delivered = none := by
  intro exits
  induction exits with
  | nil =>
    intro _ _ hmem
    cases hmem
  | cons head rest ih =>
    intro sawNull delivered hmem
    cases List.mem_cons.mp hmem with
    | inl hEq =>
      subst hEq
      exact hbad rest sawNull delivered
    | inr hTail =>
      cases head with
      | unwritten => rfl
      | ambiguous => rfl
      | nullConst => exact ih true delivered hTail
      | freshSite siteNullable disposition kind =>
        simp only [outModeFrom]
        split
        · rfl
        · exact ih sawNull true hTail

/-- Core fail-closed theorem: if any reachable exit holds a possibly-null fresh
site (`nullable = true`), `outMode` publishes no summary (`none`). -/
theorem nullable_fresh_site_refuses_out_mode
    (exits : List OutSlotObs) (d : Disposition) (k : ResourceKind)
    (hmem : OutSlotObs.freshSite true d k ∈ exits) :
    outMode exits = none :=
  refusing_exit_forces_none (.freshSite true d k)
    (fun _ _ _ => by simp [outModeFrom]) exits false false hmem

/-- A possibly-null fresh site never publishes a non-null `Out` summary. -/
theorem nullable_fresh_site_never_publishes_nonnull
    (exits : List OutSlotObs) (d : Disposition) (k : ResourceKind)
    (hmem : OutSlotObs.freshSite true d k ∈ exits) :
    outMode exits ≠ some .outNonNull := by
  rw [nullable_fresh_site_refuses_out_mode exits d k hmem]
  decide

/-- A possibly-null fresh site never publishes a nullable `Out` summary either;
`Out(nullable)` is reserved for determinate null-constant exits. -/
theorem nullable_fresh_site_never_publishes_nullable
    (exits : List OutSlotObs) (d : Disposition) (k : ResourceKind)
    (hmem : OutSlotObs.freshSite true d k ∈ exits) :
    outMode exits ≠ some .outNullable := by
  rw [nullable_fresh_site_refuses_out_mode exits d k hmem]
  decide

/-- Single-exit unchecked nullable store (`*out = q_alloc_nullable();`) yields
no summary. -/
theorem single_unchecked_nullable_store_refused :
    outMode [.freshSite true .live .heap] = none := rfl

/-- A non-live or non-heap fresh site also yields no summary. -/
theorem dead_or_nonheap_fresh_site_refused
    (exits : List OutSlotObs) (b : Bool) (d : Disposition) (k : ResourceKind)
    (hbad : d ≠ .live ∨ k ≠ .heap)
    (hmem : OutSlotObs.freshSite b d k ∈ exits) :
    outMode exits = none := by
  refine refusing_exit_forces_none (.freshSite b d k) ?_ exits false false hmem
  intro rest sawNull delivered
  simp only [outModeFrom]
  cases hbad with
  | inl hd =>
    have hne : (d != Disposition.live) = true := by simpa using hd
    simp [hne]
  | inr hk =>
    have hne : (k != ResourceKind.heap) = true := by simpa using hk
    simp [hne]

/-- An unwritten exit yields no ordinary `Out` summary. -/
theorem unwritten_exit_refused (exits : List OutSlotObs)
    (hmem : OutSlotObs.unwritten ∈ exits) :
    outMode exits = none :=
  refusing_exit_forces_none .unwritten (fun _ _ _ => rfl) exits false false hmem

/-- An ambiguous exit yields no `Out` summary. -/
theorem ambiguous_exit_refused (exits : List OutSlotObs)
    (hmem : OutSlotObs.ambiguous ∈ exits) :
    outMode exits = none :=
  refusing_exit_forces_none .ambiguous (fun _ _ _ => rfl) exits false false hmem

/-- A body that only stores `NULL` on every exit delivers no resource and
yields no summary. -/
theorem only_null_const_refused :
    outMode [.nullConst] = none := rfl

/-! ## 3. Positive admission theorems and structural invariants -/

/-- A single-exit non-null fresh heap store (`*out = q_alloc();`) publishes
`Out(nonnull)`. -/
theorem nonnull_fresh_site_publishes_out_nonnull :
    outMode [.freshSite false .live .heap] = some .outNonNull := rfl

/-- A null-checked nullable allocation storing `NULL` on the failure path and
the non-null site on the success path publishes `Out(nullable)`. -/
theorem null_checked_with_null_const_publishes_out_nullable :
    outMode [.nullConst, .freshSite false .live .heap] = some .outNullable := rfl

/-- Structural invariant: whenever `outModeFrom` succeeds, every exit in `exits`
is either a determinate `nullConst` or a non-null live heap `freshSite`. -/
theorem out_mode_from_sound :
    ∀ (exits : List OutSlotObs) (sawNull delivered : Bool) (m : OutSummaryMode),
      outModeFrom exits sawNull delivered = some m →
      ∀ s ∈ exits, s = .nullConst ∨ s = .freshSite false .live .heap := by
  intro exits
  induction exits with
  | nil =>
    intro _ _ _ _ s hmem
    cases hmem
  | cons head rest ih =>
    intro sawNull delivered m hres s hmem
    cases head with
    | unwritten => simp [outModeFrom] at hres
    | ambiguous => simp [outModeFrom] at hres
    | nullConst =>
      cases List.mem_cons.mp hmem with
      | inl hEq => exact Or.inl hEq
      | inr hTail => exact ih true delivered m hres s hTail
    | freshSite siteNullable disposition kind =>
      simp only [outModeFrom] at hres
      split at hres
      · cases hres
      · rename_i hcond
        have hfalse : siteNullable = false ∧ disposition = .live ∧ kind = .heap := by
          cases siteNullable <;> cases disposition <;> cases kind <;> simp at hcond ⊢
        rcases hfalse with ⟨rfl, rfl, rfl⟩
        cases List.mem_cons.mp hmem with
        | inl hEq => exact Or.inr hEq
        | inr hTail => exact ih sawNull true m hres s hTail

/-- Any published `outMode` guarantees no exit holds a possibly-null fresh site. -/
theorem published_out_mode_implies_no_nullable_site
    (exits : List OutSlotObs) (m : OutSummaryMode)
    (h : outMode exits = some m) :
    ∀ s ∈ exits, s = .nullConst ∨ s = .freshSite false .live .heap :=
  out_mode_from_sound exits false false m h

/-- Helper: `sawNull = true` is preserved through `outModeFrom` whenever it
returns `some m`, forcing `m = .outNullable`. -/
theorem out_mode_from_saw_null_implies_nullable :
    ∀ (exits : List OutSlotObs) (delivered : Bool) (m : OutSummaryMode),
      outModeFrom exits true delivered = some m → m = .outNullable := by
  intro exits
  induction exits with
  | nil =>
    intro delivered m hres
    cases delivered <;> simp [outModeFrom] at hres
    exact hres.symm
  | cons head rest ih =>
    intro delivered m hres
    cases head with
    | unwritten => simp [outModeFrom] at hres
    | ambiguous => simp [outModeFrom] at hres
    | nullConst => exact ih delivered m hres
    | freshSite siteNullable disposition kind =>
      simp only [outModeFrom] at hres
      split at hres
      · cases hres
      · exact ih true m hres

/-- If `outMode` publishes `Out(nonnull)`, then no exit stores `nullConst`;
every exit stores a non-null live heap fresh site. -/
theorem published_out_nonnull_implies_all_nonnull_fresh
    (exits : List OutSlotObs)
    (h : outMode exits = some .outNonNull) :
    ∀ s ∈ exits, s = .freshSite false .live .heap := by
  intro s hmem
  have hdisj := published_out_mode_implies_no_nullable_site exits .outNonNull h s hmem
  cases hdisj with
  | inr hfresh => exact hfresh
  | inl hnull =>
    subst hnull
    have hcontra : ∀ (xs : List OutSlotObs) (sn del : Bool),
        OutSlotObs.nullConst ∈ xs →
        outModeFrom xs sn del = some .outNonNull → False := by
      intro xs
      induction xs with
      | nil => intro _ _ hm _; cases hm
      | cons hd tl ih =>
        intro sn del hm hres
        cases List.mem_cons.mp hm with
        | inl hEq =>
          subst hEq
          have hnullable := out_mode_from_saw_null_implies_nullable tl del .outNonNull hres
          cases hnullable
        | inr hTail =>
          cases hd with
          | unwritten => simp [outModeFrom] at hres
          | ambiguous => simp [outModeFrom] at hres
          | nullConst =>
            have hnullable := out_mode_from_saw_null_implies_nullable tl del .outNonNull hres
            cases hnullable
          | freshSite b d k =>
            simp only [outModeFrom] at hres
            split at hres
            · cases hres
            · exact ih sn true hTail hres
    exact False.elim (hcontra exits false false hmem h)

/-- Helper: if `outModeFrom exits false delivered = some .outNullable`, then
`.nullConst ∈ exits`. -/
theorem out_mode_from_nullable_has_null_const :
    ∀ (exits : List OutSlotObs) (delivered : Bool),
      outModeFrom exits false delivered = some .outNullable →
      OutSlotObs.nullConst ∈ exits := by
  intro exits
  induction exits with
  | nil =>
    intro delivered hres
    cases delivered <;> simp [outModeFrom] at hres
  | cons head rest ih =>
    intro delivered hres
    cases head with
    | unwritten => simp [outModeFrom] at hres
    | ambiguous => simp [outModeFrom] at hres
    | nullConst => exact List.mem_cons_self
    | freshSite b d k =>
      simp only [outModeFrom] at hres
      split at hres
      · cases hres
      · exact List.mem_cons_of_mem _ (ih true hres)

/-- Helper: if `outModeFrom exits sawNull false = some m`, then
`.freshSite false .live .heap ∈ exits`. -/
theorem out_mode_from_delivered_has_fresh_site :
    ∀ (exits : List OutSlotObs) (sawNull : Bool) (m : OutSummaryMode),
      outModeFrom exits sawNull false = some m →
      OutSlotObs.freshSite false .live .heap ∈ exits := by
  intro exits
  induction exits with
  | nil =>
    intro _ _ hres
    simp [outModeFrom] at hres
  | cons head rest ih =>
    intro sawNull m hres
    cases head with
    | unwritten => simp [outModeFrom] at hres
    | ambiguous => simp [outModeFrom] at hres
    | nullConst =>
      exact List.mem_cons_of_mem _ (ih true m hres)
    | freshSite b d k =>
      simp only [outModeFrom] at hres
      split at hres
      · cases hres
      · rename_i hcond
        have hfalse : b = false ∧ d = .live ∧ k = .heap := by
          cases b <;> cases d <;> cases k <;> simp at hcond ⊢
        rcases hfalse with ⟨rfl, rfl, rfl⟩
        exact List.mem_cons_self

/-- `Out(nullable)` is published only when the body has both a determinate
null-constant exit and a non-null live heap fresh-site exit. -/
theorem published_out_nullable_requires_null_const
    (exits : List OutSlotObs)
    (h : outMode exits = some .outNullable) :
    OutSlotObs.nullConst ∈ exits ∧ OutSlotObs.freshSite false .live .heap ∈ exits :=
  ⟨out_mode_from_nullable_has_null_const exits false h,
   out_mode_from_delivered_has_fresh_site exits false .outNullable h⟩

/-! ## 4. Caller-side verdict and contract validation gate -/

inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

inductive CallerAction where
  | releaseNonNull
  | releaseNullable
  | drop
  deriving DecidableEq, Repr

/-- Caller-side verdict when invoking a local helper whose out-slot summary is
`summary`. When no summary was published (`none`), the caller is refused
fail-closed (`unknown`), regardless of what the caller does with its local. -/
def callerVerdict (summary : Option OutSummaryMode) (action : CallerAction) : Verdict :=
  match summary, action with
  | none, _ => .unknown
  | some .outNonNull, .releaseNonNull => .safe
  | some .outNonNull, .releaseNullable => .safe
  | some .outNonNull, .drop => .unsafe_
  | some .outNullable, .releaseNullable => .safe
  | some .outNullable, .releaseNonNull => .unknown
  | some .outNullable, .drop => .unsafe_

/-- Fail-closed caller boundary: when the callee stores an unchecked possibly-null
fresh site into `*out`, no caller action can certify `Safe`. -/
theorem unchecked_nullable_caller_never_safe
    (exits : List OutSlotObs) (d : Disposition) (k : ResourceKind)
    (hmem : OutSlotObs.freshSite true d k ∈ exits)
    (action : CallerAction) :
    callerVerdict (outMode exits) action = .unknown := by
  rw [nullable_fresh_site_refuses_out_mode exits d k hmem]
  rfl

/-- Mirror of `legacy_summary::out_slots_match` for one out slot against a
contract's `nullable` flag. -/
def outSlotMatchesContract (contractNullable : Bool) : OutSlotObs → Bool
  | .freshSite siteNullable .live .heap => !siteNullable || contractNullable
  | .nullConst => contractNullable
  | _ => false

/-- A non-null `Out` contract never validates an exit holding a possibly-null
fresh site. -/
theorem nonnull_contract_rejects_nullable_site :
    outSlotMatchesContract false (.freshSite true .live .heap) = false := rfl

/-! ## 5. Per-value relational class mode (`legacy_unwritten_class.rs`) -/

inductive RelationalSlotMode where
  | unwritten
  | out (mode : OutSummaryMode)
  deriving DecidableEq, Repr

def isUnwritten : OutSlotObs → Bool
  | .unwritten => true
  | _ => false

/-- Per-value return-code class reading: unwritten when every exit in the class
leaves the slot unwritten; otherwise `outMode`. -/
def classMode (exits : List OutSlotObs) : Option RelationalSlotMode :=
  if exits.isEmpty then
    none
  else if exits.all isUnwritten then
    some .unwritten
  else
    (outMode exits).map RelationalSlotMode.out

/-- Even in relational per-value inference, a class containing a possibly-null
fresh site yields `none`. -/
theorem relational_class_refuses_nullable_site
    (exits : List OutSlotObs) (d : Disposition) (k : ResourceKind)
    (hmem : OutSlotObs.freshSite true d k ∈ exits) :
    classMode exits = none := by
  unfold classMode
  have hne : exits.isEmpty = false := by
    cases exits with
    | nil => cases hmem
    | cons _ _ => rfl
  have hall : exits.all isUnwritten = false := by
    cases hall' : exits.all isUnwritten with
    | false => rfl
    | true =>
      rw [List.all_eq_true] at hall'
      have := hall' _ hmem
      simp [isUnwritten] at this
  simp [hne, hall, nullable_fresh_site_refuses_out_mode exits d k hmem]

/-- Positive relational control: a failure class leaving `*out` unwritten and a
null-checked success class storing the non-null fresh site both certify. -/
theorem null_checked_relational_classes_certify :
    classMode [.unwritten] = some .unwritten ∧
    classMode [.freshSite false .live .heap] = some (.out .outNonNull) :=
  ⟨rfl, rfl⟩

end QCore.OutParameterNullableSite
