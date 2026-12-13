# FL-03: W44-CALLEE-NO-CORPUS-BODY, OpenSSL slice

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FL-03, follow-up `W44-CALLEE-NO-CORPUS-BODY` (effort L,
triaged by FT-2). Base `56f0bf31b`, semantic commit `28ab7a973`. Fluent Bit
046accf6 (prepared tree `private/fb-046accf6`, read only).

**Increment.** The two OpenSSL callees that no analysed unit defines and
whose manual pages and 3.5.5 bodies state a custody-neutral reading are now
declared in `quirin-provider-openssl`: `SSL_CTX_check_private_key`
(`openssl/ssl_ctx.qv`, documented 1.0.2) and `X509_NAME_cmp`
(`openssl/x509_store.qv`, documented 1.1.1). Both are flexible. Every
argument is borrowed, no custody is returned, and neither names a premise,
because neither creates, copies nor frees an object of an ex_data class at
3.5.5. `RAND_priv_bytes` is the only OpenSSL callee that blocks a row
alone (`rd_rand_bytes_by_ossl`). An earlier session drafted it, and this
card withdraws it fail-closed. Like `RAND_bytes`, which
MISSING-CONTRACTS-53 refused, it calls the `bytes()` of a global
application `RAND_METHOD` when one is installed
(`crypto/rand/rand_lib.c:444-452` at 3.5.5), and no premise names that.
No analyser, gateway or Lean code changes, so no rule and no Lean parity
is due. Measured on opt-in `current` at base and tip, no row's status moves
(1,163 Safe, 7 Pending, 3,613 Unknown and 21 Unsafe at both revisions).
The two declared callees' leaves leave their three rows, and every one
of those rows keeps other refusals (§5).

## 1. Scope: why this slice

The follow-up is large (effort L). The common brief's "Large follow-ups"
rule asks for one sound slice, end to end. W44-CALLEE-REMAINDER's tip
re-count ([its recount-tip.json](../w44-callee-remainder/artifacts/recount-tip.json))
attributes 17 opt-in no-body callees (33 leaves) to
`quirin-provider-openssl` and none on fluent-bit-system:

| Callee | Leaves | Rows blocked alone | Disposition here |
|---|---|---|---|
| `RAND_priv_bytes` | 1 | 1 (`rdrand.c::rd_rand_bytes_by_ossl`) | **withdrawn**: global application `RAND_METHOD` (§3) |
| `SSL_CTX_check_private_key` | 1 | 0 | **declared** |
| `X509_NAME_cmp` | 1 | 0 | **declared** |
| `OPENSSL_sk_pop_free` | 10 | 0 | open: calls the caller's free function on every element |
| `BIO_new_mem_buf` | 5 | 0 | open: refused by MISSING-CONTRACTS-53 (the BIO retains `buf`; C04.14.2 admits `result` as a holder only beside a nonnull owned result) |
| `BIO_ctrl`, `SSL_ctrl`, `SSL_CTX_ctrl` | 2, 1, 2 | 0 | open: the command selects the effect (value-dependent) |
| `X509_NAME_oneline` | 2 | 0 | open: the result is a fresh allocation when `buf` is NULL and `buf` otherwise |
| `ERR_get_error_all`, `ERR_peek_last_error_all` | 1, 1 | 0 | open: write interior pointers of the error queue to out slots |
| `CRYPTO_free`, `SSL_set_fd`, `SSL_certs_clear`, `SSL_CTX_use_cert_and_key`, `X509_OBJECT_get0_X509`, `X509_STORE_add_cert` | 1 each | 0 | open: frees or replaces objects (free audit and teardown statements needed); `X509_OBJECT_get0_X509` is a getter not yet read against a manual page; `X509_STORE_add_cert` is declared since MISSING-CONTRACTS-53 and its leaf is a stale count |

The slice is the two callees that can be declared truthfully in the
existing vocabulary and the crate's existing statements. The sole blocker
is not one of them (§3).

## 2. Declared

Each reading is in the comment above its declaration.

