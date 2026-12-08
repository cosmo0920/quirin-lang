# MISSING-CONTRACTS-53-OPENSSL-ERR-BN-PROVIDER

USER DECISION 2026-12-04: work the remaining queue rows five at a time (this
is batch r132). This card is queue row **#53** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md):
OpenSSL error queue, BIGNUM/RSA and provider loading, in the user crate
`quirin-provider-openssl`. The base is `36efb14d0`. The card changes no
analyser code, no rule and no Lean; outside the crate it raises one pinned
test count (`crates/qcore-frontend/tests/premise_formula.rs`).

## Increment

**MISSING-CONTRACTS-53-OPENSSL-ERR-BN-PROVIDER** (USER DECISION 2026-12-04; queue row #53; [report](../../reports/missing-contracts-53-openssl-err-bn-provider/README.md)). The user crate `quirin-provider-openssl` declares six of the row's ten OpenSSL functions in its own form. Each declaration is flexible, takes its version range from the official manual page's HISTORY, is cross-checked against the pinned OpenSSL 3.5.5 prototype, and is bound to the `openssl-check` checker. Each is loaded only through `providers/user-crates-load-path.json`, so a caller is at most Pending. `ERR_get_error` (`err.qv`, documented 1.0.2) pops the thread's error queue and takes no custody. `BN_free` (new family module `bn.qv`, documented 1.0.2) is `resource_released(a, nullable)`: it frees the digit array and, for every BIGNUM a caller can hold (each constructor sets `BN_FLG_MALLOCED`), the structure (`bn_lib.c:224-232` at 3.5.5). `EVP_md5` (`evp_digest.qv`) returns a static table, as `EVP_sha256` does. `EVP_default_properties_is_fips_enabled` (`init.qv`, since 3.0.0) borrows `libctx`. It loads the default configuration first, so it names `openssl_ex_data_callbacks`, as `OPENSSL_init_ssl` does. `SSL_state_string_long` (`ssl_io.qv`) borrows `s` and returns a literal. `X509_STORE_add_cert` (`x509_store.qv`, documented 1.1.1) borrows both arguments: the store takes its own reference. Four functions are omitted fail-closed. `OSSL_PROVIDER_try_load` runs a loaded provider module's init function, which no premise states, and its counted result's release `OSSL_PROVIDER_unload` is in the same position. `BIO_new_mem_buf` returns a BIO that retains `buf`, but C04.14.2 admits `result` as a holder only beside a nonnull owned result. `RAND_bytes` calls a global application `RAND_METHOD` (`rand_lib.c:482-490`). `OPENSSL_thread_stop` runs the providers' thread-stop handlers. The crate's evidence files were extended by its own scripts. `fetch_docs.py --merge` added 9 page snapshots. `pin_prototypes.py` added 6 prototypes; every existing prototype and header digest is unchanged. The audits `FREE_AUDIT` and `EX_DATA_AUDIT` gained one and two readings, and the pinned premise counts were raised in the crate's `check.rs` (premise clauses 108, ex_data `Runs` 31) and in `qcore-frontend`'s `premise_formula` test (31 ex_data clauses, 108 in all). `quirin-audit pin` reports 163 flexible (6 added, no other entry changed). `contracts.py sync`/`check` exit 0. The read-only pin checks at `66910c10`, `046accf6` and `6d12f29c` exit 0 with nothing recorded, since flexible entries carry no source identity. Call sites at `1a9b0d532` equal the queue's. No fluent-bit-system unit calls a candidate, so the prediction is `none`; the integrator measures the batch.

## The crate's form, and which provider steps apply

`quirin-provider-openssl` is a user crate on the `quirin-provider-plugin` SDK,
not a shipped provider (see [providers/README.md](../../../providers/README.md)).
A row card in it follows the form its landed cards
(OPENSSL-PROVIDER-REMAINING-CALLEES, OPENSSL-REMAINING-HANDSHAKE-SETTERS) use:

- **Declarations.** Every declaration is `resource_revision(flexible)`: the
  crate audits no OpenSSL source to pin. Each states one
  `resource_library_version(openssl, ...)` range taken from the official
  manual page's HISTORY (`documented "S"` at the oldest series checked when
  HISTORY names no version). The checker (`quirin-openssl-check`) refuses any
  declaration whose clause set differs from the one derived from its
  `src/documented.rs` entry.
