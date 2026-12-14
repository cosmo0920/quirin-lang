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

import QCore.PremiseFormula
import QCore.OpensslRemainingSetters

/-!
# The lookups a handshake reads through (card OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS)

Gateway rule 12n and contract specification C04.19.3 (the opaque slot),
C04.18.9 (premise statements). Abstract theorems over the checker
`providers/quirin-provider-openssl/src/check.rs` (`lookup_reads_audited`)
and the crate's declarations of `SSL_connect`, `SSL_do_handshake`,
`SSL_read`, `SSL_write`, `SSL_shutdown` and the two verify-path calls, not an
extraction of them.

* **The statements.** The handshake's unstated-slots statement drops the
  lookup methods' conjunct (`QCore.PremiseFormula.unstatedFormula`, the
  conjunct kept as `lookupConjunct`), and the built-in lookup premise gains a
  statement of a read (`builtinLookupReadFormula`), over the lookups of every
  store an SSL or SSL_CTX argument holds; all three are well formed
  (`the_statements_are_well_formed`).
* **Nothing the dropped conjunct covered is lost.** Where every function of
  an application's lookup method the call runs is stated (the get_by_subject
  slot's run-wide set) and the read statement holds, the dropped conjunct
  holds (`the_dropped_conjunct_is_recovered`), the read statement's stores
  including the context's own (`#store`, `#lookups` read pointwise, so
  monotone). The narrowed statement alone does not entail it
  (`the_handshake_statement_alone_leaves_the_lookups_uncovered`): dropping
  the conjunct without stating the slot would leave a lookup function
  silent.
* **A statement drops a kind only when its slots are stated**
  (`QCore.OpensslRemainingSetters.dropping_a_kind_needs_its_slots_stated`):
  a handshake declaration whose statement no longer names the lookup methods
  stays honest only when it states get_by_subject
  (`dropping_the_lookup_kind_needs_get_by_subject_stated`), the handshake's
  vector is honest with it and not without it.
* **Stating the slot never improves a verdict**
  (`stating_get_by_subject_never_improves_a_verdict`, by
  `QCore.OpensslHandshakeSlots`): a closed empty or identity set keeps a row
  `Safe`, and a candidate that is not the identity refuses it.

## What this is not

That OpenSSL 3.5.5's verification runs only get_by_subject of an
application's lookup method (`X509_LOOKUP_by_subject_ex`, no setter for
get_by_subject_ex), that the stores the handshake reads are the SSL's or its
context's verify or chain store or the context's own, that the built-in
methods' functions are inert, and that the Rust checker computes these
readings are premises, pinned by the crate's checker test
`a_drifted_lookup_read_is_refused` and
`crates/qcore-c-gateway/tests/openssl_undeclared_handshake_callbacks.rs`.
-/

namespace QCore.OpensslLookupHandshakeInvocations

open QCore.PremiseFormula (Model Val eval binVal lk prim0 prim1 prim2 inertEff noRes wf
  unstatedFormula lookupConjunct builtinLookupReadFormula FluentBitTerms)
open QCore.OpensslUnstatedSlots (Runnable rowVerdict)
open QCore.OpensslRemainingSetters (Kind honest)
open QCore.CallbackContracts (Decision)
open QCore.VerdictSemigroup

/-! ## The statements -/

set_option maxRecDepth 8192 in
theorem the_statements_are_well_formed :
    wf unstatedFormula = true ∧ wf builtinLookupReadFormula = true ∧
      wf lookupConjunct = true := by decide

/-! ## Nothing the dropped conjunct covered is lost -/

/-- The SSL arguments, the SSL_CTX of each, and the SSL_CTX arguments: the
set whose stores the read statement reads. -/
def readSet (M : Model) : M.U → Prop := fun u =>
  ((M.args u ∧ M.cls u = M.const "SSL") ∨
      M.ctx (fun o => M.args o ∧ M.cls o = M.const "SSL") u) ∨
    (M.args u ∧ M.cls u = M.const "SSL_CTX")

