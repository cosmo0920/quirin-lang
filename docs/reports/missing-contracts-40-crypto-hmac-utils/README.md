# MISSING-CONTRACTS-40-CRYPTO-HMAC-UTILS

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r128, rows #37-#41). Queue row **#40** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `99e33064a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-40-CRYPTO-HMAC-UTILS** (USER DECISION 2026-12-04; queue row #40; [report](README.md)). New provider module `quirin-provider-fluent-bit:fluent_bit/crypto_hmac_utils.qv` (every candidate is defined directly in Fluent Bit `src/`, so the module is flat) declares ten of the eleven row-40 candidates in resource contract v1, each Linux body read at `1a9b0d532`: `flb_sds_list_destroy_str_array` releases a nullable `array` (a leading NULL guard, then every element and the array are freed on every non-NULL path); `flb_unescape_string` (writes into the caller's `*unesc_buf` and allocates nothing), `flb_crypto_cleanup` (frees members of `context` only, never `context`, as `flb_oauth2_jwt_destroy`), `flb_crypto_sign_simple`, `flb_hmac_simple`, `flb_hash_simple_batch` (each creates and releases its OpenSSL objects inside the call on every path), `flb_utils_timer_consume`, `flb_utils_uuid_v4_gen`, `flb_time_msleep` and `flb_time_diff` (all pointer parameters, no by-value struct) borrow every argument. `flb_utils_split_free_entry` is omitted fail-closed (it frees one entry owned by a split list, which the caller reaches only through the list: container custody). Call sites re-measured at `1a9b0d532` (9/9, 8/1, 7/5, 6/6, 6/6, 6/3, 6/3, 6/2, 4/4, 5/4, 5/4; none a macro or static inline). Pinned with 0 flexible (378 pinned, 10 added, insertions only); `contracts.py sync`/`check` exit 0. The prediction (no fluent-bit-system row moves: the one system caller, `flb_engine_handle_event`, keeps five other uncontracted callees) rests on the probe; the system route and opt-in current are left to the integrator's batch measurement.

## Declarations

