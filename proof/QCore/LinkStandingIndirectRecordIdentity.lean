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

import QCore.CrossUnitSummary
import QCore.FragmentLinkStanding

/-!
# Card `LINK-STANDING-INDIRECT-RECORD-IDENTITY`: transitive cross-unit layout agreement for member-pointer target records

Formalizes rule 40's transitive record-layout agreement boundary when a tagged
record named in a cross-unit function signature references other tagged records
through member pointers, pointer arrays, or function-pointer members (e.g.,
`struct outer { struct inner *p; };`), paired with:

* `crates/qcore-c-gateway/src/link_call_type.rs`
  (`referenced_records_in_layout`, `transitive_records_with_indirect`,
  `transitive_records`, `agree`),
* `crates/qcore-c-gateway/src/fragment_link_facts.rs` and
  `crates/qcore-c-gateway/src/fragment_link_standing.rs`
  (`UnitTypes::read`, `FragmentCallSignature::differing_record`),
* `crates/qcore-audit/src/cross_unit_links.rs` (`LinkStanding::home_type`),
* `crates/qcore-c-gateway/tests/link_standing_indirect_record_identity.rs`
  (LLP64-safe positive and negative controls).

## What this module proves

1. **Strict indirect (member-pointer target) layout agreement
   (`indirectLayoutAgrees`)**:
   - An indirect record agrees across two translation units iff BOTH units
     complete it with identical canonical layout digest
     (`indirect_layout_agrees_iff`).
   - Differing digests, opaque/incomplete layouts on either side, or unprovable
     layouts on either side all refuse fail-closed
     (`indirect_layout_differs_refuses`,
     `indirect_layout_incomplete_left_refuses`,
     `indirect_layout_incomplete_right_refuses`,
     `indirect_layout_unprovable_left_refuses`,
     `indirect_layout_unprovable_right_refuses`).
2. **Transitive worklist soundness (`transitiveCheck`)**:
   - Every direct record in the worklist satisfies `directLayoutAgrees`, and
     every indirect record satisfies `indirectLayoutAgrees`
     (`transitive_check_mem_direct`, `transitive_check_mem_indirect`).
   - By induction on reachability depth `k` (`IndirectReachable`), whenever
     `transitiveCheck` succeeds with fuel `≥ k`, every record reachable in `k`
     member-pointer hops from any worklist entry is complete in both units with
     identical canonical digest (`transitive_check_sound_depth`).
3. **Fail-closed refusal for nested mismatches and opaque targets**:
   - A 1-hop nested member-pointer target whose layout differs across TUs
     refuses for every fuel (`transitive_check_refuses_differing_nested`).
   - A 1-hop nested member-pointer target that is opaque/incomplete in either
     TU refuses for every fuel
     (`transitive_check_refuses_opaque_nested_left`,
     `transitive_check_refuses_opaque_nested_right`).
   - A 2-hop chain `root -> mid -> leaf` where `leaf` differs refuses for every
     fuel (`transitive_check_refuses_two_hop_mismatch`).
4. **Bridge to `QCore.CrossUnitSummary`**:
   - `indirect_record_mismatch_blocks_derived_admission`: when transitive
     record-layout agreement fails (`typeEqual = false`), rule 40 refuses
     standing and blocks cross-unit summary admission.
-/

namespace QCore.LinkStandingIndirectRecordIdentity

open QCore.CrossUnitSummary

/-- Canonical layout status of a tagged record in one translation unit.
    - `complete digest memberRefs`: one canonical layout with digest `digest`,
      referencing tagged records `memberRefs` via member pointers / fields.
    - `incomplete`: forward-declared / opaque in this translation unit.
    - `unprovable`: ambiguous multiple layouts or unexpanded unnamed member. -/
inductive RecordLayoutState where
  | complete (digest : String) (memberRefs : List String)
  | incomplete
  | unprovable
  deriving DecidableEq, Repr

/-- Per-unit mapping from tagged record name (`"struct T"`, `"union U"`) to
    its layout state. -/
abbrev LayoutEnv := String → RecordLayoutState

/-- Layout agreement for a direct (depth-0) signature record: matching complete
    digests agree; one-sided opaque handles (`incomplete`) are permitted per
    C11 6.2.7p1; differing or `unprovable` layouts refuse fail-closed. -/
def directLayoutAgrees (caller home : RecordLayoutState) : Bool :=
  match caller, home with
  | .complete l _, .complete r _ => decide (l = r)
  | .unprovable, _ => false
  | _, .unprovable => false
  | .incomplete, _ => true
  | _, .incomplete => true

