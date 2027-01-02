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

import QCore.IndirectCalls

/-!
# Open indirect calls boundary
(card CG22-OPEN-INDIRECT-CALLS, gateway rules 11p, 10c, 12k)

Formalizes the fail-closed conformance boundary for indirect calls whose
candidate set the translation unit does **not** close, corresponding to:

* `crates/qcore-c-gateway/src/indirect_calls.rs` (`resolve`, `Open`, `join_over`)
* `crates/qcore-c-gateway/src/legacy_indirect_calls.rs` (`rewrite_unit`)
* `crates/qcore-c-gateway/src/legacy_parenthesised_callee.rs` (`opaque_callee`,
  `refuse_opaque_call`)
* `crates/qcore-c-gateway/src/legacy_callback_member_attribution.rs`
  (`statement_member_refusal`, `callback_condition_refusal`)

Every indirect call whose candidate set is open — a formal function-pointer
parameter (`cb(p)`), a struct-member function pointer (`ops->fn(p)`), a
parenthesised dereference of a formal (`(*cb)(p)`), an open or uncontracted
function-pointer table (`fns[i](p)`), or a local function pointer reassigned
from an external/unclosed source, address-taken, or uninitialized — is never
rewritten as a closed call and stays fail-closed `Unknown` (never `Safe`).
Direct calls to contracted callees (`r_borrow_code(p)`) and closed local
function pointers resolving solely to contracted callees certify `Safe`.
-/

namespace QCore.OpenIndirectCalls

open QCore.IndirectCalls (Verdict join joinOver an_open_set_is_unknown
  an_empty_set_is_unknown safe_needs_a_cover safe_means_every_candidate_safe
  join_over_ge_each foldl_ge_acc foldl_ge_each join_rank)

/-! ## Open-set reasons (`indirect_calls::Open`) -/

/-- Why a callee's candidate set is open (mirrors `indirect_calls::Open`). -/
inductive OpenReason where
  | formal
  | memberThroughPointer
  | callResult
  | explicitCast
  | nullConstant
  | addressTaken
  | noInitializer
  | mutableStatic
  | unreadTable
  | effectfulExpr
  | shadowed
  | depthLimit
  | unreadForm
  deriving DecidableEq, Repr

/-! ## Callee classification and resolution -/

/-- Conformance-boundary callee shapes for `CG22-OPEN-INDIRECT-CALLS`. -/
inductive CalleeKind where
  /-- Formal function-pointer parameter (`cb(p)`). -/
  | formalParam
  /-- Struct-member function pointer (`ops->fn(p)`). -/
  | memberThroughPtr
  /-- Parenthesised dereference of a formal (`(*cb)(p)`). -/
  | parenDerefFormal
  /-- Open array-indexed function pointer (`fns[i](p)`, pointer or mutable table). -/
  | openTable
  /-- Constant table containing at least one uncontracted entry. -/
  | constTableWithUncontracted
  /-- Local function pointer reassigned from an external/unclosed source. -/
  | reassignedLocalFromExternal
  /-- Local function pointer whose address is taken (`&f`). -/
  | addressTakenLocal
  /-- Uninitialized local function pointer (`void (*f)(void *);`). -/
  | uninitializedLocal
  /-- Positive control: closed local function pointer to a contracted callee. -/
  | closedLocalContracted
  /-- Positive control: direct call to a contracted callee (`r_borrow_code(p)`). -/
  | directContracted
  deriving DecidableEq, Repr

/-- Resolution outcome of `indirect_calls::resolve` for one call site. -/
inductive Resolution where
  | closed (candidates : List Verdict)
  | open_ (reason : OpenReason)
  deriving DecidableEq, Repr

/-- Abstract resolution of each conformance-boundary `CalleeKind`. -/
def resolveCallee : CalleeKind → Resolution
  | .formalParam => .open_ .formal
  | .memberThroughPtr => .open_ .memberThroughPointer
  | .parenDerefFormal => .open_ .formal
  | .openTable => .open_ .memberThroughPointer
  | .constTableWithUncontracted => .closed [.safe, .unknown]
  | .reassignedLocalFromExternal => .open_ .formal
  | .addressTakenLocal => .open_ .addressTaken
  | .uninitializedLocal => .open_ .noInitializer
  | .closedLocalContracted => .closed [.safe]
  | .directContracted => .closed [.safe]