| Function | Module | Page (series) | Bound | Statement | Body read at 3.5.5 |
|---|---|---|---|---|---|
| `SSL_CTX_check_private_key` | `ssl_ctx.qv` | `SSL_CTX_use_certificate` (3.5, 1.1.1, 1.0.2) | `documented "1.0.2"` (no HISTORY entry) | `ctx` borrowed, none | `ssl/ssl_lib.c:2058-2069` reads the context's certificate and key; `crypto/x509/x509_cmp.c:392-424` compares them with `EVP_PKEY_eq`; `X509_PUBKEY_get0` (`crypto/x509/x_pubkey.c:457-471`) returns the cached key and decodes nothing |
| `X509_NAME_cmp` | `x509_store.qv` | `X509_cmp` (3.5, 1.1.1; the 1.0.2 page is a 404) | `documented "1.1.1"` (no HISTORY) | `a`, `b` borrowed, none | `crypto/x509/x509_cmp.c:255-288` refreshes each name's cached canonical encoding inside the name and compares the encodings |

Neither function creates, copies or frees an object of an ex_data class.
`EVP_PKEY_eq`'s cross-export (`crypto/evp/p_lib.c:256-316` and 1897-2074)
creates key data and an `EVP_PKEY_CTX`, and neither has an ex_data class.
So no premise is named, `EX_DATA_AUDIT` gains no reading, and the pinned
premise counts (`check.rs` 108 / 31, `qcore-frontend`'s `premise_formula`
31 / 108) are unchanged. Both functions are `Plain` in `DOCUMENTED`.

The 3.5.5 sources were read from the public `openssl-3.5.5` tag. These
files were fetched to a scratch directory and are not committed:
`rand_lib.c` (SHA-256 `2752043691bc…`), `ssl_lib.c` (`b1158ad7301e…`),
`x509_cmp.c` (`2057f96b93ed…`), `x_pubkey.c` (`c535caff55c6…`) and
`p_lib.c` (`e179c4a8eddd…`).

**Evidence files** were produced by the crate's own tools:

- `doc-snapshots.json`: `X509_cmp` at 3.5 and 1.1.1, and the 1.0.2 404,
  were added with `fetch_docs.py --merge`. The `SSL_CTX_use_certificate`
  pages were already recorded. The earlier session's `RAND_bytes`
  snapshots were removed with the withdrawal.
- `pinned/openssl-3.5.5.json`: two prototypes were added.
  `pin_prototypes.py` over every pinned function regenerates the file
  byte for byte. The earlier session's `openssl/rand.h` header-list edit
  was reverted, because `rand.h` was already recorded as an included
  header.
- `quirin-plugin.json` and `quirin-provider-settings.json`: one checker
  binding and one view row per function. `quirin-audit plugin views`
  (through `providers/package.py checkers`) finds them current.
- `contracts.lock`: `quirin-audit pin --load-path
  providers/user-crates-load-path.json --source-root <1a9b0d532 tree>
  --crate quirin-provider-openssl` exits 0 with `0 pinned, 165 flexible`.
  The diff is two insertions (12 lines). The crate has no
  `contract-inventory.lock`, and `providers/contracts.py sync` writes
  nothing further. `check` exits 0, and so does `package.py checkers
  --audit-bin target/debug/quirin-audit`, including views and
  `pin --verify-contracts` on the user load path.

Hard invariant 5 holds: every provider file and the reviewed lock diff are
in the one semantic commit `28ab7a973`.

## 3. Withdrawn: `RAND_priv_bytes`

The earlier session declared `RAND_priv_bytes` in a new `openssl/rand.qv`.
That declaration borrowed `buf` and `num`, returned none and named
`openssl_ex_data_callbacks`. The body at 3.5.5 (`rand_lib.c:439-476`) runs
`RAND_get_rand_method()` first. When an application installs a method
other than the default, through `RAND_set_rand_method` or an engine's
default RAND, the call returns `meth->bytes(buf, num)`: a callback set
through a global, not a slot of an argument. When a random provider is
set (`RAND_set1_random_provider`, new in 3.5), the call runs that
provider's function instead. MISSING-CONTRACTS-53 refused `RAND_bytes`
for exactly this reason (its "Omissions" section, `rand_lib.c:482-490`). No premise
of the crate names a global method's functions, so the declaration would
read application code as inert, and it is withdrawn. This card removed
`rand.qv`, its binding, view rows, prototype, snapshots, its
`EX_DATA_AUDIT` and `DOCUMENTED` entries, and the raised premise counts.
`fl03_rand_priv_bytes_stays_uncontracted` pins the refusal.
`rd_rand_bytes_by_ossl` stays Unknown. What remains is the new follow-up
OPENSSL-GLOBAL-RAND-METHOD.

## 4. Controls