/-- The set whose store's lookups the dropped conjunct named. -/
def contextSet (M : Model) : M.U → Prop := fun u =>
  M.ctx (fun o => M.args o ∧ M.cls o = M.const "SSL") u ∨
    (M.args u ∧ M.cls u = M.const "SSL_CTX")

theorem the_context_set_is_read (M : Model) : ∀ u, contextSet M u → readSet M u := by
  intro u hu
  rcases hu with h | h
  · exact Or.inl (Or.inr h)
  · exact Or.inr h

/-- What the read statement states. -/
theorem eval_read (M : Model) :
    (eval M [] builtinLookupReadFormula).holds ↔
      ∀ l, M.lookups (M.store (readSet M)) l → M.builtin (M.method l) →
        ∀ f, M.fns l f → ∀ r, M.runs f r → inertEff M r := by
  simp [eval, builtinLookupReadFormula, lk, prim0, prim1, prim2, binVal, Val.holds, inertEff]
  exact Iff.rfl

/-- What the dropped conjunct stated. -/
theorem eval_dropped (M : Model) :
    (eval M [] lookupConjunct).holds ↔
      ∀ l, M.lookups (M.store (contextSet M)) l →
        ∀ f, (M.fns l f ∧ ¬ M.stated f) → ∀ r, M.runs f r → inertEff M r := by
  simp [eval, lookupConjunct, lk, prim0, prim1, prim2, binVal, Val.holds, inertEff]
  exact Iff.rfl

theorem the_dropped_conjunct_is_recovered (M : Model)
    (hstore : ∀ s t : M.U → Prop, (∀ u, s u → t u) → ∀ u, M.store s u → M.store t u)
    (hlookups : ∀ s t : M.U → Prop, (∀ u, s u → t u) → ∀ u, M.lookups s u → M.lookups t u)
    (hread : (eval M [] builtinLookupReadFormula).holds)
    (hstated : ∀ l f r, M.fns l f → M.runs f r → ¬ M.builtin (M.method l) → M.stated f) :
    (eval M [] lookupConjunct).holds := by
  rw [eval_dropped]
  rw [eval_read] at hread
  intro l hl f hf r hr
  have hl' : M.lookups (M.store (readSet M)) l :=
    hlookups _ _ (hstore _ _ (the_context_set_is_read M)) l hl
  by_cases hb : M.builtin (M.method l)
  · exact hread l hl' hb f hf.1 r hr
  · exact absurd (hstated l f r hf.1 hr hb) hf.2

/-- A model where one lookup of the context's store runs a function no
clause states that takes what the caller holds, and nothing else runs. -/
def leaky : Model := {
  U := Bool, Run := Unit,
  args := fun _ => True, created := fun _ => False, copied := fun _ => False,
  freed := fun _ => False, cls := fun _ => true, ctx := fun _ _ => True,
  bios := fun _ _ => False, chain := fun _ _ => False, sslOf := fun _ _ => False,
  slots := fun _ _ => False, stated := fun _ => False, exData := fun _ _ => False,
  exDataFree := fun _ _ => False, method := id, builtin := fun _ => False,
  fns := fun _ _ => True, store := fun _ _ => True, lookups := fun _ _ => True,
  teardown := fun _ _ => False, settable := fun _ => False,
  library := fun _ => False, loaded := fun _ => False,
  inTurn := fun _ _ _ => False, callerHeld := fun _ _ => True,
  takes := fun _ s => s, releases := fun _ _ _ => False,
  retains := fun _ _ _ => False, runs := fun _ _ => True, const := fun _ => true,
  fb := FluentBitTerms.none Bool }

theorem the_handshake_statement_holds_in_leaky : (eval leaky [] unstatedFormula).holds := by
  simp [eval, unstatedFormula, leaky, lk, prim0, prim1, prim2, binVal, Val.holds]