/-- Whether `legacy_indirect_calls::rewrite_unit` may rewrite a resolution. -/
def rewriteAdmitted : Resolution → Bool
  | .closed (_ :: _) => true
  | .closed [] => false
  | .open_ _ => false

/-- Decision of an indirect call from its resolution via `QCore.IndirectCalls.joinOver`. -/
def decideIndirectCall : Resolution → Verdict
  | .closed cs => joinOver true cs
  | .open_ _ => joinOver false []

/-- End-to-end verdict for a `CalleeKind`. -/
def decideCall (k : CalleeKind) : Verdict :=
  decideIndirectCall (resolveCallee k)

/-- Whether a `CalleeKind` lies on the open/unclosed fail-closed side of the boundary. -/
def isOpenOrUnclosed : CalleeKind → Bool
  | .closedLocalContracted => false
  | .directContracted => false
  | _ => true

/-! ## Structural soundness theorems -/

theorem open_resolution_never_rewritten (r : OpenReason) :
    rewriteAdmitted (.open_ r) = false := rfl

theorem open_resolution_is_unknown (r : OpenReason) :
    decideIndirectCall (.open_ r) = .unknown := rfl

theorem open_resolution_never_safe (r : OpenReason) :
    decideIndirectCall (.open_ r) ≠ .safe := by
  simp [decideIndirectCall, joinOver]

theorem closed_empty_is_unknown :
    decideIndirectCall (.closed []) = .unknown := rfl

theorem closed_with_unknown_candidate_never_safe (cs : List Verdict)
    (h : Verdict.unknown ∈ cs) :
    decideIndirectCall (.closed cs) ≠ .safe := by
  intro hsafe
  have hall := safe_means_every_candidate_safe cs hsafe
  have hcontra := hall .unknown h
  cases hcontra

theorem closed_with_unsafe_candidate_is_unsafe (cs : List Verdict)
    (h : Verdict.unsafe_ ∈ cs) :
    decideIndirectCall (.closed cs) = .unsafe_ := by
  have hge := join_over_ge_each cs .unsafe_ h
  change Verdict.unsafe_.rank ≤ (decideIndirectCall (.closed cs)).rank at hge
  cases hd : decideIndirectCall (.closed cs) with
  | unsafe_ => rfl
  | safe => rw [hd] at hge; simp [Verdict.rank] at hge
  | pending => rw [hd] at hge; simp [Verdict.rank] at hge
  | unknown => rw [hd] at hge; simp [Verdict.rank] at hge