The controls are in
[`w44_openssl_slice.rs`](../../../crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/w44_openssl_slice.rs),
a module of the existing `cfl_mpack_external_declarations` target. There
is no new binary; the parent gains one `mod` line. The earlier session's
draft of this file did not compile against the gateway's API, so it was
rewritten in W44-CALLEE-REMAINDER's form. Each test runs over the
production modules:

- `fl03_every_declared_call_shape_is_safe`: the measured shapes
  (`src/tls/openssl.c:1117`, `rdkafka_ssl.c:1707`; `rdkafka_ssl.c:1133`)
  are Safe, and each certificate rechecks.
- `fl03_without_the_card_every_call_shape_is_refused_at_an_uncontracted_call`:
  with each module cut before the card's section, both shapes are refused
  at the uncontracted call.
- `fl03_a_borrowed_position_releases_nothing`: an owned allocation handed
  only to either function is still exactly one leak (Unsafe).
- `fl03_rand_priv_bytes_stays_uncontracted`: `rd_rand_bytes_by_ossl`'s
  loop is refused at the uncontracted `RAND_priv_bytes` with the card's
  modules loaded.

The four tests pass. The LLP64 scan over the card's test files exits 0
(0 counted). Size types are `__SIZE_TYPE__`, and every contract position
is a pointer or `int`.

## 5. Measurement

[scripts/measure.sh](scripts/measure.sh) is W44-CALLEE-REMAINDER's
`job.sh`, `build.sh` and `routes.sh` reduced to the one route this card
can move. It runs the opt-in `current --monkey-linked` route over Fluent
Bit 046accf6, using [scripts/opt-in-current.sh](scripts/opt-in-current.sh),
which is copied unchanged. Only that route loads
`quirin-provider-openssl`, through `providers/user-crates-load-path.json`.
The fluent-bit-system route loads no user crate, so this card cannot move
it, and it was not run. The pinned routes have no inputs on this host and
were not run.

Each revision is a `git archive` side tree: base `56f0bf31b` and tip
`28ab7a973`. Each tree installs its own checker packages; both
`checkers.exit` are 0. One release `quirin-audit` runs both trees. It was
built in the tip tree, and `git diff --stat 56f0bf31b 28ab7a973 --
'crates/*/src' compiler` is empty, so it is the same source at both
revisions. Both routes exit 0. The inputs' digests are in
[artifacts/digests.sha256](artifacts/digests.sha256).

| Route | Base `56f0bf31b` | Tip `28ab7a973` |
|---|---|---|
| opt-in current (Safe / Pending / Unknown / Unsafe) | 1,163 / 7 / 3,613 / 21 | 1,163 / 7 / 3,613 / 21 |
| `uncontracted function` leaves of the card's callees | `SSL_CTX_check_private_key` 1, `X509_NAME_cmp` 1, `RAND_priv_bytes` 1 | `RAND_priv_bytes` 1 |

No status moves ([artifacts/optin-moved.jsonl](artifacts/optin-moved.jsonl),
`moved.py` copied from W44-CALLEE-REMAINDER). Three rows change their
diagnostics or dependencies
([artifacts/optin-changed.txt](artifacts/optin-changed.txt),
[scripts/changed_rows.py](scripts/changed_rows.py)). All three stay
Unknown:

| Row | Removed | Rests on, at tip |
|---|---|---|
| `rdkafka_ssl.c::rd_kafka_ssl_cert_issuer_match` | the uncontracted `X509_NAME_cmp` in a branch condition | adds `X509_NAME_cmp` |
| `rdkafka_ssl.c::rd_kafka_ssl_set_certs` | the uncontracted `SSL_CTX_check_private_key` at `:1707`, and the `bio` (reference-dropped) and `store` (interior-borrow-ended) use reports on that same line | adds `SSL_CTX_check_private_key` |
| `monkey/tls/tls_openssl.c::tls_load_credentials` | "unmodeled call, aggregate or indirect access in branch condition" (the uncontracted `SSL_CTX_check_private_key`) | adds `SSL_CTX_check_private_key` |

In `rd_kafka_ssl_set_certs`, the two use reports that leave sit on
`:1707` only. At base, the uncontracted call there was read as touching
every live local. Declared, the call passes only `ctx`, so it uses neither
`bio` nor `store`. The same reports stand on every earlier line (`:1609`
to `:1658`), and the row keeps 155 diagnostics. No Safe row is lost and no
Unsafe is added. No row is blocked by either declared callee alone, as
W44-CALLEE-REMAINDER's re-count already showed (0 alone each), so no row
can become Pending or Safe. `rd_kafka_ssl_cert_issuer_match` would rest on
a user-crate declaration and so would be at most Pending.

