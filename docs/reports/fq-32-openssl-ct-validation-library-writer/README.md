# FQ-32: the CT validation slot and its library writer (OPENSSL-CT-VALIDATION-LIBRARY-WRITER)

* **Base:** `7990ad584` (main). Branch `card/fq-32-openssl-ct-validation-library-writer`.
* **Follow-up:** `OPENSSL-CT-VALIDATION-LIBRARY-WRITER`, recorded by
  OPENSSL-UNDECLARED-HANDSHAKE-CALLBACKS and amended by
  OPENSSL-REMAINING-HANDSHAKE-SETTERS. It was still open at the base: no
  commit names it after `aff696736` and no provider declared a CT setter.
* **Commits:** the [prediction](PREDICTION.md) `306505f8c`, committed before
  any implementation, then the implementation with this report.

**Increment.** The certificate transparency validation slot
`ssl_ctx_st.ct_validation_callback` is a stated opaque slot now. Its two
function pointer setters are declared as registrations. The four handshake
and I/O calls invoke it. The library's own callback, which
`SSL_CTX_enable_ct` and `SSL_enable_ct` set through no function pointer
formal, is covered by a new named library-value premise,
`openssl_builtin_slot_callbacks`. The checker requires that premise on
exactly the declarations stating a library-written slot. The prose of
`openssl_unstated_callback_slots` no longer names the CT callback; its
formula is unchanged. Lean: `QCore.OpensslLibraryWrittenSlots`, beside
`QCore.OpensslHandshakeSlots`.

## 1. The reading

Evidence:

* **Page.** `SSL_CTX_set_ct_validation_callback` at 3.5 and 1.1.1, fetched
  with `fetch_docs.py --merge` on 2026-12-14; 1.0.2 has no page (404,
  recorded). Neither page has a HISTORY section, so both setters are
  `documented "1.1.1"`.
* **Source.** OpenSSL 3.5.5, `ssl/ssl_lib.c` and `ssl/statem/statem_clnt.c`.
* **Prototypes.** Pinned from the 3.5.5 headers with `pin_prototypes.py`
  over every recorded function plus the two setters. The only change is two
  added prototypes; every header digest is unchanged.

**Readings:**

* **Writers.** `SSL_CTX_set_ct_validation_callback` and
  `SSL_set_ct_validation_callback` share one key, as the earlier slot cards
  do for a context's and a connection's setter: `SSL_new` copies the
  context's callback through `SSL_set_ct_validation_callback`
  (`ssl_lib.c:952`). Each registration keeps `arg`, because the callback
  data "will be passed to the callback whenever it is invoked. Ownership of
  this context remains with the caller." A failed call (a custom SCT
  extension handler) stores nothing, so the registration states a candidate
  the slot may not hold. That over-approximates and never drops a value.
* **Library writers.** `SSL_CTX_enable_ct` and `SSL_enable_ct` set "a
  built-in CT validation callback": `ct_permissive` or `ct_strict`, static in
  `ssl_lib.c`, written through the setters with `arg` NULL. They are listed
  in the new table `LIBRARY_WRITTEN` and never declared.
