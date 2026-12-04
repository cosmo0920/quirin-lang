# MISSING-CONTRACTS-29-HTTP-SERVER-LIFECYCLE: seven HTTP server and HTTP common declarations

Queue row **#29** of the
[missing-contracts queue](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
(user decision 2026-12-04). Base `53a2ad246`. Commits: [prediction](PREDICTION.md)
`e416fde42`, semantic `fc84fdf82` (the measured tip). No analyser, rule or Lean
change; no rule id.

## Increment

**MISSING-CONTRACTS-29-HTTP-SERVER-LIFECYCLE** (provider contracts only;
`fluent_bit/http_server_lifecycle.qv`). Seven Fluent Bit functions audited at
`1a9b0d532ff37` gain resource contract v1 declarations, every parameter
`resource_borrowed`: `flb_http_response_get_header` (result borrowed from
`response`, nullable), `flb_http_server_options_init`,
`flb_http_request_destroy`, `flb_http_response_destroy`,
`flb_hs_response_send_string`, `flb_http_server_pause` and
`flb_http_server_resume`. `flb_http_stream_destroy` (frees `stream` only when
`stream->releasable` is set) and `flb_input_http_server_options_init` (stores
`user_data`, the request callback and pointers into `input_instance` in
`options`) stay undeclared, fail-closed. Pinned 309 / 0 flexible for the crate.
The fluent-bit-system route measurement over the `1a9b0d532` inputs was blocked by that route's own stall after the member-facts pre-pass (base side as well as tip), not by this change; no moved row and no Unknown -> Safe is claimed, and the integrator measures opt-in current for the batch.

## Candidates at `1a9b0d532`

Calls / files re-measured over `src/` and `plugins/` (definitions excluded); all
nine are out-of-line functions, none a macro or a static inline.

| Function | Calls / files | Outcome |
|---|---:|---|
| `flb_http_response_get_header` | 9 / 5 | declared |
| `flb_http_stream_destroy` | 8 / 4 | **omitted** (flag-selected free) |
| `flb_http_server_options_init` | 6 / 4 | declared |
| `flb_http_request_destroy` | 5 / 3 | declared |
| `flb_http_response_destroy` | 5 / 2 | declared |
| `flb_hs_response_send_string` | 5 / 3 | declared |
| `flb_input_http_server_options_init` | 5 / 5 | **omitted** (retained pointers, retained callback) |
| `flb_http_server_pause` | 5 / 5 | declared |
| `flb_http_server_resume` | 5 / 5 | declared |

## Declarations and their bodies

All citations are to Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`.

- `flb_http_response_get_header` (`src/flb_http_common.c:1164-1191`): lowercases
  `name` into its own allocation, frees it (1184), and returns the value
  `flb_hash_table_get` found in `response->headers`, or `NULL`. Borrowed
  parameters; `resource_return_borrowed_from(response, nullable)`, the same
  statement the landed `flb_http_request_get_header` makes.
- `flb_http_server_options_init` (`src/http_server/flb_http_server.c:1256-1273`):
  returns on `NULL`, otherwise `memset`s and fills `options` with scalars.
  Borrowed.
- `flb_http_request_destroy` (`src/flb_http_common.c:142-189`): destroys the
  member strings and header tables, unlinks `_head`, then `memset`s the whole
  struct (184) before testing `request->releasable == FLB_TRUE` (186). The test
  reads the zeroed field, so `flb_free(request)` is unreachable and the body
  never frees `request` itself. Borrowed. This is a statement about the pinned
  body; it is not presented as an upstream defect, and a later revision that
  reorders the test would need a re-audit (the pin catches a changed body).
- `flb_http_response_destroy` (`src/flb_http_common.c:1064-1091`): destroys the
  members, unlinks, zeroes; no free of `response`. Borrowed (the shape of the
  landed `flb_http_server_destroy`).
- `flb_hs_response_send_string` (`src/http_server/flb_hs_utils.c:103-117`):
  `strlen(payload)` (or 0 for `NULL`) and a tail call to
  `flb_hs_response_set_payload` (78-101), whose landed contract borrows every
  argument. Borrowed.
- `flb_http_server_pause` / `flb_http_server_resume`
  (`src/http_server/flb_http_server.c:1582-1606`): with a worker runtime they
  call `flb_downstream_worker_runtime_foreach` (`src/flb_downstream_worker.c:534`)
  with this file's static callbacks; otherwise pause the downstream and release
  its connections (`flb_downstream_conn_release_all`,
  `src/flb_downstream.c:711`) or reap `server->detached_clients` and resume.
  Objects reachable from `server` are torn down; `server` is never freed and no
  caller-supplied callback runs. Borrowed.

## Fail-closed omissions

- `flb_http_stream_destroy` (`src/flb_http_common.c:1596-1610`): frees `stream`
  only when `stream->releasable` is set, which `flb_http_stream_create` (1584)
  sets and embedded streams (`&session->stream`, `flb_http_server_http1.c:543`)
  do not. Resource v1 has no mode chosen by a field of the argument (C04.4
  item 3 forbids value-dependent modes), so neither `resource_released` nor
  `resource_borrowed` is true at every call. Registered as
  FLB-OBJECT-FLAG-CUSTODY.
- `flb_input_http_server_options_init` (`src/http_server/flb_http_server.c:1328-1397`):
  through `flb_http_server_options_init_from_input` (1275-1307) stores
  `user_data`, `request_callback`, `&input_instance->net_setup`,
  `input_instance->tls`, `->config` and the input's event loop in `options`.
  That is a retained pointer (C04.14 forbids reducing it to plain
  `resource_borrowed`) and a retained callback (CG22-CALLBACK-REGISTRY-CONTRACT);
  no new follow-up.

## Pins and provider records

- `quirin-audit pin --source-root <1a9b0d532 checkout> --crate quirin-provider-fluent-bit`:
  309 pinned, 0 flexible, the seven additions listed; `contracts.lock` diff purely
  additive.
- `providers/contracts.py sync` (before pin: exit 1 on the stale lock it
  reports, as expected; after pin: exit 0) regenerated
  `contract-inventory.lock` (all seven `resource_table: functions`) and
  `contract-load-path.json`; `check`: exit 0.
- Module added in sorted position to `cycle19-resource-contracts.json` and the
  crate's `src/lib.rs` index. No committed host path.

## Measurement

Blocked, not measured. The prediction (no fluent-bit-system move; none of the
nine candidates is called from the eight selected units) stands untested.

Both sides were built from their own `git archive` trees (base `53a2ad246`, tip
`fc84fdf82`) as release `quirin-audit`, and run through `gate_slot.py audit`
with `docs/reports/fb-retry-or6-element-identity/scripts/system.sh` repointed at
`private/fb-1a9b0d532` (the script, unchanged otherwise, is kept in the card's
private directory):

- Attempt 1: the **base** run printed `member facts pre-pass: 1421 unit(s), 977
  read, 2 unread` at 4 min, then no output for 2 h (one core busy, resident set
  peaking at 7.5 GiB against the 7 GiB admission) and was stopped by
  `gate_slot`'s stall timeout (exit 124, command exit 143). The tip run, started
  20 min later, showed the same shape; I stopped it.
- Attempt 2 (`--stall-timeout 8h`) reached the same point on both sides and was
  stopped after about an hour on the integrator's instruction: the route stalls
  the same way on these inputs for other cards too (MISSING-CONTRACTS-28 saw no
  progress for 2 h) and five such runs held about 38 GB.

So the stall happens on the base binary, before any declaration of this card
could take part. Moved rows: none claimed. Unknown -> Safe: none claimed. The
opt-in current route is the integrator's batch measurement, and pinned routes
(`quirin-audit measure --declared`) do not run on this host. Raw logs:
`private/measure/system-{base,tip}-attempt1-*`, `private/measure/system-{base,tip}`,
`private/logs/sys-{base,tip}*.log` and their gate-slot receipts.

## Gate

All through `private/toolchain/env.sh` and `scripts/gate_slot.py`; raw logs in
the card's `private/gate/` and `private/logs/`.

- Scoped gate `python3 scripts/gate_scope.py --base 53a2ad246 --out private/gate`
  (lean: none; provider gate: yes). Root Rust suite (7 packages, 43 test targets,
  278 units): 3,527 passed, 0 failed, 10 ignored. That run includes every
  expected-value test the card names: `qcore-compiler` `qcore_contract_corpus`,
  `contract_view_census`, `contract_loader`; `qcore-c-gateway` `neighbours`,
  `prod_contracts`; `qcore-audit` `provider_selection`, `source_contract_config`.
  No pinned expectation needed editing (the counts come from the regenerated
  locks). fmt 0, Clippy (root and per-crate) 0, `reevaluation_probe` and
  `reevaluation_followup` 0, provider package build 0, verify 0, verify-all
  (5 packages) 0. The Python suite failed once (`test_report_hygiene`: stale
  `docs/reports/INDEX.md`, this card's new report directory);
  `scripts/build_docs_index.py` regenerated it and the rerun passed 861 tests.
- The gate's provider-workspace `cargo test` (rust-suite class) was still queued
  behind other cards' audits (queue position 4 with no advance for over an hour) and was stopped unrun, so the scoped gate has no overall exit. In its place,
  `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit
  --locked --offline` passed (4 tests), and `providers/contracts.py check` exited 0.
- Windows-target Clippy
  (`cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc
  --keep-going -- -D warnings`, private target directory): exit 0.
- LLP64 fixture scan: the card changes no test file, so the scan over the changed
  tests gets an empty list and refuses it (`no paths given`, exit 2); over the
  new module it reports 0 counted, 0 found (exit 0). No C fixture was written, so
  the Windows-simulation run on touched gateway tests has nothing to exercise
  and was not run.
- `scripts/apply_amendments.py ... --check --profiles-base 53a2ad246`: exit 0.
  `scripts/check_report_hygiene.py`: pass. `gen_rule_docs.py` and
  `gen_lean_roots.py`: no change.

## Observation outside scope

The landed `flb_input_downstream_set` declaration (`http_common_downstream.qv`,
card #19) states `resource_borrowed(stream)`, but at
`src/flb_input.c:3442-3460` the body links `stream->base._head` into
`ins->downstreams` when the input is threaded: a conditional retention of
`stream` by `ins`. Not changed here (another card's file); registered as
FLB-INPUT-DOWNSTREAM-SET-RETENTION.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/contracts.lock`,
`contract-inventory.lock`, `providers/contract-load-path.json`, the crate's
`src/lib.rs` index (one sorted insertion after `http_response_props_time.qv`),
`cycle19-resource-contracts.json` (one sorted line) and row #29 of the queue.
All but the queue row are regenerated by re-running pin and sync.
