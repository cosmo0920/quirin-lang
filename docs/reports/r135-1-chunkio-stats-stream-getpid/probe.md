# R135-1 base probe (`6ac9abc02`)

Base commit: `6ac9abc02e2c919d380fbc284924eca7da4cdf0f`.  
Target Fluent Bit revision: `1a9b0d532ff372562f215e69d83555599bbaa06e`.

## 1. Source and custody audit

### `cio_stats_get` (`lib/chunkio/include/chunkio/cio_stats.h:37`, `lib/chunkio/src/cio_stats.c:28-63`)

```c
void cio_stats_get(struct cio_ctx *ctx, struct cio_stats *stats)
```

- Zeroes `*stats` via `memset(stats, 0, sizeof(struct cio_stats))` (`:35`).
- Iterates `ctx->streams` (`:38-62`) and each `stream->chunks` (`:43-61`), incrementing scalar counters in `*stats`.
- For filesystem chunks, calls `cio_chunk_is_up(ch)` (`lib/chunkio/src/cio_chunk.c:616-631`), which reads `ch->st->type` and for `CIO_STORE_FS` calls `cio_file_is_up(ch, cf)` (`lib/chunkio/src/cio_file.c:1721-1731`), which checks the pure field macros `cio_file_native_is_open(cf)` (`cf->fd != -1`) and `cio_file_native_is_mapped(cf)` (`cf->map != NULL`) (`lib/chunkio/include/chunkio/cio_file_native.h:33-34`).
- Allocates nothing, frees nothing, stores no pointers, and reaches no `cio_log_*` call (`cio_options.log_cb` is never invoked).
- Unconditional custody: `resource_borrowed(ctx)`, `resource_borrowed(stats)`, `resource_return_none()`.
- Byte-identical across `1a9b0d532`, `66910c10`, `046accf6`, and `6d12f29c` (`diff -q` exit 0 on both `cio_stats.c` and `cio_stats.h`).

### `cio_stream_get` (`lib/chunkio/include/chunkio/cio_stream.h:37`, `lib/chunkio/src/cio_stream.c:98-111`)

```c
struct cio_stream *cio_stream_get(struct cio_ctx *ctx, const char *name)
```

- Iterates `ctx->streams` (`:103-108`), compares `strcmp(st->name, name) == 0` (`:105`), and returns `st` (`:106`) or `NULL` (`:110`).
- Allocates nothing, frees nothing, stores no pointers, and reaches no `cio_log_*` call (`cio_options.log_cb` is never invoked).
- Returned `st` is a stream node owned by `ctx->streams` (valid until `cio_stream_destroy` / `cio_destroy(ctx)`), or `NULL`.
- Unconditional custody: `resource_borrowed(ctx)`, `resource_borrowed(name)`, `resource_return_borrowed_from(ctx, nullable)`.
- Byte-identical across `1a9b0d532`, `66910c10`, `046accf6`, and `6d12f29c` (`diff -q` exit 0 on both `cio_stream.c` and `cio_stream.h`).

### `getpid` (`/usr/include/unistd.h:650`)

```c
extern __pid_t getpid (void) __THROW;
```

- POSIX pure scalar process-ID query (`__pid_t` = `int` = `i32` on x86_64-pc-linux-gnu, matching `setsid` in `libc/unistd.qv:111`).
- Takes no arguments, allocates/frees/retains nothing; `resource_return_none()`.
- Revision mode: `requires resource_revision(flexible);` (rule 10j, contract spec C06.2, matching every other declaration in `quirin-provider-libc`).

## 2. Module selection

- `cio_stats_get` and `cio_stream_get`: existing `providers/qcore-provider-chunkio/contracts/chunkio/resource_content.qv`, which already holds ChunkIO's unprojected `resource_contract_v1` helpers across `cio_chunk.c`, `cio_error.c`, `cio_meta.c`, `cio_os.c`, `cio_utils.c`, `cio_file_unix.c`, and `cio_file.c`, and is already in `resource_view` and `cycle19-resource-contracts.json`.
- `getpid`: existing `providers/quirin-provider-libc/contracts/libc/unistd.qv`, which already mirrors `<unistd.h>` and declares `getpagesize`, `geteuid`, `getegid`, and `setsid`.

No new contract module is needed, and no hand-maintained list (`src/lib.rs`, `contract-load-path.json`, `cycle19-resource-contracts.json`) needs to change.

## 3. Scoped base audit (`6ac9abc02`)

Command (via `gate_slot.py short`, receipt `private/gate-slot/20261210T051114Z-377489-short.json`, exit 0):

```sh
target/release/quirin-audit current \
  --checkout /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source \
  --profile-directory contract/profiles/fluent-bit \
  --compile-database /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json \
  --report private/probe/base/diag.json \
  --selection private/probe/r135-1-selection.json \
  --library-providers contract/profiles/fluent-bit/library-providers.json \
  --function-linker private/probe/base/fragments \
  --jobs 4
```

Unit totals (`functions=126 [Safe=32 Pending=0 Unknown=94 Unsafe=0]`):

- `src/flb_storage.c`: `Safe=3 Pending=0 Unknown=18 Unsafe=0`
- `plugins/in_tail/tail_file.c`: `Safe=8 Pending=0 Unknown=32 Unsafe=0`
- `src/flb_input_chunk.c`: `Safe=21 Pending=0 Unknown=44 Unsafe=0`

Target function verdicts and diagnostics on base `6ac9abc02`:

| Unit / Function | Base verdict | Base diagnostics involving target callees |
|---|---|---|
| `src/flb_storage.c::flb_storage_chunk_count` | `Unknown` | Sole: `call to uncontracted function cio_stats_get` |
| `src/flb_storage.c::flb_storage_metrics_update` | `Unknown` | Sole: `call to uncontracted function cio_stats_get` |
| `plugins/in_tail/tail_file.c::flb_tail_file_name` | `Unknown` | Sole: `nested call getpid inside a modeled call is outside the resource projection` |
| `src/flb_input_chunk.c::generate_chunk_name` | `Unknown` | `indirect memory access is outside the resource projection` (`(uint64_t) tm.tm.tv_sec`/`tv_nsec`; also calls `getpid()`, unblocked for R135-5) |
| `src/flb_storage.c::get_or_create_rejected_stream` | `Unknown` | `call to uncontracted function cio_stream_get` + `call to uncontracted function cio_stream_create` |
| `src/flb_storage.c::flb_storage_input_create` | `Unknown` | `call to uncontracted function cio_stream_get` + 8 other diagnostics (`cio_stream_create`, indirect access, `UnknownAlias`) |
| `src/flb_storage.c::metrics_append_general` | `Unknown` | `call to uncontracted function cio_stats_get` + `msgpack_pack_*` diagnostics |
