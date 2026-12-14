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

/-!
# The client certificate engine's setter (card OPENSSL-CLIENT-CERT-ENGINE-SETTER)

Contract specification C04.18 (named premises; the formula of C04.18.9),
C04.19.3 (opaque slots), C04.14 (retention). `SSL_CTX_set_client_cert_engine`
(source-derived from OpenSSL 3.5.5, `ssl/tls_depr.c:81-94`) takes a
functional reference on the ENGINE it is handed: `ENGINE_init` runs the
engine's init function, and, when the engine has no client certificate
function, `ENGINE_finish` runs its finish function. Both are stated slots
(`engine_st.engine_init`, whose setter `ENGINE_set_init_function` is declared
now, and `engine_st.engine_finish`). A built-in engine's functions and those
of an engine module the dynamic engine loads are no setter's value, so the
declaration names two premises over the slots of the call's ENGINE argument:
the library's (`builtinEngineFormula`) and the loaded modules' one premise
(`loadedEngineFormula`, user decision 2026-11-21, "Both conjuncts").

Abstract rule theorems over the checker
`providers/quirin-provider-openssl/src/check.rs` (`engine_functions_audited`),
not an extraction of it.

* **Coverage.** When every function of the engine's slots the call runs is
  stated, the library's or a loaded module's, the two engine premises make
  every unstated one inert (`engine_premises_cover_the_unstated_functions`).
* **Fail-closed.** An unstated engine function that is neither the
  library's nor a loaded module's is covered by neither premise
  (`an_application_engine_function_is_not_covered`), so the stated slot is
  what decides it; and the teardown premises, which quantify over the call's
  freed objects, do not cover the slots of an engine the call is merely
  handed (`teardown_premises_do_not_cover_a_handed_engine`), which is why
  the setter needs premises of its own.
* **The engine audit.** An init invocation names both engine premises and
  states the finish slot on the same engine; an engine premise stands only
  beside an init invocation (`an_init_names_both_engine_premises`,
  `an_init_states_the_finish`, `an_engine_premise_needs_an_init`), with the
  checker test's controls as decided cases.

## What this is not

That the setter runs what its source reading says (read from the pinned
3.5.5 source), that a built-in engine's functions are members of `#library`
and a dynamic engine module's of `#loaded`, and that the Rust checker
computes the audit, are premises pinned by the crate's checker test
(`the_client_cert_engine_setter_runs_the_engine_slots`). The premises are
metadata: no verdict-deciding consumer reads them (card SP1).
-/

namespace QCore.OpensslClientCertEngine

open QCore.PremiseFormula

/-! ## The two engine premises -/

/-- The slots of the call's ENGINE arguments (`#slots(#of(ENGINE, #args))`). -/
def engineSlots (M : Model) : M.U → Prop :=
  M.slots (fun o => M.args o ∧ M.cls o = M.const "ENGINE")

/-- What `openssl_builtin_engine_functions` states. -/
theorem eval_builtin_engine (M : Model) :
    (eval M [] builtinEngineFormula).holds ↔
      ∀ f, engineSlots M f → M.library f → ∀ r, M.runs f r → inertEff M r := by
  simp [eval, builtinEngineFormula, engineSlots, lk, prim0, prim1, prim2, binVal, Val.holds]

/-- The call's objects a loaded function's in-turn callbacks are read on. -/
def callObjects (M : Model) : M.U → Prop := fun u => M.args u ∨ M.created u

/-- What `openssl_loaded_module_functions` states over the engine's slots:
a loaded engine module's function is inert, and every callback it runs in
turn on an object of the call is the library's own or a loaded module's. -/
theorem eval_loaded_engine (M : Model) :
    (eval M [] loadedEngineFormula).holds ↔
      ∀ f, engineSlots M f → M.loaded f →
        (∀ r, M.runs f r → inertEff M r) ∧
          ∀ g, M.inTurn f (callObjects M) g → M.library g ∨ M.loaded g := by
  unfold callObjects
  simp [eval, loadedEngineFormula, engineSlots, lk, prim0, prim1, prim2, binVal, Val.holds]

