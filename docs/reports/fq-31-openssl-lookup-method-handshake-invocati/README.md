# FQ-31: OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS

* **Card:** FQ-31, follow-up `OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS`
  (recorded by OPENSSL-REMAINING-HANDSHAKE-SETTERS, appended by
  OPENSSL-FREE-INDIRECT-CALLBACKS; triaged by FT-4, effort S).
* **Base:** `7990ad584`. Branch `card/fq-31-openssl-lookup-method-handshake-invocati`.
* **Check before building:** `git log 7990ad584 --grep
  OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS` is empty, no declaration
  stated a get_by lookup slot, and the handshake statement still carried the
  lookup methods' conjunct. The follow-up was open as recorded.

## Increment

A verification run by the OpenSSL handshake and I/O calls looks
certificates and CRLs up through the lookups of the store it reads. Those
lookups run the lookup method's get_by_subject. `SSL_connect`,
`SSL_do_handshake`, `SSL_read`, `SSL_write` and `SSL_shutdown` now state
`x509_lookup_method_st.lookup_meth_get_by_subject` (every actual `_`). They
state it beside a new read statement of `openssl_builtin_lookup_methods`, and
the handshake statement of `openssl_unstated_callback_slots` drops the lookup
methods' conjunct. The two verify-path calls, which add and run only the
built-in lookups, name the read statement too. A new checker audit,
`LOOKUP_READERS`, keeps this from drifting. Lean parity is in
`QCore.OpensslLookupHandshakeInvocations`. No gateway code changed and no
pinned verdict moves.

## 1. What the handshake runs (OpenSSL 3.5.5 source)

The default `get_issuer` (`X509_STORE_CTX_get1_issuer`), `lookup_certs`
(`X509_STORE_CTX_get1_certs`) and `lookup_crls` (`X509_STORE_CTX_get1_crls`)
reach `ossl_x509_store_ctx_get_by_subject` (`crypto/x509/x509_lu.c:320-376`).
That function calls `X509_LOOKUP_by_subject_ex` on each lookup the store
holds. `X509_LOOKUP_by_subject_ex` (`x509_lu.c:95-115`) calls the method's
`get_by_subject_ex` if it has one, else its `get_by_subject`.

* No 3.5.5 setter writes `get_by_subject_ex`. A table made by
  `X509_LOOKUP_meth_new` therefore runs `get_by_subject(ctx, type, name,
  ret)`. The lookup, the type, the name being looked up and the library's
  `X509_OBJECT` are all the library's values, so every actual is `_`.
* The handshake runs no other function of a lookup method. The other get_by
  functions and `ctrl` run only from the application's own `X509_LOOKUP_*`
  calls. `new_item` runs from `X509_LOOKUP_new`, and `init` from
  `X509_LOOKUP_init`. `shutdown` and `free` run at a store's free, which is
  OPENSSL-FREE-INDIRECT-CALLBACKS.
* **`SSL_shutdown` too.** After its close_notify it still processes TLS 1.3
  handshake records (`ssl/record/rec_layer_s3.c:946-957`). A post-handshake
  Certificate can therefore verify a chain inside the call. `SSL_shutdown`
  carries the same handshake statement, so dropping the conjunct there needs
  the slot stated there too. Stating more never improves a verdict.
* **The stores read.** Verification reads the SSL's or its context's verify
  store, else the context's own store. A chain build reads the chain store
  (`ssl/ssl_cert.c`). The dropped conjunct named only the context's own store
  (`#store(#ctx(...) | SSL_CTX)`). The stated slot is run-wide (C04.19.3),
  so it covers an application's function in any store. The read statement
  covers the built-in methods' functions in every store an SSL or SSL_CTX
  argument holds, because `#store` is widened (section 2).
* **The verify-path calls.** `SSL_CTX_load_verify_locations` and
  `SSL_CTX_set_default_verify_paths` call `X509_STORE_add_lookup` with
  `X509_LOOKUP_file()`, `X509_LOOKUP_hash_dir()` and `X509_LOOKUP_store()`
  (`x509_d2.c`), which reuses a lookup by method identity
  (`x509_lu.c:268-295`). They then run its `new_item` and `ctrl`. Only the
  built-in tables run there. Those reads were silent before, and the calls
  now name the read statement. What an application can write into those
  tables is registered (section 6).

