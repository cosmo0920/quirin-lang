# MISSING-CONTRACTS-59-CMETRICS-CODEC-LABELS prediction

Written after the probe (`22a57d2c1`) and before the semantic commit, on base
`035b4637c`. This is a prediction, not a measurement.

The card adds one provider module, `qcore-provider-cmetrics:cmetrics/resource_codec_labels.qv`,
with ten `resource_contract_v1` declarations, one for each row-59 candidate:

- owned, nullable results: `cmt_encode_text_create` and
  `cmt_encode_opentelemetry_create` (a fresh CFL SDS string), and
  `cmt_histogram_buckets_create_size` (a fresh `struct cmt_histogram_buckets`);
- NULL-guarded releases: `cmt_encode_text_destroy` and
  `cmt_encode_opentelemetry_destroy` (both `cfl_sds_destroy`);
- conditional out slots: `cmt_encode_msgpack_create` (`*out_buf` written with
  a fresh non-NULL buffer exactly on `0`) and `cmt_decode_prometheus_create`
  (`*out_cmt` written with a fresh non-NULL context exactly on `0`);
- borrow-all: `cmt_label_add`, `cmt_gauge_get_val` and `cmt_counter_get_val`.

No candidate is planned as an omission. The card changes no analyser code,
and a declaration can only change a row that calls one of these functions.

The probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)) found that one of the
eight fluent-bit-system units calls a candidate: `src/flb_output.c` calls
`cmt_histogram_buckets_create_size` twice (`:2222`, `:2237`), both in
`flb_output_init_all` (the census-unit callers "output 2" of the queue row).
Each result is passed to `cmt_histogram_create`, which stays uncontracted
(omitted fail-closed by row #44 for its conditional `buckets` transfer), so
`flb_output_init_all` keeps that blocker and its other ones, and stays
Unknown. No system row can move:

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current's selection reads a calling unit
(`src/flb_pack.c`, `src/http_server/api/v2/metrics.c`,
`src/flb_metrics_exporter.c`, `src/flb_input_metric.c`,
`src/opentelemetry/flb_opentelemetry_otlp_proto.c`,
`src/opentelemetry/flb_opentelemetry_metrics.c` and the plugin units in the
probe), a caller row blocked only by one of these calls could move from
Unknown to Safe. Some declarations can also expose new findings:

- the three owned results and the two out slots: a caller that drops one on
  some path can show a new leak candidate, and a caller that frees one twice
  a new double-free candidate. Such a candidate is provisional, not an
  upstream defect.
- `cmt_histogram_buckets_create_size` callers hand the result to the
  uncontracted `cmt_histogram_create`; those rows keep that blocker
  (`src/flb_output.c`, `src/opentelemetry/flb_opentelemetry_metrics.c`,
  `plugins/filter_log_to_metrics/log_to_metrics.c`).
- `src/flb_input_metric.c:96` forwards its own `out_buf` parameter as the
  slot actual rather than `&NAME`, which the conditional-out-slot reading
  refuses (C04.13); that row stays Unknown.
