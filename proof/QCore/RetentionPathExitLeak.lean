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

import QCore.RetentionPath

/-!
# A path-held identity is refused at the exit, not accused (card CB-4-VTABLE-EXIT-RELEASE)

Gateway rule 12t, amended in place by card CB-4-VTABLE-EXIT-RELEASE (USER
DIRECTION 2026-12-14, "We have some custody breakage paths so we need to fix
them"). The abstract rule beside `QCore.RetentionPath` (the retention table
with path holders), implemented by
`crates/qcore-c-gateway/src/retained_by.rs` (`exit_withholds_leak`,
`EXIT_LEAK_VECTORS`) and its route-G adapter `legacy_retained_by.rs`
(`exit_withheld_sites`), read at every exit of `legacy_transfer.rs`.

An inline setter `set(ctx, p) { ctx->m = p; }` is rule 70's retention
`retained_by(p, ctx.m)`. A caller that hands it a tracked identity records
`(site s, path ctx.m)`; the record outlives the frame, so the exit refuses
(`outlivesFrame`, `retention-undecided`). Whether the path's owner took
custody of `s` is exactly what that record leaves undecided, so accusing `s`
of a leak at the same exit is a verdict the model cannot validate. The exit
withholds the leak of exactly such an identity (`withholds`), and of no other:

* a withheld leak always stands beside the record's refusal
  (`a_withheld_leak_is_refused`), so the exit is never `Safe`
  (`withholding_never_yields_safe`);
* withholding changes only `Unsafe` to `Unknown`, never anything else
  (`withholding_only_lowers_unsafe_to_unknown`);
* a live identity no path holder retains still leaks
  (`an_unheld_live_identity_still_leaks`), and so does one held by a frame or
  tracked holder, or held only as an interior
  (`a_frame_holder_keeps_the_leak`, `a_tracked_holder_keeps_the_leak`,
  `an_interior_record_keeps_the_leak`);
* `exitLeakVectors` are `EXIT_LEAK_VECTORS`.

## What this is not

It does not prove that the plugin's teardown (`cb_exit` through the vtable)
releases the context: the row is `Unknown`, not `Safe`. Reading the setter as
rule 38k's hand-off (a `Safe` row under the stated premise `mes_caller_slot`)
is the follow-up CUSTODY-BREAKAGE-SETTER-HANDOFF.
-/

namespace QCore.RetentionPathExitLeak

open QCore.RetentionPath

/-- Whether a holder is a path holder. -/
def isPath : HeldBy → Bool
  | .path _ _ => true
  | _ => false

/-- Whether one record withholds the leak of identity `s`
(`retained_by::exit_withholds_leak`, no forwarded proof in this model). -/
def withholdsRec (s : Nat) (r : Rec) : Bool :=
  r.object == .site s && isPath r.holder

/-- Whether the exit withholds the leak of `s` (`exit_withheld_sites`). -/
def withholds (rs : Records) (s : Nat) : Bool := rs.any (withholdsRec s)

/-- What one exit reports for one identity: its leak and the records'
refusal. -/
structure ExitReport where
  leak : Bool
  refused : Bool
  deriving DecidableEq, Repr

/-- The amended exit (`live`: the identity is live there). -/
def report (rs : Records) (s : Nat) (live : Bool) : ExitReport :=
  { leak := live && !withholds rs s, refused := rs.any outlivesFrame }

/-- The exit before the amendment. -/
def reportBefore (rs : Records) (live : Bool) : ExitReport :=
  { leak := live, refused := rs.any outlivesFrame }

inductive Verdict where
  | safe | unknown | unsafe_
  deriving DecidableEq, Repr

/-- The join of the exit's leaves (`Safe < Unknown < Unsafe`). -/
def verdict (e : ExitReport) : Verdict :=
  if e.leak then .unsafe_ else if e.refused then .unknown else .safe

theorem withholdsRec_outlives (s : Nat) (r : Rec) (h : withholdsRec s r = true) :
    outlivesFrame r = true := by
  unfold withholdsRec at h
  simp only [Bool.and_eq_true] at h
  obtain ⟨_, hp⟩ := h
  unfold outlivesFrame
  cases hr : r.holder with
  | frame n => rw [hr] at hp; simp [isPath] at hp
  | site n => rfl
  | path a b => rfl

