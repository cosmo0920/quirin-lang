# R133-58 prediction

Written after the probe (`b8b61195c`) and before the semantic commit, on base
`035b4637c`. This is a prediction, not a measurement.

The card adds one provider module, `librdkafka/conf_poll_topic.qv`, to
`qcore-provider-librdkafka`, with seven `resource_contract_v1`
declarations: `rd_kafka_err2str`, `rd_kafka_last_error`, `rd_kafka_name`,
`rd_kafka_topic_name` (a `quant #view_of librdkafka/null_deref.qv`
projection), `rd_kafka_conf_set_opaque`, `rd_kafka_conf_destroy` and
`rd_kafka_poll`. It omits three fail-closed: `rd_kafka_conf_set`,
`rd_kafka_destroy` and `rd_kafka_topic_destroy`. The card changes no
analyser code, and a declaration can only change a row that calls one of
these functions.

The probe ([run/system-refs.txt](run/system-refs.txt)) found that none of
the eight fluent-bit-system units calls any of the ten candidates. No system
row can move:

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. The calling units are `src/flb_kafka.c`,
`src/aws/flb_aws_msk_iam.c`, `plugins/in_kafka/in_kafka.c`,
`plugins/out_kafka/kafka.c`, `plugins/out_kafka/kafka_config.c` and
`plugins/out_kafka/kafka_topic.c` ([run/probe.txt](run/probe.txt)). Where
opt-in current reads one of them:

- `rd_kafka_err2str`, `rd_kafka_last_error`, `rd_kafka_name` and
  `rd_kafka_topic_name` are borrow-only (the last two return a pointer
  derived from their argument); a caller row blocked only by one of them
  could move from Unknown toward Safe.
- `rd_kafka_conf_destroy` is the first declared release of the owned
  result of the already declared `rd_kafka_conf_new`: a caller that drops a
  conf on a path where `rd_kafka_new` was not reached could show a new leak
  candidate. The calls after `rd_kafka_new` stay Unknown (`rd_kafka_new` is
  undeclared).
- `rd_kafka_conf_set_opaque` retains `opaque` in `conf`: a caller that frees
  the opaque while the conf lives could show a new candidate.
- `rd_kafka_poll` states its callback invocations; where a member's run set
  is not closed or a candidate has no contract the call is refused by name
  (rule 12n), so its rows stay Unknown with a named reason rather than an
  uncontracted callee.
