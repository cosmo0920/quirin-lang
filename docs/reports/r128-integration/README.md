# R128-INTEGRATION: integration decisions for batch r128

This page records what the integrator changed while assembling
`integrate/r128`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `99e33064a` (no later main commit to merge):

- the missing-contract cards #37-#41 of
  [missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
  (`docs/reports/missing-contracts-37-…` to `…-41-…`);
- [PIN-LIVE-ROUTE-REVISIONS](../pin-live-route-revisions/README.md), which pins
  reviewed contracts at the live routes' audited revisions;
- [FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT](../fb-plugin-chunk-lifecycle-audit/README.md),
  the plugin and chunk lifecycle census and rule 110 (linker parity).

USER DECISION 2026-12-04: the queue is worked five rows per batch, merged onto
one tip and evaluated by one full gate on that tip. No card ran the full gate.

## Decisions

- **No withdrawals** (USER DECISION 2026-12-05). The integrator first withdrew
  `flb_log_event_encoder_create` (`ddc6364e3`). The user reversed that, so
  `049b8bd37` reverts it, and the pin card's branch (based on `ddc6364e3`)
  carries its own revert `385e5cabc`. The function stays declared in
  `fluent_bit/mp_pack_aws_sqldb.qv`, and it is in force at all three live
  revisions through its `1a9b0d532` identity. `flb_input_log_append` also
  stays declared, and it is pinned at the live revisions.
- **Contracts pinned at the live routes' revisions** (USER DECISION
  2026-12-05, "Pin at audited revisions"). A contract is in force only when the
  audited sites match a reviewed identity in `contracts.lock`. The live routes
  audit `66910c10` (corpus, twelve-home), `046accf6` (system) and `6d12f29c`
  (slice), not the `1a9b0d532` revision the cards pin at. Each card therefore
  also ran `pin --check` at those revisions. The PIN-LIVE-ROUTE-REVISIONS card
  pinned, function by function, the entries whose custody is unchanged there,
  across fluent-bit, ctraces, cmetrics and chunkio. The Monkey contracts
  (`qcore-provider-libevent`) were checked too and needed no pin.
- **Module placement.** Modules follow the source directory. #39 and #41 are
  split into three modules each:
  - #39: `fluent_bit/`, `config_format/` and `record_accessor/`;
  - #41: `fluent_bit/`, `stream_processor/` and `stream_processor/parser/`.

  #37, #38 and #40 stay flat.
- **Pin lock.** `providers/quirin-provider-fluent-bit/contracts.lock`
  conflicted where cards inserted entries next to each other.
  - Resolution: the union of the `pinned` entries, keyed by
    (function, module) and sorted as `quirin-audit pin` writes it.
  - Check: no entry was lost, and each of the 35 entries the pin card re-pinned
    only gained identities.
  - Result: 368 entries become 405 (+4 #37, +7 #38, +6 #39, +10 #40, +10 #41).
  - Then: `contract-inventory.lock` and `contract-load-path.json` were
    regenerated with `contracts.py sync`; `sync` and `check` exit 0.
- **Hand-maintained lists.** `cycle19-resource-contracts.json` (127 → 131
  modules) and the provider's `src/lib.rs` `CONTRACTS` keep every card's lines.
- **Queue rows and report index.** Each card's own row was taken. The report
  index and rule docs were regenerated.
- **#38 correction.** An integrator remark during the batch said the system
  route calls #38's throttle functions. That holds only at `1a9b0d532`: the
  three throttle functions do not exist at the live revisions. #38 records
  this as a revision-specific omission.

## Live-revision checks on the merged tip

`quirin-audit views --check`: exit 0.

`quirin-audit pin --check` (logs in the integrator's `private/r128/`) exits 1
at every revision, and only for the known withheld entries:

| Revision | fluent-bit not in force | ctraces | cmetrics | chunkio | libevent |
|---|---|---|---|---|---|
| `66910c10` | 16 | 3 | 0 | 0 | `mk_vhost_set` only |
| `046accf6` | 15 | 0 | 0 | 0 | `mk_vhost_set` only |
| `6d12f29c` | 15 | 0 | 0 | 0 | `mk_vhost_set` only |

The fluent-bit entries not in force:

- **Absent at the live revisions:** the four `flb_file_*_safe` functions,
  `flb_http_retry_after_parse_headers`, `flb_output_dispatch_destroy`, five
  `flb_output_throttle_*` functions and two `flb_task_route_*` functions.
- **Custody or signature differs:** `flb_mp_chunk_record_create` and
  `flb_oauth2_create`.
- **At `66910c10` only:** `flb_input_instance_destroy`.

The three ctraces entries are destroy functions with no NULL check at
`66910c10`. `mk_vhost_set` tracks an unreleased Monkey branch
(`repository-missing`). None of the 37 functions declared by #37-#41 is out of
force at any live revision.

## Open decisions raised by the batch

- `flb_lua_tomsgpack` (row 25, declared borrow-all) has the same shape as #41's
  omitted `flb_lua_tompack`. Whether to withdraw it is a user decision; it is
  unchanged here.
- Thread-local getters: `retry_lifecycle.qv` declares
  `flb_output_thread_instance_get`, but rows 11 and 37 omit
  `flb_sched_ctx_get` and `flb_engine_evl_get`. One rule should settle all
  three.
- FB-PLUGIN-CB-INIT-EXIT-CUSTODY: what `cb_exit` may do to a context the caller
  still holds.
