# MISSING-CONTRACTS-47-LIBC-PTHREAD

USER DECISION 2026-12-04: work the queue five rows at a time (this is batch
r131, card R131-47). This card is queue row **#47** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md),
POSIX mutex and thread lifecycle, crate `quirin-provider-libc`. The base is
`79563be2f`; call sites are measured at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. Each candidate was audited
against the documented POSIX/glibc contract and the landed specification, as
the landed libc modules are.

**Outcome: no row-47 candidate is declarable in resource contract v1 on this
base**, so the card adds no module and changes no provider file, analyser
code, rule, test or Lean. Each of the ten is omitted fail-closed for a reason
the specification or a pinned test fixes, and each omission is mapped below
to the vocabulary extension that would let it be declared. Following the user
decision that contracts must not be ignored, the follow-ups are recorded
against the existing tracking entries (and one new entry), with the
1a9b0d532 measurements, so the integrator can propose extension cards. This
is not a recommendation to close the row: it reopens with those extensions.

## Increment

**MISSING-CONTRACTS-47-LIBC-PTHREAD** (USER DECISION 2026-12-04, batch r131; queue row #47; [report](../../reports/missing-contracts-47-libc-pthread/README.md)). The ten row-47 candidates in `quirin-provider-libc` were audited against the POSIX/glibc contract and the landed specification, and none is declarable in resource contract v1 on base `79563be2f`, so the card adds no module and changes no provider file, analyser code, rule, test or Lean. Six open or close an in-place lifecycle on a caller object, outside the closed in-place kind set `regex`/`thread_key` (contract spec C04.6.1), where a neutral declaration would erase the obligation (the landed `libc/threads.qv` grounds for `mtx_init`/`mtx_destroy` and `pthread_attr_init`): `pthread_mutex_destroy` (100/34 calls/files at `1a9b0d532`), `pthread_mutex_init` (62/47), `pthread_mutexattr_init` (2/2), `pthread_attr_destroy` (2/1), `pthread_condattr_destroy` (2/1) and `pthread_attr_init` (1/1); the pinned tests `std_modules_libc::the_functions_the_card_leaves_undeclared_still_refuse` and `w48_external_callee_contracts::a_global_mutex_destroy_stays_uncontracted` fix the mutex pair as uncontracted. 58 of the 62 `pthread_mutex_init` and 98 of the 100 `pthread_mutex_destroy` first arguments are struct members, which C04.6.1's `&NAME` automatic binding would not admit even with a kind; the four attribute calls all pass `&NAME`. `pthread_mutex_trylock` (4/4), `pthread_cond_broadcast` (4/2) and `pthread_create` (11/10) are named intentionally undeclared by C04.10 (constraint 27, rules 10j and 10q). `pthread_exit` (4/3) is in the loader's `UNDECLARABLE_C_NAMES` (C04.3.3). One system unit calls a candidate (`src/flb_task.c:503`, `pthread_mutex_init`), which stays uncontracted; the prediction is `none`. The ledger appends the measurements to `CG25-IN-PLACE-RESIDUAL-PAIRS`, `RSCM-MUTEX-THREAD-IDENTITY-SYNC` and `RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`, and registers `LIBC-PTHREAD-TRYLOCK-CUSTODY` for the try-lock.

## Candidates and omissions

Call sites are calls/files in Fluent Bit `src/` and `plugins/` (`*.c`) at
`1a9b0d532`, from [scripts/count.sh](scripts/count.sh)
([run/probe-call-sites.txt](run/probe-call-sites.txt)). No candidate name is
defined, wrapped or `#define`d in the Fluent Bit tree, so every call is the C
library's. None is declared in resource v1 today (`rg "fn pthread_"` over the
provider contracts finds only `pthread_mutex_lock`/`_unlock`, the
`pthread_cond_*`/`pthread_join` set and the `threads.qv` helpers). Prototypes
are the audited host's `/usr/include/pthread.h`.