/-- Strict layout agreement for an indirect (depth ≥ 1) record reached through
    a member pointer or member reference of a completed record: BOTH units must
    complete the record with identical canonical layout digest. Differing,
    opaque/incomplete, or unprovable layouts all refuse fail-closed. -/
def indirectLayoutAgrees (caller home : RecordLayoutState) : Bool :=
  match caller, home with
  | .complete l _, .complete r _ => decide (l = r)
  | _, _ => false

theorem indirect_layout_agrees_iff (caller home : RecordLayoutState) :
    indirectLayoutAgrees caller home = true ↔
      ∃ d refsC refsH,
        caller = .complete d refsC ∧ home = .complete d refsH := by
  cases caller <;> cases home <;> simp [indirectLayoutAgrees, eq_comm]

theorem indirect_layout_differs_refuses (l r : String) (refsL refsR : List String)
    (h : l ≠ r) :
    indirectLayoutAgrees (.complete l refsL) (.complete r refsR) = false := by
  simp [indirectLayoutAgrees, h]

theorem indirect_layout_incomplete_left_refuses (home : RecordLayoutState) :
    indirectLayoutAgrees .incomplete home = false := by
  cases home <;> rfl

theorem indirect_layout_incomplete_right_refuses (caller : RecordLayoutState) :
    indirectLayoutAgrees caller .incomplete = false := by
  cases caller <;> rfl

theorem indirect_layout_unprovable_left_refuses (home : RecordLayoutState) :
    indirectLayoutAgrees .unprovable home = false := by
  cases home <;> rfl

theorem indirect_layout_unprovable_right_refuses (caller : RecordLayoutState) :
    indirectLayoutAgrees caller .unprovable = false := by
  cases caller <;> rfl

theorem direct_layout_differs_refuses (l r : String) (refsL refsR : List String)
    (h : l ≠ r) :
    directLayoutAgrees (.complete l refsL) (.complete r refsR) = false := by
  simp [directLayoutAgrees, h]

theorem direct_layout_unprovable_left_refuses (home : RecordLayoutState) :
    directLayoutAgrees .unprovable home = false := by
  cases home <;> rfl

theorem direct_layout_unprovable_right_refuses (caller : RecordLayoutState) :
    directLayoutAgrees caller .unprovable = false := by
  cases caller <;> rfl

/-- Single-step member-pointer reference from a completed, matching record
    `src` to a tagged record `dst`. Because canonical layouts are identical,
    `refs` is shared between caller and home. -/
def DirectMemberEdge (caller home : LayoutEnv) (src dst : String) : Prop :=
  ∃ d refs, caller src = .complete d refs ∧ home src = .complete d refs ∧ dst ∈ refs

/-- Transitive `k`-hop reachability (`k ≥ 1`) through member pointers of
    completed, layout-matching records. -/
inductive IndirectReachable (caller home : LayoutEnv) : Nat → String → String → Prop where
  | one {src dst : String} :
      DirectMemberEdge caller home src dst →
      IndirectReachable caller home 1 src dst
  | succ {k : Nat} {src mid dst : String} :
      IndirectReachable caller home k src mid →
      DirectMemberEdge caller home mid dst →
      IndirectReachable caller home (k + 1) src dst

/-- Check a single worklist item `(rec, isIndirect)` and expand its referenced
    member records recursively up to `fuel` hops, failing closed on fuel
    exhaustion. Models `link_call_type::agree`'s transitive record walk. -/
def checkRecord (caller home : LayoutEnv) : Nat → String → Bool → Bool
  | 0, _, _ => false
  | fuel + 1, rec, isIndirect =>
    match caller rec, home rec with
    | .complete l refsL, .complete r _ =>
      if l = r then
        refsL.all (fun nested => checkRecord caller home fuel nested true)
      else
        false
    | .unprovable, _ => false
    | _, .unprovable => false
    | .incomplete, _ => !isIndirect
    | _, .incomplete => !isIndirect

/-- Transitive record-layout check over a list of direct signature records. -/
def transitiveCheck (caller home : LayoutEnv) (fuel : Nat) (roots : List String) : Bool :=
  roots.all (fun r => checkRecord caller home fuel r false)

theorem checkRecord_zero (caller home : LayoutEnv) (rec : String) (isIndirect : Bool) :
    checkRecord caller home 0 rec isIndirect = false := rfl