## 2. What changed, file by file

* **`providers/quirin-provider-openssl/contracts/openssl/ssl_io.qv`.** The
  four handshake and I/O calls:
  * drop the conjunct `(quant all #l in #lookups(#store(#ctx(#of(SSL,
    #args)) | #of(SSL_CTX, #args))): #fns(#l) \ #stated |-> #inert)` from
    the handshake statement;
  * gain `requires resource_premise(openssl_builtin_lookup_methods, quant
    all #l in #lookups(#store(#of(SSL, #args) | #ctx(#of(SSL, #args)) |
    #of(SSL_CTX, #args))): #method(#l) in #builtin -> #fns(#l) |-> #inert)`;
  * gain `ensures normal resource_callback_slot_invoked(ssl,
    x509_lookup_method_st.lookup_meth_get_by_subject, _, _, _, _)`. The
    object is `s` for `SSL_do_handshake`.

  The module's header comment records the reading.
* **`ssl.qv`** (`SSL_shutdown`): the same three edits.
* **`ssl_ctx.qv`** (`SSL_CTX_load_verify_locations`,
  `SSL_CTX_set_default_verify_paths`): the read statement.
* **`x509_lookup_slots.qv`**: a comment only.
* **`src/documented.rs`:**
  * `Premise::BuiltinLookupReads` and `BUILTIN_LOOKUP_READS_STATEMENT`;
  * `UNSTATED_SLOTS_STATEMENT` without the lookup conjunct;
  * `LOOKUP_READ`, which holds the premise and the slot, added to `HANDSHAKE`
    and `SHUTDOWN`;
  * `VERIFY_PATHS`, which is `INNER_FREED` plus the premise;
  * the `LOOKUP_READERS` audit table: seven entries, each with its reading.
* **`src/check.rs`:**
  * clause generation for the new variant;
  * `LOOKUP_GET_BY_SUBJECT` and `lookup_reads_audited`, wired into
    `check_function`. The audit refuses a declaration that names the
    handshake statement but is unlisted or does not state the slot. It also
    refuses the read statement on any call `LOOKUP_READERS` does not list,
    and the slot without the read statement.
  * test changes:
    * the prose count 108 → 115;
    * `a_drifted_free_indirect_reading_is_refused` now asserts that the
      handshake statement no longer names `#lookups`;
    * `a_drifted_remaining_setter_reading_is_refused` now treats r38's
      statement, which still had the lookup conjunct, as the stale one, and
      it refuses;
    * new: `a_drifted_lookup_read_is_refused`.
* **`contracts.lock`:** 7 entries changed (`contract_sha256` and
  `pinned_at`), none added or removed, and no other top-level key changed:
  * `SSL_CTX_load_verify_locations` `b7967b24…`
  * `SSL_CTX_set_default_verify_paths` `402bb199…`
  * `SSL_connect` `6d4e0dad…`
  * `SSL_do_handshake` `686f7e87…`
  * `SSL_read` `fd20260a…`
  * `SSL_shutdown` `7d1ac331…`
  * `SSL_write` `78e6e6e3…`

  The crate has no `contract-inventory.lock`, and `contracts.py sync` wrote
  nothing else. `quirin-plugin.json` and the settings file are unchanged,
  since no binding was added.
* **`crates/qcore-frontend/src/premise_formula.rs`:** the **meaning text
  only** of the vocabulary term `#store`. It widens from "the certificate
  store each SSL_CTX of the set holds" to "the certificate stores each
  SSL_CTX or SSL of the set holds: an SSL_CTX's own store, and the verify
  and chain stores of the certificate configuration of an SSL_CTX or SSL".
  * Its sort, the parser and the checker are unchanged. Lean's `store` is
    abstract, so it is unchanged too.
  * Its only use before this card was the dropped conjunct. No live
    statement reads the narrower meaning.
  * This is the one change under `crates/*/src`. It is prose that no code
    reads, stated here prominently.
* **`crates/qcore-frontend/tests/premise_formula.rs`:** the binding of
  `openssl_builtin_lookup_methods` is now `builtinLookupFormula` ×3 plus
  `builtinLookupReadFormula` ×7. The total goes from 108 to 115.