| Function | Calls/files | Prototype | Reason omitted | Would be declarable with |
|---|---:|---|---|---|
| `pthread_mutex_destroy` | 100/34 | `:786` | Finaliser of an in-place lifecycle (POSIX: the object becomes uninitialised; an implementation may release resources). The in-place kinds are `regex` and `thread_key` only (C04.6.1, gateway rule 11v); a borrowed declaration would erase the obligation (`threads.qv`, STD-MODULES-LIBC-CONTRACTS). Pinned as uncontracted by `std_modules_libc.rs` (`mutex_lifecycle`) and, for the C11 twin, `w48_external_callee_contracts.rs:193`. | An in-place kind `pthread_mutex` **and** a member/formal storage class (98 of 100 actuals are `&p->field`). `CG25-IN-PLACE-RESIDUAL-PAIRS`. |
| `pthread_mutex_init` | 62/47 | `:781` | Initialiser of the same lifecycle; same grounds and pinned test. Also the only candidate a system unit calls (`src/flb_task.c:503`, `&task->lock`). | As above (58 of 62 actuals are members, 2 `&NAME`, 2 other). |
| `pthread_create` | 11/10 | `pthread.h:202` | Retains `arg` and runs `start_routine` on a new thread after the call returns: C04.10 and rule 10j name it intentionally undeclared; `resource_callback_invoked` states only a callback run during the call. The condvar census binds it by name as the spawn hop (`condvar_census.rs:157`). | A spawned-entry clause ("the call starts a thread running E on A"), spec, grammar, loader, Lean. `RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`. |
| `pthread_mutex_trylock` | 4/4 | `:790` | C04.10: "try/timed mutex locks ... remain undeclared"; constraint 27 and rule 10q keep them refused. `libc/pthread_sync.qv` lists it under "Deliberately NOT declared". | Custody alone is `pthread_mutex_lock`'s (borrowed, `int` result), and the census already refuses it by name (`ReadRefusal::TryOrTimedLock`, `condvar_census.rs:181`), as it refuses the declared `cnd_wait` and `pthread_rwlock_rdlock`. A spec amendment of C04.10 (and the wording of constraint 27 / rule 10q) admitting a custody-only declaration. New entry `LIBC-PTHREAD-TRYLOCK-CUSTODY`. |
| `pthread_exit` | 4/3 | `:211` | In the loader's `UNDECLARABLE_C_NAMES` (C04.3.3 item 2, gateway rule on exit kinds): a thread exit abandons the frame's live resources while the process continues. | Nothing: permanently undeclarable by design. |
| `pthread_cond_broadcast` | 4/2 | `:1125` | C04.10 names it intentionally undeclared; constraint 27 keeps it refused; the loader rejects `resource_thread_sync(cond, cond_broadcast)` (`condvar_join_census.rs:665`). A plain borrowed declaration would make it the one condvar call the per-unit route applies, against C04.10's "per-unit routes MUST refuse every call carrying `resource_thread_sync`". | A `cond_broadcast` thread-sync role (loader, census discharge while the paired mutex is held, `QCore.CondvarJoin`). `RSCM-MUTEX-THREAD-IDENTITY-SYNC`. |
| `pthread_mutexattr_init` | 2/2 | `:874` | Opens an attribute-object lifecycle (POSIX: `pthread_mutexattr_destroy` may release what init allocated); outside the in-place kinds. | An in-place attribute kind; both actuals are `&NAME`, so C04.6.1's existing storage rule would bind them. `CG25-IN-PLACE-RESIDUAL-PAIRS`. |
| `pthread_attr_destroy` | 2/1 | `:288` | Finaliser of `pthread_attr_t` (glibc frees the attribute's extension, e.g. an affinity set); the landed `threads.qv` declines `pthread_attr_init` on this ground. | As above (both `&NAME`). |
| `pthread_condattr_destroy` | 2/1 | `:1198` | Finaliser of `pthread_condattr_t`; same grounds. | As above (both `&NAME`). |
| `pthread_attr_init` | 1/1 | `:285` | Declined by name in `threads.qv` ("OBJECT LIFECYCLE pairs"). | As above (`&NAME`). |

`pthread_create` measured 11/10 here against the queue's 10/10: the count
script does not blank comments or literals, and
`plugins/filter_geoip2/libmaxminddb-1.12.2/bin/mmdblookup.c:679` is a string
literal. The other nine figures equal the queue's.

**Lifecycle-census callers** (row note): `pthread_mutex_destroy` (`flb_input.c`
8), `pthread_mutex_init` (`flb_input.c` 3, `flb_task.c` 1),
`pthread_mutexattr_init` (`flb_input.c` 1), `pthread_condattr_destroy`
(`flb_input.c` 2). All stay uncontracted, so none can move.

**Sound remainder.** None on this base. A custody-only `pthread_mutex_trylock`
declaration would be custody-sound and would not relax the census, but it
contradicts C04.10's text, which a row card may not change; it is the
smallest extension (spec wording only) and is recorded first among the
follow-ups.

## Measurement and prediction

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`22edca7c6`) after the probe (`084bb8b1b`). Since no declaration is
added, no route can move: every candidate call keeps `call to uncontracted
function`. [scripts/system_refs.sh](scripts/system_refs.sh)
([run/probe-system-refs.txt](run/probe-system-refs.txt)) finds one candidate
call in the eight fluent-bit-system units, `src/flb_task.c:503`. The card does
not run the system route or opt-in current (batch brief); the integrator
measures the batch.

