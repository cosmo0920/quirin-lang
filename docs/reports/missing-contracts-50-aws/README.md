# MISSING-CONTRACTS-50-AWS

USER DECISION 2026-12-04: work the queue rows five at a time (this is batch
r131, card R131-50). This card is queue row **#50** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `79563be2f` and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card changes one provider
contract module only: no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-50-AWS** (R131-50; USER DECISION 2026-12-04; queue row #50; [report](../../reports/missing-contracts-50-aws/README.md)). The new provider module `quirin-provider-fluent-bit:fluent_bit/aws/aws_generator_locks_compress.qv` sits beside `aws_client_sigv4.qv`, because every candidate is defined in `src/aws/`. It declares all nine row-50 candidates in resource contract v1, each against its body at `1a9b0d532`; the probe found external linkage for the four the brief flagged as possibly static (`try_lock_provider`, `unlock_provider`, `removeProtocol`, `is_error_reporting_enabled`), so nothing is omitted. `flb_aws_client_generator` returns the address of a file-static object and `is_error_reporting_enabled` and `flb_aws_compression_get_type` return an `int`: all three are custody-neutral, and the last borrows its keyword. `try_lock_provider` and `unlock_provider` wrap `pthread_mutex_trylock`/`_unlock` on `&provider->lock` and borrow `provider`; like `libc/pthread_mutex.qv` they state custody only, with no lock claim, and the rule-10q census, which reads bodies and its own program table, is unaffected. `removeProtocol` returns `endpoint` or `endpoint + strlen(protocol)`, declared `resource_return_interior(endpoint, nullable)`; no caller frees it. `flb_aws_xml_error` returns an owned nullable `flb_sds_t` (`flb_aws_xml_get_val`'s fresh copy), released by `flb_sds_destroy`. `flb_read_file` and `flb_aws_compression_compress` use the return-code disposition: on `0` a fresh non-NULL `flb_calloc`/`flb_malloc` buffer is written through the out slot, released by `flb_free`; every other return is -1 and leaves the slot unwritten. The compressor's one indirect call goes through a `static const` table whose three targets (`flb_gzip_compress`, `flb_zstd_compress` and the static snappy wrapper) were each read. Call sites re-measured at `1a9b0d532` equal the queue's (92 calls / 25 files). The crate was pinned with 0 flexible (425 pinned, 9 added, insertions only), and all nine declarations are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity (bodies identical there). `contracts.py sync`/`check` exit 0. The prediction is `route system` / `none`: the only system-unit reference (`flb_engine.c:1877`) is compiled out because the prepared build has `FLB_AWS_ERROR_REPORTER` OFF, and no census unit calls a candidate. This card does not run the system route or opt-in current; the integrator measures the batch. Follow-up: callee-internal scratch state on two compressor failure arms (`flb_gzip.c:226`, `flb_snappy.c:64`), provisional and not reaching the caller.

## Declarations

Module `quirin-provider-fluent-bit:fluent_bit/aws/aws_generator_locks_compress.qv`.
Every candidate is defined in `src/aws/`, so the module sits beside the
existing `fluent_bit/aws/aws_client_sigv4.qv` (one module per source
directory; existing modules are not moved or extended).

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_aws_client_generator` | `src/aws/flb_aws_util.c:318-321` | none (`()`) | none: `&default_generator`, a file-static object (`:314-316`) |
| `try_lock_provider` | `src/aws/flb_aws_credentials.c:859-867` | `provider` borrowed | none (`int`) |
| `unlock_provider` | `src/aws/flb_aws_credentials.c:869-872` | `provider` borrowed | none |
| `removeProtocol` | `src/aws/flb_aws_util.c:195-200` | `endpoint`, `protocol` borrowed | `resource_return_interior(endpoint, nullable)` |
| `is_error_reporting_enabled` | `src/aws/flb_aws_error_reporter.c:305-308` | none (`()`) | none (`int`) |
| `flb_aws_compression_get_type` | `src/aws/flb_aws_compress.c:79-96` | `compression_keyword` borrowed | none (`int`) |
| `flb_aws_compression_compress` | `src/aws/flb_aws_compress.c:98-115` | `compression_type`, `in_data`, `in_len`, `out_len` borrowed; `out_data`: `resource_out(nonnull)` on `0`, unwritten otherwise | none (`int`) |
| `flb_read_file` | `src/aws/flb_aws_util.c:149-192` | `path`, `out_size` borrowed; `out_buf`: `resource_out(nonnull)` on `0`, unwritten otherwise | none (`int`) |
| `flb_aws_xml_error` | `src/aws/flb_aws_util.c:629-632`, `:639-671` | `response`, `response_len` borrowed | `resource_return_owned(nullable)`, released by `flb_sds_destroy` |

The module header cites every fact by file and line. The points that
decided the modes:

- **The two out-slot functions** use the return-code disposition
  (C04.13), as `flb_fstore_file_content_copy` does (`fstore_storage.qv`).
  `flb_read_file` returns -1 on each of its four failures without writing
  `*out_buf` and 0 after writing a non-NULL `flb_calloc` buffer; the
  descriptor is closed on every path. `flb_aws_compression_compress` makes
  one indirect call, `o->compress(...)`, through the file-static
  `static const compression_options` table, whose only targets are
  `flb_gzip_compress`, `flb_zstd_compress` and the static
  `flb_snappy_compress_wrapper`. Each returns 0 after writing a fresh
  non-NULL `flb_malloc` block through `out_data`, or -1 (the snappy wrapper
  maps -1/-2/-3 to -1) without writing it; an unknown type returns -1. The
  callee set is closed and every target was read, so this is not a callback
  with unproven effects. Both buffers are released by `flb_free`
  (`resource_memory.qv`).
- **`removeProtocol`** returns `endpoint` or `endpoint + strlen(protocol)`:
  an interior pointer owning nothing. No caller frees the result: the STS
  provider frees `implementation->endpoint` only when `custom_endpoint` is
  false (`flb_aws_credentials_sts.c:266-267`, `:540-541`), and the
  `removeProtocol` arm sets it true (`:329`, `:626`). The result is declared
  `nullable`, the weaker claim (it is NULL only for a NULL `endpoint`, which
  `strncmp` dereferences).
- **The lock helpers** wrap `pthread_mutex_trylock` / `pthread_mutex_unlock`
  on `&provider->lock`. Their declarations state custody only, exactly as
  `libc/pthread_mutex.qv` does for `pthread_mutex_lock`/`_unlock`: nothing
  is allocated, freed or stored. No mutual-exclusion or trylock-success
  claim is made. `pthread_mutex_trylock` itself remains undeclared in
  `libc/pthread_sync.qv`; the thread-synchronization census (rule 10q)
  reads bodies and its program table, not these declarations, so its kept
  refusal of try locks is unchanged.
- **`flb_aws_client_generator`** returns the address of a file-static
  object: no allocation and no thread-local read, so no custody moves to the
  caller (`resource_return_none()`, the `getenv` and
  `flb_output_thread_instance_get` precedents). The brief's omission class
  "TLS/global pointers" was weighed: the function neither reads TLS nor
  stores or publishes anything, and its result carries no obligation. It is
  declared; the integrator may withhold it if the class is meant to cover
  every returned global address.
- **`is_error_reporting_enabled`** returns `getenv(...) != NULL`. All six
  call sites (`flb_log.c:1311`, `flb_engine.c:1877`, `flb_lib.c:223`,
  `:255`, `flb_utils.c:176`, `:185`) are inside
  `#ifdef FLB_HAVE_AWS_ERROR_REPORTER`, and the prepared build has
  `FLB_AWS_ERROR_REPORTER:BOOL=OFF`, so the declaration is inert there.

The header's NOT CLAIMED list covers: lock semantics; that the generator
object may be written or freed; that `removeProtocol`'s result differs
from `endpoint`; the log-callback reach of the `flb_error` calls
(W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT); the compressors' internal
scratch state on failure (see Follow-ups); contents and sizes; `errno`;
and argument nullability.

## Omissions

None. The brief names `try_lock_provider`, `unlock_provider`,
`removeProtocol` and `is_error_reporting_enabled` as possibly static: the
probe found a plain definition and a header prototype for each, so all four
have external linkage.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (calls/files in Fluent
Bit `src/` and `plugins/`). Every figure equals the queue row's:
`flb_aws_client_generator` 27/13, `try_lock_provider` 18/5,
`unlock_provider` 18/5, `removeProtocol` 7/5, `is_error_reporting_enabled`
6/4, `flb_aws_compression_get_type` 4/4, `flb_aws_compression_compress` 4/3,
`flb_read_file` 4/3, `flb_aws_xml_error` 4/2 (92 calls). Each has one
definition in `src/aws/` and a prototype in `include/fluent-bit/`; none is a
macro or static inline, and none was already declared under `providers/`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`7b715cbbd`) after the probe (`5d46e8faf`) and before the
semantic commit. [scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt): the only
fluent-bit-system reference is `src/flb_engine.c:1877`
(`is_error_reporting_enabled`), compiled out in the prepared build. The
lifecycle-census units call no candidate.

