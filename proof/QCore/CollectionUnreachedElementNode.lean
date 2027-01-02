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
# Card W43-COLLECTION-UNREACHED-ELEMENT-NODE

Formal Lean 4 parity model for the certificate firewall containment invariant
on element instructions (`ElementStore`, `ElementRelease`,
`BranchOnElementNull`) carrying a `LegacyInstruction::Unknown` fallback.

In `crates/qcore-c-gateway/src/legacy_transfer.rs`
(`report_unreached_element_nodes`) and `crates/qcore-c-gateway/src/legacy_c.rs`
(`check_legacy_safety_certificate` / `has_graph_unreachable_element_fallback`):

1. An element node wraps the classifier's `LegacyInstruction::Unknown` refusal
   as `fallback`. When no abstract state reaches the node
   (`incoming[node_id].is_none()`), `transfer` never runs, so the settled-state
   pass emits the fallback's `Unsupported` refusal fail-closed.
2. Any reachable, resolved element node (`incoming[node_id].is_some()` and
   `resolved = true`) is untouched by the unreached-node refusal and stays
   `Safe`.
3. Any reachable, unresolved element node applies `fallback` in `transfer`,
   yielding `Unknown`.
4. The structural firewall (`check_legacy_safety_certificate`) rejects both raw
   `Unknown` instructions and graph-unreachable element nodes carrying an
   `Unknown` fallback, while accepting every reachable resolved collection body.
5. Joining the unreached-element refusal is strictly fail-closed: it never
   flips `Unknown` or `Unsafe` to `Safe`.
-/

namespace QCore.CollectionUnreachedElementNode

/-- The three element-node lowering forms from W43-INDEXED-RESOURCE-COLLECTIONS. -/
inductive ElementKind where
  | store
  | release
  | nullTest
  deriving DecidableEq, Repr

/-- Abstract classification of a CFG node for the certificate firewall. -/
inductive NodeKind where
  | modelled
  | unknown
  | element (kind : ElementKind) (fallbackIsUnknown : Bool)
  deriving DecidableEq, Repr