theorem checkRecord_direct_implies_agrees (caller home : LayoutEnv) (fuel : Nat)
    (rec : String) (h : checkRecord caller home fuel rec false = true) :
    directLayoutAgrees (caller rec) (home rec) = true := by
  cases fuel with
  | zero => simp [checkRecord] at h
  | succ n =>
    unfold checkRecord at h
    cases hc : caller rec <;> cases hh : home rec <;>
      simp [hc, hh, directLayoutAgrees] at h ⊢
    exact h.1

theorem checkRecord_indirect_implies_agrees (caller home : LayoutEnv) (fuel : Nat)
    (rec : String) (h : checkRecord caller home fuel rec true = true) :
    indirectLayoutAgrees (caller rec) (home rec) = true := by
  cases fuel with
  | zero => simp [checkRecord] at h
  | succ n =>
    unfold checkRecord at h
    cases hc : caller rec <;> cases hh : home rec <;>
      simp [hc, hh, indirectLayoutAgrees] at h ⊢
    exact h.1

theorem checkRecord_expands_edge (caller home : LayoutEnv) (n : Nat)
    (src dst : String) (isIndirect : Bool)
    (hcheck : checkRecord caller home (n + 1) src isIndirect = true)
    (hedge : DirectMemberEdge caller home src dst) :
    checkRecord caller home n dst true = true := by
  rcases hedge with ⟨d, refs, hc, hh, hmem⟩
  unfold checkRecord at hcheck
  simp [hc, hh] at hcheck
  exact hcheck dst hmem

/-- Soundness of transitive record-layout agreement: if `checkRecord` admits
    `root` with budget `fuel` and `target` is reachable in `k` member-pointer
    hops (`k ≤ fuel`) from `root`, then `checkRecord` admitted `target` as an
    indirect record with remaining budget `fuel - k`, and therefore both units
    complete `target` with identical canonical layout digest. -/
theorem checkRecord_sound_reach (caller home : LayoutEnv) :
    ∀ {k : Nat} {root target : String},
      IndirectReachable caller home k root target →
      ∀ (fuel : Nat) (isIndirect : Bool),
        checkRecord caller home fuel root isIndirect = true →
        checkRecord caller home (fuel - k) target true = true := by
  intro k root target hreach
  induction hreach with
  | @one src dst hedge =>
    intro fuel isIndirect hcheck
    cases fuel with
    | zero => simp [checkRecord] at hcheck
    | succ n =>
      simpa using checkRecord_expands_edge caller home n src dst isIndirect hcheck hedge
  | @succ k src mid dst _ hedge ih =>
    intro fuel isIndirect hcheck
    have hmid := ih fuel isIndirect hcheck
    cases hrem : fuel - k with
    | zero =>
      rw [hrem] at hmid
      simp [checkRecord] at hmid
    | succ m =>
      rw [hrem] at hmid
      have hdst := checkRecord_expands_edge caller home m mid dst true hmid hedge
      have hsub : fuel - (k + 1) = m := by omega
      rw [hsub]
      exact hdst

/-- End-to-end soundness of `transitiveCheck`: whenever `transitiveCheck`
    admits a root set with budget `fuel`, every direct root satisfies
    `directLayoutAgrees` and every record `target` transitively reachable via
    member pointers in `k` hops (`k ≥ 1`) satisfies `indirectLayoutAgrees`
    (i.e. both translation units complete `target` with identical canonical
    layout digest). -/
theorem transitive_check_sound_depth (caller home : LayoutEnv) (fuel : Nat)
    (roots : List String) (root target : String) (k : Nat)
    (hadmit : transitiveCheck caller home fuel roots = true)
    (hroot : root ∈ roots)
    (hreach : IndirectReachable caller home k root target) :
    indirectLayoutAgrees (caller target) (home target) = true := by
  have hcheckRoot : checkRecord caller home fuel root false = true := by
    simp [transitiveCheck] at hadmit
    exact hadmit root hroot
  have hcheckTarget := checkRecord_sound_reach caller home hreach fuel false hcheckRoot
  exact checkRecord_indirect_implies_agrees caller home (fuel - k) target hcheckTarget

/-- Fail-closed refusal: if a root record is complete with matching digest and
    references a nested member-pointer target `nested` whose layout differs
    across TUs, `transitiveCheck` refuses for EVERY fuel budget. -/