/-- The second conjunct: a loaded engine function runs no application
callback in turn on an object of the call. -/
theorem loaded_engine_functions_run_no_application_callback (M : Model)
    (h : (eval M [] loadedEngineFormula).holds) {f g : M.U} (hs : engineSlots M f)
    (hl : M.loaded f) (hg : M.inTurn f (callObjects M) g) : M.library g ∨ M.loaded g :=
  ((eval_loaded_engine M).1 h f hs hl).2 g hg

/-- Every function of the engine's slots is stated, the library's or a
loaded module's. -/
def AllCovered (M : Model) : Prop :=
  ∀ f, engineSlots M f → M.stated f ∨ M.library f ∨ M.loaded f

theorem engine_premises_cover_the_unstated_functions (M : Model) (hA : AllCovered M)
    (hb : (eval M [] builtinEngineFormula).holds)
    (hl : (eval M [] loadedEngineFormula).holds) :
    ∀ f, engineSlots M f → ¬ M.stated f → ∀ r, M.runs f r → inertEff M r := by
  rw [eval_builtin_engine] at hb
  rw [eval_loaded_engine] at hl
  intro f hs hn r hr
  rcases hA f hs with hst | hlib | hld
  · exact absurd hst hn
  · exact hb f hs hlib r hr
  · exact (hl f hs hld).1 r hr

/-- A model whose every function is an unstated slot function of an engine
argument, neither the library's nor a loaded module's, and not inert; nothing
is freed. -/
def appEngine : Model := {
  U := Bool, Run := Unit,
  args := fun _ => True, created := fun _ => False, copied := fun _ => False,
  freed := fun _ => False, cls := id, ctx := fun _ _ => False,
  bios := fun _ _ => False, chain := fun _ _ => False, sslOf := fun _ _ => False,
  slots := fun _ _ => True, stated := fun _ => False, exData := fun _ _ => False,
  exDataFree := fun _ _ => False, method := id, builtin := fun _ => False,
  fns := fun _ _ => False, store := fun _ _ => False, lookups := fun _ _ => False,
  teardown := fun _ _ => True, settable := fun _ => False,
  library := fun _ => False, loaded := fun _ => False,
  inTurn := fun _ _ _ => False, callerHeld := fun _ _ => True,
  takes := fun _ s => s, releases := fun _ _ _ => False,
  retains := fun _ _ _ => False, runs := fun _ _ => True, const := fun _ => true }

theorem appEngine_not_inert : ¬ inertEff appEngine () := by
  intro h
  have h1 := congrFun h.1.1 true
  simp [appEngine, noRes] at h1

/-- Fail-closed: both engine premises hold, yet an unstated engine function
that is neither the library's nor a loaded module's is not inert. The
premises never stand in for a stated slot. -/
theorem an_application_engine_function_is_not_covered :
    ¬ ∀ M : Model, (eval M [] builtinEngineFormula).holds →
      (eval M [] loadedEngineFormula).holds →
        ∀ f, engineSlots M f → ¬ M.stated f → ∀ r, M.runs f r → inertEff M r := by
  intro hall
  have hb : (eval appEngine [] builtinEngineFormula).holds := by
    rw [eval_builtin_engine]; intro f _ hlib; exact absurd hlib (by simp [appEngine])
  have hl : (eval appEngine [] loadedEngineFormula).holds := by
    rw [eval_loaded_engine]; intro f _ hld; exact absurd hld (by simp [appEngine])
  have hs : engineSlots appEngine true := by simp [engineSlots, appEngine]
  exact appEngine_not_inert
    (hall appEngine hb hl true hs (by simp [appEngine]) () (by simp [appEngine]))

/-- A model whose engine functions are the library's but not inert, with
nothing freed: the teardown premises hold vacuously. -/
def libEngine : Model := { appEngine with library := fun _ => True }

