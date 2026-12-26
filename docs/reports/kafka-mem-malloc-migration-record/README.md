# AO8: the migration record of `rd_kafka_mem_malloc`

Wave AO (card AO8, commit `b650e4f7e`) declared `rd_kafka_mem_malloc` in
`librdkafka/kafka_mem.qv`, a module that card SP10's record pins by digest.
[migration.json](migration.json) records the added text, with the module's digest
before and after it.

`tests/support/sp2_premise_checkpoint.rs` reads the record: it takes the added
text out again, checks both digests, and so still reaches the bytes the earlier
records pin. The declaration itself is unchanged here.
