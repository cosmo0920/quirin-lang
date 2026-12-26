# Quant Variant Inline-Wrapper Census — Codecs & Buffers: MPack, MsgPack, ChunkIO, LwRB (Card QVI8)

**Audited source revision:** Fluent Bit `da48bebbd878116853252914d9766491449e770f`
**Source root:** `build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source`
**Audited header trees (38 headers total):**
- `lib/mpack-amalgamation-1.1.1/` (`src/mpack/mpack.h`: 177 `MPACK_INLINE` definitions; **0** literal `static inline` definitions — `mpack.h:1210,1274` expands `MPACK_INLINE` to `inline`/`extern inline` on C99 and `static inline` only on pre-C99/tcc)
- `lib/msgpack-c/include/` (19 headers: 45 inline definitions — 4 `static inline int`, 3 non-`static` `inline int` in `pack.h`, plus 38 macro-expanded `inline int msgpack_pack_*` in `pack_template.h`)
- `lib/chunkio/include/chunkio/` (17 headers: 11 `static inline` definitions — 2 `int` under `#ifdef _WIN32`, 2 `ssize_t`)
- `lib/lwrb/` (`lwrb/src/include/lwrb/lwrb.h`: **0** `static inline` or `inline` definitions; all 16 public API functions are out-of-line `extern` declarations defined in `lwrb/src/lwrb/lwrb.c`)

**Headline result:** **0 admissible** `quant variant` candidates across all four libraries (8 literal `static inline` definitions returning signed `int`/`ssize_t`, plus 3 `MPACK_INLINE int` and 41 non-`static` `inline int` definitions — all **MUST REFUSE** fail-closed).

---

## 1. Summary Table of Verified `static inline` Functions Returning Signed `int` / `ssize_t`

### 1.1 Literal `static inline` Functions (`int` / `ssize_t`)

