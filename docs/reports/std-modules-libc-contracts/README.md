# STD-MODULES-LIBC-CONTRACTS

USER DECISION 2026-12-03 (verbatim): "we must evaluate and launch this card to
fill the existing gap of libc contracts", then "launch the four queued cards
and the census". Started on main `6912ac342` (r122); rebased twice at the coordinator's instruction, and the branch now sits on origin/main `129cd0eb9` (rebases onto `894306418`, then `129cd0eb9`, had no conflicts and no provider file changed on main). The card adds
`quirin-provider-libc` declarations for the libc calls the standard modules'
emitted C makes (STD-MODULES-O: `std.io`, `std.buffer`, `std.socket`,
`std.event`, `std.http`, `std.string`, `std.loop`). No gateway, loader, rule
or Lean change: each declaration uses the existing vocabulary and is a trusted
assumption about the C library (trust boundary 28), `revision flexible`.

## 1. Census (re-measured at `6912ac342`)

Script: [`scripts/libc_census.py`](scripts/libc_census.py) reading identifiers followed by `(` in
`crates/qcore-core/src/*c_emit.rs`, `io_emit.rs` and the three compat headers,
intersected with `providers/quirin-provider-libc/libc-names.txt`, minus English
words and Rust method names that `libc-names.txt` happens to contain (`all`,
`and`, `clone`, `from`, ...).

The brief counted 38 functions (23 declared, 15 undeclared). This census finds
**47 (26 declared, 21 undeclared)**. The difference is the C11 `<threads.h>`
names: `c11_threads_compat.h` defines `thrd_*`/`mtx_*` itself on its Windows
and Apple arms, but on GNU/Linux it includes the system `<threads.h>`, so the
emitted program calls glibc's `thrd_create`, `thrd_join`, `thrd_equal`,
`thrd_yield`, `mtx_init`, `mtx_destroy` (undeclared) and `mtx_lock`,
`mtx_unlock` (already declared). Conversely, the five `pthread_*`/`sched_yield`
names the brief lists are called only on the Apple arm.

| Function | Emitted by (arm) | Decision | Ground |
|---|---|---|---|
| `fwrite` | `io_emit.rs` text line (all) | **declared** (`stdio.qv`) | `fread` mirrored: stream used, buffer read |
| `htons` | socket compat (all arms) | **declared** (`socket.qv`) | `htonl`'s scalar statement |
| `pthread_equal` | c11-threads compat (Apple) | **declared** (`threads.qv`) | two scalars |
| `sched_yield` | c11-threads compat (Apple) | **declared** (`threads.qv`) | no argument, scalar status |
| `thrd_equal` | `<threads.h>` (GNU/Linux) | **declared** (`threads.qv`), widened past the brief | `pthread_equal`'s statement |
| `thrd_yield` | `<threads.h>` (GNU/Linux) | **declared** (`threads.qv`), widened past the brief | `void`, no argument |
| `socketpair` | event-poll compat (POSIX) | not declared | C04.6: multi-descriptor array out parameter, outside the vocabulary (W43-DESCRIPTOR-REFUSED-SHAPES) |
| `atexit` | event-poll compat (Windows AF_UNIX) | not declared | registration kept past the call, `sigaction`'s shape (LIBC-SIGACTION-ASYNC-HANDLER) |
| `pthread_create` | c11-threads compat (Apple) | not declared | rules 10j/10q, C04.10: retained `arg` and a callback run after the call |
| `thrd_create` | `mutex_c_emit.rs` (GNU/Linux) | not declared | same as `pthread_create` |
| `pthread_mutex_init` / `_destroy` | c11-threads compat (Apple) | not declared | in-place lifecycle; kinds are `regex`/`thread_key` only (CG25-IN-PLACE-RESIDUAL-PAIRS) |
| `mtx_init` / `mtx_destroy` | `mutex_c_emit.rs` (GNU/Linux) | not declared (unchanged) | same; `threads.qv` already records it |
| `thrd_join` | `mutex_c_emit.rs` (GNU/Linux) | not declared | the join obligation (C04.10) is bound by the census to `pthread_join` only; new follow-up STD-MODULES-C11-THRD-JOIN |
| `bind`, `connect`, `accept`, `sendto`, `recvfrom`, `getsockname` | socket/event compat | W43-LIBC-ABI-READER-SHAPES | transparent-union `sockaddr`; not this card's |

`htons` under glibc: `netinet/in.h:406` declares the function; under
`__OPTIMIZE__` (`in.h:415-431`) a macro replaces it by `__bswap_16 (x)`, a
`static __inline` header body over `__builtin_bswap16`, so at `-O1`+ no call
reaches the declaration. The emitted programs' native tests compile at `-O0`
(`compiler/tests/std_socket.rs`, `std_socket_inet.rs`), and only 3 of the 1,412 Fluent Bit
production compile commands pass an optimising flag (`-Os` 2, `-Og` 1; 91
pass `-O0`, the rest none), so almost everywhere the call is to the external
function.

Other spellings: no provider declares any of the nine under another name
(`grep -rn` over `providers/*/contracts`); `pthread_create` and the in-place
pairs are deliberately undeclared by rules 10j/10q and `threads.qv`, recorded
again in the new sections.

