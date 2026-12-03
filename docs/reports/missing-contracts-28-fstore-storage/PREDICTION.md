# MISSING-CONTRACTS-28-FSTORE-STORAGE prediction

Committed after the probe and before the semantic commit. Base `53a2ad246`
(main). Fluent Bit inputs: the prepared `1a9b0d532ff37` checkout and
compile database.

**What changes.** One new module, `fluent_bit/fstore_storage.qv`, declaring
five functions of `src/flb_fstore.c`: `flb_fstore_stream_create`,
`flb_fstore_file_create` (results borrowed from `fs` / `fs_stream`),
`flb_fstore_file_meta_set`, `flb_fstore_file_append` (all borrowed) and
`flb_fstore_file_content_copy` (a C04.13 out slot: fresh non-NULL `*out_buf`
on `0`, unwritten otherwise). `flb_storage_input_create` stays undeclared
(success-only retention of `cio` in `in->storage`). No gateway rule, schema
or route changes.

**Probe.** The fluent-bit-system selection
(`contract/profiles/fluent-bit/system-selection.json`: `sb.c`,
`flb_input_chunk.c`, `flb_storage.c`, `flb_task.c`, `flb_engine.c`,
`flb_engine_dispatch.c`, `flb_scheduler.c`, `flb_output.c`) contains no call
site of any of the five declared functions; its only candidate site is
`src/flb_storage.c:651` (`flb_storage_input_create`), which this card leaves
uncontracted. Every declared function's call sites lie in `src/flb_fstore.c`
(one internal `flb_fstore_stream_create` call) and in the `out_s3`, `out_gcs`,
`out_azure_blob`, `out_azure_kusto` and `out_calyptia` plugins, none of which
the system route reads.

**Predicted statuses: no move on the system route**, and no leaf change
(no selected unit names a declared function). Totals unchanged.

```measure-prediction
route system
none
```

The opt-in `current` route is not run by this card (the integrator measures
it once for the batch). There, rows of the five plugins that call these
functions may lose `call to uncontracted function` leaves; borrowed results
are ended by rule 12y at later calls naming places outside the borrow's
family, so this card makes no row-level prediction for that route and claims
no move there.