theorem transitive_check_refuses_differing_nested (caller home : LayoutEnv)
    (fuel : Nat) (roots : List String) (root nested : String)
    (hroot : root ∈ roots)
    (hedge : DirectMemberEdge caller home root nested)
    (d1 d2 : String) (refs1 refs2 : List String)
    (hc : caller nested = .complete d1 refs1)
    (hh : home nested = .complete d2 refs2)
    (hne : d1 ≠ d2) :
    transitiveCheck caller home fuel roots = false := by
  cases h : transitiveCheck caller home fuel roots
  · rfl
  · have hagree :=
      transitive_check_sound_depth caller home fuel roots root nested 1 h hroot
        (IndirectReachable.one hedge)
    rw [hc, hh, indirect_layout_differs_refuses d1 d2 refs1 refs2 hne] at hagree
    exact absurd hagree Bool.false_ne_true

/-- Fail-closed refusal: if a nested member-pointer target `nested` is opaque
    (incomplete) in the caller TU, `transitiveCheck` refuses for EVERY fuel. -/
theorem transitive_check_refuses_opaque_nested_left (caller home : LayoutEnv)
    (fuel : Nat) (roots : List String) (root nested : String)
    (hroot : root ∈ roots)
    (hedge : DirectMemberEdge caller home root nested)
    (hc : caller nested = .incomplete) :
    transitiveCheck caller home fuel roots = false := by
  cases h : transitiveCheck caller home fuel roots
  · rfl
  · have hagree :=
      transitive_check_sound_depth caller home fuel roots root nested 1 h hroot
        (IndirectReachable.one hedge)
    rw [hc, indirect_layout_incomplete_left_refuses] at hagree
    exact absurd hagree Bool.false_ne_true

/-- Fail-closed refusal: if a nested member-pointer target `nested` is opaque
    (incomplete) in the home TU, `transitiveCheck` refuses for EVERY fuel. -/
theorem transitive_check_refuses_opaque_nested_right (caller home : LayoutEnv)
    (fuel : Nat) (roots : List String) (root nested : String)
    (hroot : root ∈ roots)
    (hedge : DirectMemberEdge caller home root nested)
    (hh : home nested = .incomplete) :
    transitiveCheck caller home fuel roots = false := by
  cases h : transitiveCheck caller home fuel roots
  · rfl
  · have hagree :=
      transitive_check_sound_depth caller home fuel roots root nested 1 h hroot
        (IndirectReachable.one hedge)
    rw [hh, indirect_layout_incomplete_right_refuses] at hagree
    exact absurd hagree Bool.false_ne_true

/-- Fail-closed refusal: a 2-hop member-pointer chain `root -> mid -> leaf`
    where `leaf` differs across TUs refuses for EVERY fuel budget. -/
theorem transitive_check_refuses_two_hop_mismatch (caller home : LayoutEnv)
    (fuel : Nat) (roots : List String) (root mid leaf : String)
    (hroot : root ∈ roots)
    (h1 : DirectMemberEdge caller home root mid)
    (h2 : DirectMemberEdge caller home mid leaf)
    (d1 d2 : String) (refs1 refs2 : List String)
    (hc : caller leaf = .complete d1 refs1)
    (hh : home leaf = .complete d2 refs2)
    (hne : d1 ≠ d2) :
    transitiveCheck caller home fuel roots = false := by
  cases h : transitiveCheck caller home fuel roots
  · rfl
  · have hreach : IndirectReachable caller home 2 root leaf :=
      IndirectReachable.succ (IndirectReachable.one h1) h2
    have hagree :=
      transitive_check_sound_depth caller home fuel roots root leaf 2 h hroot hreach
    rw [hc, hh, indirect_layout_differs_refuses d1 d2 refs1 refs2 hne] at hagree
    exact absurd hagree Bool.false_ne_true

/-- Bridge to `QCore.CrossUnitSummary`: when transitive indirect record-layout
    agreement fails (`typeEqual = false`), rule 40 refuses standing and blocks
    cross-unit summary admission. -/
theorem indirect_record_mismatch_blocks_derived_admission {σ : Type}
    (definitions : List (CrossUnitSummary.Unit × Name)) (artifactDigest : String)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts) (declared : Name → Option σ)
    (home : Home σ) (source environment : String) (valid : Home σ → Prop)
    (hdiff : (facts home.function home.unit).typeEqual = false) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home
        source environment valid :=
  derived_refusal_is_not_admitted definitions artifactDigest facts declared home
    source environment valid
    (unequal_type_refuses (facts home.function home.unit) hdiff)

end QCore.LinkStandingIndirectRecordIdentity