theorem the_dropped_conjunct_fails_in_leaky : ¬ (eval leaky [] lookupConjunct).holds := by
  rw [eval_dropped]
  intro h
  have := h true (by simp [leaky]) true ⟨by simp [leaky], by simp [leaky]⟩ () trivial
  have h1 := congrFun this.1.1 true
  simp [leaky, noRes] at h1

theorem the_handshake_statement_alone_leaves_the_lookups_uncovered :
    ¬ ∀ M : Model, (eval M [] unstatedFormula).holds → (eval M [] lookupConjunct).holds :=
  fun hall => the_dropped_conjunct_fails_in_leaky
    (hall leaky the_handshake_statement_holds_in_leaky)

/-! ## A statement drops a kind only when its slots are stated -/

/-- The slot a verification's lookups run. -/
def getBySubject : String := "x509_lookup_method_st.lookup_meth_get_by_subject"

/-- The kinds of the handshake's runnables, as its statements name them. -/
def kindOf : Runnable → Kind
  | .slot k => if k = getBySubject then "lookup methods" else "slots"
  | .exData => "ex_data"

/-- A handshake's runnables, abridged: the lookups' get_by_subject, a stated
context slot, an undocumented setter's slot under the premise, ex_data. -/
def handshakeRuns : List Runnable :=
  [.slot getBySubject, .slot "ssl_ctx_st.cert_cb", .slot "ssl_ctx_st.not_resumable_session_cb",
   .exData]

/-- The kinds the statement named before this card. -/
def namedBefore : List Kind := ["slots", "lookup methods", "ex_data"]

theorem the_old_vector_was_honest_without_the_slot :
    honest kindOf handshakeRuns ["ssl_ctx_st.cert_cb"] namedBefore = true := by decide

theorem dropping_the_lookup_kind_needs_get_by_subject_stated {stated : List String}
    (h : honest kindOf handshakeRuns stated (namedBefore.filter (· ≠ "lookup methods")) = true) :
    getBySubject ∈ stated :=
  QCore.OpensslRemainingSetters.dropping_a_kind_needs_its_slots_stated h (by decide)
    (by simp [kindOf])

theorem the_handshake_vector_is_honest_with_the_slot :
    honest kindOf handshakeRuns [getBySubject, "ssl_ctx_st.cert_cb"]
      (namedBefore.filter (· ≠ "lookup methods")) = true := by decide

theorem the_handshake_vector_is_dishonest_without_the_slot :
    honest kindOf handshakeRuns ["ssl_ctx_st.cert_cb"]
      (namedBefore.filter (· ≠ "lookup methods")) = false := by decide

/-! ## Stating the slot never improves a verdict -/

theorem stating_get_by_subject_never_improves_a_verdict (own : V) (ds : List Decision)
    (d : Decision) (p : QCore.OpensslUnstatedSlots.Premise)
    (h : rowVerdict own (ds ++ [d]) p = .safe) : rowVerdict own ds p = .safe :=
  QCore.OpensslHandshakeSlots.stating_more_invocations_never_improves_a_verdict own ds [d] p h

theorem a_closed_empty_or_identity_set_keeps_the_row_safe
    (p : QCore.OpensslUnstatedSlots.Premise) :
    rowVerdict .safe [] p = .safe ∧ rowVerdict .safe [.identity] p = .safe := by
  constructor <;> rfl

theorem a_candidate_that_is_not_the_identity_refuses (p : QCore.OpensslUnstatedSlots.Premise) :
    rowVerdict .safe [.refused] p ≠ .safe ∧ rowVerdict .safe [.releasesElements] p ≠ .safe := by
  rw [QCore.OpensslUnstatedSlots.the_verdict_ignores_the_premise .safe [.refused] p .none,
    QCore.OpensslUnstatedSlots.the_verdict_ignores_the_premise .safe [.releasesElements] p .none]
  decide

end QCore.OpensslLookupHandshakeInvocations
