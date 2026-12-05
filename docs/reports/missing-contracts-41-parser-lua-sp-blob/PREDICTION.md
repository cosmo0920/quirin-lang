# MISSING-CONTRACTS-41-PARSER-LUA-SP-BLOB prediction

Written after the probe (`31deb5cd0`), before the semantic commit. Base
`99e33064a`. A prediction, not a measurement.

The card adds provider modules named `parser_lua_sp_blob.qv` (one per Fluent
Bit source directory of the declared functions) with `resource_contract_v1`
declarations for the row-41 candidates that survive the audit, from
`flb_sp_aggregate_node_destroy`, `flb_lua_tompack`,
`flb_parser_decoder_list_destroy`, `flb_blob_db_unlock`,
`flb_lua_pushmsgpack`, `flb_sp_cmd_stream_prop_get`, `flb_sp_cmd_destroy`,
`flb_blob_db_file_set_aborted_state`, `flb_blob_db_file_fetch_part_count`,
`flb_luajit_destroy`, `flb_parser_tm2time_parser` and
`flb_parser_time_lookup`, and changes no analyser code. A declaration can only
change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): every call site is in
`src/stream_processor/*.c`, `src/stream_processor/parser/flb_sp_parser.c`,
`src/flb_lua.c`, `src/flb_luajit.c`, `src/flb_parser*.c`, `src/flb_blob_db.c`,
`plugins/out_s3/s3.c`, `plugins/filter_lua/lua.c` or
`plugins/processor_fts/fts_runtime.c`. None of the eight fluent-bit-system
units names any of the twelve candidates (the only family references are
`flb_sp_do`, `flb_sp_fd_event`, `flb_sp_create` and `flb_sp_destroy`, none of
which this card declares). So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit, a caller row blocked only
by one of the declared calls could move Unknown -> Safe. No row can move to
Unsafe except through a validated misuse (double release or use after release)
of a declared release (`flb_sp_aggregate_node_destroy`, `flb_sp_cmd_destroy`,
`flb_parser_decoder_list_destroy`, `flb_luajit_destroy`, if the audit keeps
them).
