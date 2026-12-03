# RELATIONAL-REFUSAL-PROVISIONAL-LEAK prediction

Written after the probe (`2f20e15e9`) and the base census, before the
semantic commit. Base `28c7684c6` (the merged harness tip `bbe816e84` changes
no analyser source). A prediction, not a measurement.

The change (rule 11r(12), rule 12m amended) only adds unresolved effects at a
refused rule 11r or 12m test, so it can only withdraw a leak leaf whose site
the refused test's condition handed on: a row can move only from provisional
`Unsafe` to `Unknown`, or lose a leak leaf while another violation keeps it
`Unsafe`. No row can become `Safe`.

Base census ([census.py](scripts/census.py), [refused_rows.py](scripts/refused_rows.py)):
fluent-bit-system has no row with a relational refusal; opt-in current has 9
(five CTraces `unpack_*` rows refusing `ctr_mpack_consume_string_or_nil_tag`,
three librdkafka cJSON rows refusing `add_item_to_array`,
`rd_kafka_push_telemetry_payload_compress` refusing the three compressors),
all `Unknown`, none with a violation leaf. So nothing can be withdrawn:

```measure-prediction
route corpus
none
route system
none
```

No leaf of either whole report changes. In the fixture population, the 12
case-2 rows whose refused test has its own line move `Unsafe -> Unknown` and
lose their `leak` leaf: the ten `object_*` assignment-form rows and both
`guard_spanning` rows; `object_unsigned` and `object_bool` become correct
abstentions (8 of 8). No other case row moves.
