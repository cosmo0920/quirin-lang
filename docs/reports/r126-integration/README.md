# R126-INTEGRATION: integration decisions for batch r126

This page records what the integrator changed while assembling
`integrate/r126`, beyond merging the cards. The batch landed on 2026-12-04
(`8aa8cea30`) without its gate record; see [Gate evidence](#gate-evidence).

## Contents

The missing-contract cards #27-#31 (`docs/reports/missing-contracts-27-…` to
`…-31-…`), AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS and
AUDIT-WALL-TIME-MEASURE, on main `daf3593ce` (which introduced declarative
`quant #view_of` and `providers/contract-views.lock`).

## Decisions

- **SYNC-PREPASS-WALL-TIME not landed.** The batch evaluation
  (R126-GATE-EVALUATION, tip `fa527c287`) ran the card's callee memo over the
  full Fluent Bit 1a9b0d532 compile database (1,421 entries): it did not
  finish in 5,550.7 s and its resident set reached 94,406,724 KiB (about
  90 GiB of a 121 GiB host) before it was stopped to protect the host. The
  memo's 500,000-exit-state bound does not bound memory. Site decisions and
  RunSyncFacts were byte-identical base vs tip on the 1,307- and 1,315-entry
  cuts only, neither of which exercises the expensive test roots. Its merge
  (`3deb0c10c`) is reverted; the finding is amended onto its entry.
- **#27 `flb_downstream_create` withdrawn** (USER DECISION 2026-12-04,
  "Withdraw it"). Its owned result has no declared release, every audited
  caller stores it into a field of a parameter (in_forward ×2, in_tcp,
  in_udp, in_mqtt, in_unix_socket, in_syslog ×2, `flb_http_server.c:1467`),
  and the full-route comparison that would show whether that reads as an
  escape or a leak was not run. The module lands with
  `flb_tls_session_create` and `flb_tls_set_alpn`.
- **#29 `flb_http_request_destroy` confirmed** by reading at 1a9b0d532:
  `src/flb_http_common.c:184` zeroes the request before the `releasable`
  test at `:186`, so the `flb_free` at `:187` is unreachable; the borrowed
  declaration stands.
- **Dispatch window** (USER DECISION 2026-12-04, "Land after control run"):
  lands only if the re-gate's control run (the tip with `parallel.rs`
  reverted, same tree) produces byte-identical artifacts; otherwise its merge
  is reverted. Evaluation at 16 jobs: unit phase 1,502.2 s against the base's
  2,273.8 s, 5.81 workers busy on average, peak RSS 13,999 MiB against
  11,101 MiB (contended host).
- **Main's tree-walk tripwire fixed.** `crates/qcore-audit/tests/link_audit_cli.rs`
  (from main) walks its own temporary fragment directory twice; it is added
  to `scripts/tests/test_tracked_files.py`'s reviewed walks.
- **Load path.** One merge left `providers/contract-load-path.json` without
  its views; `providers/contracts.py sync` regenerated them, equal to main's
  plus the five new Fluent Bit modules.

## Gate evidence

The record is late and does not come from the r126 tip. On 2026-12-22 the full
landing gate ran on main `8632e6a7f`, which contains `8aa8cea30` and every
later landing up to `integrate/conf4`; all 14 steps exited 0
([gate.json](integration/gate.json)):

| Step | Result |
|---|---|
| Rust suite | 11,887 passed, 0 failed, 27 ignored (832 units) |
| Provider tests | 237 passed, 0 failed, 1 ignored |
| Lean | 715 audits |
| Python | 938 tests |
| fmt, Clippy, submodules, provider fmt/Clippy/package, both reevaluation examples | exit 0 |

It shows the batch's content passes on that commit together with the later
changes. It says nothing about the tree at `8aa8cea30`.

The route measurements of #27, #28, #29 and #31 stopped at the 2 h stall
limit. A full opt-in `current` run now completes (`8632e6a7f`, Fluent Bit
`1a9b0d532`, 16 jobs, exit 0, 2,709.7 s), but no base-against-tip comparison of
those cards was made, so their row movement stays unmeasured.
