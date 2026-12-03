# STD-MODULES-LIBC-CONTRACTS: prediction

Frozen before any tip measurement. Base `6912ac342` (r122).

**Disclosure.** The six declarations (`fwrite` in `libc/stdio.qv`, `htons` in
`libc/socket.qv`, `pthread_equal`, `sched_yield`, `thrd_equal`, `thrd_yield`
in `libc/threads.qv`), the regenerated `contract-inventory.lock`, the pinned
flexible entries in `contracts.lock` and the fixture tests
(`crates/qcore-c-gateway/tests/libc_gap_declarations/std_modules_libc.rs`)
were drafted in the worktree before this file was committed. They were run
only on those fixtures. The base routes were built (release binary built,
exit 0) but were still queued for an audit slot behind four long jobs, so
the probe below is static.

## Probe at base

1. **Fixtures.** Without the six declarations every fixture call keeps
   `call to uncontracted function \`NAME\`` (`Unknown`); the test's
   `without_card` side pins that at base text.
2. **Call sites in the measured units** (`grep -w` over the 046accf6 checkout,
   restricted to units in the production compile database):
   - `pthread_equal`: `src/flb_worker.c::flb_worker_lookup` (a
     `mk_list_foreach` over `config->workers` returning a `mk_list_entry`
     pointer) and `src/flb_downstream_worker.c::downstream_worker_runtime_is_worker_thread`
     (a loop over `runtime->workers[i]` reading two members and comparing
     with `pthread_self()`, which is declared);
   - `fwrite`: large flush and helper functions in `out_file/file.c`,
     `out_file/file_rotate.c`, `out_stdout/stdout.c`, `out_es/es.c`,
     `out_opensearch/opensearch.c`, `in_calyptia_fleet.c` and
     `src/flb_avro.c`, each with other refusals (record decoding, sds and
     msgpack calls, indirect accesses);
   - `htons`, `sched_yield`, `thrd_equal`, `thrd_yield`: no call site in the
     measured Fluent Bit or Monkey units outside the vendored libevent and
     mbedTLS trees, which the routes do not analyse.
3. **Earlier census.** LIBC-GAP-DECLARATIONS' census of every
   `call to uncontracted function` libc leaf in a 046accf6 `current` run
   (`docs/reports/archive/contracts-and-premises/libc-gap-declarations/README.md`)
   lists none of the six names. That run's selection differs from the opt-in
   `--monkey-linked` route, so it bounds, but does not fix, the count.

## Prediction

- **Opt-in current (`--monkey-linked`).** Rows naming one of the six lose
  that leaf. `downstream_worker_runtime_is_worker_thread` is the one row whose
  only refusal can be `pthread_equal`'s: predicted **Unknown -> Safe**, resting
  on the new `pthread_equal` declaration (two `u64` scalars borrowed, result
  owns nothing) and the existing `pthread_self` one. `flb_worker_lookup` keeps
  its `mk_list_entry` refusal and stays Unknown. Every `fwrite` caller stays
  Unknown on its other refusals. No row moves to Unsafe: the declarations
  create no obligation, and a stream already tracked by `fopen` was already a
  use at a borrowed position only where declared, so a `fwrite` after
  `fclose` would be a new candidate; no measured function writes after its
  own `fclose`.
- **fluent-bit-system.** No row names these callees in the system selection's
  units as far as the static probe shows; nothing moves.
- No Safe row moves away from Safe.

```measure-prediction
route current
move flb_downstream_worker.c::downstream_worker_runtime_is_worker_thread Unknown -> Safe
delta Safe +1
route system
none
```