| # | File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|-----------|-----------|-------------------|------------------------|------------------------------|
| 1 | `lib/msgpack-c/include/msgpack/fbuffer.h:27` | `static inline int msgpack_fbuffer_write(void* data, const char* buf, size_t len)` | `fwrite(buf, len, 1, (FILE *)data)` | `assert(buf \|\| len == 0);` `if(!buf) return 0;` ternary `(1 == fwrite(...)) ? 0 : -1` | **MUST REFUSE** — borrows `data` (`FILE*`) and `const char* buf`; no conditional custody, out-slot, or `written` subject parameter. |
| 2 | `lib/msgpack-c/include/msgpack/sbuffer.h:60` | `static inline int msgpack_sbuffer_write(void* data, const char* buf, size_t len)` | `realloc(sbuf->data, nsize)`, `memcpy(...)` | `assert(...)`, `if(!buf) return 0;`, capacity-doubling `while` loop, `if(!tmp) return -1;`, updates `sbuf->data`/`alloc`/`size` | **MUST REFUSE** — multi-statement allocator/copy helper mutating interior-owned `sbuf->data` (already contracted unconditionally with `resource_interior_limited_owned(data, data)` in `providers/quirin-provider-msgpack/contracts/msgpack/sbuffer.qv:46-54`); no conditional custody/out/written subject. |
| 3 | `lib/msgpack-c/include/msgpack/vrefbuffer.h:115` | `static inline int msgpack_vrefbuffer_write(void* data, const char* buf, size_t len)` | `msgpack_vrefbuffer_append_copy(vbuf, buf, len)` or `msgpack_vrefbuffer_append_ref(vbuf, buf, len)` | `assert(...)`, `if(!buf) return 0;`, dynamic branch `if(len < vbuf->ref_size)` | **MUST REFUSE** — two-callee branch; `append_ref` (`vrefbuffer.c:110-133`) retains a non-owning raw alias `iov_base = (char*)buf` (never freed by `destroy`), not custody transfer, out-slot, or `written` initialization. |
| 4 | `lib/msgpack-c/include/msgpack/zbuffer.h:121` | `static inline int msgpack_zbuffer_write(void* data, const char* buf, size_t len)` | `msgpack_zbuffer_expand(zbuf)`, `deflate(&zbuf->stream, Z_NO_FLUSH)` | `assert(...)`, `if(!buf) return 0;`, sets `zbuf->stream.next_in`/`avail_in`, `while (avail_in > 0)` loop | **MUST REFUSE** — multi-callee loop over stateful zlib stream; no conditional custody/out/written subject parameter. |
| 5 | `lib/chunkio/include/chunkio/chunkio_compat.h:75` | `static inline int cio_getpagesize(void)` (`#ifdef _WIN32`, `#ifndef CIO_HAVE_GETPAGESIZE`) | `GetSystemInfo(&system_info)` | `SYSTEM_INFO system_info; GetSystemInfo(&system_info); return system_info.dwPageSize;` | **MUST REFUSE** — zero pointer parameters; pure scalar query (Windows-only `#ifdef _WIN32`). |
| 6 | `lib/chunkio/include/chunkio/chunkio_compat.h:82` | `static inline int cio_getpagesize(void)` (`#ifdef _WIN32`, `#else`) | `getpagesize()` | None (`return getpagesize();`) | **MUST REFUSE** — zero pointer parameters; pure scalar query (Windows-only `#ifdef _WIN32`). |
| 7 | `lib/chunkio/include/chunkio/cio_file_st.h:109` | `static inline ssize_t cio_file_st_infer_content_len(char *map, size_t size)` | `cio_file_st_get_meta_len(map)` | `content_length = size; content_length -= CIO_FILE_HEADER_MIN; content_length -= cio_file_st_get_meta_len(map);` | **MUST REFUSE** — pure scalar length computation over borrowed `map`; no custody, out-slot, or `written` subject. |
| 8 | `lib/chunkio/include/chunkio/cio_file_st.h:134` | `static inline ssize_t cio_file_st_get_content_len(char *map, size_t size, size_t page_size, int tainted_data_flag)` | `cio_file_st_get_meta_len(map)`, conditionally `cio_file_st_infer_content_len(map, size)` + `cio_file_st_set_content_len(map, content_length)` | `if (size < CIO_FILE_HEADER_MIN) return -1;`, big-endian 4-byte read from `map`, legacy-header upgrade `if (!tainted_data_flag && content_length == 0 && size > content_offset && content_buffer[0] != 0x00)` | **MUST REFUSE** — returns byte length `>= 0` or `-1`; conditionally patches 4 header bytes inside an already-initialized `map` only on a legacy-upgrade sub-condition, not a conditional custody transfer, out-slot, or whole-object `written` subject. |

### 1.2 Non-`static` `inline` / `MPACK_INLINE` Functions Returning Signed `int` (Checked for Completeness)

| # | File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|-----------|-----------|-------------------|------------------------|------------------------------|
| 9 | `lib/mpack-amalgamation-1.1.1/src/mpack/mpack.h:5651` | `MPACK_INLINE int mpack_expect_int_range(mpack_reader_t* reader, int min_value, int max_value)` | `mpack_expect_i32_range` / `mpack_expect_i64_range` | Compile-time `if (sizeof(int) == 4)` branch | **MUST REFUSE** — returns decoded payload `int` (errors recorded on `reader->error`); no custody/out/written subject. |
| 10 | `lib/mpack-amalgamation-1.1.1/src/mpack/mpack.h:5719` | `MPACK_INLINE int mpack_expect_int_max(mpack_reader_t* reader, int max_value)` | `mpack_expect_int_range(reader, 0, max_value)` | None | **MUST REFUSE** — value-returning decoder wrapper; no custody/out/written subject. |
| 11 | `lib/mpack-amalgamation-1.1.1/src/mpack/mpack.h:5791` | `MPACK_INLINE int mpack_expect_int(mpack_reader_t* reader)` | `mpack_expect_i32` / `mpack_expect_i64_range` | Compile-time `if (sizeof(int) == 4)` branch | **MUST REFUSE** — value-returning decoder wrapper; no custody/out/written subject. |
| 12 | `lib/msgpack-c/include/msgpack/pack.h:149` | `inline int msgpack_pack_str_with_body(msgpack_packer* pk, const void* b, size_t l)` | `msgpack_pack_str(pk, l)` then `msgpack_pack_str_body(pk, b, l)` | `if (ret != 0) { return ret; }` | **MUST REFUSE** — sequential two-callee serializer; no custody/out/written subject. |
| 13 | `lib/msgpack-c/include/msgpack/pack.h:156` | `inline int msgpack_pack_bin_with_body(msgpack_packer* pk, const void* b, size_t l)` | `msgpack_pack_bin(pk, l)` then `msgpack_pack_bin_body(pk, b, l)` | `if (ret != 0) { return ret; }` | **MUST REFUSE** — sequential two-callee serializer; no custody/out/written subject. |
| 14 | `lib/msgpack-c/include/msgpack/pack.h:163` | `inline int msgpack_pack_ext_with_body(msgpack_packer* pk, const void* b, size_t l, int8_t type)` | `msgpack_pack_ext(pk, l, type)` then `msgpack_pack_ext_body(pk, b, l)` | `if (ret != 0) { return ret; }` | **MUST REFUSE** — sequential two-callee serializer; no custody/out/written subject. |
| 15 | `lib/msgpack-c/include/msgpack/pack_template.h:282-904` (via `pack.h:114-128`) | 38 `inline int msgpack_pack_*` functions (fixed ints, cints, float/double, nil/bool, array/map, str/bin/v4raw/ext, timestamp) | Indirect callback `(*(user)->callback)((user)->data, buf, len)` | Stack-buffer encoding of MsgPack wire bytes | **MUST REFUSE** — indirect function-pointer callback; no conditional custody/out/written subject. |

