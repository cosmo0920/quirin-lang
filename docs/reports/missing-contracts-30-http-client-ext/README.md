# MISSING-CONTRACTS-30-HTTP-CLIENT-EXT: HTTP client auth, debug, Retry-After and config-map contracts

Card MISSING-CONTRACTS-30-HTTP-CLIENT-EXT, queue row #30 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `53a2ad246` (main). Prediction `a81983f8f` ([PREDICTION.md](PREDICTION.md)).
Semantic commit `2ed06ab73`. Contracts are audited and pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No gateway rule, schema, route or
Lean change: this card adds declarations only.

## Increment paragraph

**MISSING-CONTRACTS-30-HTTP-CLIENT-EXT** (queue row #30; [report](../../reports/missing-contracts-30-http-client-ext/README.md)). New module `fluent_bit/http_client_ext.qv` in `quirin-provider-fluent-bit` declares all six row #30 candidates in resource contract v1, each read from its body at Fluent Bit `1a9b0d532ff37`. `flb_http_retry_after_parse_headers`, `flb_http_bearer_auth` and `flb_http_allow_duplicated_headers` borrow every argument and return a status. `flb_http_server_get_config_map` (via `flb_config_map_create`) and `flb_http_server_convert_string_to_lowercase` (an `flb_calloc` copy) return owned nullable results. `flb_http_client_debug` stores `cb_ctx` in `c->cb_ctx` through the static inline `flb_http_client_debug_enable`, so it is declared `resource_retained_by(cb_ctx, c)` (C04.14) and withheld from the plain function map. No candidate is omitted. Pinned 308 / 0 flexible for the crate; `providers/contracts.py sync` and `check` exit 0; the pinned expected-value tests pass unchanged, because the counts come from the locks. Not measured: on the prepared `1a9b0d532` inputs, the fluent-bit-system route ran single-threaded with no I/O after its member-facts pre-pass until the 2 h stall bound stopped it. That stall blocks the route for every card in the batch and is not caused by this change; at the integrator's instruction the measurement was stopped. No moved row and no Unknown -> Safe is claimed. Statically, the route's only call site of a candidate is `src/flb_output.c:1951` (`flb_http_server_get_config_map` in `flb_output_http_server_property_check`), and the prediction is no status move.

## Declarations

| Function | Body at `1a9b0d532` | Parameters | Result |
|---|---|---|---|
| `flb_http_retry_after_parse_headers` | `src/flb_http_retry_after.c:365-446` | all borrowed | none (status) |
| `flb_http_bearer_auth` | `src/flb_http_client.c:1840-1875` | `c`, `token` borrowed | none (status) |
| `flb_http_allow_duplicated_headers` | `src/flb_http_client.c:112-120` | `c`, `allow` borrowed | none (status) |
| `flb_http_server_get_config_map` | `src/http_server/flb_http_server_config_map.c:128-131` | `config` borrowed | owned, nullable |
| `flb_http_server_convert_string_to_lowercase` | `src/flb_http_common.c:1635-1651` | both borrowed | owned, nullable |
| `flb_http_client_debug` | `src/flb_http_client.c:63-70` | `c`, `cb_ctx` borrowed; `resource_retained_by(cb_ctx, c)` | none |

Notes on the custody decisions:

- `flb_http_retry_after_parse_headers` only parses. Its file's helpers
  (lines 29-363) do not allocate, and it writes scalars through `delay_ms`
  and `invalid_count`.
- `flb_http_bearer_auth` builds `Bearer <token>` in a local sds that it
  destroys before returning. `flb_http_add_header` (`:1280-1318`) copies the
  value into a new `flb_kv` on `c->headers`
  (`flb_kv_item_create_len`, `src/flb_kv.c:30-59`, copies both buffers).
- `flb_http_server_get_config_map` returns `flb_config_map_create`'s list,
  which is owned by the caller and freed by `flb_config_map_destroy`, the
  reading landed `fluent_bit/mp_pack_aws_sqldb.qv` already declares for
  `flb_config_map_create`.
- `flb_http_client_debug`, with `FLB_HAVE_HTTP_CLIENT_DEBUG` (defined in the
  production compile database), assigns `c->cb_ctx = cb_ctx` when `cb_ctx`
  is non-NULL. Nothing is freed and no custody moves. The holder keeps an
  unowned pointer, which is C04.14 shape (b). The brief's "retained pointers
  stay undeclared" covers what the vocabulary cannot state; this retention
  it can state exactly, so the function is declared, as landed
  `append_to_ring_buffer` (`input_chunk_helpers.qv`) and
  `msgpack_packer_init` are. A NULL actual designates no object, so rule 12t
  discharges it. A caller that cannot show `cb_ctx` outlives `c` is refused
  `retention-undecided` (Unknown, never Safe). All six plugin call sites
  pass `ctx->ins->callback`.

NOT CLAIMED: that `delay_ms` is written (it is not on the ABSENT and INVALID
paths), any bound of `headers` or `input_buffer` against `length`, or that a
result is non-NULL.

Log reach, recorded rather than hidden. `flb_http_bearer_auth` and
`flb_http_server_get_config_map` can reach `flb_errno` or `flb_warn` on
allocation-failure arms, through `flb_sds_create_size`, `flb_sds_printf`,
`flb_http_add_header` and `flb_config_map_create`. Those callees are already
declared in landed modules (`sds_lifetime.qv`, `http_upstream_slist.qv`,
`mp_pack_aws_sqldb.qv`), so these two declarations add no log reach the
loaded contracts do not already state as neutral. The other four reach no log
call. W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT's refusal concerns counted-user
accounting helpers in `flb_input_chunk.c`, none of which is touched here. Its
general point applies to every declared function that logs, these two
included. That is a question about the whole queue for the integrator, not
something this card settles.

## Call sites re-measured at `1a9b0d532`

Static `name\s*(` occurrences in `src/` and
`plugins/`, excluding the definition. The queue's figures (from `046accf6`)
counted the definition too.

| Function | Calls / files | Queue figure |
|---|---:|---:|
| `flb_http_retry_after_parse_headers` | 9 / 5 | 10 / 6 |
| `flb_http_bearer_auth` | 7 / 6 | 8 / 6 |
| `flb_http_server_get_config_map` | 6 / 3 | 7 / 4 |
| `flb_http_client_debug` | 6 / 6 | 7 / 7 |
| `flb_http_allow_duplicated_headers` | 6 / 6 | 7 / 6 |
| `flb_http_server_convert_string_to_lowercase` | 5 / 1 | 6 / 1 |

None of the six is a macro or a static inline, so none was dropped.
(`flb_http_client_debug_enable`, which `flb_http_client_debug` calls, is a
static inline whose body the audit reads; it is not a candidate.)

## Pin, sync and registration

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: **308 pinned, 0 flexible**, recorded at
  `1a9b0d532ff37`, with the six new names added. Exit 0.
- `python3 providers/contracts.py sync`: exit 0. `check`: exit 0. The lock
  diffs (`contracts.lock` +174, `contract-inventory.lock` +88: five
  `functions` entries and one `retaining` entry) are in the semantic commit.
- Module registered in `src/lib.rs`, `providers/contract-load-path.json`
  (generated) and `cycle19-resource-contracts.json` (one sorted insertion each).
- No host path in a committed file.

## Expected-value tests

All run through `env.sh` and a `gate_slot` build slot; no expectation needed
editing.

| Command | Exit | Result |
|---|---:|---|
| `cargo test -p qcore-compiler --test qcore_contract_corpus --test contract_view_census --test contract_loader` | 0 | 11, 2, 6 passed |
| `cargo test -p qcore-c-gateway --test neighbours --test prod_contracts` | 0 | 20, 14 passed |
| `cargo test -p qcore-audit --test provider_selection --test source_contract_config` | 0 | 17, 12 passed |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed |

The first provider run (before `git add`) failed
`index_is_exactly_the_contract_tree`, because the test reads only tracked
files. It passed once the module was tracked.

## Measurement

Not measured; blocked by a route stall that is not caused by this change.
`docs/reports/fb-retry-or6-element-identity/scripts/system.sh`, with its
inputs pointed at `private/fb-1a9b0d532`, ran from a `git archive` tree of
the base and a tree of the tip, each with its own release binary.

- Attempt 1 (base): after the member-facts pre-pass (1,421 units, 977 read),
  the audit ran on one thread with about 7.5 GiB resident and no I/O. After
  2 h `gate_slot`'s default audit stall bound stopped it (exit 124, child
  143; 7,164 CPU-s in the 7,200 s window). No report was written.
