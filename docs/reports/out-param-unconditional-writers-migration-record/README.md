# OUT-PARAM-UNCONDITIONAL-WRITERS-REMAINDER: the migration record of the out-parameter writers

Commit `39da0e02b` declared `resource_written` for `rd_kafka_anyconf_dump` and
added five more out-parameter writers to `librdkafka/client.qv`, a module that
card RD-SLICE-READ's record pins by digest. [migration.json](migration.json)
records the changed and added text, with the module's digest before and after it.

`tests/support/sp2_premise_checkpoint.rs` reads the record: it takes the text out
again, checks both digests, and so still reaches the bytes the earlier records
pin. The declarations themselves are unchanged here.
