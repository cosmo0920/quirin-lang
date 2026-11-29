# FLB-SDS-REALLOC-CONTRACTS: prediction

Frozen before any tip measurement. Base `1c948fa14`.

**Disclosure.** The declarations (`quirin-provider-fluent-bit`
`fluent_bit/sds_lifetime.qv`), gateway rule 109 (`realloc_co_actual.rs`, its
route-G hook and three small hook points), the Lean module
`QCore.ReallocCoActual` and the fixtures
(`tests/slot_move_interior_borrow/flb_sds_contracts.rs`) were drafted in the
worktree before this file was committed. They were run only on the fixtures
and the rule's unit tests. The base runs below are the only native
measurements taken.

## Probe at base

* `src/flb_sds.c` and `include/fluent-bit/flb_sds.h` are byte-identical at
  046accf6 (prepared tree) and 66910c10 (fetched from the public upstream
  repository): SHA-256 `83bc0ffc6c68…` and `275ed9d6f8bf…`.
* Opt-in `current --monkey-linked` (046accf6, base release binary): 1,223
  Safe / 2 Pending / 3,572 Unknown / 7 Unsafe. **No** `call to uncontracted
  function flb_sds_*` leaf: the route's units are librdkafka, cmetrics,
  Monkey, ctraces, chunkio and two `src/flb_input_chunk.c` units, none of
  which calls an undeclared `flb_sds` function in an analysed row.
* fluent-bit-system route: 124 Safe / 320 Unknown / 4 Unsafe. Six leaves in
  four Unknown rows: `flb_sds_create_size` and `flb_sds_len_set` in both
  `flb_task_running_print` units (`src/flb_task.c`), `flb_sds_create` in both
  `flb_output_set_property` units (`src/flb_output.c`). No row is blocked by
  `flb_sds` leaves alone: each carries other refusals (`mk_list_size`,
  indirect access, unresolved identities, `flb_env_var_translate`, …).
* Rule 109's lexical census (`scripts/co_actual_census.py`) over the whole
  prepared tree: 9 reallocating calls whose first actual's name is read by
  another actual, none in a unit either route analyses (five in
  `lib/cfl/tests/sds.c`, two in `src/flb_sds.c`, one each in
  `in_elasticsearch` and `out_datadog`).

## Predicted moves

* Opt-in current: no status move and no changed row.
* System: no status move. The four rows above lose their `flb_sds` leaves
  (each may gain an unresolved-identity leaf instead) and stay Unknown.
* Corpus and slice: the pinned routes cannot run on this host (no
  `build/cycle19` inputs). The corpus's Fluent Bit units call the newly
  declared functions, so moves there are possible and are not predicted
  here; rule 109 can only add refusals.

```measure-prediction
route system
none
```
