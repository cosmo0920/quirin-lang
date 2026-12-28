# RD-SLICE-READ: the migration record of the `rd_slice` readers

Commit `5a097ae38` declared `rd_slice_read`, `rd_slice_peek` and
`rd_slice_read_uvarint` in `librdkafka/client.qv`, a module that card FQ-16's
record pins by digest. [migration.json](migration.json) records the added text,
with the module's digest before and after it.

`tests/support/sp2_premise_checkpoint.rs` reads the record: it takes the added
text out again, checks both digests, and so still reaches the bytes the earlier
records pin. The declarations themselves are unchanged here.