/-- The teardown premises quantify over the call's freed objects, so they do
not cover the slots of an engine the call is handed and does not free: the
setter needs the engine premises. -/
theorem teardown_premises_do_not_cover_a_handed_engine :
    ¬ ∀ M : Model, (eval M [] builtinTeardownFormula).holds →
      (eval M [] loadedTeardownFormula).holds →
        ∀ f, engineSlots M f → M.library f → ∀ r, M.runs f r → inertEff M r := by
  intro hall
  have hb : (eval libEngine [] builtinTeardownFormula).holds := by
    simp [eval, builtinTeardownFormula, lk, prim0, prim1, binVal, Val.holds, libEngine,
      appEngine]
  have hl : (eval libEngine [] loadedTeardownFormula).holds := by
    simp [eval, loadedTeardownFormula, lk, prim0, prim1, prim2, binVal, Val.holds, libEngine,
      appEngine]
  have h := hall libEngine hb hl true (by simp [engineSlots, libEngine, appEngine])
    (by simp [libEngine]) () (by simp [libEngine, appEngine])
  have h1 := congrFun h.1.1 true
  simp [libEngine, appEngine, noRes] at h1

theorem the_engine_formulas_are_well_formed :
    wf builtinEngineFormula = true ∧ wf loadedEngineFormula = true :=
  engine_formulas_wf

/-! ## The engine audit (`engine_functions_audited`) -/

/-- An entry, as far as the engine audit reads it: the parameters it invokes
the init and finish slots on, and the engine premises it names. -/
structure Entry where
  initOn : List Nat
  finishOn : List Nat
  builtin : Bool
  loaded : Bool
  deriving DecidableEq, Repr

/-- `engine_functions_audited`'s acceptance. -/
def audit (e : Entry) : Bool :=
  (if e.initOn.isEmpty then !(e.builtin || e.loaded) else e.builtin && e.loaded) &&
    e.initOn.all e.finishOn.contains

theorem an_init_names_both_engine_premises {e : Entry} (h : audit e = true)
    (hi : e.initOn ≠ []) : e.builtin = true ∧ e.loaded = true := by
  have hne : e.initOn.isEmpty = false := by simpa using hi
  simp only [audit, hne, Bool.false_eq_true, ↓reduceIte, Bool.and_eq_true] at h
  exact h.1

theorem an_init_states_the_finish {e : Entry} (h : audit e = true) :
    ∀ o ∈ e.initOn, o ∈ e.finishOn := by
  simp only [audit, Bool.and_eq_true, List.all_eq_true, List.contains_iff_mem] at h
  exact h.2

theorem an_engine_premise_needs_an_init {e : Entry} (h : audit e = true)
    (hp : e.builtin = true ∨ e.loaded = true) : e.initOn ≠ [] := by
  intro hn
  simp only [audit, hn, List.isEmpty_nil, ↓reduceIte, Bool.and_eq_true] at h
  rcases hp with hb | hl <;> simp_all

/-- `SSL_CTX_set_client_cert_engine` as declared: init and finish on the
engine (parameter 1), both premises. -/
def setter : Entry := ⟨[1], [1], true, true⟩

/-- The checker test's controls: the declaration passes; one premise, the
teardown premises in their place (neither engine premise), no init, and no
finish each refuse; an entry with no engine slot and no premise passes. -/
theorem the_audit_cases :
    audit setter = true ∧
      audit ⟨[1], [1], true, false⟩ = false ∧
      audit ⟨[1], [1], false, true⟩ = false ∧
      audit ⟨[1], [1], false, false⟩ = false ∧
      audit ⟨[], [1], true, true⟩ = false ∧
      audit ⟨[1], [], true, true⟩ = false ∧
      audit ⟨[], [], false, true⟩ = false ∧
      audit ⟨[], [], false, false⟩ = true := by
  decide

end QCore.OpensslClientCertEngine