All bodies are in `src/` directly, so the module stays at
`fluent_bit/crypto_hmac_utils.qv` under the placement rule.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_unescape_string` | `src/flb_unescape.c:279-334` | all borrowed | none |
| `flb_crypto_cleanup` | `src/flb_crypto.c:324-339` | `context` borrowed | none |
| `flb_crypto_sign_simple` | `src/flb_crypto.c:466-495`, `:266-321`, `:107-154` | all borrowed | none |
| `flb_hmac_simple` | `src/flb_hmac.c:367-386`, `:330-365`, `:50-121` / `:145-208`, `:297-328` | all borrowed | none |
| `flb_hash_simple_batch` | `src/flb_hash.c:156-191`, `:41-81`, `:143-154` | all borrowed | none |
| `flb_sds_list_destroy_str_array` | `src/flb_sds_list.c:106-121` | `resource_released(array, nullable)` | none |
| `flb_utils_timer_consume` | `src/flb_utils.c:531-550` | `fd` borrowed | none |
| `flb_utils_uuid_v4_gen` | `src/flb_utils.c:2153-2184` (`FLB_HAVE_OPENSSL`) | `buf` borrowed | none |
| `flb_time_msleep` | `src/flb_time.c:82-93` | `ms` (`u32`) borrowed | none |
| `flb_time_diff` | `src/flb_time.c:129-156` | all borrowed | none |

What the brief asked to audit:

- `flb_unescape_string` does **not** allocate on any path. It reads
  `*unesc_buf` once (`:286`) and writes through it; the caller supplies the
  buffer. There is no conditionally allocated out-parameter, so all three
  arguments are borrowed.
- `flb_crypto_cleanup` frees `context->key` and `context->backend_context`,
  each only when `backend_context` is non-NULL, and never frees `context`.
  All eight callers are in `src/flb_crypto.c` and pass a stack context or the
  pointer they were handed. These are interior member frees of a borrowed
  argument, as with `flb_oauth2_jwt_destroy` (row 31).
- `flb_sds_list_destroy_str_array` returns `-1` on NULL and otherwise frees
  every element up to the NULL terminator, then the array: a nullable
  release. Its constructor `flb_sds_list_create_str_array` is not declared.
  Declaring a release without its constructor declares no owned result, so
  the r126 rule (an owned result needs a declared release) is respected.
- `flb_time_diff` takes three `struct flb_time *` (prototype
  `include/fluent-bit/flb_time.h:165`); no struct is passed by value.
- OpenSSL callees: `flb_crypto_sign_simple`, `flb_hmac_simple` and
  `flb_hash_simple_batch` build every `EVP_*`/`HMAC_*`/`BIO` object in a
  stack context and release it before returning, on every path. On a
  successful init the matching cleanup always runs, and every init failure
  path releases what it created. No caller callback is reached. This is the
  practice already landed for `flb_hash_simple` (`io_hash_metrics_fstore.qv`),
  `flb_hash_simple_batch`'s one-entry wrapper. The prepared build defines
  `FLB_HAVE_OPENSSL` (`include/fluent-bit/flb_info.h:78`). The custody claims
  hold under each `FLB_CRYPTO_OPENSSL_COMPAT_MODE` branch of `flb_hmac.c`.
- `flb_utils_split` (row 9, `http_response_props_time.qv`, owned nullable)
  and `flb_utils_split_free` (row 7, `ra_decoder_regex.qv`, releases
  non-NULL `list`) are unchanged. The omission below keeps them consistent:
  the split list stays the only owned resource.

The module header cites each fact and lists what is NOT CLAIMED: pointer
nullability; `flb_crypto_cleanup`'s member state; `flb_unescape_string`'s
bounds; OpenSSL's default passphrase prompt; the Windows types and bodies;
log reach.

## Omissions

| Function | Body | Reason |
|---|---|---|
| `flb_utils_split_free_entry` | `src/flb_utils.c:509-514` | It unconditionally unlinks one `struct flb_split_entry` and frees its value and itself. The entry, though, is owned by the split list (the owned result of `flb_utils_split`, released whole by `flb_utils_split_free`). Every caller (`src/flb_signv4.c:174-183`, `src/flb_utils.c:524`, `plugins/in_http/http_prot.c:433`, `:443`) reaches it through `mk_list_entry` while iterating that list. The caller never holds custody of the entry, so `resource_released(entry)` would claim the release of a resource the caller does not own. This is container custody, omitted fail-closed (row-34 precedent `flb_log_event_encoder_dynamic_field_scope_leave`). |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses; definitions and prototypes
excluded): `flb_unescape_string` 9/9 (10/10), `flb_crypto_cleanup` 8/1 (9/1),
`flb_utils_timer_consume` 7/5 (8/6), `flb_crypto_sign_simple` 6/6 (7/7),
`flb_hmac_simple` 6/6 (7/7), `flb_hash_simple_batch` 6/3 (7/3),
`flb_utils_split_free_entry` 6/3 (7/3), `flb_sds_list_destroy_str_array` 6/2
(7/3), `flb_utils_uuid_v4_gen` 4/4 (6/4), `flb_time_msleep` 5/4 (6/5),
`flb_time_diff` 5/4 (6/5). No candidate is a macro or static inline:
`flb_utils_uuid_v4_gen` has two definitions in `src/flb_utils.c`, one under
`#ifdef FLB_HAVE_OPENSSL` and the other its `#else`. No candidate was
already declared under `providers/*/contracts`.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`6e7788255`) before the semantic commit (`6e7b09901`).
[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): of the eight
fluent-bit-system units only `src/flb_engine.c` calls a candidate, namely
`flb_utils_timer_consume` at `:1121` and `:1127`, both in
`flb_engine_handle_event`. That row keeps the uncontracted callees
`flb_engine_flush`, `flb_engine_adaptive_flush_update`,
`flb_input_collector_fd`, `flb_me_fd_event` and `flb_sp_fd_event` (none
declared at `99e33064a`), so it stays Unknown.

**Not measured by this card.** Per the batch brief the fluent-bit-system
route, opt-in current and full-route audits are not run here, and the
integrator measures the batch once. Pinned routes (`quirin-audit measure
--declared`) cannot run on this host. No moved row and no Unknown -> Safe
move is claimed.

Where a move could appear on opt-in current: a caller row blocked only by
one of the ten calls (units listed in the probe: `flb_parser_decoder.c`,
`flb_oauth2.c`, `flb_signv4*.c`, `aws/flb_aws_msk_iam.c`, `flb_crypto.c`,
`flb_hash.c`, the record accessors, `flb_metrics_exporter.c`,
`flb_input*.c`, `stream_processor/flb_sp.c`, `flb_pipe.c`, `flb_reload.c`,
and the plugin units).

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 378 pinned, 0 flexible (368 before).
  The ten new entries were added and the lock diff is insertions only
  (296 lines).
