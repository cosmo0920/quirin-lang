# FQ-33: OPENSSL-CLIENT-CERT-ENGINE-SETTER

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `7990ad584`, branch `card/fq-33-openssl-client-cert-engine-setter`.
Follow-up `OPENSSL-CLIENT-CERT-ENGINE-SETTER` (source
[openssl-free-remaining-indirect-callbacks](../archive/contracts-and-premises/openssl-free-remaining-indirect-callbacks/README.md)
§5; triage FT-4 Batch H, effort S, area `providers/contracts`, no
`depends_on`).

## Increment paragraph

**FQ-33 OPENSSL-CLIENT-CERT-ENGINE-SETTER** (2026-12-14; base `7990ad584`).
`quirin-provider-openssl` declares the client certificate engine's setter and
the engine init function's setter in a new module, `client_cert_engine.qv`.
`ENGINE_set_init_function` is documented on `ENGINE_add` 1.1.1 (as its finish
and destroy siblings) and registers the new opaque slot
`engine_st.engine_init`. `SSL_CTX_set_client_cert_engine` is source-derived
(user decision 2026-11-21, "Admit pinned source"; `ssl/tls_depr.c:81` at
3.5.5, `since "3.5.5"`). It states the context's retention of the engine, the
engine's init invocation (`ENGINE_init`) and its finish invocation (the
`ENGINE_finish` of the failure path), each handed the engine. A built-in
engine's functions fall under a new library-value premise,
`openssl_builtin_engine_functions`
(`quant all #f in #slots(#of(ENGINE, #args)): #f in #library -> #f |-> #inert`).
An engine module the dynamic engine loads falls under the one loaded-module
premise, `openssl_loaded_module_functions`, stated over the same slots with
both conjuncts. The crate checker gains an engine audit
(`engine_functions_audited`). An init invocation must name both engine
premises and state the finish slot on the same engine, and an engine premise
stands only beside an init invocation. `QCore.OpensslClientCertEngine` (12
audited theorems, no project axioms) states what the premises cover. It also
proves they never stand in for a stated slot, that the teardown premises do
not cover an engine the call is handed but does not free, and the audit's
rule. The two formulas are bound to `QCore.PremiseFormula`'s
`builtinEngineFormula` and `loadedEngineFormula` by `qcore-frontend`'s
formula test. The OpenSSL plugin publishes these declarations `Pending` at
best. No Fluent Bit source calls either function, so no route verdict moves.
`contracts.lock` gains two flexible entries. The follow-up is retired.
([report](../../reports/fq-33-openssl-client-cert-engine-setter/README.md))

## 1. Check before building

At base `7990ad584` the entry was open in
`docs/reviews/r0_3/acceptance_matrix.json` `named_followups` with the
triage's text. `git log 7990ad584 --grep OPENSSL-CLIENT-CERT-ENGINE-SETTER`
finds nothing. No provider module declared either function, and no slot
`engine_st.engine_init` existed (`git grep` over `providers/`).

## 2. The source reading (OpenSSL 3.5.5)

The source was read from the pinned tarball (sha256 `b28c9153…`, checked):

* `SSL_CTX_set_client_cert_engine` (`ssl/tls_depr.c:81-94`) calls
  `ENGINE_init(e)` and returns 0 if it fails. If
  `ENGINE_get_ssl_client_cert_function(e)` is NULL, it calls
  `ENGINE_finish(e)` and returns 0. Otherwise it stores
  `ctx->client_cert_engine = e` and returns 1.
* `ENGINE_init` (`crypto/engine/eng_init.c:86-103`) returns 0 for NULL.
  `engine_unlocked_init` (lines 20-45) runs `e->init(e)` on the first
  functional reference. If the structural count cannot be raised, it runs
  `e->finish(e)` (line 38).
* `ENGINE_finish` (lines 106-121) leads to `engine_unlocked_finish`
  (lines 52-81), which runs `e->finish(e)` on the last functional reference.
  It then drops the structural reference `ENGINE_init` took, never the
  caller's, so no destroy function runs inside the call.
* `e->init` is written only by `ENGINE_set_init_function`
  (`eng_lib.c:229-233`), `engine_set_all_null` (NULL) and `ENGINE_cpy`
  (the dynamic engine copying a loaded module's engine, which makes it
  `#loaded`, reading R8).

## 3. What changed, file by file