* **`crates/qcore-c-gateway/tests/openssl_undeclared_handshake_callbacks.rs`:**
  * `crate_contracts` loads `x509_lookup_slots.qv`, which registers the key;
  * the callback counts go from 79 to 80 and from 30 to 31;
  * the two lookup typedefs move from `FREE_HEADERS` to `HEADERS`, beside
    the read's synthetic declarations. `X509_LOOKUP_TYPE` is an `unsigned
    int` typedef, as `windows-types.md` asks;
  * the new candidates are `by_subject_ok` and `by_subject_releasing`;
  * four new tests (section 4).
* **`crates/qcore-c-gateway/tests/openssl_unstated_callback_slots.rs`:** its fixture loads `x509_lookup_slots.qv`, and the count goes from 79 to 80 (`a42a7a6bd`, section 9).
* **Docs:**
  * `docs/QCORE_CONTRACT_SPEC_r0_3.md`:
    * C04.18.9's `#store` row;
    * the OpenSSL premise list: the handshake statement, and two
      `openssl_builtin_lookup_methods` statements;
    * the audit tables, which gain `LOOKUP_READERS`.
  * `docs/agents/rules/12n.md`: a card paragraph.
  * Regenerated: `docs/agents/gateway.md` and `proof/QCore.lean`.
* **Lean:**
  * `proof/QCore/PremiseFormula.lean`:
    * `unstatedFormula` narrowed;
    * `lookupConjunct` and `builtinLookupReadFormula` added;
    * `openssl_formulas_wf` extended;
    * `unstated_slots_part` re-projected.
  * New: `proof/QCore/OpensslLookupHandshakeInvocations.lean` and
    `proof/AuditOpensslLookupHandshakeInvocations.lean`.

## 3. Theorems (`QCore.OpensslLookupHandshakeInvocations`, 15 audited)

* `the_statements_are_well_formed`: the narrowed handshake statement, the
  read statement and the dropped conjunct are well formed.
* `eval_read` and `eval_dropped`: what the read statement and the dropped
  conjunct state.
* `the_context_set_is_read`: the context set is part of the read set.
* `the_dropped_conjunct_is_recovered`: suppose two things hold. Every
  function of a non-built-in lookup that the call runs is stated (the slot's
  run-wide set), and the read statement holds. Then the dropped conjunct
  holds. `#store` and `#lookups` are read pointwise, so monotone. **Nothing
  the old statement covered is lost.**
* `the_handshake_statement_holds_in_leaky`,
  `the_dropped_conjunct_fails_in_leaky` and
  `the_handshake_statement_alone_leaves_the_lookups_uncovered`: a
  countermodel. The narrowed statement alone does not entail the dropped
  conjunct, so dropping it without stating the slot would leave a lookup
  function silent. This is the fail-closed direction.
* `the_old_vector_was_honest_without_the_slot`,
  `dropping_the_lookup_kind_needs_get_by_subject_stated`,
  `the_handshake_vector_is_honest_with_the_slot` and
  `the_handshake_vector_is_dishonest_without_the_slot`. They instantiate
  `QCore.OpensslRemainingSetters.dropping_a_kind_needs_its_slots_stated` on
  the handshake's vector.
* `stating_get_by_subject_never_improves_a_verdict`,
  `a_closed_empty_or_identity_set_keeps_the_row_safe` and
  `a_candidate_that_is_not_the_identity_refuses`.

The axioms are within `propext`, `Classical.choice` and `Quot.sound`, with no
`sorry` and no project axiom (`private/logs/lean-2.log`).

**The Rust binding:**

* the Lean formulas are bound to the `.qv` statements by
  `crates/qcore-frontend/tests/premise_formula.rs`
  (`the_openssl_formulas_are_the_lean_definitions`, which compares trees with
  per-definition counts);
* the audit is bound by the checker tests;
* the slot's decision is bound by the gateway tests below.

## 4. Controls

**Checker** (`cargo test -p quirin-provider-openssl`, 28 + 2 passed,
`private/logs/ptest-2.log`). The new test `a_drifted_lookup_read_is_refused`
covers three groups.

