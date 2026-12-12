-- SPDX-License-Identifier: Apache-2.0
import QCore.VerdictSemigroup

/-!
Provider launch. Numbers abstract digests, symbols and complete plain resource
modes. The implementation is held by the operator. The C gateway's complete
certificate replay under an empty environment, ABI extraction, authentication
and the kernel observations are premises. A proposed mode supplies none of them.
-/
namespace QCore.UserContractBodyReplay
open QCore.VerdictSemigroup

structure Held where
  authorized : Bool
  isolated : Bool
  task : Nat
  source : Nat
  symbols : List Nat
  scopeReplayed : Bool
  abi : Nat → Bool
  declared : Nat → Option Nat
  inferred : Nat → Option Nat

structure Proposal where
  task : Nat
  source : Nat
  modes : List (Nat × Nat)

def validates (h : Held) (r : Nat × Nat) : Bool :=
  h.abi r.1 && decide (h.declared r.1 = some r.2) &&
  decide (h.inferred r.1 = some r.2)

def accepts (h : Held) (p : Proposal) : Bool :=
  h.authorized && h.isolated && h.scopeReplayed &&
  decide (h.task = p.task) && decide (h.source = p.source) &&
  !h.symbols.isEmpty && decide (p.modes.map Prod.fst = h.symbols) &&
  p.modes.all (validates h)

theorem exact_nonempty_inventory (h : Held) (p : Proposal) (ok : accepts h p = true) :
    h.symbols ≠ [] ∧ p.modes.map Prod.fst = h.symbols := by
  simp [accepts] at ok
  exact ⟨ok.1.1.2, ok.1.2⟩

theorem every_obligation_independently_checked (h : Held) (p : Proposal)
    (ok : accepts h p = true) (s : Nat) (hs : s ∈ h.symbols) :
    ∃ m, (s, m) ∈ p.modes ∧ h.abi s = true ∧
      h.declared s = some m ∧ h.inferred s = some m := by
  rw [← (exact_nonempty_inventory h p ok).2] at hs
  obtain ⟨⟨name, m⟩, hm, eq⟩ := List.mem_map.mp hs
  change name = s at eq
  subst name
  simp [accepts] at ok
  have row := ok.2 s m hm
  simp [validates] at row
  exact ⟨m, hm, row.1.1, row.1.2, row.2⟩

theorem scope_and_identity (h : Held) (p : Proposal) (ok : accepts h p = true) :
    h.authorized = true ∧ h.isolated = true ∧ h.scopeReplayed = true ∧
    h.task = p.task ∧ h.source = p.source := by
  simp [accepts] at ok
  exact ⟨ok.1.1.1.1.1.1.1, ok.1.1.1.1.1.1.2, ok.1.1.1.1.1.2,
    ok.1.1.1.1.2, ok.1.1.1.2⟩

theorem absent_summary_refuses (h : Held) (p : Proposal)
    (s : Nat) (hs : s ∈ h.symbols) (missing : h.inferred s = none) :
    accepts h p = false := by
  cases ok : accepts h p with
  | false => rfl
  | true =>
    obtain ⟨_, _, _, _, verified⟩ := every_obligation_independently_checked h p ok s hs
    simp [missing] at verified

def contribution (h : Held) (p : Proposal) : V :=
  if accepts h p then .safe else .unknown

theorem failure_cannot_certify_caller (h : Held) (p : Proposal)
    (no : accepts h p = false) (host : V) (rest : List V) :
    fold (host :: contribution h p :: rest) ≠ .safe := by
  apply a_non_safe_link_keeps_the_chain_non_safe (x := contribution h p)
  · simp
  · simp [contribution, no]

end QCore.UserContractBodyReplay
