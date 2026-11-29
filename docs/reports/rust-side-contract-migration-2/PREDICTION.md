# RUST-SIDE-CONTRACT-MIGRATION phase 2: plan and prediction

Committed after the probe (`139f70abe`) and before any semantic change.
Base: `6940d59db` (main, integrate/r100).

## Plan: one destination per class A, B and D item

User decision of 2026-11-29: production crates carry no built-in contract
about a C callee. Each fact either moves to a provider `.qv` (**i**) or
leaves production for a testing-only crate (**ii**), where production then
reads the call fail-closed. Census at base: A 1, B 195, D 218
(`census-base.json`).

| item (census group, hits) | where in Rust | dest. | owner and form | this card |
|---|---|---|---|---|
| reads-only (B, 7) | `list_length_bound::READ_ONLY_LIBRARY` | i | quirin-provider-libc, new literal-fact module `libc/frame_effects.qv` (`callee == "N"; object_writes == 0;`, the G06 fact grammar `libc/callee_effects.qv` already uses) | **moved** |
| `__errno_location` non-null (A, 1) | `null_deref/ast.rs::is_errno_location` | i | `nonnull_result()` (G05e) in a quirin-provider-libc bounds module, loaded by every route running the null pass | remainder |
| zero-filled allocation (B, 2) | `constructed_state::ZEROING_ALLOCATORS` | i | a literal fact `result_zero_filled == 1` on `calloc` (libc) and `rd_calloc` (qcore-provider-librdkafka), the reader of this card's module | remainder |
| descriptor close (B, 1) | `legacy_descriptor_cells::statement_step` | i | a literal fact `closes_descriptor_argument == 0` on libc `close` | remainder |
| byte writer (B, 56) | 7 lists in 7 modules | i | a literal fact `writes_bytes_argument == P` on libc's declarations; the five lists reconciled first (each keeps its narrowing: moving is not widening) | remainder |
| no-return outside custody (B, 14) | `null_deref/ast.rs::NO_RETURN_BUILTINS`, `condvar_census` exits | i | `abort`, `exit`, `__assert_fail`: the existing `resource_no_return()` read from the environment; `_exit`, `_Exit`, `quick_exit`, `__assert`: new libc declarations (custody widening measured first); `pthread_exit`, `longjmp`, `siglongjmp` (rule-10j undeclarable): a non-local-exit fact; `__builtin_trap`, `__builtin_unreachable`: the builtins provider | remainder |
| mutex and thread identity (B, 12) | `condvar_census`, `stop_paths` | i | new `resource_thread_sync` operations (mutex lock, unlock, init, destroy, broadcast) and thread-identity facts in `libc/pthread_mutex.qv`, `libc/threads.qv` | remainder |
| thread spawn (B, 6) | 4 modules, `pthread_create` | i | a spawned-entry clause on libc `pthread_create` (r97 landed without it: its callback clause states a during-call invocation only) | remainder |
| nonzero-argument premise (B, 6) | `bit_count_builtins::BUILTINS` | i | the compiler-builtins provider (decision needed: see the report) plus a site premise bound to rule 94's guard reader | remainder |
| value identity (B, 18) | 11 modules, `__builtin_expect*` | i | the compiler-builtins provider plus a value-identity fact | remainder |
| compiler builtins (B, 73) | atomics, `va_list`, null walk | i | the compiler-builtins provider | remainder |
| program binding tables (D, 38) | census and loop-owner tables | i | quirin-provider-fluent-bit literal-fact module | remainder |
| chunkio lifecycle API (D, 5) | `obligation_derivation::LIFECYCLE_API` | i | qcore-provider-chunkio literal-fact module | remainder |
| contract relation registry (D, 31) | `contract_views::REGISTERED_RELATIONS` | i | a provider-side relation manifest | remainder |
| caller frame table (D, 2) | `caller_frame::FRAMES` | i | qcore-provider-librdkafka | remainder |
| descriptor observation calls (D, 108) | `descriptor_observation` kinds | i | a data module beside `library/descriptor_native_observation.qv` | remainder |
| checker bindings (D, 34) | libcurl checker table | i | generated from quirin-provider-libcurl's declarations | remainder |

Every item has a sound contract-side form, so no item is planned as (ii)
now. A (ii) retirement would be proposed only for a fact a later batch finds
no sound clause for, measured first. The end-to-end mechanism is built
anyway (a testing-only crate whose facts reach a gateway run through the
same reader as production, never through production's own load), with one
test, so such a retirement has somewhere to go.

## What this card changes

Rule 48's frame reads the read-only C library functions from
quirin-provider-libc's `libc/frame_effects.qv` instead of a Rust table. The
module declares exactly the seven libc names of the table (`memcmp`,
`strcasecmp`, `strcmp`, `strlen`, `strncasecmp`, `strncmp`, `strnlen`); the
compiler builtin `__builtin_expect` stays in Rust (value-identity group). The
reader is total or refused: a malformed module, a duplicate callee or a
nonzero fact admits no library function, which only refuses more loops
(`frame-callee-undefined`).

## Prediction

The list-length bound is a fact no verdict reads, selected only with
`QCORE_LOOP_MEASURE_PROPERTY` and a premise file. Neither measured verdict
route sets them, so no verdict row can move on either:

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Parity runs** (Fluent Bit `046accf6`, base and tip each built from its own
`git archive` tree): the opt-in `current --monkey-linked` and
fluent-bit-system reports have the same rows and statuses; the
fluent-bit-system route with rule 44/48 selected (`system-loops.sh`, the
Fluent Bit premise file) has identical loop-measure rows, including every
`list_bound` and its `frame_library`. Any difference stops the item.