- **Placement.** Modules are named by OpenSSL object family under
  `contracts/openssl/`, not by OpenSSL source directory; earlier cards
  appended to the family module. This card does the same and adds one new
  family module, `openssl/bn.qv`. No existing declaration changed.
- **Evidence files.** The new pages are snapshotted in `doc-snapshots.json`
  by `scripts/fetch_docs.py --merge` (pages already recorded are not
  refetched). The prototypes are pinned in `pinned/openssl-3.5.5.json` by
  `scripts/pin_prototypes.py`, rerun over every function already pinned plus
  the six new ones. Every existing prototype and header digest came out
  byte-identical, and the diff is six insertions.
- **Hand-maintained lists.** `src/lib.rs` `MODULES` (sorted, `bn.qv`),
  `quirin-plugin.json` (one checker binding per function), the
  `src/documented.rs` table and its two audits (`FREE_AUDIT`,
  `EX_DATA_AUDIT`), and two pinned counts in `src/check.rs` tests (premise
  clauses 107 to 108, ex_data `Runs` readings 30 to 31). The crate is not in
  `cycle19-resource-contracts.json` and has no `CONTRACTS` list.
- **Lock and load path.** The crate has `contracts.lock` (per-function
  `flexible` entries, `pinned: []`) and no `contract-inventory.lock`. It is
  not on `contract-load-path.json`; it rides the generated
  `providers/user-crates-load-path.json`. That file was regenerated with
  `quirin-plugin load-path` and `quirin-audit plugin views --write`, and the
  lock with `quirin-audit pin --load-path providers/user-crates-load-path.json
  --crate quirin-provider-openssl`. `contracts.py sync` and `check` then ran.

## Pin and provider checks

- `quirin-plugin load-path --extends contract-load-path.json --output
  user-crates-load-path.json quirin-provider-libcurl quirin-provider-onigmo
  quirin-provider-openssl`: exit 0. Its views were then stale, so `quirin-audit
  plugin views --load-path providers/user-crates-load-path.json --write`
  refused first (`QI014`: no installed checker package). It exited 0 after
  `providers/package.py checkers` had installed the packages; that install
  run itself exited 1 at its trailing views check, as expected while the
  views were stale. The final diff is six binding insertions plus the new
  module in the openssl record's `modules` and views.
- `quirin-audit pin --load-path providers/user-crates-load-path.json
  --source-root <prepared 1a9b0d532 checkout> --crate quirin-provider-openssl`:
  exit 0, `0 pinned, 163 flexible` (157 before). The six new entries are the
  only change; the `contracts.lock` diff is insertions only (36 lines). Every
  OpenSSL entry is flexible by the crate's design, so the brief's
  "0 flexible" does not apply to this crate.
- `python3 providers/contracts.py sync`: exit 0, nothing further written.
  `check`: exit 0. `python3 providers/package.py checkers --audit-bin
  target/release/quirin-audit` (views and `pin --verify-contracts` on the
  user load path): exit 0.
