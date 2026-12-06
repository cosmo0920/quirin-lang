# R129-INTEGRATION: integration decisions for batch r129

This page records what the integrator changed while assembling
`integrate/r129`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

On main `10716d0c9` (no later main commit to merge), five cards of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md):

- [MISSING-CONTRACTS-42-OTEL-JSON-LOG-EXT](../missing-contracts-42-otel-json-log-ext/README.md)
  (row #42, `quirin-provider-fluent-bit`);
- [MISSING-CONTRACTS-43-CFL-CONSTRUCTORS](../missing-contracts-43-cfl-constructors/README.md)
  (row #43, `quirin-provider-cfl`);
- [MISSING-CONTRACTS-44-CMETRICS-REMAINDER](../missing-contracts-44-cmetrics-remainder/README.md)
  (row #44 remainder and the CMetrics projection bullet);
- [MISSING-CONTRACTS-46-OVERLAP-PROJECTIONS](../missing-contracts-46-overlap-projections/README.md)
  (row #46 remainder and the CFL projection bullet);
- [MISSING-CONTRACTS-CHUNKIO-PROJECTIONS](../missing-contracts-chunkio-projections/README.md)
  (the ChunkIO projection bullet).

USER DECISION 2026-12-04: the queue is worked five rows per batch, merged onto
one tip and evaluated by one full gate on that tip. No card ran the full gate.

## Decisions

- **No withdrawals** (USER DECISION 2026-12-05) still hold. ChunkIO noted that
  the landed `cio_stream_destroy` projection does not state the chunks it
  closes; it is recorded, not withdrawn.
- **Projections link in place.** Every projection carries `quant #view_of` its
  existing model, and no model module was moved. The queue section's older
  instruction to quarantine models under a subdirectory is not followed; #46
  notes this on the CFL bullet.
- **Live-revision pins** (USER DECISION 2026-12-05). Each card ran
  `pin --check` at `66910c10`, `046accf6` and `6d12f29c`. #42 pinned
  `flb_otel_utils_json_payload_get_wrapped_value` and
  `flb_otel_utils_clone_kvlist_from_otlp_json_array` with `--function` at all
  three (source changed, custody unchanged). No other card needed a
  per-revision pin.
- **Pin locks.** `providers/quirin-provider-cfl/contracts.lock` conflicted
  between #43 and #46. Resolution: the union of the `pinned` entries keyed by
  (function, module), sorted as `quirin-audit pin` writes it, with every
  shared entry identical on both sides (58 + 3 = 61). The fluent-bit lock
  merged without conflict. Totals against main:

  | Crate | Entries |
  |---|---|
  | `quirin-provider-fluent-bit` | 405 → 414 (+8 #42, +1 #46) |
  | `quirin-provider-cfl` | 54 → 61 (+4 #43, +3 #46) |
  | `qcore-provider-cmetrics` | 78 → 91 (+13 #44) |
  | `qcore-provider-chunkio` | 43 → 48 (+5) |

- **Generated files.** `contract-inventory.lock`, `contract-load-path.json`
  and `providers/contract-views.lock` were regenerated on the merged tree with
  `providers/contracts.py sync` and `quirin-audit views --sync`; the views lock
  goes from 54 to 75 multi-module functions and from 58 to 79 checked
  relations (+5 ChunkIO, +4 #46, +12 #44).
- **Hand-maintained lists.** `cycle19-resource-contracts.json` (131 → 138
  modules) and each crate's own list keep every card's lines.
- **Queue rows and report index.** Each card's row and projection bullet was
  taken from that card. The report index was regenerated.
- **#43 scoped gate.** It exited 1 (two root units and one slot-queue timing
  test). The card attributes the failures to its own concurrent
  `contracts.py check` rebuilding the shared `target/`; all three passed when
  rerun on the same tree. The full gate on this tip is the evidence.

## Live-revision checks on the merged tip

`providers/contracts.py sync` and `check`: exit 0. `quirin-audit views
--check`: exit 0 (75 functions, 79 relations).

`quirin-audit pin --check` (logs in the integrator's `private/r129/`) exits 1
at every revision, and only for withheld entries:

| Revision | fluent-bit not in force | cfl | ctraces | cmetrics | chunkio | libevent |
|---|---|---|---|---|---|---|
| `66910c10` | 17 | 0 | 3 | 0 | 0 | `mk_vhost_set` only |
| `046accf6` | 16 | 0 | 0 | 0 | 0 | `mk_vhost_set` only |
| `6d12f29c` | 16 | 0 | 0 | 0 | 0 | `mk_vhost_set` only |

Against r128 (16/15/15) the one added fluent-bit entry is
`flb_opentelemetry_logs_json_cfl_destroy`, which does not exist at the live
revisions (#42's revision-specific omission). None of the other 33 functions
declared by this batch is out of force at any live revision.

## Open decisions raised by the batch

Carried from r128 and still open: withdrawing `flb_lua_tomsgpack`; one rule
for thread-local getters; FB-PLUGIN-CB-INIT-EXIT-CUSTODY (#46's
`flb_input_instance_exit` and `flb_input_pause` wait on it).

New:

- `flb_output_new` and `flb_filter_new` (#46) retain `config` and `data`. The
  landed `flb_input_new` has the same shape and is declared with
  `resource_review_pending`. Whether these follow that precedent is a user
  decision.
- ChunkIO models: `chunkio/chunk_destructor.qv` gives `cio_chunk_delete` a
  one-parameter signature (the C function is `(ctx, st, name)`), and
  `chunkio/lock_state.qv` types `cio_chunk_is_locked`'s chunk `const`.
  Correcting either model would let a projection land.
- Vocabulary: an arena-conditional ownership mode (#43's six `*_in`
  constructors, 38 call sites), ownership moved into a caller-held container
  (`cmt_decode_opentelemetry_create`), conditional release of a caller
  argument on failure (`cmt_histogram_create`), and a stream closing its
  linked chunks (`cio_stream_delete`).
