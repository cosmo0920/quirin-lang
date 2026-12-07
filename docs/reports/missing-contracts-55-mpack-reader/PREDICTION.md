# MISSING-CONTRACTS-55-MPACK-READER prediction

Written after the probe (`5cd7eefdf`), before the semantic commit. Base
`36efb14d0`. A prediction, not a measurement.

The card adds one module to `quirin-provider-mpack`, `mpack/reader.qv`,
mirroring `src/mpack/` of the bundled mpack copies (the landed `writer.qv`'s
directory). It declares six of the eight row-55 candidates, each body read in
all four copies at `1a9b0d532`:

- `mpack_reader_error`, `mpack_reader_flag_error`, `mpack_skip_bytes`,
  `mpack_discard` and `mpack_done_ext`: `reader` borrowed, every scalar
  borrowed, `resource_return_none()` (the landed reader primitives'
  reading);
- `mpack_reader_init_data(reader, data, count)`: all borrowed, plus
  `resource_retained_by(data, reader)` (C04.14: the reader keeps `data` and
  `data + count` as its read bounds). The declaration is withheld from the
  plain function map, so an unaware consumer still reads the callee as
  uncontracted.

Two are omitted fail-closed: `mpack_read_tag` (returns `mpack_tag_t` by
value; C04.1 admits no structure result) and `mpack_reader_remaining` (writes
a pointer into the buffer the reader references through its `const char **`
slot; no derived out-slot mode names a buffer a holder references). No
analyser code changes.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-unit-refs.txt](run/probe-unit-refs.txt)): every Fluent Bit call
site is in `src/flb_mp.c`, `src/flb_time.c` or `src/flb_lua.c`. None of the
eight r128 lifecycle-census units and none of the eight r129 system units
calls a candidate. The system route therefore reads no call of a declared
function, and no system row can move.

```measure-prediction
route system
none
```

Outside the system route (not run by this card): the bundled cmetrics,
ctraces and cprofiles decoders call `mpack_read_tag`, `mpack_reader_error`,
`mpack_reader_init_data`, `mpack_reader_remaining` and
`mpack_reader_flag_error` (`cmt_mpack_utils.c`, `cmt_decode_msgpack.c`,
`cmt_otlp_metadata.c`, `ctr_mpack_utils.c`, `ctr_decode_msgpack.c`,
`cprof_mpack_utils.c`, `cprof_decode_msgpack.c`). On a route that analyses
those units, a caller row whose only uncontracted leaves were
`mpack_reader_error` or `mpack_reader_flag_error` calls could move Unknown ->
Safe. Most of them also call the omitted `mpack_read_tag` or
`mpack_reader_remaining` and keep that blocker. Every `mpack_reader_init_data`
actual measured there is `&in_buf[*offset]`, a cast expression or a member
holder (`&context.reader`), which rule 12t refuses as `retention-undecided`,
so no row moves on that call. No row can move to Unsafe: every declaration
transfers no custody.