* **Not-writers.** `ssl_ct_validation_cb`, the two disable macros ("by
  setting a NULL callback") and the two `ct_is_enabled` queries. The page's
  NAME list must equal the writers, not-writers and library writers.
* **The invocation.** `ssl_validate_ct` calls the slot during a client
  handshake's certificate processing (`statem_clnt.c:2991`) with the policy
  context, the peer's SCT list and the kept `arg`. All three come from the
  library, so all three actuals are `_`. `SSL_write`, `SSL_read`,
  `SSL_connect` and `SSL_do_handshake` state it; each now has 80 slot
  invocations, up from 79. `SSL_shutdown` runs no handshake and keeps the
  slot under its unstated-slots premise.
* **The library value.** The run's set is what the declared setters are
  handed, so it never holds `ct_permissive` or `ct_strict`. This card covers
  that value with the follow-up's "premise naming it":

  ```
  openssl_builtin_slot_callbacks:
    quant all #f in #slots(#of(SSL, #args) | #ctx(#of(SSL, #args)) | #of(SSL_CTX, #args)):
      #f in #library -> #f |-> #inert
  ```

  The meaning of `#library` (C04.18.9, `premise_formula.rs`) gains "the
  built-in certificate transparency validation callbacks SSL_CTX_enable_ct
  and SSL_enable_ct set". The term's sort, its Lean model and every existing
  formula are unchanged. `#library` only grows, which strengthens the
  teardown premise's statement and weakens nothing it requires.

## 2. What changed, file by file

No change under `crates/*/src` or `compiler/src` other than the meaning
string of `#library` in `crates/qcore-frontend/src/premise_formula.rs`, which
no code reads.

* **`providers/quirin-provider-openssl/`**
  * `contracts/openssl/ssl_handshake_setters.qv`: the two setter declarations
    and the slot's reading.
  * `contracts/openssl/ssl_io.qv`: the invocation and the premise on the four
    calls; the CT phrase is dropped from the unstated-premise prose and a
    bullet added to the invocation list.
  * `contracts/openssl/ssl_handshake.qv`: the "not stated here" paragraph
    now points at this card.
  * `src/documented.rs`:
    * the slot in `SLOTS` (87 → 88) and the new `LibraryWritten` /
      `LIBRARY_WRITTEN` table;
    * `Premise::BuiltinSlotCallbacks`, `BUILTIN_SLOT_CALLBACKS` and its
      statement;
    * `CT_VALIDATION` in `HANDSHAKE`, and two `DOCUMENTED` entries;
    * the CT phrase dropped from the `UNSTATED_SLOTS_STATEMENT`
      documentation.
  * `src/check.rs`:
    * `slot_writers_declared` accounts for library writers and refuses one
      that is also listed, or documented as a registration;
    * `library_writers` and `library_written_covered`, the latter called from
      `check_function`;
    * `ssl_ct_validation_cb` added to `FUNCTION_POINTER_TYPEDEFS`;
    * tests: see §4.
  * `doc-snapshots.json` (3 entries appended), `pinned/openssl-3.5.5.json`
    (2 prototypes added), `quirin-plugin.json` (2 bindings),
    `quirin-provider-settings.json` (regenerated by `contracts.py sync`),
    `contracts.lock` (§3).
* **`proof/`**
  * `QCore/PremiseFormula.lean`: `builtinSlotFormula` and
    `builtin_slot_formula_wf`.
  * `QCore/OpensslLibraryWrittenSlots.lean` and
    `AuditOpensslLibraryWrittenSlots.lean`: new.
  * `QCore/OpensslHandshakeSlots.lean`, `AuditOpensslHandshakeSlots.lean`:
    docstrings point at the new module.
  * `QCore.lean`: regenerated.
* **`crates/qcore-frontend/tests/premise_formula.rs`**: the new premise bound
  to `def builtinSlotFormula` on 4 declarations; the total is 112, up from
  108.
* **`crates/qcore-c-gateway/tests/`**:
  * `openssl_undeclared_handshake_callbacks.rs`: the setters and counts, and
    two new tests;
  * `openssl_unstated_callback_slots.rs`: the count, 79 → 80.
* **`docs/`**:
  * the spec, at C04.18.9's `#library` row, the OpenSSL premise list
    (C04.18) and the opaque-slot writers bullet (C04.19.3);
  * rule 12n, amended in place;
  * `docs/agents/gateway.md`, regenerated.

## 3. Lock and regeneration

**Order.** The regeneration ran in this worktree, with logs under `private/`:

| Step | Exit |
|---|---:|
| `providers/contracts.py sync` | 0 |
| `providers/package.py checkers` (build lane; refuses the stale lock, as expected) | 1 |
| `target/debug/quirin-audit pin --load-path providers/user-crates-load-path.json --crate quirin-provider-openssl --source-root docs/reports/archive/contracts-and-premises/openssl-provider-remaining-callees/evidence/fixture` | 0 |
| `providers/contracts.py sync` | 0 |
| `providers/package.py checkers` | see §6 |

**The `contracts.lock` diff** is exactly the predicted one:

* 2 entries added: `SSL_CTX_set_ct_validation_callback` and
  `SSL_set_ct_validation_callback`;
* 4 `contract_sha256`/`pinned_at` changes: `SSL_connect`,
  `SSL_do_handshake`, `SSL_read` and `SSL_write`;
* every other entry and top-level key unchanged.

`user-crates-load-path.json` is unchanged, since no module was added.

## 4. Theorems, binding and controls

**Lean** (`QCore.OpensslLibraryWrittenSlots`, 11 theorems, plus
`QCore.PremiseFormula.builtin_slot_formula_wf`; audit
`proof/AuditOpensslLibraryWrittenSlots.lean`):

* `a_library_writer_listed_as_a_writer_refuses`: a library writer (an entry
  registering nothing) listed as a writer refuses the slot. This is the
  follow-up's `a_library_written_slot_is_never_accepted`.
* `a_named_function_is_accounted_for`, `an_unaccounted_name_refuses`,
  `a_library_writer_no_longer_named_refuses`: the NAME list equals writers,
  not-writers and library writers.
* `a_library_written_invocation_needs_the_premise`,
  `dropping_the_premise_refuses`: a declaration stating a library-written
  slot passes only with `openssl_builtin_slot_callbacks`.
* `the_premise_needs_a_library_written_invocation`,
  `a_premise_without_a_library_written_slot_refuses`: the premise is never
  vacuous.
* `eval_builtinSlot`: what the formula states, over the model of C04.18.9.
* `a_slot_value_is_a_candidate_or_inert`: with the premise, every value of
  the slot is a candidate the run decides or inert, when candidates and
  library values exhaust what the slot holds.
* `stating_the_library_written_slot_never_improves_a_verdict`.

Axioms are within `propext`, `Classical.choice` and `Quot.sound`
(`private/lean-2.log`).

**Binding.** `crates/qcore-frontend/tests/premise_formula.rs` checks that
the four clauses parse to the tree of `def builtinSlotFormula`. The checker
functions are pinned by the crate tests.

**Checker controls** (`a_drifted_library_written_slot_reading_is_refused`):

* the slot is accepted as landed;
* the library writers are neither declared nor documented;
* exactly the four calls state the slot and name the premise, and
  `SSL_shutdown` does neither;
* refused: the premise dropped from `SSL_write`; the premise on
  `SSL_get_error`; a page that stops naming `SSL_CTX_enable_ct`; a page
  naming a further, unaccounted writer.

`a_multi_slot_writer_writes_each_slot` now accepts the CT slot. The
prose-premise test counts 112 refusals, up from 108.

**Gateway tests** (Clang). The fixtures use only `int`, pointers and opaque
structs, so they read the same under LLP64:

* `the_crate_states_every_handshake_slot`: the two setters' registrations,
  80 invocations with the CT key on each I/O call, none on `SSL_shutdown`,
  and no declaration of the library writers.
* `the_ct_validation_slot_is_decided_over_its_setters`:
  * an identity candidate through either setter decides `write_some`;
  * so does a run whose only write is `SSL_CTX_enable_ct`, over the empty
    set, the library's value resting on the published premise;
  * an uncontracted candidate through either setter refuses `write_some`
    with `callback-uncontracted`, naming it and the key;
  * `shut` reads no CT candidate.
* `the_ct_validation_slot_no_declaration_registers_refuses`: without
  `ssl_handshake_setters.qv` the key is undecided and `write_some` refuses
  with `no declaration registers`.

## 5. Verdict movement

**Pinned routes.** No pinned route loads the OpenSSL crate (user load path
only), and no gateway code changed, so there is no move. The prediction's
block is `none` on corpus, system and slice.

**Opt-in `current` run.** Not run by this card. The shared queue was hours
deep, and the integrator's arbiter is `quirin-audit measure --declared`.

**Locks and pins.**

* `scripts/gateway_verdicts.py check --base 7990ad584` exits 0: 16 locks,
  315 suites.
* Both touched gateway suites are allowlisted legacy suites. No pinned
  verdict flipped. Only declaration counts (79 → 80) moved, and new tests
  were added.

**Rows.** The new slot cannot move a row.

* No unit of the pinned Fluent Bit checkout calls a CT setter or
  `*_enable_ct`, or names the token `ct_validation_callback`. So the slot's
  set is empty and closed, and the member pre-pass reads nothing new.
* An I/O row reaching the slot decides it over that empty set: one more
  identity decision, never an improvement (Lean above).

## 6. Gate

The targeted checks ran before the scoped gate; the gate's record follows them.

| Command | Exit | Counts / record |
|---|---:|---|
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-openssl --locked --offline` | 0 | 28 unit + 2 integration passed |
| `gate_slot.py lean -- gate_lean.py --module QCore.OpensslLibraryWrittenSlots --audit AuditOpensslLibraryWrittenSlots.lean` | 0 | 1 audit, `private/lean-2.log` |
| `python3 scripts/gateway_verdicts.py check --base 7990ad584` | 0 | 16 locks, 315 suites |
| `rustfmt --check --edition 2024` (touched files) | 0 | |
| `providers/contracts.py check` | 0 | `private/check-1.log` |
| `providers/package.py checkers` (after the pin, build lane) | 0 | `private/pkg-2.log` |
| `cargo test -p qcore-frontend --test premise_formula -p qcore-c-gateway --test openssl_undeclared_handshake_callbacks --test openssl_unstated_callback_slots` (short lane) | 0 | 13, 35, 8 passed; `private/targeted-1.log` |
| Windows-target Clippy (`--target x86_64-pc-windows-msvc`): `-p qcore-c-gateway -p qcore-frontend --all-targets`; provider `-p quirin-provider-openssl --all-targets` | 0, 0 | `private/winclippy-{1,2}.log` |
| LLP64 fixture scan over the card's test files (plain and `--strict`) | 0, 0 | 0 counted |
| `apply_amendments.py ... --check`, `check_report_hygiene.py` | 0, 0 | |

**Scoped gate.** `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 7990ad584 --out private/gate`, at tip `ec287a1a1` (Clang 21, Lean
4.35.0). It exited 0 with 14 steps passed (`private/gate-1.log`,
`private/gate/gate.json`):

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (12 packages), provider fmt, provider clippy | 0 | `third_party/libevent` at `d82464a27` |
| Lean (all) | 0 | 661 audits |
| Python suite | 0 | 933 tests |
| provider package build, verify-all, verify `qcore.libevent` | 0, 0, 0 | 5 packages verified |
| Rust suite (scoped, 12 packages) | 0 | 723 units, 755 summaries; 9672 passed, 0 failed, 24 ignored, 152 filtered |
| provider tests | 0 | 82 summaries; 225 passed, 0 failed, 1 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

## 7. Findings, follow-ups, conflicts

**Findings.**

* **The disable macros name no declared function.** The pinned 3.5.5
  `openssl/ssl.h` defines `SSL_disable_ct(s)` as
  `SSL_set_validation_callback(...)` and `SSL_CTX_disable_ct` as
  `SSL_CTX_set_validation_callback(...)`. Neither function is declared, and
  the source defines only the `_ct_` setters. So a unit calling a disable
  macro calls an undeclared function, which the gateway already refuses. The
  macros are recorded as not-writers.
* **The CT callback's NULL arguments.** It may get `scts` NULL (`ct_strict`
  guards `scts != NULL`) and `arg` NULL (the enable calls pass NULL). No
  page states either, so both are `_`. Appended to
  CALLBACK-UNSET-ARGUMENT-NULL.

**Follow-ups** ([`integration-amendments.json`](integration-amendments.json)):

* retires OPENSSL-CT-VALIDATION-LIBRARY-WRITER;
* appends to CALLBACK-UNSET-ARGUMENT-NULL;
* registers OPENSSL-CT-ENABLE-DECLARATIONS: `SSL_CTX_enable_ct` and
  `SSL_enable_ct` stay undeclared, so a function calling one stays `Unknown`
  on that call.

**Files likely to conflict** with FQ-31 (OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS):

* `providers/quirin-provider-openssl/contracts/openssl/ssl_io.qv`: the four
  handshake declarations and the unstated-premise prose;
* `src/documented.rs`: `HANDSHAKE`, the `UNSTATED_SLOTS_STATEMENT`
  documentation, the `Premise` enum;
* `src/check.rs`: imports, `expected_clauses`, the prose test's count;
* `contracts.lock`. Regenerate it in §3's order on the merged tree; the
  digests of the four calls then change again;
* the I/O invocation counts in both gateway suites. Each card adds its own:
  80 here, plus FQ-31's;
* `crates/qcore-frontend/tests/premise_formula.rs`: the per-name table and
  the total, if FQ-31 adds a premise clause;
* rule 12n's premise paragraph, the spec's OpenSSL premise list, and the
  generated `docs/agents/gateway.md` and `proof/QCore.lean`. Rerun the
  generators.
