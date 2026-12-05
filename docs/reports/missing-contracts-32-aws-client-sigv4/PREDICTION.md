# MISSING-CONTRACTS-32-AWS-CLIENT-SIGV4 prediction

Written after the probe (`c85d0d387`), before the semantic commit. Base
`27f1d9c55`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/aws/aws_client_sigv4.qv`, with
at most seven `resource_contract_v1` declarations (`flb_aws_client_destroy`,
`flb_aws_endpoint`, `flb_aws_error`, `flb_aws_aggregation_reset`,
`flb_aws_print_xml_error`, `flb_aws_print_error`, `flb_aws_imds_destroy`;
`flb_sts_provider_create` and `flb_signv4_do` are omitted fail-closed for
indirect calls with unproven effects) and changes no analyser code. A
declaration can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): every call site is in
`src/aws/*.c` or in AWS-using plugins (`out_kinesis_firehose`,
`out_kinesis_streams`, `out_cloudwatch_logs`, `out_s3`, `out_es`,
`out_opensearch`, `out_http`, `out_opentelemetry`,
`out_prometheus_remote_write`, `out_bigquery`, `filter_aws`). None of the
eight fluent-bit-system units calls any of the nine candidates (the only
textual match, `flb_aws_error_reporter_clean` in `src/flb_engine.c`, is a
different function). So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Its selection decides whether any calling plugin or `src/aws`
unit is read; where one is, a caller row blocked only by one of these calls
could move Unknown -> Safe, and none can move to Unsafe except through a
validated leak of an owned `flb_aws_endpoint` or `flb_aws_error` result, or a
validated use after `flb_aws_client_destroy` / `flb_aws_imds_destroy`.
