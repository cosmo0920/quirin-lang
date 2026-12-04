# R126-INTEGRATION: integration decisions for batch r126

This page records what the integrator changed while assembling
`integrate/r126`, beyond merging the cards. The landing gate record is added
when the batch lands.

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