* `providers/quirin-provider-openssl/contracts/openssl/client_cert_engine.qv`
  (new) declares the two functions. A new module keeps the merge with the
  sibling OpenSSL cards mechanical.
  * `ENGINE_set_init_function`: `documented "1.1.1"`, registers
    `engine_st.engine_init`.
  * `SSL_CTX_set_client_cert_engine`: `since "3.5.5"`, source-derived. It
    states `resource_retained_by(e, ctx)`, invokes `engine_st.engine_init`
    and `engine_st.engine_finish` on `e` with `e`, and names the two engine
    premises.
  * The retention is the conservative reading: the context also holds its
    own functional reference. A caller releasing its engine while the
    context lives is therefore refused (`retention-released-while-held`,
    `Unknown`), never accepted.
* `src/documented.rs`:
  * premises `Premise::BuiltinEngine` and `Premise::LoadedEngine`, with
    `BUILTIN_ENGINE`, `BUILTIN_ENGINE_STATEMENT`, `LOADED_ENGINE_STATEMENT`
    and `ENGINE_INIT`;
  * the `SLOTS` entry `engine_st.engine_init` (page `ENGINE_add`, writer
    `ENGINE_set_init_function`; the page's other NAME entries stay accounted
    by the finish slot's lists);
  * the `SOURCE_CITATIONS` entry for the setter (`ssl/tls_depr.c`, line 81);
  * the `CLIENT_CERT_ENGINE` premises and two `DOCUMENTED` entries.
* `src/check.rs`:
  * the two premise renderings and the new audit `engine_functions_audited`,
    called from `check_function`;
  * tests: the prose-premise test covers the two engine statements (110
    premise clauses, was 108), `SLOTS.len()` is 88 (was 87), and the
    teardown setter test counts only `teardown_slots.qv`'s source citations;
  * the new test `the_client_cert_engine_setter_runs_the_engine_slots`
    (§5).
* `src/lib.rs` and `quirin-plugin.json` gain the module and two checker
  bindings; `quirin-provider-settings.json` is regenerated by `contracts.py
  sync`. The module is in the resource view, so the loader accepts the
  retention beside the slot invocations and the premises.
* `pinned/openssl-3.5.5.json`: `pin_prototypes.py` was rerun with every
  pinned function plus the two new ones. The diff is the two prototypes
  only; every header digest is unchanged.
* `contracts.lock`: two flexible entries (§6).
* `proof/QCore/PremiseFormula.lean`: `builtinEngineFormula`,
  `loadedEngineFormula`, `engine_formulas_wf`.
* `proof/QCore/OpensslClientCertEngine.lean` and its audit (new), plus
  `proof/QCore.lean`, regenerated.
* `crates/qcore-frontend/tests/premise_formula.rs`: the module joins
  `OPENSSL_MODULES`. The binding maps `openssl_builtin_engine_functions` to
  `builtinEngineFormula` (1) and adds `loadedEngineFormula` (1) under
  `openssl_loaded_module_functions` (110 statements, was 108).
* `docs/QCORE_CONTRACT_SPEC_r0_3.md`: new bullets under C04.18 (the engine
  audit) and the canonical premise list. No existing line is edited.

No change under `crates/*/src` or `compiler/src`. No gateway rule changes
(rule 12n reads the new slot as it reads every opaque slot), so
`docs/agents/rules/` is unchanged.

## 4. Lean

`QCore.OpensslClientCertEngine`, audited by
`proof/AuditOpensslClientCertEngine.lean`, has 12 theorems. Axioms are
within `propext`, `Classical.choice` and `Quot.sound`.

* `eval_builtin_engine` and `eval_loaded_engine` state what the two
  premises say over `#slots(#of(ENGINE, #args))`.
* `loaded_engine_functions_run_no_application_callback`: the second
  conjunct.
* `engine_premises_cover_the_unstated_functions`: when every function of
  the engine's slots is stated, the library's or a loaded module's, the two
  premises make every unstated one inert.
* `an_application_engine_function_is_not_covered` (with
  `appEngine_not_inert`) is the fail-closed direction. Both premises hold
  in a model where an unstated engine function, neither the library's nor
  loaded, is not inert, so the premises never stand in for a stated slot.
* `teardown_premises_do_not_cover_a_handed_engine`: the teardown premises
  hold vacuously when nothing is freed, while a library engine function of
  the handed engine is not inert. This is why the setter needs premises of
  its own.
* `the_engine_formulas_are_well_formed`.
* The audit rule: `an_init_names_both_engine_premises`,
  `an_init_states_the_finish`, `an_engine_premise_needs_an_init`, and
  `the_audit_cases`, which decides the checker test's controls.

The Rust binding has two parts. `qcore-frontend`'s
`the_openssl_formulas_are_the_lean_definitions` binds each statement to its
Lean definition. The crate checker test binds the audit's controls (§5).
Lean hygiene: no `sorry` or `admit`, no project axioms, and no reserved
names.

## 5. Controls

`the_client_cert_engine_setter_runs_the_engine_slots` in the crate's
`check.rs`:

* **Positive control:** both declarations pass `check_function`. The
  setter is source-cited from `ssl/tls_depr.c`, the init setter registers
  exactly `engine_st.engine_init` and is cited nowhere, and the slot's
  writers are declared against the `ENGINE_add` 3.5 NAME list.
* **Negative controls for the engine audit:** each of these refuses:
  * an init with only one engine premise (either one);
  * the teardown premises in place of the engine premises;
  * no init invocation beside both premises;
  * no finish invocation;
  * an engine premise alone.
* **Negative controls for module drift:** `check_function` refuses each of
  these:
  * the init invocation dropped;
  * the finish invocation dropped;
  * the retention dropped;
  * the builtin premise renamed to the teardown one;
  * `#library` replaced by `#loaded`;
  * the range widened to `since "1.0.0"`;
  * the init setter registering the finish slot.

## 6. Regeneration, lock and measurement

Logs are under `private/logs/` in the worktree.

* `contracts.py sync` (through the build slot, `regen-sync-1.log`) exited 0.
  It wrote `quirin-provider-settings.json`: two bindings, the module in
  `modules` and `resource_view`, and two ABI rows.
* `quirin-audit pin --load-path providers/user-crates-load-path.json
  --source-root <fixture> --crate quirin-provider-openssl`: see the gate
  table. It adds two flexible entries, `ENGINE_set_init_function` and
  `SSL_CTX_set_client_cert_engine`, and changes no other entry.
* **Measurement.** No source file of the local Fluent Bit checkout
  (`ce0a03ae`) calls `SSL_CTX_set_client_cert_engine` or
  `ENGINE_set_init_function`. The new slot is registered by no Fluent Bit
  call, so its run set is the closed empty set. The premises are metadata
  read by no verdict-deciding consumer (SP1), and the plugin publishes the
  two bindings `Pending` at best. The prediction is `none`; the integrator
  measures the batch.

## 7. Findings and follow-ups

* **Handshake run of the client certificate engine.** A client handshake
  with a client certificate engine set (`statem_clnt.c:4099`) runs
  `ENGINE_load_ssl_client_cert` on it. That runs the engine's
  `load_ssl_client_cert` function, whose setter
  `ENGINE_set_load_ssl_client_cert_function` is undeclared. An application
  engine whose function was set by that undeclared setter refuses at the
  setter's call, and a built-in or loaded engine's is library or loaded
  code. Whether the handshake statement's `#slots(#ctx(…))` names it, or the
  handshake should state the slot with the library and loaded premises, is
  not decided here. It is registered as
  OPENSSL-CLIENT-CERT-ENGINE-HANDSHAKE-LOAD.
* `SSL_CTX_new_ex` calls the setter only under the compile-time
  `OPENSSL_SSL_CLIENT_ENGINE_AUTO` (`ssl_lib.c:4187`), which is not defined
  by default. No action is needed.

## 8. Files likely to conflict

Sibling cards FQ-31 and FQ-32 edit the same crate. The likely conflicts:

* `providers/quirin-provider-openssl/src/check.rs`: the `refused` count
  (110), `SLOTS.len()` (88) and the import block. Resolve by summing both
  sides' additions.
* `providers/quirin-provider-openssl/src/documented.rs`: `SLOTS`,
  `SOURCE_CITATIONS` and `DOCUMENTED` tails, all additions.
* `contracts.lock`, `quirin-provider-settings.json`, `quirin-plugin.json`
  and `pinned/openssl-3.5.5.json`: regenerate with `contracts.py sync`,
  `pin_prototypes.py` and `quirin-audit pin`.
* `proof/QCore/PremiseFormula.lean` (the block after `teardown_formulas_wf`)
  and `crates/qcore-frontend/tests/premise_formula.rs` (the `lean_names`
  table and the total, 110).
* `docs/QCORE_CONTRACT_SPEC_r0_3.md`: inserted lines only.

## 9. Gate

**Scoped card gate.** `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 7990ad584 --out private/gate` on tree `a89b24b75`, with Clang 21 and Lean 4.35.0. Log: `private/logs/gate-1.log`; record: `private/gate/gate.json`. **Exit 0, 19 steps passed.** Neither `--full` nor `--landing` was passed.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (root and the 5 scoped packages) | 0 | `third_party/libevent` at `d82464a2` |
| Lean (all: `proof/QCore.lean` changed) | 0 | 661 audits (new `AuditOpensslClientCertEngine`) |
| Python suite | 0 | 933 tests |
| provider package build, verify-all, verify `qcore.libevent` | 0, 0, 0 | |
| provider fmt, provider clippy | 0, 0 | |
| Rust suite (scoped: 7 packages, 44 targets) | 0 | 298 units, 305 summaries; 3664 passed, 0 failed, 10 ignored, 10 filtered (4278 s, after about 57 min in the queue) |
| provider tests | 0 | 82 summaries; 225 passed, 0 failed, 1 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

The targeted checks run before the gate follow.

### Gate table

| Step | Command | Exit | Counts / log |
|---|---|---:|---|
| provider crate tests | `gate_slot.py build -- cargo test --manifest-path providers/Cargo.toml -p quirin-provider-openssl --locked --offline` | 0 | 28 + 2 passed; `private/logs/provider-test-3.log` (earlier attempts 1-2 failed: a borrow error, then two stale counts, fixed) |
| Lean (targeted) | `gate_slot.py lean -- gate_lean.py --module QCore.OpensslClientCertEngine --module QCore.PremiseFormula --audit …` | 0 | 3 audits passed; `private/logs/lean-1.log` |
| contracts sync | `gate_slot.py build -- providers/contracts.py sync` | 0 | settings regenerated; `private/logs/regen-sync-1.log` |
| checker packages (before pin) | `gate_slot.py build -- providers/package.py checkers --audit-bin target/release/quirin-audit` | 1 (expected) | stale lock for exactly the two new functions; `private/logs/regen-checkers-1.log` |
| pin | `quirin-audit pin --load-path providers/user-crates-load-path.json --source-root <archived openssl-provider-remaining-callees fixture> --crate quirin-provider-openssl` | 0 | 0 pinned, 167 flexible, two insertions; `private/logs/regen-pin-1.log` |
| contracts sync / check | `providers/contracts.py sync`, `check` | 0 / 0 | nothing further written; `regen-sync-2.log`, `regen-check-1.log` |
| checker packages (after pin) | `providers/package.py checkers --audit-bin target/release/quirin-audit` | 0 | views and `pin --verify-contracts`; `private/logs/regen-checkers-2.log` |
| frontend formula binding | `cargo test -p qcore-frontend --test premise_formula` (test link config) | 0 | 13 passed; `private/logs/frontend-premise-1.log` |
| verdict locks | `scripts/gateway_verdicts.py check --base 7990ad584` | 0 | 16 locks, 315 suites; no gateway test changed |
| provider clippy (Linux, Windows MSVC target) | `cargo clippy --manifest-path providers/Cargo.toml -p quirin-provider-openssl --all-targets [--target x86_64-pc-windows-msvc] -- -D warnings` | 0 / 0 | `clippy-linux-provider.log`, `clippy-win-provider.log` |
| fmt (root, providers) | `cargo fmt --all -- --check` | 0 / 0 | |
| amendments, report hygiene | `apply_amendments.py … --check`, `check_report_hygiene.py` | 0 / 0 | |

## Integration fix (FQ8)

`proof/QCore/PremiseFormula.lean`'s OpenSSL section header still counted
the names and statements from before this card. With FQ-31 and FQ-32 merged,
it now reads nine names and twelve statements. This card adds the
`openssl_builtin_engine_functions` name and its statement, and the loaded
module premise's engine statement. This is a comment only. The merged
binding total in `premise_formula.rs` is 124 (FQ-31 +7, FQ-32 +4, this card
+2, FQ-34 +3, over 108). The merged `SLOTS.len()` is 89: FQ-32's CT slot and
this card's init slot.