This card committed no `PREDICTION.md`, and the common brief does not
ask for one.

## 6. What stays open

`W44-CALLEE-NO-CORPUS-BODY` is amended so that it names only what remains
(the amendment text in [integration-amendments.json](integration-amendments.json)).
The OpenSSL callees of §1 other than the two declared stay open. The two
new follow-ups below hold the reason this card met. Every non-OpenSSL
owner the entry already names is unchanged by this card: Fluent Bit
helpers refused by W44 or W46, libc refusals, builtins and `realloc`
(RUST-SIDE-CONTRACT-MIGRATION), and zlib, zstd and SASL, which have no
crate.

New follow-ups (registered):

- **OPENSSL-GLOBAL-RAND-METHOD.** `RAND_bytes` and `RAND_priv_bytes` run
  an application `RAND_METHOD` installed through a global, or a random
  provider set by `RAND_set1_random_provider`. Declaring either needs a
  premise that names those functions (a user decision on its form), or a
  statement that the run installs none. It blocks
  `rd_rand_bytes_by_ossl` alone.
- **OPENSSL-KEY-COMPARISON-METHOD-FUNCTIONS.** `X509_check_private_key`'s
  `EVP_PKEY_eq` runs the keys' `pub_cmp` and `param_cmp` (an ASN.1
  method, which an application can register with `EVP_PKEY_asn1_add0` and
  `EVP_PKEY_asn1_set_public`, or an engine's) or a key management's
  `match` (a loaded provider's). No statement of the crate names these
  non-teardown method functions. `SSL_CTX_use_certificate`, its file and
  chain variants and now `SSL_CTX_check_private_key` run them unstated.
  This is the crate's existing reading, recorded here rather than changed.

## 7. Findings

- The earlier headless session's draft would have been unsound
  (`RAND_priv_bytes`, §3), and its test module did not compile. Both are
  fixed here, and nothing from it was committed before this card's
  review.
- The `X509_STORE_add_cert` leaf in W44-CALLEE-REMAINDER's tip re-count
  is stale. MISSING-CONTRACTS-53 has declared it since, so a re-count at
  this base no longer lists it.

## 8. Files likely to conflict

- `providers/quirin-provider-openssl/contracts.lock`,
  `quirin-plugin.json`, `quirin-provider-settings.json`,
  `doc-snapshots.json`, `pinned/openssl-3.5.5.json` and `src/documented.rs`
  are generated or sorted tables that any OpenSSL card also edits. On a
  conflict, rerun the crate's tools and `quirin-audit pin`.
- `crates/qcore-c-gateway/tests/cfl_mpack_external_declarations.rs` gains
  one `mod` line.

## 9. Gates

These are the semantic commit `28ab7a973`'s gates. Each log is under the
card worktree's `private/`.

| Command | Exit | Counts / log |
|---|---|---|
| `env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate` (scoped; Lean step planned: none) | 0 | 18 steps passed; rust suite 299 units, 3,721 passed, 0 failed, 10 ignored; provider test 224 passed, 0 failed, 1 ignored; python 922 tests; `private/gate/gate.json` |
| `env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits passed; `private/lean-audits.log` |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-openssl` | 0 | 27 + 2 passed; `private/openssl-tests.log` |
| `cargo test -p qcore-c-gateway --test cfl_mpack_external_declarations fl03` | 0 | 4 passed; `private/gw-tests.log` |
| Windows-target clippy (`x86_64-pc-windows-msvc`, `-D warnings`): the OpenSSL crate (all targets) and the gateway test target | 0 / 0 | `private/win-clippy-{openssl,gw}.log` |
| `providers/contracts.py sync` / `check`; `providers/package.py checkers --audit-bin target/debug/quirin-audit` | 0 / 0 / 0 | `private/{sync,check,checkers}.log` |
| `quirin-audit pin --load-path providers/user-crates-load-path.json --source-root <1a9b0d532> --crate quirin-provider-openssl` | 0 | 0 pinned, 165 flexible; `private/pin-openssl.log` |
| LLP64 fixture scan over the card's test files | 0 | 0 counted |
| `scripts/measure.sh 56f0bf31b 28ab7a973` (opt-in current, base and tip) | 0 | both routes exit 0; `private/m/` |
| `apply_amendments.py --check`; `check_report_hygiene.py`; `build_docs_index.py` | 0 / 0 / 0 | |

