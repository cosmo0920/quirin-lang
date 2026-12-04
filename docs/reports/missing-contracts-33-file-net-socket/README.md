# MISSING-CONTRACTS-33-FILE-NET-SOCKET

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r127, rows #32-#36). Queue row **#33** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `27f1d9c55`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code and no rule
change; no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-33-FILE-NET-SOCKET** (USER DECISION 2026-12-04; queue row
#33; [report](README.md)). New provider module
`quirin-provider-fluent-bit:fluent_bit/file_net_socket.qv` declares nine of
the ten row-33 candidates in resource contract v1, each Linux body read at
`1a9b0d532` (all defined directly in `src/`): `flb_file_open_safe` and
`flb_net_udp_connect` return an owned `descriptor` or `-1`
(`resource_return_owned(sentinel)`, released by libc `close`; every
intermediate directory descriptor, temporary path and address list is
released inside, and a socket whose `connect` fails is closed);
`flb_file_fopen_safe` returns an owned `stream` or `NULL`
(`resource_return_owned(nullable)`, released by libc `fclose`; its internal
`fdopen` failure closes the descriptor); `flb_file_rename_safe`,
`flb_file_unlink_safe`, `flb_net_socket_nonblocking`,
`flb_net_socket_set_rcvtimeout`, `flb_socket_error` and
`flb_connection_reset_io_timeout` borrow every argument.
`flb_net_dns_lookup_context_cleanup` is omitted fail-closed (it frees
interior list members of `dns_ctx` and resumes each context's coroutine, an
unproven effect). Call sites re-measured at `1a9b0d532` (14/7, 10/4, 9/4,
7/4, 7/4, 7/4, 7/3, 5/3, 5/3, 5/4; none a macro or static inline on Linux).
Pinned with 0 flexible; `contracts.py sync`/`check` exit 0. The prediction
(no fluent-bit-system row can move: the one system unit calling a candidate,
`src/flb_engine.c`, calls only the omitted one) rests on the probe; the
system route and opt-in current are left to the integrator's batch
measurement.

## Resource kinds

The resource_contract_v1 vocabulary
([C04.6](../../QCORE_CONTRACT_SPEC_r0_3.md#c046-resource-kinds-and-integer-carried-identities))
has a `descriptor` kind (`i32`, failure sentinel `-1`, validity `sentinel` /
`valid`) and a `stream` kind (pointer, `nullable` / `nonnull`), both admitted
on `resource_return_owned`. Their releases are declared in the libc provider:
`close(fd)` is `resource_released(fd, valid)` of kind `descriptor`
(`libc/unistd.qv`), `fclose(stream)` is `resource_released(stream, nonnull)`
of kind `stream` (`libc/stdio.qv`); `flb_socket_close` is the macro `close`
on Linux (`include/fluent-bit/flb_socket.h:43`). The three owned results are
declared in those kinds, so each has a declared release and a cross-kind
release (`free` of the stream, `fclose` of a descriptor) does not discharge.
`fdopen`'s success-conditional cross-kind transfer is outside C04.6, but it
happens inside `flb_file_fopen_safe`: to its caller the function either
returns an owned stream or `NULL` with nothing open.

## Declarations

All bodies are in `src/` directly (no subdirectory), so the module stays at
`fluent_bit/file_net_socket.qv` under the r127 placement rule.

| Function | Source directory and body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_file_open_safe` | `src/flb_file.c:104-223` | all borrowed | `resource_return_owned(sentinel)`, kind `descriptor` |
| `flb_file_fopen_safe` | `src/flb_file.c:226-268` | all borrowed | `resource_return_owned(nullable)`, kind `stream` |
| `flb_file_rename_safe` | `src/flb_file.c:329-358`, `:294-327` | `source`, `destination` borrowed | none |
| `flb_file_unlink_safe` | `src/flb_file.c:360-378`, `:294-327` | `path` borrowed | none |
| `flb_net_socket_nonblocking` | `src/flb_network.c:272-285` | `fd` borrowed | none |
| `flb_net_socket_set_rcvtimeout` | `src/flb_network.c:312-331` | `fd`, `timeout_in_seconds` borrowed | none |
| `flb_socket_error` | `src/flb_socket.c:26-44` | `fd` borrowed | none |
| `flb_connection_reset_io_timeout` | `src/flb_connection.c:260-273` | `connection` borrowed | none |
| `flb_net_udp_connect` | `src/flb_network.c:1588-1660`, `:1295-1325` | all borrowed | `resource_return_owned(sentinel)`, kind `descriptor` |

Platform conditions checked: the Linux compile database
(`fluent-bit-clang-production/compile_commands.json`) compiles
`src/flb_file.c`, `src/flb_network.c`, `src/flb_socket.c` and
`src/flb_connection.c`, not `src/flb_file_win32.c` (which holds the Windows
`flb_file_open_safe`, `flb_file_rename_safe` and `flb_file_unlink_safe`);
`flb_socket_error` is a function under `#ifndef _WIN32` and a macro only in
the `_WIN32` branch of `flb_socket.h`. `flb_net_udp_connect`'s `port` is
`unsigned long`, declared `u64` for the LP64 pin target; under LLP64 the
position is 32 bits and the declaration is withdrawn there (rule 11q),
fail-closed. The module header cites each custody fact and lists what is NOT
CLAIMED (pointer nullability, the Windows bodies, file type and race freedom
of the opened path, `flb_net_bind_address`'s error test).

## Omissions

| Function | Body | Reason |
|---|---|---|
| `flb_net_dns_lookup_context_cleanup` | `src/flb_network.c:730-748` | Frees every lookup context queued on `dns_ctx->lookups_drop` (`flb_net_dns_lookup_context_destroy`, `:700-705`: list unlink, `ares_destroy`, `flb_free`), then resumes the context's coroutine (`flb_coro_resume`, `:745`), which runs arbitrary code: an unproven effect. Omitted fail-closed. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses; definitions and prototypes
excluded): `flb_net_socket_nonblocking` 14/7 (15/7), `flb_socket_error` 10/4
(11/5), `flb_file_fopen_safe` 9/4 (10/5), `flb_file_open_safe` 7/4 (9/5),
`flb_connection_reset_io_timeout` 7/4 (8/5),
`flb_net_dns_lookup_context_cleanup` 7/4 (8/5),
`flb_net_socket_set_rcvtimeout` 7/3 (8/3), `flb_file_rename_safe` 5/3 (7/5),
`flb_file_unlink_safe` 5/3 (7/5), `flb_net_udp_connect` 5/4 (6/5). No
candidate is a macro or static inline on Linux. No candidate was already
declared under `providers/*/contracts`.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed before the semantic commit.
[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): of the eight
fluent-bit-system units only `src/flb_engine.c` calls a candidate
(`flb_net_dns_lookup_context_cleanup`, `:1703`, `:1867`), the omitted one.

**Not measured by this card.** Per the batch brief the fluent-bit-system
route, opt-in current and full-route audits are not run here (the system
route stalls on this host over these inputs, r126); the integrator measures
the batch once. Pinned routes (`quirin-audit measure --declared`) cannot run
on this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear: units calling the nine (`src/flb_io.c`,
`src/flb_network.c`, `src/flb_http_client.c`, `src/flb_upstream.c`,
`src/flb_downstream.c`, `src/tls/flb_tls.c`, `src/tls/openssl.c`,
`src/flb_utils.c`, `src/flb_file.c`, `in_tail`, `in_blob`,
`in_calyptia_fleet`, `in_unix_socket`, `in_forward`, `in_syslog`,
`in_event_test`, `out_file`, `out_gelf`, `out_udp`, `out_syslog`). A caller
row blocked only by one of these calls can move Unknown -> Safe; the three
owned results can expose a provisional leak candidate in a caller that drops
one on some path, and a caller storing a returned descriptor into a field
(`ctx->fd`, `ctx->endpoint_descriptor`) is refused (`Unknown`) by C04.6
point 4.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 338 pinned, 0 flexible (329 before),
  the nine new entries added, no existing entry changed (the lock diff has
  insertions only). For `flb_file_open_safe`, `flb_file_rename_safe` and
  `flb_file_unlink_safe` the pin records the `src/flb_file_win32.c`
  definition as a second identity site beside `src/flb_file.c`. Those Windows
  bodies (`:448-453` with `file_open_safe`, `:407-446`; `:490-583`;
  `:597-609`) have the same top-level custody shape (a CRT descriptor from
  `_open_osfhandle` or `-1`, with the handle closed on every failure;
  rename/unlink release every handle and path they create), but the
  contracts claim only the Linux bodies.
- `python3 providers/contracts.py sync` then `check`: exit 0 (the first sync,
  before the pin, exits 1 asking for the pin, as designed). Every declaration
  loads into the `functions` table (`contract-inventory.lock`: module
  `fluent_bit/file_net_socket.qv`, 9 declarations, 41 clauses; result kinds
  `descriptor`, `stream`, `descriptor` for the three owned results).
- The module is registered in `providers/quirin-provider-fluent-bit/src/lib.rs`
  (`CONTRACTS`, sorted) and selected in `cycle19-resource-contracts.json`
  (118 modules; the first scoped gate failed on its omission, below). No host
  path in `providers/`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each, or generated: resolve by re-running pin and sync; the
cycle19 manifest is hand-edited and every r127 card inserts one line in the
Fluent Bit block), `docs/reports/INDEX.md` (regenerate) and the queue row #33 line of
`missing-contracts-queue.md`. No hook point in any analyser crate.

## Follow-ups

- `flb_net_dns_lookup_context_cleanup` stays uncontracted until the
  vocabulary can state a coroutine resume's effects (or a caller-side model
  of `lookups_drop` exists); its seven callers keep the call `Unknown`.
- `flb_net_bind_address` (`src/flb_network.c:1308`) tests `getaddrinfo`'s
  result against `-1`, so a failing lookup dereferences a NULL `res`; a
  null-dereference observation, not a custody fact, recorded for the
  maintainer-findings track rather than fixed here.

## Gate

Every command through `private/toolchain/env.sh`, heavy steps under
`scripts/gate_slot.py`; logs under the worktree's `private/mc33/`,
`private/gate-run1/` and `private/gate2/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 27f1d9c55` run 1 (tip `b12528a2f`) | stopped | rust-suite exit 101: 275 binaries ok, 4 failed on one cause, the cycle19 manifest selecting 117 modules against the locks' 118 (`contract_loader` 3, `neighbours` 1, `prod_contracts` 1, `provider_selection` 2); fixed in `1973ae27e`; the run was stopped while queued for its provider steps |
| `scripts/gate_scope.py --base 27f1d9c55` run 2 (tip `1973ae27e`) | 0 | 17 steps passed; rust-suite 279 units, 3,536 passed, 0 failed, 10 ignored; Python 861 tests OK; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored; fmt and Clippy (root and providers) 0 |
| of which `contract_loader` / `qcore_contract_corpus` / `contract_view_census` | 0 | 11 / 6 / 2 passed |
| of which `neighbours` / `prod_contracts` | 0 | 20 / 14 passed |
| of which `provider_selection` / `source_contract_config` | 0 | 17 / 12 passed |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed (doc-tests 0) |
| `providers/contracts.py check` | 0 | at tip `1973ae27e`; first `check` (before the cycle19 fix, which touches no provider file) also 0 |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid |
| `scripts/check_report_hygiene.py` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |
| LLP64 fixture scan | not run | no test path changed |

No Rust code changed beyond the generated-style `CONTRACTS` entry in
`src/lib.rs`, so Windows-target Clippy was not run. The fluent-bit-system
route, opt-in current and pinned routes were not run (batch brief). No Lean
change.
