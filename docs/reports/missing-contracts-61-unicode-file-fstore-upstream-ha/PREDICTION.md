# MISSING-CONTRACTS-61-UNICODE-FILE-FSTORE-UPSTREAM-HA prediction

Written after the probe (`3766e1a5e`), before the semantic commit. Base
`035b4637c`. A prediction, not a measurement.

The card adds two `quirin-provider-fluent-bit` modules, split by source
directory (same base name):

- `fluent_bit/unicode_file_fstore_ha.qv` (functions defined in `src/`):
  - `flb_file_read`: `path` borrowed, result owned nullable (an sds, released
    by the declared `flb_sds_destroy`);
  - `flb_fstore_create`: `path` borrowed (chunkio copies it), result owned
    nullable (released by the declared `flb_fstore_destroy`);
  - `flb_fstore_file_inactive`: `fs` borrowed, `fsf` released nonnull (the
    landed `flb_fstore_file_delete` reading);
  - `flb_upstream_ha_node_get`: `ctx` borrowed, result borrowed from `ctx`,
    nullable;
  - `flb_hash_table_create_with_ttl`: scalars borrowed, result owned nullable
    (the landed `flb_hash_table_create` it forwards to; released by the
    declared `flb_hash_table_destroy`);
  - `flb_hash_table_set_case_sensitivity`: borrows only.
- `fluent_bit/unicode/unicode_file_fstore_ha.qv` (`src/unicode/flb_conv.c`):
  `flb_convert_to_local_internal` and `flb_convert_to_utf_internal`, every
  pointer borrowed and `resource_callback_invoked_or_default(conv_func, _)`
  (the converter is called during the call only, with an internal code
  point; callers pass a literal `NULL` or a static designator).

No analyser code changes.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-unit-refs.txt](run/probe-unit-refs.txt),
[run/probe-unit-refs-046accf6.txt](run/probe-unit-refs-046accf6.txt)). The
`1a9b0d532` call counts reproduce the queue row: 6/6, 6/6, 5/5, 5/4, 5/4,
5/4, 5/2 and 5/2. None is a macro or a static inline.

**No live route reaches a candidate.**

- No census unit, system unit or the slice unit
  (`plugins/in_tail/tail_config.c`) calls any of the eight at `1a9b0d532`,
  nor at `046accf6` (the system route's tree) or `6d12f29c`.
- The corpus routes' Fluent Bit unit is `src/flb_input_chunk.c`, which calls
  none of them.

```measure-prediction
route system
none
route slice
none
```

A miss would be a row in a unit that the probe says does not call these
functions; the comparison would name it as unpredicted.

Opt-in current at `1a9b0d532` (the integrator measures it once for the
batch), where moves could show:

- `flb_env.c` (`flb_file_read` :175, :275) and the plugin store units
  (`s3_store.c`, `azure_blob_store.c`, `azure_kusto_store.c`, `gcs_store.c`,
  `calyptia.c`) could move Unknown -> Safe where the candidate was the only
  blocker.
- A caller that drops an `flb_file_read` / `flb_fstore_create` /
  `flb_hash_table_create_with_ttl` result on a path could show a
  provisional leak candidate. That is not an upstream defect until
  validated.
- `flb_fstore_destroy`'s own call of `flb_fstore_file_inactive` (`:545`)
  releases a list member no declared creator bound, which refuses rather
  than accuses.
- The `src/unicode/flb_utf8_and_*.c` wrappers write through `*dest`; their
  rows keep any other blocker. The gb18030 wrappers pass static converters,
  each of which must have an in-unit summary for the call to stand.
