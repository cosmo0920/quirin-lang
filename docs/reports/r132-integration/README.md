# R132-INTEGRATION: integration decisions for batch r132

This page records what the integrator changed while assembling
`integrate/r132`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `bd82503ed`, five cards: queue rows #52–#56 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Each card started from main `36efb14d0`.

| Card | Row | Crate | Declared | Omitted | Module |
|---|---|---|---|---|---|
| [R132-52](../missing-contracts-52-compress-parser-regex/README.md) | #52 compression, parser and regex helpers | `quirin-provider-fluent-bit` | 7 of 9 | 2 | `fluent_bit/compress_parser_strptime.qv` (new) |
| [R132-53](../missing-contracts-53-openssl-err-bn-provider/README.md) | #53 OpenSSL error queue, BIGNUM/RSA and provider loading | `quirin-provider-openssl` | 6 of 10 | 4 | `bn.qv` (new); `err.qv`, `evp_digest.qv`, `init.qv`, `ssl_io.qv`, `x509_store.qv` |
| [R132-54](../missing-contracts-54-pipe-event-channel/README.md) | #54 pipe and event channel lifecycle | `quirin-provider-fluent-bit` | 4 of 6 | 2 | `fluent_bit/pipe_event_channel.qv` (new) |
| [R132-55](../missing-contracts-55-mpack-reader/README.md) | #55 mpack reader and tag helpers | `quirin-provider-mpack` | 6 of 8 | 2 | `mpack/reader.qv` (new) |
| [R132-56](../missing-contracts-56-cfl-variant-kvlist-sds/README.md) | #56 CFL variant and kvlist builders, SDS and arena options | `quirin-provider-cfl` | 7 of 10 | 3 | `cfl/variant_kvlist_sds.qv` (new) |

In all, 30 of 43 candidates are declared and 13 are omitted fail-closed.