theorem safe_requires_closed_and_all_safe (res : Resolution)
    (h : decideIndirectCall res = .safe) :
    ∃ cs, res = .closed cs ∧ cs ≠ [] ∧ ∀ v ∈ cs, v = .safe := by
  cases res with
  | open_ r =>
    simp [decideIndirectCall, joinOver] at h
  | closed cs =>
    cases cs with
    | nil => simp [decideIndirectCall, joinOver] at h
    | cons c cs' =>
      refine ⟨c :: cs', rfl, by simp, ?_⟩
      exact safe_means_every_candidate_safe (c :: cs') h

/-! ## Per-form negative fail-closed theorems -/

theorem formal_param_call_refuses :
    rewriteAdmitted (resolveCallee .formalParam) = false ∧
      decideCall .formalParam = .unknown ∧
      decideCall .formalParam ≠ .safe := by
  decide

theorem member_through_ptr_call_refuses :
    rewriteAdmitted (resolveCallee .memberThroughPtr) = false ∧
      decideCall .memberThroughPtr = .unknown ∧
      decideCall .memberThroughPtr ≠ .safe := by
  decide

theorem paren_deref_formal_call_refuses :
    rewriteAdmitted (resolveCallee .parenDerefFormal) = false ∧
      decideCall .parenDerefFormal = .unknown ∧
      decideCall .parenDerefFormal ≠ .safe := by
  decide

theorem open_table_call_refuses :
    rewriteAdmitted (resolveCallee .openTable) = false ∧
      decideCall .openTable = .unknown ∧
      decideCall .openTable ≠ .safe := by
  decide

theorem const_table_uncontracted_entry_refuses :
    decideCall .constTableWithUncontracted = .unknown ∧
      decideCall .constTableWithUncontracted ≠ .safe := by
  decide

theorem reassigned_local_from_external_refuses :
    rewriteAdmitted (resolveCallee .reassignedLocalFromExternal) = false ∧
      decideCall .reassignedLocalFromExternal = .unknown ∧
      decideCall .reassignedLocalFromExternal ≠ .safe := by
  decide

theorem address_taken_local_refuses :
    rewriteAdmitted (resolveCallee .addressTakenLocal) = false ∧
      decideCall .addressTakenLocal = .unknown ∧
      decideCall .addressTakenLocal ≠ .safe := by
  decide

theorem uninitialized_local_refuses :
    rewriteAdmitted (resolveCallee .uninitializedLocal) = false ∧
      decideCall .uninitializedLocal = .unknown ∧
      decideCall .uninitializedLocal ≠ .safe := by
  decide

/-! ## Unified fail-closed theorem -/

theorem all_open_or_unclosed_forms_never_safe (k : CalleeKind)
    (h : isOpenOrUnclosed k = true) :
    decideCall k = .unknown ∧ decideCall k ≠ .safe := by
  cases k <;> simp_all [isOpenOrUnclosed, decideCall, decideIndirectCall,
    resolveCallee, joinOver, join, Verdict.rank]

/-! ## Positive control theorems -/

theorem direct_contracted_call_certifies_safe :
    decideCall .directContracted = .safe := by
  decide

theorem closed_local_contracted_call_certifies_safe :
    rewriteAdmitted (resolveCallee .closedLocalContracted) = true ∧
      decideCall .closedLocalContracted = .safe := by
  decide

/-! ## Callback-member attribution monotonicity (`legacy_callback_member_attribution.rs`) -/

/-- Rule 12k amended (`legacy_callback_member_attribution.rs`) only refines an
existing `Unknown` refusal's description; it never lowers `Unknown` to `Safe`. -/
def attributeMemberRefusal (v : Verdict) (memberRefused : Bool) : Verdict :=
  match v, memberRefused with
  | .unknown, true => .unknown
  | v, _ => v

theorem attribution_preserves_unknown (memberRefused : Bool) :
    attributeMemberRefusal .unknown memberRefused = .unknown ∧
      attributeMemberRefusal .unknown memberRefused ≠ .safe := by
  cases memberRefused <;> decide

/-! ## Function-level sticky fail-closed composition -/

theorem join_non_safe_left (a b : Verdict) (ha : a ≠ .safe) :
    join a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [join, Verdict.rank]

theorem join_non_safe_right (a b : Verdict) (hb : b ≠ .safe) :
    join a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [join, Verdict.rank]

/-- Function verdict across a sequence of call sites, folded with `join`. -/
def functionVerdict (calls : List CalleeKind) : Verdict :=
  calls.foldl (fun acc k => join acc (decideCall k)) .safe

theorem foldl_join_preserves_non_safe (acc : Verdict) (calls : List CalleeKind)
    (hacc : acc ≠ .safe) :
    calls.foldl (fun a k => join a (decideCall k)) acc ≠ .safe := by
  induction calls generalizing acc with
  | nil => exact hacc
  | cons k ks ih =>
    simp only [List.foldl]
    exact ih (join acc (decideCall k)) (join_non_safe_left acc (decideCall k) hacc)

theorem functionVerdict_refuses_on_any_open_call (calls : List CalleeKind)
    (k : CalleeKind) (hmem : k ∈ calls) (hopen : isOpenOrUnclosed k = true) :
    functionVerdict calls ≠ .safe := by
  unfold functionVerdict
  suffices ∀ acc, calls.foldl (fun a c => join a (decideCall c)) acc ≠ .safe from this .safe
  induction calls with
  | nil => simp at hmem
  | cons c cs ih =>
    intro acc
    simp only [List.foldl]
    rcases List.mem_cons.mp hmem with rfl | htail
    · have hns : decideCall k ≠ .safe := (all_open_or_unclosed_forms_never_safe k hopen).2
      exact foldl_join_preserves_non_safe (join acc (decideCall k)) cs
        (join_non_safe_right acc (decideCall k) hns)
    · exact ih htail (join acc (decideCall c))

end QCore.OpenIndirectCalls