- Attempt 2 (base and tip): it reached the same state after the pre-pass.
  I stopped it at about 10 min to restart with a longer bound.
- Attempt 3 (6 h bound): queued, then stopped before it started, at the
  integrator's instruction. Other cards in the batch saw the same stall on
  these inputs.

The opt-in current route was not run (the integrator measures it once for the
batch). Pinned routes (`quirin-audit measure --declared`) cannot run on this
host. The prediction stands unverified: no status move on the system route,
whose only candidate call site is `src/flb_output.c:1951`.

## Gates

Scoped gate (`python3 scripts/gate_scope.py --base 53a2ad246`, through `env.sh`;
[gate.json](gate.json), run at `2ed06ab73`): exit 1, from the Python step
alone. Submodules, fmt, Clippy (workspace and four per-crate runs), the
Rust suite (278 units, 3,527 passed, 0 failed, 10 ignored), both
reevaluation probes, the provider package build and verify steps, provider
tests (190 passed, 0 failed, 1 ignored), provider fmt and provider Clippy all
exit 0. The Python failure was this card's:
`test_report_hygiene.test_real_repository_passes_hygiene_and_index_checks`
found `docs/reports/INDEX.md` stale after the new report directory was
added. `python3 scripts/build_docs_index.py` regenerated it (`e3dfd620e`).
The suite then passed: 861 tests, OK (`gate_slot` build slot, exit 0).
No Lean step was selected.
Windows-target Clippy (`cargo clippy --workspace --all-targets --target
x86_64-pc-windows-msvc --keep-going -- -D warnings`, own target directory,
build slot): exit 0. The LLP64 fixture scan has no changed tests to read
(the scan refuses an empty list); over the new module it counts 0. No gateway
test was touched, so the Windows simulation does not apply.
`gen_rule_docs.py` and `gen_lean_roots.py` wrote nothing.

## Follow-ons

None registered. The system-route stall on the `1a9b0d532` inputs is the
integrator's batch-level finding. The log-reach question above applies to the
whole queue and is already named by W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT.
