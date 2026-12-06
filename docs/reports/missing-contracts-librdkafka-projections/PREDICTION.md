# R130-RDKAFKA prediction

Written after the probe (`00ee033ac`), before any provider change. Base
`9e1ef771a`. A prediction, not a measurement.

The probe ([run/probe.txt](run/probe.txt)) and the bodies at `1a9b0d532`
leave no candidate of the librdkafka bullet declarable:

- `rd_refcnt_add0` is a macro for `rd_atomic32_add(R, 1)` in the audited
  build (`HAVE_ATOMICS_32` is 1), and a `static RD_INLINE` otherwise.
- `rd_refcnt_sub0`, `rd_kafka_q_enq0` and `rd_kafka_q_deq0` are header
  `static RD_INLINE` definitions.
- `rd_refcnt_destroy_final` does not exist in librdkafka 2.15.0.
- `rd_kafka_q_destroy_final` is a real function, but it frees the queue only
  when `RD_KAFKA_Q_F_ALLOCATED` is set, and it drops a forward-queue reference
  and destroys queued ops whose cascade can reach `rk_conf` callbacks.

So the card adds no declaration, changes no provider file and no analyser
code. No unit's input changes. No call site exists in Fluent Bit `src/` or
`plugins/` (0/0 for all six), so no fluent-bit-system row can move:

```measure-prediction
route system
none
```

The same holds for opt-in current and every other route: with no provider
change, no row on any route can move.