/-- Four-value verdict lattice `Safe < Pending < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice join of two verdicts (`Safe < Pending < Unknown < Unsafe`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

/-- Per-node reachability and resolution summary after the worklist settles. -/
structure NodeState where
  cfgReachable : Bool
  settledIncoming : Bool
  resolved : Bool
  node : NodeKind
  deriving DecidableEq, Repr

/-- Whether a node is an element instruction carrying an `Unknown` fallback. -/
def isElementWithUnknownFallback : NodeKind → Bool
  | .element _ true => true
  | _ => false

/-- Verdict contributed by `transfer` alone (runs only when `settledIncoming`). -/
def transferVerdict (n : NodeState) : Verdict :=
  if !n.settledIncoming then
    .safe
  else
    match n.node with
    | .modelled => .safe
    | .unknown => .unknown
    | .element _ true => if n.resolved then .safe else .unknown
    | .element _ false => .safe

/-- Verdict contributed by `report_unreached_element_nodes` from settled states. -/
def unreachedElementRefusal (n : NodeState) : Verdict :=
  if !n.settledIncoming && isElementWithUnknownFallback n.node then
    .unknown
  else
    .safe

/-- Combined per-node verdict after `transfer` and `report_unreached_element_nodes`. -/
def combinedNodeVerdict (n : NodeState) : Verdict :=
  Verdict.join (transferVerdict n) (unreachedElementRefusal n)

/-- Fold of per-node combined verdicts over a function's CFG nodes. -/
def foldVerdict : List NodeState → Verdict
  | [] => .safe
  | n :: ns => Verdict.join (combinedNodeVerdict n) (foldVerdict ns)

/-- Fold of `unreachedElementRefusal` alone over a function's CFG nodes. -/
def foldUnreachedRefusal : List NodeState → Verdict
  | [] => .safe
  | n :: ns => Verdict.join (unreachedElementRefusal n) (foldUnreachedRefusal ns)

/-- Structural firewall predicate in `check_legacy_safety_certificate`:
    rejects any raw `Unknown` node and any graph-unreachable element node
    carrying an `Unknown` fallback. -/
def structuralNodeOk (n : NodeState) : Bool :=
  match n.node with
  | .unknown => false
  | .element _ true => n.cfgReachable
  | _ => true

/-- Structural firewall check over all CFG nodes. -/
def structuralFirewallAccepts (nodes : List NodeState) : Bool :=
  nodes.all structuralNodeOk

/-- Full certificate firewall decision: summary must be `Safe` and the
    structural firewall must accept the CFG. -/
def firewallAccepts (summaryVerdict : Verdict) (nodes : List NodeState) : Bool :=
  (summaryVerdict == .safe) && structuralFirewallAccepts nodes

-- Helper lemmas on Verdict.join

theorem join_safe_left (v : Verdict) : Verdict.join .safe v = v := by
  cases v <;> rfl

theorem join_safe_right (v : Verdict) : Verdict.join v .safe = v := by
  cases v <;> rfl

theorem join_eq_safe_iff (a b : Verdict) :
    Verdict.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [Verdict.join]

theorem join_unknown_not_safe_left (v : Verdict) :
    Verdict.join .unknown v ≠ .safe := by
  cases v <;> simp [Verdict.join]

theorem join_unknown_not_safe_right (v : Verdict) :
    Verdict.join v .unknown ≠ .safe := by
  cases v <;> simp [Verdict.join]

-- Core containment theorems

/-- 1. Any unreached element node carrying an `Unknown` fallback is refused
    (`Unknown`, never `Safe`). -/
theorem unreached_element_node_is_refused
    (k : ElementKind) (cfgReachable resolved : Bool) :
    combinedNodeVerdict
      { cfgReachable := cfgReachable
        settledIncoming := false
        resolved := resolved
        node := .element k true } = .unknown := by
  rfl

/-- 2. If a function CFG contains any unreached element node carrying an
    `Unknown` fallback, the folded verdict is never `Safe` and the certificate
    firewall rejects it. -/
theorem unreached_element_node_cannot_certify_safe
    (nodes : List NodeState) (n : NodeState) (k : ElementKind)
    (hMem : n ∈ nodes)
    (hUnreached : n.settledIncoming = false)
    (hElem : n.node = .element k true) :
    foldVerdict nodes ≠ .safe ∧
    firewallAccepts (foldVerdict nodes) nodes = false := by
  have hFoldNotSafe : foldVerdict nodes ≠ .safe := by
    induction nodes with
    | nil => cases hMem
    | cons x xs ih =>
      simp only [List.mem_cons] at hMem
      simp only [foldVerdict]
      intro hSafe
      rw [join_eq_safe_iff] at hSafe
      rcases hMem with rfl | hTail
      · have hNode : combinedNodeVerdict n = .unknown := by
          simp [combinedNodeVerdict, transferVerdict, unreachedElementRefusal,
            isElementWithUnknownFallback, hUnreached, hElem, Verdict.join]
        rw [hNode] at hSafe
        cases hSafe.1
      · exact ih hTail hSafe.2
  refine ⟨hFoldNotSafe, ?_⟩
  simp only [firewallAccepts, Bool.and_eq_false_iff, beq_eq_false_iff_ne]
  exact Or.inl hFoldNotSafe

/-- 3. A reachable, resolved element node is untouched by the unreached-node
    refusal and stays `Safe`. -/
theorem reachable_resolved_element_node_stays_safe
    (k : ElementKind) (cfgReachable : Bool) (fb : Bool) :
    unreachedElementRefusal
      { cfgReachable := cfgReachable
        settledIncoming := true
        resolved := true
        node := .element k fb } = .safe ∧
    combinedNodeVerdict
      { cfgReachable := cfgReachable
        settledIncoming := true
        resolved := true
        node := .element k fb } = .safe := by
  cases fb <;> exact ⟨rfl, rfl⟩

/-- 4. A reachable, unresolved element node carrying an `Unknown` fallback
    applies its fallback in `transfer` and yields `Unknown`. -/
theorem reachable_unresolved_element_node_applies_fallback
    (k : ElementKind) (cfgReachable : Bool) :
    combinedNodeVerdict
      { cfgReachable := cfgReachable
        settledIncoming := true
        resolved := false
        node := .element k true } = .unknown := by
  rfl

/-- 5. Every collection body whose nodes are modelled or reachable, resolved
    element nodes folds to `Safe` and passes the certificate firewall. -/
theorem reachable_resolved_collection_body_passes_firewall
    (nodes : List NodeState)
    (hAll : ∀ n ∈ nodes,
      n.node = .modelled ∨
      ∃ k fb, n.node = .element k fb ∧ n.cfgReachable = true ∧
              n.settledIncoming = true ∧ n.resolved = true) :
    foldVerdict nodes = .safe ∧
    firewallAccepts (foldVerdict nodes) nodes = true := by
  have hFoldSafe : foldVerdict nodes = .safe := by
    induction nodes with
    | nil => rfl
    | cons x xs ih =>
      simp only [foldVerdict]
      have hx : combinedNodeVerdict x = .safe := by
        rcases hAll x (List.mem_cons_self) with hMod | ⟨k, fb, hNode, _, hIn, hRes⟩
        · cases hS : x.settledIncoming <;>
            simp [combinedNodeVerdict, transferVerdict, unreachedElementRefusal,
              isElementWithUnknownFallback, hMod, hS, Verdict.join]
        · cases fb <;>
            simp [combinedNodeVerdict, transferVerdict, unreachedElementRefusal,
              isElementWithUnknownFallback, hNode, hIn, hRes, Verdict.join]
      have hxs : foldVerdict xs = .safe :=
        ih (fun n hn => hAll n (List.mem_cons_of_mem x hn))
      rw [hx, hxs]
      rfl
  have hStructOk : structuralFirewallAccepts nodes = true := by
    simp only [structuralFirewallAccepts, List.all_eq_true]
    intro n hn
    rcases hAll n hn with hMod | ⟨k, fb, hNode, hCfg, _, _⟩
    · simp [structuralNodeOk, hMod]
    · cases fb <;> simp [structuralNodeOk, hNode, hCfg]
  refine ⟨hFoldSafe, ?_⟩
  simp [firewallAccepts, hFoldSafe, hStructOk]

/-- 6. Fail-closed monotonicity: joining `foldUnreachedRefusal` onto any prior
    verdict never flips a non-`Safe` verdict (`Pending`, `Unknown`, `Unsafe`)
    to `Safe`, and preserves `Unsafe`. -/
theorem fail_closed_monotonicity_never_flips_non_safe_to_safe
    (prior : Verdict) (nodes : List NodeState)
    (hNonSafe : prior ≠ .safe) :
    Verdict.join prior (foldUnreachedRefusal nodes) ≠ .safe := by
  intro hSafe
  rw [join_eq_safe_iff] at hSafe
  exact hNonSafe hSafe.1

/-- 7. `Unsafe` is preserved under joining `foldUnreachedRefusal`. -/
theorem fail_closed_preserves_unsafe
    (nodes : List NodeState) :
    Verdict.join .unsafe_ (foldUnreachedRefusal nodes) = .unsafe_ := by
  rfl

/-- 8. Direct structural firewall containment: any graph-unreachable element
    node carrying an `Unknown` fallback is rejected by `structuralFirewallAccepts`
    even without reanalysis. -/
theorem graph_unreachable_element_rejected_by_structural_firewall
    (nodes : List NodeState) (n : NodeState) (k : ElementKind)
    (hMem : n ∈ nodes)
    (hUnreach : n.cfgReachable = false)
    (hElem : n.node = .element k true) :
    structuralFirewallAccepts nodes = false := by
  simp only [structuralFirewallAccepts, List.all_eq_false]
  exact ⟨n, hMem, by simp [structuralNodeOk, hElem, hUnreach]⟩

/-- 9. Soundness of the structural firewall with respect to settled reachability:
    if every settled-reachable node is graph-reachable, no raw `Unknown` node
    exists, and every element node carrying an `Unknown` fallback has a settled
    incoming state, then the structural firewall accepts. -/
theorem settled_reachable_satisfies_structural_firewall
    (nodes : List NodeState)
    (hReachSound : ∀ n ∈ nodes, n.settledIncoming = true → n.cfgReachable = true)
    (hNoRawUnknown : ∀ n ∈ nodes, n.node ≠ .unknown)
    (hAllElemSettled : ∀ n ∈ nodes, ∀ k, n.node = .element k true → n.settledIncoming = true) :
    structuralFirewallAccepts nodes = true := by
  simp only [structuralFirewallAccepts, List.all_eq_true]
  intro n hn
  cases hNode : n.node with
  | modelled => simp [structuralNodeOk, hNode]
  | unknown => exact False.elim (hNoRawUnknown n hn hNode)
  | element k fb =>
    cases fb with
    | false => simp [structuralNodeOk, hNode]
    | true =>
      have hSettled := hAllElemSettled n hn k hNode
      have hCfg := hReachSound n hn hSettled
      simp [structuralNodeOk, hNode, hCfg]

end QCore.CollectionUnreachedElementNode
