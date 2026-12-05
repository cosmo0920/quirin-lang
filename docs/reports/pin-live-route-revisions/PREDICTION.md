# PIN-LIVE-ROUTE-REVISIONS prediction

Written after the read-only pin checks and body comparisons, before the pin
commits. Base `ddc6364e3` plus the revert of its withdrawal (`ed1f468ef`,
USER DECISION 2026-12-05). A prediction, not a measurement.

The card adds reviewed identities to existing lock entries at the three live
revisions and changes no contract text and no analyser code. A newly in-force
contract can only change a row that calls it: a caller held `Pending` on
`contract-pin-mismatch` for that call loses the hold and is decided by its
other callees (it may stay `Pending` on another held call, or become `Safe`,
`Unknown` or a validated `Unsafe`).

The system route audits `046accf6`. Of the contracts pinned there, the eight
fluent-bit-system units call these (probe: `scripts/system_refs.py` and
`scripts/enclosing.py` on the `046accf6` tree):

| Newly in force at `046accf6` | Calling system row |
|---|---|
| `flb_mp_count_log_records` | `flb_input_chunk.c::get_input_chunk_record_count`, `flb_input_chunk.c::flb_input_chunk_map`, `flb_input_chunk.c::input_chunk_append_raw` |
| `cio_meta_write` (chunkio) | `flb_input_chunk.c::input_chunk_write_header`, `flb_input_chunk.c::flb_input_chunk_write_header_v2` |
| `flb_output_upstream_set` | `flb_output.c::flb_output_upstream_ha_set` |
| `flb_tls_create` | `flb_output.c::flb_output_proxy_tls_ca_check`, `flb_output.c::flb_output_init_all` |

No other pinned function (and none of the omissions) is named by a system
unit. Each listed row may leave `Pending`; whether it does depends on its
other callees, so the target status is left open:

```measure-prediction
route system
move flb_input_chunk.c::get_input_chunk_record_count Pending -> *
move flb_input_chunk.c::flb_input_chunk_map Pending -> *
move flb_input_chunk.c::input_chunk_append_raw Pending -> *
move flb_input_chunk.c::input_chunk_write_header Pending -> *
move flb_input_chunk.c::flb_input_chunk_write_header_v2 Pending -> *
move flb_output.c::flb_output_upstream_ha_set Pending -> *
move flb_output.c::flb_output_proxy_tls_ca_check Pending -> *
move flb_output.c::flb_output_init_all Pending -> *
```

A row in this list that was not `Pending` on one of these calls before will
show as a missing move; that is a wrong guess about its prior hold, not a
change of verdict. The corpus and twelve-home routes (`66910c10`) and the slice
(`6d12f29c`) can move the same way for callers of the contracts pinned there;
this card does not predict them row by row (the integrator measures the
batch). No row can become `Safe` through a contract that stays withheld (the
omissions), and no `Unknown` becomes `Safe` except through a discharged
obligation.
