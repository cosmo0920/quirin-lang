# MISSING-CONTRACTS-50-AWS prediction

Written after the probe (`5d46e8faf`) and before the semantic commit, on base
`79563be2f`. This is a prediction, not a measurement.

The card adds one provider module, `fluent_bit/aws/aws_generator_locks_compress.qv`
in `quirin-provider-fluent-bit`, with nine `resource_contract_v1`
declarations, one per row-50 candidate: `flb_aws_client_generator`,
`try_lock_provider`, `unlock_provider`, `removeProtocol`,
`is_error_reporting_enabled`, `flb_aws_compression_get_type`,
`flb_aws_compression_compress`, `flb_read_file` and `flb_aws_xml_error`. The
probe confirmed that all nine have external linkage in `src/aws/`. The card changes no analyser code, and a
declaration can only change a row that calls one of these functions.

The probe ([run/probe-system-refs.txt](run/probe-system-refs.txt)) found one
textual reference in the eight fluent-bit-system units:
`src/flb_engine.c:1877`, `is_error_reporting_enabled()`. It sits inside
`#ifdef FLB_HAVE_AWS_ERROR_REPORTER` (`:1876`), and the prepared build has
`FLB_AWS_ERROR_REPORTER:BOOL=OFF` (`fluent-bit-clang-production/CMakeCache.txt:552`),
so the preprocessed unit contains no call. No system row can move. The
lifecycle-census units call no candidate (the queue row records none).

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current's selection reads a calling unit, a
caller row blocked only by one of the declared calls could move from Unknown
to Safe. The calling units are `src/aws/flb_aws_credentials*.c`,
`src/aws/flb_aws_msk_iam.c`, `src/aws/flb_aws_compress.c`, and the plugin
units `out_s3`, `out_kinesis_*`, `out_cloudwatch_logs`, `out_es`,
`out_opensearch`, `out_http`, `out_opentelemetry`,
`out_prometheus_remote_write`, `out_bigquery`, `out_gcs` and `filter_aws`
(full list in [run/probe-call-sites.txt](run/probe-call-sites.txt)). The six
`is_error_reporting_enabled` calls are all under the same `#ifdef` and are
compiled out in the prepared build. Three declarations hand the caller
custody:

- `flb_aws_xml_error` returns an owned, nullable `flb_sds_t`, released by the
  already declared `flb_sds_destroy`.
- `flb_read_file` writes an owned `flb_calloc` buffer through `out_buf` on a
  `0` return, released by the already declared `flb_free`.
- `flb_aws_compression_compress` writes an owned `flb_malloc` buffer through
  `out_data` on a `0` return, released by `flb_free`.

A caller that drops one of these on some path without releasing it, or
without handing it to a declared consumer, can show a new leak candidate
there; a caller that ignores the return code of the two out-slot functions
refuses as `relational-untested` (Unknown).
