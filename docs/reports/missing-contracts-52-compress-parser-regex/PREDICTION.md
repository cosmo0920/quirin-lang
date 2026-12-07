# MISSING-CONTRACTS-52-COMPRESS-PARSER-REGEX prediction

Written after the probe (`439d8d518`) and before the semantic commit, on base
`36efb14d0`. This is a prediction, not a measurement.

The card adds one provider module, `fluent_bit/compress_parser_strptime.qv`
in `quirin-provider-fluent-bit`, with seven `resource_contract_v1`
declarations: `flb_gzip_compress`, `flb_zstd_compress`,
`flb_decompression_context_create`, `flb_decompress`,
`flb_decompression_context_get_append_buffer`, `flb_parser_decoder_do` and
`flb_strptime`. `flb_parser_do` and `flb_regex_parse` are omitted fail-closed
(see the report). The card changes no analyser code, and a declaration can
only change a row that calls one of these functions.

The probe ([run/probe-system-refs.txt](run/probe-system-refs.txt)) found no
reference to any row-52 candidate in the eight fluent-bit-system units, so no
system row can move. The lifecycle-census units call no candidate (the queue
row records none).

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current's selection reads a calling unit, a
caller row blocked only by one of the declared calls could move from Unknown
to Safe. The calling units are listed in
[run/probe-call-sites.txt](run/probe-call-sites.txt): the compressors in the
output plugins (`out_http`, `out_es`, `out_opensearch`, `out_loki`,
`out_splunk`, `out_datadog`, `out_stackdriver`, `out_forward` and others)
and `src/flb_http_common.c`; the decompression context in `in_forward`,
`in_tail` and `src/flb_compression.c`; `flb_parser_decoder_do` in the parser
back-ends; `flb_strptime` in `src/flb_time.c`, `src/flb_parser.c` and two
input plugins. Three declarations hand the caller custody:

- `flb_gzip_compress` and `flb_zstd_compress` write an owned `flb_malloc`
  buffer through `out_data` on a `0` return only, released by `flb_free`;
- `flb_parser_decoder_do` writes an owned msgpack buffer through `out_buf`
  on a `0` return only, released by `flb_free`;
- `flb_decompression_context_create` returns an owned nullable context,
  released by the already declared `flb_decompression_context_destroy`.

A caller that drops one of these on some path without releasing it can show
a new leak candidate there; a caller that does not test the return code of
the three out-slot functions refuses as `relational-untested` (Unknown). A
use of the append buffer after a later call naming the context refuses as
`interior-borrow-ended` (Unknown).