## Pin and provider checks

No provider file changed, so `quirin-audit pin` (at `1a9b0d532` and the
`--check` runs at `66910c10`, `046accf6`, `6d12f29c`) has no declaration of
this card to pin: per-revision counts are 0 added / 0 in force / 0 not in
force. `providers/contracts.py check` and the crate's tests were run on the
unchanged crate (Gate).

## Files likely to conflict

- The row #47 line of `missing-contracts-queue.md` (this card's only).
- `docs/reports/INDEX.md`: regenerate.
- R131-48 also targets `quirin-provider-libc`; this card touches none of the
  crate's files.

## Follow-ups

Ledger operations are in [integration-amendments.json](integration-amendments.json).

- **`CG25-IN-PLACE-RESIDUAL-PAIRS`** (append): the six in-place lifecycle
  candidates with their `1a9b0d532` figures and actual shapes. The mutex pair
  needs a kind and a member storage class; the four attribute calls need only
  kinds.
- **`RSCM-MUTEX-THREAD-IDENTITY-SYNC`** (append): `pthread_cond_broadcast` 4/2.
- **`RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`** (append): `pthread_create` 11/10.
- **`LIBC-PTHREAD-TRYLOCK-CUSTODY`** (register): a custody-only
  `pthread_mutex_trylock` declaration after a C04.10 amendment.
- **Stale comment once a follow-up lands**: `libc/pthread_sync.qv`'s
  "Deliberately NOT declared" list names `pthread_mutex_trylock` and
  `pthread_cond_broadcast`; whichever card declares one updates it there.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc47/` and
`private/gate/`. The scoped gate ran on tree `f9cd4f1f1` (records commit);
only this gate table was added after it.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 79563be2f --out private/gate` (scoped: 0 affected crates, no Lean, no provider gate) | 0 | 3 steps: submodules 0, fmt 0, Python 861 tests OK (136.8 s) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-libc --locked --offline` (unchanged crate) | 0 | 3 passed, 0 failed (doc-tests 0) |
| `providers/contracts.py check` (unchanged providers; run before the gate) | 0 | |
| `quirin-audit pin` / `--check` at `66910c10`, `046accf6`, `6d12f29c` | not run | no declaration added: 0 to pin at each revision |
| `quirin-audit views --check` | not run | no `#view_of` added |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (3 appends, 1 register; would write `wave-48-part13.md` and the matrix) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

No Rust code or test fixture changed, so no Windows-target Clippy and no
LLP64 scan were needed. No Lean change.