**Not measured by this card.** Per the batch brief, this card does not run
the fluent-bit-system route, opt-in current or the full-route audits; the
integrator measures the batch once. No moved row and no Unknown -> Safe
move is claimed. On opt-in current, caller rows in `src/aws/` and the AWS
output plugins blocked only by one of these calls could move; the three
custody-handing declarations can also expose a new leak candidate in a
caller that drops the buffer, and an untested return of the two out-slot
functions refuses as `relational-untested`.

## Pin and provider checks

PIN_SECTION

## Files likely to conflict

R131-49 and R131-51 also add modules to `quirin-provider-fluent-bit`, and
R131-INSTANCE-CONSTRUCTORS edits it:

- `providers/quirin-provider-fluent-bit/contracts.lock` and
  `contract-inventory.lock`: resolve by re-running pin and sync, or by the
  union of `pinned` entries.
- `providers/quirin-provider-fluent-bit/src/lib.rs` (`CONTRACTS`) and
  `cycle19-resource-contracts.json` (end of the fluent-bit group): keep
  every card's line.
- `providers/contract-load-path.json`.
- `docs/reports/INDEX.md`: regenerate.
- The row #50 line of `missing-contracts-queue.md` (this card's own row
  only).

## Follow-ups

- **Compressor scratch state on failure (provisional, callee-internal).**
  `flb_gzip_compress` returns -1 at `src/flb_gzip.c:226` after a deflate
  error without freeing `out_buf` (`:178`), and `flb_snappy_compress`
  returns -3 at `src/flb_snappy.c:64` without `snappy_free_env` for the
  environment `snappy_init_env` set up (`:51`). Neither reaches the caller's
  custody (the caller receives nothing on -1), so the declaration of
  `flb_aws_compression_compress` is unaffected. Recorded for those
  functions' own analysis, not as a validated upstream defect.
- **`flb_aws_client_generator` and the "global pointer" class.** If the
  integrator reads the brief's omission class as covering every returned
  global address, withhold this one declaration; nothing else in the module
  depends on it.

## Gate

GATE_SECTION