### 1.3 Notable Non-Signed Inline Findings (Out of `§C04.13.2a` Signed-Integer ABI)

- **`lib/msgpack-c/include/msgpack/timestamp.h:25`** — `static inline bool msgpack_object_to_timestamp(const msgpack_object* obj, msgpack_timestamp* ts)`:
  Genuinely initializes `*ts` (`tv_sec`, `tv_nsec`) **only** when returning `true` (ext type `-1` and size 4/8/12) and leaves `*ts` completely unwritten when returning `false`. This is the **only** conditional-`written` inline function in the four audited libraries, **but MUST REFUSE** under `§C04.13.2a` item 1 because its return type is `bool`, not signed `i32`/`i64`.
- **`lib/mpack-amalgamation-1.1.1/src/mpack/mpack.h`** — 10 `MPACK_INLINE` functions return fixed-width signed integers (`int8_t`/`int16_t`/`int32_t`/`int64_t`: tag accessors, big-endian loaders, `mpack_expect_i*_max`) and 9 return enum `mpack_error_t` (`mpack_writer_error`, `mpack_reader_error`, `mpack_reader_flag_if_error`, `mpack_reader_track_*`, `mpack_tree_error`, `mpack_node_error`). All are pure value/error-flag queries or internal tracker helpers with no custody, out-slot, or `written` subject (**MUST REFUSE**).

---

## 2. Ready-to-Use `quant variant { ... };` and `trait ...: quant_variant` Snippets

**None (0 admissible candidates).**

Under `§C04.13.2a` (inline `quant variant` blocks) and `§C04.23` (`trait ...: quant_variant`), every audited signed `int`/`ssize_t` inline function in MPack, MsgPack, ChunkIO, and LwRB fails admission because none wraps a conditional `custody(p)`, `out(slot, nonnull|nullable)`, or `written(slot)` disposition over a signed integer return code. Strictly fail-closed, no `quant variant { ... };` or `trait ...: quant_variant` declarations are emitted for these four libraries.

- Existing unconditional contracts (`providers/quirin-provider-msgpack/contracts/msgpack/sbuffer.qv`, `providers/qcore-provider-chunkio/contracts/chunkio/cio_file_st.qv`, `providers/quirin-provider-mpack/`, `providers/quirin-provider-lwrb/`) remain sufficient for the in-scope inline helpers.
- **Follow-up (out of scope for signed `int`/`ssize_t`):** If `§C04.13.2a` is ever extended to `bool`-returning C functions, `msgpack_object_to_timestamp` (`lib/msgpack-c/include/msgpack/timestamp.h:25`) is the sole conditional-`written(ts)` candidate in these four libraries.
