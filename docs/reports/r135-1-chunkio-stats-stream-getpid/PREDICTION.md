# R135-1 prediction (`cio_stats_get`, `cio_stream_get`, `getpid`)

Written after the base `6ac9abc02` probe ([probe.md](probe.md)), before any contract change. A prediction, not a measurement.

## Planned change

1. Declare `cio_stats_get` and `cio_stream_get` in existing `providers/qcore-provider-chunkio/contracts/chunkio/resource_content.qv`, pinned via `quirin-audit pin` at Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e` (and verified at live revisions `66910c10`, `046accf6`, and `6d12f29c`):
   - `cio_stats_get(ctx, stats)`: `resource_borrowed(ctx)`, `resource_borrowed(stats)`, `resource_return_none()`.
   - `cio_stream_get(ctx, name)`: `resource_borrowed(ctx)`, `resource_borrowed(name)`, `resource_return_borrowed_from(ctx, nullable)`.
2. Declare `getpid() -> i32` in existing `providers/quirin-provider-libc/contracts/libc/unistd.qv`, flexible per rule 10j (`requires resource_revision(flexible);`, `ensures normal resource_return_none();`).
3. Run `python3 providers/contracts.py sync` and `check`.

No analyser code, gateway rule, or Lean change.

## Expected movement

```measure-prediction
route system
move flb_storage.c::flb_storage_chunk_count Unknown -> Safe
move flb_storage.c::flb_storage_metrics_update Unknown -> Safe
delta Safe +4
route tail-pause
move tail_file.c::flb_tail_file_name Unknown -> Safe
delta Safe +1
```

### Scoped 3-file audit at `1a9b0d532` (`private/probe/r135-1-selection.json`)

- `src/flb_storage.c::flb_storage_chunk_count`: `Unknown` → `Safe` (`cio_stats_get` was its sole blocker).
- `src/flb_storage.c::flb_storage_metrics_update`: `Unknown` → `Safe` (`cio_stats_get` was its sole blocker).
- `plugins/in_tail/tail_file.c::flb_tail_file_name`: `Unknown` → `Safe` (`getpid` nested call was its sole blocker).
- `src/flb_input_chunk.c::generate_chunk_name`: stays `Unknown` (`indirect memory access is outside the resource projection` on `(uint64_t) tm.tm.tv_sec`/`tv_nsec`), with its `getpid()` call now contracted so R135-5 can move it to `Safe`.
- `src/flb_storage.c::get_or_create_rejected_stream`, `src/flb_storage.c::flb_storage_input_create`, and `src/flb_storage.c::metrics_append_general`: stay `Unknown`, losing their `cio_stream_get` / `cio_stats_get` uncontracted-callee diagnostics while retaining their remaining blockers (`cio_stream_create`, `msgpack_pack_*`, indirect access, `UnknownAlias`).
- Unit totals (1 config per file): `Safe=32, Unknown=94` → `Safe=35, Unknown=91` (`flb_storage.c` `Safe=3→5`, `tail_file.c` `Safe=8→9`, `flb_input_chunk.c` `Safe=21→21`).