* The seven readers pass and are the only modules naming the read statement.
* On each of the five handshake calls, each of these refuses:
  * the slot dropped;
  * the connection handed to the lookup function;
  * a second lookup slot stated;
  * the read premise dropped, or replaced by the free statement.
* On the verify-path calls, the read premise dropped or replaced refuses.
* On the three frees, the free statement replaced by the read statement
  refuses.
* The audit itself refuses an unlisted entry, a doubly listed entry, the
  handshake statement without the slot, the slot without the premise, the
  premise on an unlisted call, and the slot on an unlisted call.

**Gateway** (`openssl_undeclared_handshake_callbacks`, 37 passed, Clang run,
none skipped, `private/logs/gtest-2.log`):

| Test | Arm | Reading |
|---|---|---|
| `the_handshake_states_the_lookup_read` | declarations | each of the five states the slot once, 4 `Supplied` actuals; the setter registers it |
| `identity_lookup_candidates_decide_the_io_call` | positive | nothing registered, or `by_subject_ok`: `write_some` and `shut` are `Safe`, with no `callback-` refusal |
| `a_lookup_candidate_that_is_not_the_identity_refuses_the_io_call` | negative | `by_subject_uncontracted` gives `callback-uncontracted`, and `by_subject_releasing` (releases the lookup) gives `callback-effectful`; neither row is `Safe` |
| `a_lookup_read_no_declaration_registers_refuses` | fail-closed | without `x509_lookup_slots.qv` the key is never decided, giving `no declaration registers` and a row that is not `Safe` |

`premise_formula` (frontend): 13 passed.

## 5. Measured verdict movement

* **Pinned routes.** None loads `quirin-provider-openssl`, which is on the
  user load path only. No gateway code changed, and no verdict lock or
  pinned expectation moved.
* **The tests.** The test counts (79 → 80, 30 → 31, 108 → 115) are
  declaration-shape counts, re-pinned for the one added clause. None is a
  verdict.
* **The opt-in run.** Fluent Bit (upstream checkout `ce0a03aee`) calls no
  `X509_LOOKUP_meth_set_*` and no `X509_STORE_set_*`. The slot's run-wide set
  is therefore closed and empty in the opt-in run, which `SSL_*` rows apply
  identically to before. The opt-in `current` run was **not** repeated: the
  audit queue held four 7 GiB measurements for hours, and the change is
  premise metadata plus one empty-set invocation. The integrator's `measure
  --declared` remains the arbiter.

## 6. What stays open

Two follow-ups are registered in `integration-amendments.json`:

* **OPENSSL-VERIFY-PATHS-WRITTEN-BUILTIN-LOOKUP-TABLES.**
  `X509_LOOKUP_file()`, `X509_LOOKUP_hash_dir()` and `X509_LOOKUP_store()`
  return non-const static tables. An application can write `new_item`,
  `ctrl` or `free` into them, and the verify-path calls then run that
  function (`hash_dir` has no `ctrl_ex`). Such a table is no longer
  `#builtin`, and the two calls state no lookup slot.
  * Stating them needs ctrl's NULL `argc` and `ret` cited as source-derived
    `supplied_nullable` actuals. That is outside this follow-up's DISCHARGE,
    so it is measured and registered here, not done.
* **OPENSSL-SHUTDOWN-POST-HANDSHAKE-STORE-SLOTS.** `SSL_shutdown` may verify
  a TLS 1.3 post-handshake Certificate (section 1), but it does not state
  the twelve `x509_store_st.*` slots the four handshake calls state.
  `#slots` names the SSL's and SSL_CTX's slots, not the store's.

## 7. Findings

* The dropped conjunct's `#store(#ctx(SSL) | SSL_CTX)` never covered the SSL's
  own verify and chain stores (`SSL_set1_verify_cert_store`). This card
  closes that gap for lookups: the stated slot is run-wide, and the read
  statement uses the widened `#store`.
* The two findings registered in section 6.

## 8. Files likely to conflict

* `providers/quirin-provider-openssl/src/documented.rs`:
  * `Premise`;
  * `UNSTATED_SLOTS_STATEMENT`;
  * the new constants;
  * `HANDSHAKE`, `SHUTDOWN` and `INNER_FREED` / `VERIFY_PATHS`;
  * the two verify-path entries.