Windows API calls on the Windows arms (out of scope, no Windows provider):
`WSAStartup`, `WSAPoll`, `WSAGetLastError`, `closesocket`, `_beginthreadex`,
`WaitForSingleObject`, `CloseHandle`, `SwitchToThread`, `InitializeSRWLock`,
`AcquireSRWLockExclusive`, `ReleaseSRWLockExclusive`, `GetProcessHeap`,
`HeapAlloc`, `HeapFree`, `GetLastError`, `GetTempPathW`, `GetTempFileNameW`,
`DeleteFileW`, `WideCharToMultiByte`, `_stricmp`. New follow-up
STD-MODULES-WINDOWS-API-CONTRACTS.

## 2. Declarations

Six `extern fn`s, each `revision flexible`, every parameter
`resource_borrowed`, every result `resource_return_none()` (27 clauses):
`fwrite` (`libc/stdio.qv`, appended), `htons` (`libc/socket.qv`, inserted after
`ntohl`), `pthread_equal`, `sched_yield`, `thrd_equal`, `thrd_yield`
(`libc/threads.qv`, appended). Each section records the prototype it was read
from and what it does NOT claim (short writes, errors, byte order,
scheduling). `fwrite`'s count result decides no custody, so no return-code
disposition (C04.13) is stated. `libc/stdlib.qv` gains a comment-only section
recording why `atexit` stays undeclared; `threads.qv`'s section records
`pthread_create`, `thrd_create`, `pthread_mutex_init`/`_destroy` and
`thrd_join`; `socket.qv`'s records `socketpair`.

**Locks.** `providers/contracts.py sync` regenerated
`providers/quirin-provider-libc/contract-inventory.lock` (four modules' digests
and counts; no other crate's lock, `contract-load-path.json` unchanged).
`quirin-audit pin --source-root <046accf6 checkout> --crate quirin-provider-libc
--function ...` (the base release binary) wrote the six flexible entries in
`contracts.lock`. `providers/contracts.py check`: exit 0.

No gateway, loader, rule or Lean change; `gen_rule_docs.py` and
`gen_lean_roots.py` have nothing to regenerate.

## 3. Tests

`crates/qcore-c-gateway/tests/libc_gap_declarations/std_modules_libc.rs`, a
module of the existing `libc_gap_declarations` binary (GNU/Linux only; one
`#[path]` hook in `libc_gap_declarations.rs`). Production modules loaded byte
for byte, units include the host glibc headers:

- stdio: `fwrite` pass-through and `fopen`/`fwrite`/`fclose` `Safe`; a write
  after `fclose` `Unsafe` with `UseAfterClose`;
- socket: `htons` pass-through and a closed socket `Safe`; a socket left open
  `Unsafe` with `Leak`;
- threads: the four calls `Safe`; an allocation left unreleased across
  `sched_yield` `Unsafe` with `Leak`;
- without the six declarations every one of those calls keeps `call to
  uncontracted function`; the undeclared nine still refuse with it.

`cargo test -p qcore-c-gateway --test libc_gap_declarations` at the pre-rebase
tip: 11 passed, 0 failed (`private/card/t1.log`). LLP64 fixture scan over the
changed tests: exit 0 (0 counted: the binary is Linux-gated).

## 4. Measurement: NOT DONE

FROZEN by USER DECISION 2026-12-03 (r123 landing gate for five cards). The
base and tip opt-in current and fluent-bit-system runs at `6912ac342`, then
`894306418`, then `129cd0eb9` were queued or running in audit slots when each
rebase or the freeze stopped them; **no run finished, and no row figure is
claimed**. The prediction in [PREDICTION.md](PREDICTION.md) (one opt-in current
row, `downstream_worker_runtime_is_worker_thread`, Unknown -> Safe; nothing on
the system route) stands unmeasured; the r123 landing gate is its arbiter.
Pinned routes (`quirin-audit measure --declared`) cannot run on this host.

## 5. Gate: NOT DONE

Scoped gate (`gate_scope.py --base <base>`) was started three times and
stopped by the rebases and the freeze before its Rust suite ran; the r123
landing gate replaces it. Windows-target Clippy
(`--target x86_64-pc-windows-msvc --keep-going -D warnings`): exit 0 at
`6912ac342`-based, `894306418`-based and `129cd0eb9`-based tips. The Windows
simulation was not run; the touched binary is `cfg(all(target_os = "linux",
target_env = "gnu"))` and includes glibc headers, so Windows CI never builds it.

## 6. Follow-ups

- STD-MODULES-C11-THRD-JOIN (new): `thrd_join` on the GNU/Linux arm.
- STD-MODULES-WINDOWS-API-CONTRACTS (new): the Windows API calls of §1.
- Amended: STD-MODULES-O, W43-DESCRIPTOR-REFUSED-SHAPES (`socketpair`),
  CG25-IN-PLACE-RESIDUAL-PAIRS (`pthread_mutex_*`, `mtx_*`),
  LIBC-SIGACTION-ASYNC-HANDLER (`atexit`).
- Staleness: the brief's census (38 functions) omits the six C11 `<threads.h>`
  calls the GNU/Linux arm makes; see §1.