- `python3 providers/contracts.py sync`, then `check`: exit 0 each. The
  first sync, before the pin, exited 1 asking for the pin, as designed.
  `contract-inventory.lock`: module `fluent_bit/crypto_hmac_utils.qv`, 10
  declarations, 53 clauses.
- Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited
  revisions"). I ran `quirin-audit pin --source-root <tree> --check --crate
  quirin-provider-fluent-bit` (read only) at each revision:

  | Revision | Route | This card's 10 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 10 in force through the `1a9b0d532` identity, 0 not in force | 82 recorded, 248 in force via another revision, 48 not in force, 0 stale |
  | `046accf6` | system | 10 in force through the `1a9b0d532` identity, 0 not in force | 147 recorded, 190 via another, 41 not in force, 0 stale |
  | `6d12f29c` | slice | 10 in force through the `1a9b0d532` identity, 0 not in force | 0 recorded, 337 via another, 41 not in force, 0 stale |

  Each check exits 1 only because of other modules' not-in-force entries;
  none of those entries is this card's. The audited sites at each revision
  match the identity reviewed at `1a9b0d532`, so no `--function` pin was
  needed and the lock is unchanged by this step. Logs:
  `private/mc40/check-{66910c10,046accf6,6d12f29c}.log`.
- The module is registered by hand in
  `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`, sorted)
  and in `cycle19-resource-contracts.json` (sorted), in the module commit.
- This card wrote no host path under `providers/`. The base already holds
  `/home/...` strings in three other crates' `contracts.lock` files
  (`quirin-provider-onigmo`, `qcore-provider-libevent`,
  `quirin-provider-libcurl`), untouched here; recorded as a follow-up.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json` and `cycle19-resource-contracts.json`
each take one sorted insertion. Resolve the generated files by re-running pin
and sync; the hand-edited cycle19 manifest and `src/lib.rs` take every batch
card's line. Also `docs/reports/INDEX.md` (regenerate) and the row #40 line
of `missing-contracts-queue.md`. No hook point in any analyser crate.

## Follow-ups

- `flb_utils_split_free_entry` stays uncontracted until the vocabulary can
  state the release of a container-owned element (or a caller-side model of
  the split list exists). Its six callers keep the call `Unknown`.
- Upstream observations, not custody facts, for the maintainer-findings
  track:
  - `flb_unescape_string` reads `buf[buf_len]` when the input ends in a
    backslash (`src/flb_unescape.c:289`, `:326-330`).
  - `flb_crypto_cleanup` frees `context->key` only when `backend_context`
    is set, so `flb_crypto_init` (`:304-311`) and
    `flb_crypto_init_from_rsa_components` (`:590-595`) leak the imported key
    when `EVP_PKEY_CTX_new` fails.
  - `flb_sds_list_create_str_array` (`src/flb_sds_list.c:158-161`) frees
    only the array, not the elements already copied, when an element
    allocation fails.
- The pre-existing host paths in three other providers' `contracts.lock`
  (above).

## Gate

Every command through `private/toolchain/env.sh`, builds under
`scripts/gate_slot.py`; logs under the worktree's `private/mc40/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 99e33064a` (scoped; tree of `6e7b09901`) | 0 | 17 steps passed; rust-suite 279 units, 3,536 passed, 0 failed, 10 ignored (1,146 s; includes `contract_loader`, `qcore_contract_corpus`, `neighbours`, `prod_contracts`, `provider_selection`, the binaries that read the cycle19 manifest); Python 861 tests OK; fmt and Clippy (root) 0; probes 0; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (14,150 s); provider fmt and Clippy 0 (Clippy 6,080 s) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed (doc-tests 0) |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | this card's 10 in force at each; the nonzero exits come from other modules' entries (48 / 41 / 41 not in force) |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md`, `README.md` regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

Unlike the r127 cards, the first scoped gate run passed: the hand-maintained
lists were updated in the module commit.

No Rust code changed (the `src/lib.rs` `CONTRACTS` entry aside), so no
Windows-target Clippy; no test fixture changed, so no LLP64 scan. The
fluent-bit-system route, opt-in current and pinned routes were not run (batch
brief). No Lean change.