USER DECISION 2026-12-04, restated 2026-12-08 ("we MUST NOT run the full
gate on each of the implementation cards. We MUST run the full gate in the tip
branch for r132"): the cards ran only scoped gates, and one full gate runs on
this tip.

## What each card declares

- **R132-52.**
  - `flb_gzip_compress` and `flb_zstd_compress` write a fresh buffer to
    `out_data` on return 0; the caller releases it with `flb_free`.
  - `flb_parser_decoder_do` writes its output buffer on return 0.
  - `flb_decompression_context_create` returns an owned context, released
    by the declared `flb_decompression_context_destroy`.
  - `flb_decompress` borrows all its arguments.
  - `flb_decompression_context_get_append_buffer` returns a pointer
    borrowed from the context.
  - `flb_strptime` returns a pointer into `buf`, as `strchr` does.
- **R132-53.**
  - `ERR_get_error`: no custody.
  - `BN_free`: releases its argument (nullable).
  - `EVP_md5`: returns a static table.
  - `EVP_default_properties_is_fips_enabled`: borrows `libctx`.
  - `SSL_state_string_long`: returns a literal.
  - `X509_STORE_add_cert`: borrows both arguments; the store takes its own
    reference.
  - Every entry is flexible, as in the rest of this crate, and the crate is
    loaded only through `providers/user-crates-load-path.json`. A caller can
    therefore reach Pending at most.
- **R132-54.**
  - `flb_pipe_event_channel_create` has the clauses of the
    `mk_event_channel_create` it forwards to.
  - `flb_pipe_close` releases a descriptor (`valid`, so a possible -1 is
    refused).
  - `flb_pipe_set_nonblocking` and `flb_pipe_write_all` borrow only.
- **R132-55.**
  - Five reader helpers borrow only.
  - `mpack_reader_init_data` records that the reader retains `data`.
- **R132-56.**
  - `cfl_variant_create_from_bytes` is declared for the copying arm only,
    under `referenced == 0`; all 9 call sites pass 0. It returns an owned
    variant.
  - `cfl_kvlist_insert_kvlist_s` consumes `value` on return 0.
  - `cfl_sds_increase` reallocates.
  - `cfl_kvlist_fetch_s` returns a pointer borrowed from the list.
  - Three helpers borrow only.

## Omissions and the vocabulary each needs

| Function(s) | Card | Missing capability |
|---|---|---|
| `flb_parser_do` | R132-52 | A size premise (input ≤ `INT_MAX`) beside a return-code rule |
| `flb_regex_parse` | R132-52 | A callback the callee stores in its own search record, plus member custody of `flb_regex_search.region` |
| `OSSL_PROVIDER_try_load`, `OPENSSL_thread_stop` | R132-53 | Effects of a loaded provider module's code |
| `RAND_bytes` | R132-53 | The library's global state as a slot holder (an installed `RAND_METHOD`) |
| `BIO_new_mem_buf` | R132-53 | A nullable result allowed as a retention holder |
| `flb_pipe_create`, `flb_pipe_destroy` | R132-54 | A per-element descriptor slot for `int[2]` (FLB-PIPE-CREATE-CELL-DECLARATION) |
| `mpack_read_tag` | R132-55 | A custody-free struct result by value (MPACK-STRUCT-RESULT-BY-VALUE) |
| `mpack_reader_remaining` | R132-55 | An out slot derived from a buffer the holder retains (MPACK-READER-REFERENCED-BUFFER-RESULT) |
| `cfl_variant_create_from_kvlist`, `cfl_variant_create_from_array` | R132-56 | A handoff conditional on a non-NULL result (CFL-RESULT-NULLNESS-HANDOFF) |
| `cfl_kvlist_create_like` | R132-56 | An owned-unless result chosen by a member of a parameter (CFL-OWNED-UNLESS-MEMBER) |

## Decisions

- **Rebase.** The batch was assembled on main `d267ea9e3`, then rebased with
  `--rebase-merges` onto `796296fe7` (`5b1f00caa`, `796296fe7`: `Rc<T>`)
  onto `e1ccfd290` (cross-function `Rc<T>` handoff), and onto `bd82503ed`
  (`84d13820a`: the `quirin-provider-sqlite` user crate; `bd82503ed`: CRLF
  in the `std_rc` runner). The first two share no file with the batch. The
  sqlite crate shares one, the generated `providers/user-crates-load-path.json`:
  main adds the sqlite entries and the batch the openssl ones, and the two
  merged without a conflict; `contracts.py sync` afterwards changes nothing.
  Each rebased tip differs from the previous tip by exactly main's own diff.
  The full gates on `8f1430fb9` and on `fc29cb8ed` were stopped when main
  moved.
- **Base.** Main `d267ea9e3` already
  carries the user's `19929fead`. That commit updates the previous-mode
  table in `compiler/tests/contract_loader.rs` for the guarded
  `output_singleplex.qv` clauses from `83e0c6719`. Each card's scoped gate
  ran on `36efb14d0` and failed only that test.
  `production_contracts_preserve_the_previous_resource_modes` passes on
  this tip (`contract_loader`: 11 passed).
- **Merges.** The cards were merged in the order 55, 56, 54, 53, 52.
  - The report index was regenerated after each conflict.
  - Queue conflicts were resolved row by row (each card owns only its row).
  - In `cycle19-resource-contracts.json`, R132-54 and R132-52 each added a
    line to the fluent-bit group; both lines are kept. The manifest goes
    from 145 to 149 modules (+1 each from #52, #54, #55 and #56). R132-53's
    crate is not in it.
  - The fluent-bit locks and `src/lib.rs` merged without conflict.
- **Pin locks.** Totals against main:

  | Crate | Entries |
  |---|---|
  | `quirin-provider-fluent-bit` | 444 → 455 (+7 R132-52, +4 R132-54) |
  | `quirin-provider-mpack` | 34 → 40 (+6) |
  | `quirin-provider-cfl` | 70 → 77 (+7) |
  | `quirin-provider-openssl` | +6 flexible (163) |

  Each diff only adds entries. R132-55 pinned only its six functions: a plain
  pin would have given the 34 landed `writer.qv` entries a 1a9b0d532
  identity they were never reviewed at. R132-52 also pinned
  `flb_decompress` and `flb_decompression_context_create` at the three live
  revisions, where `flb_compression.c` differs but custody is unchanged.
- **Generated files.** `providers/contracts.py sync` on the merged tree
  changes nothing, and `check` exits 0. `quirin-audit views --check` exits
  0 (79 multi-module functions, 83 relations; no card added a `#view_of`).
- **Brief correction.** The r132 card brief asked R132-54 for a `#view_of`
  projection of `flb_pipe_create`. That would have hidden two descriptor
  creations, so the card added none. The omission stands.
- **Lean.** No card changes Lean.
- **Landing gate.** One full gate ran on the merged tip, as the user
  required, with `gate_scope.py --full --landing` through the private
  toolchain. The gates on `8f1430fb9` and `fc29cb8ed` were stopped when
  main moved.
  - The gate ran on `45fbc9826` (base `bd82503ed`): the user's merge
    `6fbc30db3` of the rebased tip `db53f3f71`, plus the README commit for
    the third rebase. The merge's tree is identical to `db53f3f71`.
  - 13 of 14 steps exit 0. Rust: 736 units, 10882 passed, 0 failed, 25
    ignored. fmt, Clippy and both reevaluation examples exit 0. Provider
    package build and verify exit 0. Provider tests: 194 passed, 1 ignored.
    Provider fmt and Clippy exit 0.
  - Python failed one of 861 tests, on the committed matrix's Lean count
    alone: 587 committed against 589 on disk, because main added audits
    since r131. `build_matrix.py` regenerated the count on this record.
  - Landing: the user merged `db53f3f71` into main as `6fbc30db3`. This
    record follows main `c17951915`. Main's later commits (`88e76e1ff` to
    `c17951915`: the yyjson and LuaJIT user crates and
    `resource_non_local_exit`) were not gated here with r132.
    `check_lean_audits.py` exits 0 on the records tree (589 audits).

## For the user

- **`BN_free`.** OpenSSL frees the struct only when `BN_FLG_MALLOCED` is set.
  Every constructor that hands a caller a BIGNUM sets it, so R132-53
  declared an unconditional release.
- **`OPENSSL_init_ssl`.** The landed declaration loads the default
  configuration, which can run a configured provider's init function. Its
  ex_data premise does not name that. `EVP_default_properties_is_fips_enabled`
  now carries the same reading.
- **Stale notes left unchanged.**
  - `providers/quirin-provider-cfl/README.md` says "6 modules".
  - `writer.qv`'s NOT CLAIMED list says `mpack_reader_init_data` is
    undeclared.