- Live routes' revisions (USER DECISION 2026-12-05). `quirin-audit pin
  --load-path providers/user-crates-load-path.json --source-root <tree>
  --check --crate quirin-provider-openssl` at `66910c10`, `046accf6` and
  `6d12f29c`: each exit 0, `0 recorded, 0 in force through another revision,
  0 not in force, 0 stale`. Flexible entries carry no source identity, so
  there is nothing to pin with `--function` at any revision. Logs:
  `private/r132-53/check-{66910c10,046accf6,6d12f29c}.log`.
- No host path was added under `providers/`. `pinned/openssl-3.5.5.json`
  keeps its existing `/usr/include/openssl/*` header keys, the form
  `pin_prototypes.py` has always written; the six new prototypes reuse
  headers already recorded.

## Declarations

Each body was also read in the pinned OpenSSL 3.5.5 release
(`openssl-3.5.5.tar.gz`, sha256 `b28c9153...2a89`, the tarball
`SOURCE_TARBALL_SHA256` names). That reading confirms the documented shape;
the range and the shape still come from the pages.

| Function | Module | Page / range | Shape | Body (3.5.5) |
|---|---|---|---|---|
| `ERR_get_error` | `err.qv` | `ERR_get_error` 1.0.2, `documented "1.0.2"` | Plain: no custody, `u64` | `crypto/err/err.c:351-354`, `get_error_values` `:446`; pops the thread's queue, whose data the queue frees |
| `BN_free` | `bn.qv` (new) | `BN_new` 1.0.2, `documented "1.0.2"` | `Release(0, Nullable)`: `resource_released(a, nullable)` | `crypto/bn/bn_lib.c:224-232` |
| `EVP_md5` | `evp_digest.qv` | `EVP_DigestInit` 1.0.2 (NAME lists it), `documented "1.0.2"` | Plain: const table, as `EVP_sha256` | `crypto/evp/legacy_md5.c:31-34`, `return &md5_md;` |
| `EVP_default_properties_is_fips_enabled` | `init.qv` | `EVP_set_default_properties` 3.5, `since "3.0.0"` | Plain + `openssl_ex_data_callbacks` | `crypto/evp/evp_fetch.c:559-569`; `ossl_ctx_global_properties(libctx, 1)` loads the configuration (`crypto/property/property.c:134-137`) |
| `SSL_state_string_long` | `ssl_io.qv` | `SSL_state_string` 1.0.2, `documented "1.0.2"` | Plain: string literal result | `ssl/ssl_stat.c:14-130` |
| `X509_STORE_add_cert` | `x509_store.qv` | `X509_STORE_add_cert` 1.1.1, `documented "1.1.1"` | Plain: both borrowed | `crypto/x509/x509_lu.c:386-436` |

The readings that needed a decision:

- **`BN_free` is a release, not a conditional free.** The body frees the
  digit array unless `BN_FLG_STATIC_DATA` is set and frees the structure only
  when `BN_FLG_MALLOCED` is set. Both flags are fixed when the object is
  made, never by the call. Every constructor that hands a caller a BIGNUM
  sets `BN_FLG_MALLOCED` (`BN_new` at `bn_lib.c:248`; `BN_dup` and
  `BN_secure_new` go through it). A BIGNUM without the flag is embedded or
  pooled storage (a `BN_CTX` pool, an `RSA` member before 1.1.0, a
  `BN_init`'ed local in 1.0.2) that the caller does not own on the heap. So
  whatever the caller holds of `a` is released on every path. The page says
  the same ("frees the components of the BIGNUM, and if it was created by
  BN_new(), also the structure itself"; "If a is NULL, nothing is done", in
  all three series). A BIGNUM is no ex_data class and holds no method,
  provider or engine, so both audits read it as `NoClass`/`Nothing`. This is
  the crate's first BIGNUM declaration; `BN_new` and `BN_dup` stay
  undeclared, so Fluent Bit's `BN_free` calls release values the analyser
  never saw acquired.
- **`X509_STORE_add_cert` borrows `x`.** The page states that "the caller
  retains ownership". The store takes its own reference, which is the
  `SSL_CTX_use_certificate` reading the crate already uses. The wrapper
  `X509_OBJECT` it frees, when `x` is already present or the push fails,
  drops only the reference the call took. That is never the last one,
  because the caller's reference outlives the call, so no certificate is
  freed inside and the inner-free audit does not apply.
- **`EVP_default_properties_is_fips_enabled` loads the configuration.** The
  page says nothing about it, but the 3.5.5 body calls
  `ossl_ctx_global_properties(libctx, 1)`, which runs
  `OPENSSL_init_crypto(OPENSSL_INIT_LOAD_CONFIG, NULL)`. That is the same
  load `OPENSSL_init_ssl` runs, and the crate reads it there as possibly
  creating and freeing engines (`ExData::Runs { classes: ["ENGINE"] }`). This
  declaration names the same premise for the same reason.

Each module header cites its page, series, HISTORY sentence and pinned
prototype, and the body lines above. Each declaration's NOT CLAIMED list
names its unclaimed siblings (`ERR_get_error_all`, the `*_line` forms,
`BN_clear_free`, `SSL_state_string`, `X509_STORE_add_crl`).

## Omissions

| Function | Reason (fail-closed) |
|---|---|
| `OSSL_PROVIDER_try_load` | Loading a provider runs its module's `OSSL_provider_init` and activation, and loading `fips` opens a module from outside the run. No premise of the crate states a loaded module's non-teardown function: `openssl_loaded_module_functions` quantifies over the `#teardown` of `#freed` objects only. The result is also a counted provider reference. Its release `OSSL_PROVIDER_unload` (2/1 at `1a9b0d532`) deactivates the provider and may run the module's teardown outside any freed object's teardown, so the pair cannot be stated either. Fluent Bit also stores both results in file-scope statics (`src/flb_fips.c:128-129`, `:197-198`). |
| `BIO_new_mem_buf` | The BIO it returns keeps reading `buf` (`b->data = (void *)buf`, `crypto/bio/bss_mem.c:82-106`). Stating that needs `resource_retained_by(buf, result)`, and C04.14.2 admits `result` as a holder only beside `resource_return_owned(nonnull)`. This result is NULL on error ("returns a valid BIO structure on success or NULL on error", 3.5), and the crate's `Documented` shapes have no result-holder form. `bio.qv` already records this omission. |
| `RAND_bytes` | `RAND_bytes_ex` calls a global application `RAND_METHOD`'s `bytes(buf, num)` when one is installed (`crypto/rand/rand_lib.c:482-490`; set by `RAND_set_rand_method` or an engine's default RAND). That is a callback set through a global, not a slot of a parameter, and no premise names it. Otherwise it runs the DRBG of the default or a loaded provider. |
| `OPENSSL_thread_stop` | It runs every thread-stop handler registered for the thread (`init_thread_stop`, `crypto/initthread.c:338`). Providers register theirs through `core_thread_start` (`crypto/provider_core.c:2373`), a loaded provider's among them, and no premise states those. |

None is a macro, a static inline or already declared (probe).

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt): calls/files in Fluent
Bit `src/` and `plugins/`, comment lines dropped. They equal the queue's
figures: `ERR_get_error` 40/5, `BN_free` 10/1, `OSSL_PROVIDER_try_load` 4/1,
`EVP_md5` 3/3, `BIO_new_mem_buf` 3/2, `RAND_bytes` 3/2,
`EVP_default_properties_is_fips_enabled` 3/1, `OPENSSL_thread_stop` 3/1,
`SSL_state_string_long` 3/1, `X509_STORE_add_cert` 3/1, and
`OSSL_PROVIDER_unload` 2/1. Three of the `BN_free` calls
(`src/flb_crypto.c:47-53`) are in a compatibility `RSA_set0_key` compiled
only for OpenSSL below 1.1.0.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`).
It was committed (`0bb49c2a2`) after the probe (`8a1800ea3`) and before the
semantic commit. [scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt), which shows that
none of the eight fluent-bit-system units calls a candidate.

**Not measured by this card.** Per the batch brief, this card does not run
the fluent-bit-system route, opt-in current or the full-route audits; the
integrator measures the batch once. No moved row is claimed. The crate is
not on the shipped load path, so routes that read it cannot see these
declarations. Under the user load path, a caller row could move at most from
Unknown to Pending (`plugin-claim-uncertified`).

## Files likely to conflict

No other r132 card touches this crate. The shared files are:

- `providers/user-crates-load-path.json`: regenerate it (`quirin-plugin
  load-path`, then `quirin-audit plugin views --write`) on the merged tree.
- `providers/quirin-provider-openssl/contracts.lock`: only this card adds to it in r132; on any conflict rerun the pin.
- `crates/qcore-frontend/tests/premise_formula.rs`: the OpenSSL premise counts (another card adding an OpenSSL premise clause would add to the same two numbers).
- `docs/reports/INDEX.md` and `docs/reports/README.md`: regenerate.
- The row #53 line of `missing-contracts-queue.md`.

## Follow-ups

- **Loaded-module functions outside teardown (vocabulary).** A premise, or
  a slot form, for functions of a provider module the library loads that run
  outside the teardown of a freed object: `OSSL_provider_init` and activation
  (`OSSL_PROVIDER_try_load`, `OSSL_PROVIDER_load`), the deactivation in
  `OSSL_PROVIDER_unload`, and the provider thread-stop handlers
  (`OPENSSL_thread_stop`). It would cover 4 + 2 + 3 call sites at
  `1a9b0d532`.
- **A global callback registry (vocabulary).** A slot whose holder is the
  library's global state rather than a parameter, for `RAND_set_rand_method`
  and an engine's default RAND method, which `RAND_bytes` (3/2) runs. The
  crate already records the same gap for `X509_CRL_METHOD` (`CRL_METHOD_FREE`).
- **A nullable result as a retention holder (vocabulary).** C04.14.2 admits
  `resource_retained_by(p, result)` only beside `resource_return_owned(nonnull)`.
  `BIO_new_mem_buf` (3/2) needs it beside a nullable counted result, and the
  checker would need a matching `Documented` shape.
- **Configuration loading on the landed `OPENSSL_init_ssl` (for the user).**
  Both `OPENSSL_init_ssl` and, by the same reading,
  `EVP_default_properties_is_fips_enabled` load the default configuration.
  That load may activate configured providers and so run a loaded module's
  init function, which the ex_data premise does not name. This card follows
  the landed reading and does not change `OPENSSL_init_ssl`.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/r132-53/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 36efb14d0 --out private/gate` (scoped, never `--full`/`--landing`; ran on `189e42ffb`) | 1 | **Passed:** submodules, fmt, the six Clippy steps (root), both probes, Python (861 tests), provider package build/verify, provider workspace tests (54 summaries, 190 passed, 0 failed, 1 ignored, 20,583 s under queueing), provider Clippy (6,593 s). **Failed:** rust-suite (282 units, 3,600 passed, **2 failed**, 10 ignored) and provider fmt |
| Fix 1 (`09fa4a1f0`): `qcore-frontend::test::premise_formula` pins the clause count of each OpenSSL premise. `EVP_default_properties_is_fips_enabled` is the 31st `openssl_ex_data_callbacks` clause (108 in all), so the pin moved 30 to 31 and 107 to 108, as in the crate's own `check.rs` | | |
| Fix 2 (`88f9aa643`): rustfmt's one-line form of the new `MODULES` entry in `src/lib.rs` | | |
| Reruns on `88f9aa643`: `cargo fmt --manifest-path providers/Cargo.toml --all -- --check` / `cargo fmt --all -- --check` | 0 / 0 | |
| Rerun, gate link config, rust-suite slot: `cargo test -p qcore-frontend --test premise_formula` | 0 | 13 passed |
| Same: `cargo test -p qcore-compiler --test contract_loader` | 101 | 10 passed, **1 failed**: `production_contracts_preserve_the_previous_resource_modes`, on `flb_output_task_singleplex_enqueue` (not this card's; see below) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-openssl --locked --offline` (before the gate) | 0 | 27 + 2 passed |
| Windows-target Clippy: `cargo clippy --manifest-path providers/Cargo.toml -p quirin-provider-openssl --all-targets --locked --offline --target x86_64-pc-windows-msvc -- -D warnings` (`CARGO_TARGET_DIR=private/win-target`) | 0 | |
| LLP64 scan: no path under `*tests*` changed; scan of `providers/quirin-provider-openssl/src/check.rs` (its test module changed) | 0 | 0 counted |
| `providers/contracts.py sync` / `check`; `providers/package.py checkers` | 0 / 0 / 0 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 0 / 0 / 0 | 0 recorded, 0 not in force, 0 stale |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid |
| `scripts/check_report_hygiene.py`; `scripts/build_docs_index.py` | 0; 0 | index regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

**The `contract_loader` failure is not this card's.** The test pins the
resource modes of production contracts. It fails on
`flb_output_task_singleplex_enqueue`, whose loaded contract now carries the
`dispatch_state` guarded `resource_user_exit` clauses that base commit
`83e0c6719` added to `output_singleplex.qv`, while the test's expectation
still has the unguarded pair. This card's diff against `36efb14d0` touches
no fluent-bit contract and no file of that test, so the failure is the
base's. It is recorded as a follow-up for the integrator.

The scoped gate was not rerun after the two fixes, per the brief; the reruns
above cover the steps that failed.