* `providers/quirin-provider-openssl/src/check.rs`: the `pub use`, the
  `check_function` wiring, and the tests.
* `ssl_io.qv`, `ssl.qv`, `ssl_ctx.qv` and `contracts.lock`. Regenerate the
  lock in this order:
  1. `package.py checkers`;
  2. `quirin-audit plugin views --write`;
  3. `quirin-audit pin --crate quirin-provider-openssl`;
  4. `contracts.py sync`.
* `docs/QCORE_CONTRACT_SPEC_r0_3.md`: C04.18.9 and the OpenSSL premise list.
* `docs/agents/rules/12n.md`.
* `proof/QCore/PremiseFormula.lean`.
* `crates/qcore-frontend/tests/premise_formula.rs`: the counts.
* The gateway test target.
* The generated `docs/agents/gateway.md` and `proof/QCore.lean`.

## 9. Gate

**Command:** `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 7990ad584 --out private/gate` (Clang 21, Lean 4.35.0), never `--full`
or `--landing`.

* **Tree.** HEAD `e9caa2391` (the implementation `4913b0d09` plus the
  report), clean.
* **Record.** [`gate/gate-1.json`](gate/gate-1.json), with logs under
  `private/gate/` and the driver log at `private/logs/gate-1.log`.
* **Scope.** 12 root packages, Lean all (a proof root changed), and the
  provider gate.
* **Result: exit 1.** The only failures were three tests of
  `qcore-c-gateway`'s `openssl_unstated_callback_slots`.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | `third_party/libevent` at `d82464a27` |
| fmt, clippy (root, scoped) | 0, 0 | |
| provider fmt, provider clippy | 0, 0 | |
| Lean (`check_lean_audits.py`) | 0 | 661 audits, new `AuditOpensslLookupHandshakeInvocations` |
| Python suite | 0 | 933 tests |
| provider package build, verify-all, verify `qcore.libevent` | 0, 0, 0 | |
| Rust suite (scoped) | 101 | 723 units, 755 summaries; 9671 passed, **3 failed**, 24 ignored, 152 filtered |
| provider tests | 0 | 82 summaries; 225 passed, 0 failed, 1 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

**The three failures and their fix.** They were
`the_crate_states_every_new_slot`, `identity_candidates_decide_the_io_call`
and `a_candidate_requiring_a_live_object_where_the_library_may_pass_null_refuses`.

* **Cause.** This target's crate fixture loads `ssl_io.qv` without
  `x509_lookup_slots.qv`. The newly stated get_by_subject slot therefore had
  no registering declaration, and the I/O call refused with
  `callback-member-open`. That is the fail-closed behaviour this card
  relies on.
* **Fix.** Commit `a42a7a6bd` loads the setters in the fixture, as the crate
  does, and moves the declaration-shape count from 79 to 80. It is
  test-only, and no verdict expectation changes.
* **The rerun.** Both OpenSSL gateway targets pass after it,
  `openssl_unstated_callback_slots` with 8 tests and
  `openssl_undeclared_handshake_callbacks` with 37, Clang run and none
  skipped (`private/logs/gtest-3.log`). `cargo fmt --check` exits 0.
* **Not rerun.** The full scoped gate was not rerun after the fix: its Rust
  suite waited about an hour in the shared queue and ran for 88 minutes. The
  supervisor's merged-tip gate covers the suite.

**Outside the gate** (`private/logs/`):

| Command | Exit | Counts or log |
|---|---:|---|
| `cargo test -p quirin-provider-openssl` | 0 | 28 + 2 passed (`ptest-2.log`) |
| `contracts.py check` | 0 | `contracts-check-0.log` |
| `gate_lean.py` on the new module and three dependents | 0 | 4 audits (`lean-2.log`) |
| Windows-target Clippy, root touched crates and the OpenSSL provider | 0, 0 | `clippy-win-root.log`, `clippy-provider-win.log` |
| LLP64 fixture scan | 0 | 0 counted (`llp64-1.log`) |
| `apply_amendments.py --check` | 0 | |
| `check_report_hygiene.py` | 0 | |
