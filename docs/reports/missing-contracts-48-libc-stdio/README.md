# R131-48 (MISSING-CONTRACTS-48-LIBC-STDIO)

USER DECISION 2026-12-04: work the queue five rows at a time (this is batch
r131). This card is queue row **#48** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `79563be2f`, and the call sites were measured at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card adds one provider
contract module. It changes no analyser code, no rule and no Lean.

## Increment

**R131-48 (MISSING-CONTRACTS-48-LIBC-STDIO)** (USER DECISION 2026-12-04, batch r131; queue row #48; [report](../../reports/missing-contracts-48-libc-stdio/README.md)). The new module `quirin-provider-libc:libc/stream_path_helpers.qv` declares four of the ten row-48 candidates in resource contract v1. They are trusted assumptions read from the documented POSIX/C11 contract and the audited host's prototypes, and they are flexible (rule 10j). `fputs` and `fputc` use a stream the caller keeps, and `unlinkat` uses a directory descriptor and reads a path. Each borrows every parameter and returns no custody, as `fwrite` and `unlink` already do. `realpath` is declared only under `resource_literal_argument(resolved, 0)` (C04.5). With a null `resolved`, POSIX says the result is allocated as if by `malloc`, so it is an owned nullable heap result released by `free`. Calls that pass a caller buffer stay uncontracted. Six candidates are omitted fail-closed. `fgets` and `readdir` return derived results, which the native descriptor binding refuses, and pinned native runs record both calls. `fscanf` can allocate through its variadic tail with a `%ms` conversion, and no tail clause states that. `strtok`'s `NULL`-first calls return a pointer into an earlier call's string, which is hidden static state. `getaddrinfo`'s list is released only by `freeaddrinfo`, but the closed kind set has no `addrinfo` kind, so under the heap kind `free(res)` would discharge it; `freeaddrinfo` alone decides nothing. Call sites at `1a9b0d532` are unchanged from the row (153 calls). The declarations cover 68 of them: `fputs` 29, `fputc` 24, `unlinkat` 10 and five literal-NULL `realpath` calls. `quirin-audit pin` exited 0: the crate's entries go from 190 to 194, all flexible, insertions only. `pin --check` exits 0 at `66910c10`, `046accf6` and `6d12f29c`, because the flexible entries bind at every revision. `contracts.py sync` and `check` exit 0. The prediction is that no fluent-bit-system row moves, because no system unit calls a candidate. The integrator measures the batch.

## Declarations

All four are `requires resource_revision(flexible)`. Each is a trusted
assumption about the C library (trust boundary 28), and no libc body is
analysed. No unit of the audited build defines `_FORTIFY_SOURCE`: of its
1,421 compile commands, 70 pass `-U_FORTIFY_SOURCE` and none passes `-D`.
Only 2 enable optimisation, which glibc's fortify wrappers also require. So
no unit sees a fortify inline wrapper of these functions.

| Function | Prototype (audited host) | Parameters | Result |
|---|---|---|---|
| `fputs` | `stdio.h:711-712` | `s`, `stream` borrowed | none (`int`) |
| `fputc` | `stdio.h:615` | `c`, `stream` borrowed | none (`int`) |
| `unlinkat` | `unistd.h:862-863` | `fd` (`i32`), `name`, `flag` borrowed | none (`int`) |
| `realpath`, only where `resolved` is a null pointer constant | `stdlib.h:962-963` | `name`, `resolved` borrowed | `resource_return_owned(nullable)`, heap, released by `free` (`libc/memory.qv`) and `flb_free` |

- **Stream and descriptor uses.** None of the three opens, closes,
  allocates or retains anything. A tracked `stream` or `descriptor` passed
  to one after its release is a `use_after_release` candidate (C04.6
  rule 6), as with `fwrite` and `unlink`.
- **`realpath`.** POSIX.1-2008 says that with a null `resolved` the result
  is allocated "as if by a call to malloc()" or is NULL. With a caller
  buffer, the result is that buffer or NULL, which is a conditional alias
  (`libc/stdlib.qv` records it). The literal premise selects the first arm
  only: every other call stays uncontracted.
- **NOT CLAIMED** (module header): short writes, the error indicator,
  buffering, `errno`, that a result is checked, file-system state,
  `AT_FDCWD` or any `flag` value, path contents or length, and `realpath`
  with a non-null `resolved`.

**Module placement.** Each libc module is named after its header or topic,
and every prototype here comes from one directory, `/usr/include`. So the
card adds one new module, `libc/stream_path_helpers.qv`, and leaves
`stdio.qv`, `unistd.qv` and `stdlib.qv` unchanged.

## Omissions

| Function | Calls/files | Reason |
|---|---|---|
| `fgets` | 24/18 | It returns exactly `s` or NULL (`resource_return_alias(s, nullable)`). The native descriptor binding (`crates/qcore-contract/src/descriptor_contract_binding.rs:272-290`) returns an error for any result mode other than `none` and `owned`, and the pinned native runs record `fgets` (`engine_dummy_null.jsonl` 11 times, `probe_libc.jsonl` once). A declaration would leave those runs unbindable; `libc/stdio.qv` already records this reason. A `none` result would drop the alias, so it is not a sound substitute. |
| `readdir` | 15/10 | It returns storage owned by the directory stream, which the next `readdir` and `closedir` invalidate. That is a `resource_return_borrowed_from(dirp, nullable)` shape, and the same binding refusal applies: `probe_libc.jsonl` records 7 calls. `libc/dirent.qv` also records the derived-result reason. |
| `fscanf` | 10/7 | It writes through its variadic tail, and a `%ms`/`%m[` conversion stores a fresh `malloc` allocation there. Neither `resource_variadic_data_tail` nor `resource_variadic_borrowed_tail` states created custody, and a literal-argument premise (C04.5) matches integers, not format strings. None of the 10 Fluent Bit calls uses `%m` (each reads one integer), but the declaration would bind by name everywhere. |
| `strtok` | 10/6 | It keeps a hidden static pointer, so `strtok(NULL, d)` (5 of the 10 calls) returns a pointer into the string an earlier call received. `resource_return_interior(s, …)` would bind those results to a NULL base and lose the use-after-release check. This is the global-state omission class. |
| `getaddrinfo` | 10/5 | `*res` holds a list exactly when the call returns `0`, which a C04.13 disposition can state (the spec's own example). The list must be released by `freeaddrinfo`, which frees every node and its `ai_canonname`. The closed kind set (C04.6) has no `addrinfo` kind, so a heap-kinded out slot would let `free(res)` discharge the list and leak the tail. |
| `freeaddrinfo` | 13/5 | Without its acquisition it decides nothing. A heap-kinded `resource_released` would also let it discharge a `malloc` result (`libc/socket.qv` records the same reason). |

## Call sites at `1a9b0d532`

[scripts/call_sites.sh](scripts/call_sites.sh) reruns R130-REFILL's
`measure_uncontracted.py` and writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (every call line).
Figures are calls/files in Fluent Bit `src/` and `plugins/`. They equal the
row's: `fputs` 29/3, `fgets` 24/18, `fputc` 24/5, `readdir` 15/10,
`freeaddrinfo` 13/5, `fscanf` 10/7, `strtok` 10/6, `getaddrinfo` 10/5,
`unlinkat` 10/5, `realpath` 8/5. None is a macro or a static inline in the
audited build. All ten are glibc functions, and the WAMR/mruby definitions
the measurement lists are other platforms' units. None was already declared
in resource v1 (`contracts.lock` at the base has none of the ten).
`realpath`'s literal-NULL calls are `src/flb_lib.c:736`,
`src/fluent-bit.c:822`, `src/config_format/flb_cf_fluentbit.c:500`
(`_WIN32` only), and `src/config_format/flb_cf_yaml.c:4087` (Windows only)
and `:4139`. Its caller-buffer calls are `src/flb_file.c:136`, `:140` and
`flb_cf_fluentbit.c:308`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`).
It was committed (`e695e2950`) after the probe (`4b75ca452`) and before the
semantic commit (`c16f8a29e`).
[scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt), which shows that
none of the eight fluent-bit-system units calls a candidate.

**Not measured by this card.** Per the batch brief, this card does not run
the system route or opt-in current. The integrator measures the batch once.
No moved row is claimed. PREDICTION.md lists the calling units where
opt-in current could move a caller row, and the new owned result of
`realpath(…, NULL)`.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-libc`: exit 0, "0 pinned, 194 flexible". The four new
  entries are flexible, as every libc entry is (rule 10j). The
  `contracts.lock` diff is insertions only (24 lines).
- The first pin, before sync, refused with `QI014`, because the load path
  did not yet list the module. The first `contracts.py sync` exited 1 and
  asked for the pin (`stale lock: unlinkat`), as designed. After the pin,
  sync exited 0. `contract-inventory.lock` records
  `libc/stream_path_helpers.qv` with 4 declarations and 22 clauses.
- **Live revisions** (USER DECISION 2026-12-05). `quirin-audit pin
  --source-root <tree> --check --crate quirin-provider-libc` reported
  "0 recorded, 0 in force through another revision, 0 not in force, 0 stale"
  and exited **0** at `66910c10`, `046accf6` and `6d12f29c`. A flexible
  entry binds at any revision, so no `--function` pin is needed. A first
  attempt ran while this worktree's own sync was rewriting
  `contract-load-path.json`. It refused with "declares no resource view to
  pin" (exit 2) and was discarded. Logs:
  `private/logs/check-{66910c10,046accf6,6d12f29c}.log`.
- The module is registered by hand in
  `providers/quirin-provider-libc/src/lib.rs` (`CONTRACTS`, sorted between
  `stdlib.qv` and `string.qv`) and in `cycle19-resource-contracts.json`
  (the end of the libc group, after `dirent.qv`).
- No host path was written under `providers/`.

## Files likely to conflict

R131-47 (libc pthread) is in the same crate. These files take one insertion
from each card:

- `providers/quirin-provider-libc/contracts.lock` and
  `contract-inventory.lock`: resolve by rerunning pin and sync.
- `providers/quirin-provider-libc/src/lib.rs` and
  `cycle19-resource-contracts.json`: keep both lines.
- `providers/contract-load-path.json`: regenerate with sync.
- `docs/reports/INDEX.md`: regenerate.

## Follow-ups (vocabulary, for the integrator)

- **`addrinfo` kind.** A pointer-carried kind admitted on `resource_out`
  under a C04.13 disposition and on `resource_released`. It would cover
  `getaddrinfo` (10/5) and `freeaddrinfo` (13/5). Their calls are in
  `src/flb_network.c` (6 and 9), `plugins/filter_kubernetes/kube_meta.c`
  (1 and 1) and the bundled libmaxminddb (3 and 3).
- **Derived results in the native descriptor binding.** If
  `descriptor_contract_binding.rs` could bind `alias`/`borrowed_from`
  results (a derived result acquires nothing), `fgets` (24/18,
  `alias(s, nullable)`) and `readdir` (15/10, `borrowed_from(dirp,
  nullable)` of a `directory` base) could be declared. `readdir` also needs
  a check that a derived base of the `directory` kind is admitted (C04.6
  lists no kind for derived results).
- **Format-directed variadic allocation.** A premise that restricts a
  declaration to string-literal formats with no `%m` conversion would
  cover `fscanf` (10/7).
- **Hidden-state derived results.** `strtok` (10/6) needs a result derived
  from the base of an earlier call. That is per-thread hidden state, the
  open thread-local and global getter decision.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/logs/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `gate_slot.py build -- cargo build --release --locked -p qcore-audit` | 0 | |
| `quirin-audit pin --crate quirin-provider-libc` (1a9b0d532) | 0 | 194 flexible (+4) |
| `providers/contracts.py sync` (after the pin) | 0 | |
| `quirin-audit pin --check --crate quirin-provider-libc` at `66910c10` / `046accf6` / `6d12f29c` | 0 / 0 / 0 | 0 not in force, 0 stale |
| `providers/contracts.py check` (tree `c16f8a29e`) | 0 | |
| `scripts/gate_scope.py --base 79563be2f --out private/gate` (scoped, head `c16f8a29e`, clean tree) | 1 | 18 steps. **Passed:** fmt and Clippy (root, gateway, contract) 0; probes 0; Python 861 tests OK; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (21,593 s); provider fmt 0; provider Clippy 0 (13,247 s). **Failed, environmental:** `submodules` 1, then `clippy-qcore-verification`, `clippy-qcore-verification-lib` and `rust-suite` 101. Each failure was a missing `third_party/libevent/event.c`: this worktree's libevent submodule had not been initialized (the brief's setup step had not taken effect), and the rust-suite built 0 units |
| Rerun of the four failed steps after `git submodule update --init third_party/libevent`, same argv, same tree (`private/gate-rerun/`) | 0 / 0 / 0 / 0 | submodules 0; both Clippy steps 0; the first rust-suite attempt exited 1 on a pre-created log directory (`FileExistsError`, the harness's mistake, kept as `rust-suite-attempt1.log`); the second rust-suite: 280 units, 5,244 passed, 0 failed, 12 ignored |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-libc --locked --offline` | 0 | 3 passed (doc-tests 0) |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | |

The records commit (README, amendments, queue row, report index) ran no
gate after it, per the brief. The live-revision checks ran on `9d0a5093f`,
which differs from `c16f8a29e` only in one comment line of the module
header. The pin lock and the contract digests are unchanged.
