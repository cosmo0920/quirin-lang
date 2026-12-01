# W44-CALLEE-REMAINDER: prediction

Frozen before any tip measurement. Measurement base `0da0e95c9`; the card's
base is `0da0e95c9` with the W44-CALLEE-NO-CORPUS-BODY tip `83f77026c`
merged ("merged base").

**Disclosure.** The declarations (sections appended to
`quirin-provider-libc`'s `libc/{stdlib,unistd}.qv` and
`quirin-provider-fluent-bit`'s `fluent_bit/scalar_helpers.qv`, and the new
`qcore-provider-cmetrics` module `cmetrics/prometheus_remote_write.qv`) and
their fixtures (`crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/w44_callee_remainder.rs`)
were drafted in the worktree before this file was committed, from W44's
tip re-count. They were run only through `providers/contracts.py sync`,
`quirin-audit pin` and the fixtures. The base and merged-base runs below are
the only native measurements taken.

## Probe (committed: `artifacts/recount-merged.json`)

* Base `0da0e95c9`: opt-in `current --monkey-linked` 1,223 Safe / 2
  Pending / 3,572 Unknown / 7 Unsafe; fluent-bit-system 126 / 0 / 318 / 4
  (both equal to W44's base).
* Merged base: opt-in 1,227 / 2 / 3,568 / 7; system 132 / 0 / 312 / 4
  (W44's measured tip figures). Re-count (W44's `recount.py`, `defs.py`):
  opt-in 136 no-body callees / 376 leaves / 194 rows naming one / 12 rows
  blocked by one alone (W44's tip had 135 / 375: `fgets` returned when W44
  withdrew it); system 108 / 427 / 45 / 16.
* No callee that blocks a row alone is declarable: every one is refused by
  an earlier card or owned elsewhere (W44 §3; this card's report §1).
* Declared by this card (23): libc `labs`, `getenv`, `backtrace`,
  `getentropy`, `uname`, `getpwnam`; Fluent Bit
  `flb_ring_buffer_mark_flushed`, `flb_router_chunk_context_init`,
  `flb_net_ctx_init`, `flb_net_setup_init`, `flb_tls_set_verify_hostname`,
  `flb_pack_init`, `flb_http_server_property_is_allowed`,
  `flb_plugin_alias_get`; CMetrics `prometheus__{label,time_series,
  metric_metadata,sample,write_request}__init`,
  `prometheus__write_request__{get_packed_size,pack,unpack,free_unpacked}`.
  Their leaves at the merged base: opt-in 16 (14 callees, 13 rows),
  system 20 (10 callees, 14 rows).
* `scripts/upper_bound.py` over those names on the merged-base reports:
  no row has every leaf among them (opt-in 13 rows touched, system 14);
  one opt-in row (`rd_rand_bytes`) keeps exactly one other leaf
  (`rd_rand_bytes_by_ossl`).

## Predicted moves

* Base -> tip carries W44's measured moves and nothing more: opt-in
  `rd_kafka_timers_interrupt`, `mk_user_undo_uidgid`,
  `mk_utils_gmt2utime`, `tls_pread` Unknown -> Safe (Safe +4); system
  `prop_key_check`, `random_uniform`, `backoff_full_jitter` in both units
  Unknown -> Safe (Safe +6).
* Merged base -> tip: no status move on either route. The card's 16 opt-in
  and 20 system leaves leave their rows, unless a declaration exposes an
  unresolved identity or another refusal in their place; every touched row
  stays Unknown on its other leaves.
* No Safe -> non-Safe move and no new Unsafe: every new declaration is
  borrowed-only, except `prometheus__write_request__unpack` (owned
  nullable result) and `__free_unpacked` (nullable release), whose only
  measured caller (`cmt_decode_prometheus_remote_write_create`) releases
  the result on both paths.
* Corpus and slice: the pinned routes cannot run on this host; not
  predicted.

```measure-prediction
route system
move src/flb_output.c::prop_key_check Unknown -> Safe
move src/flb_scheduler.c::random_uniform Unknown -> Safe
move src/flb_scheduler.c::backoff_full_jitter Unknown -> Safe
delta Safe +6
```