/-- **A withheld leak always stands beside the record's refusal.** -/
theorem a_withheld_leak_is_refused (rs : Records) (s : Nat) (live : Bool)
    (h : withholds rs s = true) : (report rs s live).refused = true := by
  unfold withholds at h
  obtain ⟨r, hr, hw⟩ := List.any_eq_true.mp h
  simp only [report]
  exact List.any_eq_true.mpr ⟨r, hr, withholdsRec_outlives s r hw⟩

/-- **A live identity at an exit is never `Safe`, withheld or not.** -/
theorem withholding_never_yields_safe (rs : Records) (s : Nat) :
    verdict (report rs s true) ≠ .safe := by
  cases hw : withholds rs s with
  | false => simp [verdict, report, hw]
  | true =>
      have hr := a_withheld_leak_is_refused rs s true hw
      simp only [report] at hr
      simp [verdict, report, hw, hr]

/-- **Withholding changes only `Unsafe` to `Unknown`.** -/
theorem withholding_only_lowers_unsafe_to_unknown (rs : Records) (s : Nat) (live : Bool) :
    verdict (report rs s live) = verdict (reportBefore rs live) ∨
      (verdict (reportBefore rs live) = .unsafe_ ∧ verdict (report rs s live) = .unknown) := by
  cases hl : live with
  | false => left; simp [verdict, report, reportBefore]
  | true =>
      cases hw : withholds rs s with
      | false => left; simp [verdict, report, reportBefore, hw]
      | true =>
          right
          have hr := a_withheld_leak_is_refused rs s true hw
          simp only [report] at hr
          simp [verdict, report, reportBefore, hw, hr]

/-- **A live identity no path holder retains still leaks.** -/
theorem an_unheld_live_identity_still_leaks (rs : Records) (s : Nat)
    (h : withholds rs s = false) : (report rs s true).leak = true := by
  simp [report, h]

theorem a_frame_holder_keeps_the_leak (s l : Nat) :
    (report [⟨.site s, .frame l, false⟩] s true).leak = true := by
  simp [report, withholds, withholdsRec, isPath]

theorem a_tracked_holder_keeps_the_leak (s h : Nat) :
    (report [⟨.site s, .site h, false⟩] s true).leak = true := by
  simp [report, withholds, withholdsRec, isPath]

theorem an_interior_record_keeps_the_leak (s f r g : Nat) :
    (report [⟨.siteInterior s f, .path r g, false⟩] s true).leak = true := by
  simp [report, withholds, withholdsRec]

/-- The inline-setter shape: `settings` recorded at `ctx.plugin_context` is
refused at the exit, not accused (`Unknown`). -/
theorem the_setter_shape_is_unknown (s r f : Nat) :
    verdict (report [⟨.site s, .path r f, false⟩] s true) = .unknown := by
  simp [verdict, report, withholds, withholdsRec, isPath, outlivesFrame]

/-! ## Shared vectors -/

inductive OClass where
  | site | interior | name
  deriving DecidableEq, Repr

inductive BClass where
  | path | site | frame
  deriving DecidableEq, Repr

def OClass.sample : OClass → HeldObject
  | .site => .site 1
  | .interior => .siteInterior 1 0
  | .name => .name 0

def BClass.sample : BClass → HeldBy
  | .path => .path 0 0
  | .site => .site 2
  | .frame => .frame 3

/-- `EXIT_LEAK_VECTORS` of `retained_by.rs`. -/
def exitLeakVectors : List (OClass × BClass × Bool) := [
  (.site, .path, true),
  (.site, .site, false),
  (.site, .frame, false),
  (.interior, .path, false),
  (.name, .path, false)
]

theorem exit_leak_vectors_hold :
    exitLeakVectors.all
      (fun (o, b, w) => withholds [⟨o.sample, b.sample, false⟩] 1 == w) = true := by
  decide

end QCore.RetentionPathExitLeak
