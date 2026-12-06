# R130-RDKAFKA: librdkafka projections

USER DECISION 2026-12-04 (the missing-contract work goes five cards per batch;
batch r130). This card covers the librdkafka bullet of the section "Existing
detailed `.qv` models not yet projected" of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `9e1ef771a`. Bodies were read at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e` (bundled
`lib/librdkafka-2.15.0/src/`).

No candidate can be declared, so the card changes no provider file, no
analyser code, no rule and no Lean. It records the six omissions.

## Increment

**R130-RDKAFKA** (USER DECISION 2026-12-04, batch r130; the librdkafka bullet of "Existing detailed `.qv` models not yet projected"; [report](README.md)). The six librdkafka candidates were read at `1a9b0d532` (bundled librdkafka 2.15.0). None can be projected to resource contract v1, so the card adds no declaration and changes no provider file. `rd_refcnt_add0` is a macro for `rd_atomic32_add(R, 1)` in the audited build (`HAVE_ATOMICS_32` is 1; `rd.h:351`) and a `static RD_INLINE` otherwise (`:343-349`). `rd_refcnt_sub0` (`rd.h:354-366`), `rd_kafka_q_enq0` (`rdkafka_queue.h:398-409`) and `rd_kafka_q_deq0` (`:513-521`) are header `static RD_INLINE` definitions. `rd_refcnt_destroy_final` does not exist in librdkafka 2.15.0. Beyond their form, the reference counts fall under the decided reference-count class (`client.qv`, "Reference counts"), `rd_kafka_q_enq0` moves an op into a queue's custody, and `rd_kafka_q_deq0` hands an op back to the caller through a pointer the caller already holds. Neither transfer is a v1 mode. `rd_kafka_q_destroy_final` (`rdkafka_queue.c:57-78`) is a real function but is omitted fail-closed: it frees the queue only when `RD_KAFKA_Q_F_ALLOCATED` is set (`:76-77`); it drops the forward queue's reference (`rd_kafka_q_fwd_set0`, `:179-182`); and it destroys every queued op (`rd_kafka_q_purge0`, `:233-238`), a cascade that can run `rk_conf` callbacks. None of the six has a call site in Fluent Bit `src/` or `plugins/`. The three defining files are byte-identical at `66910c10`, `046accf6` and `6d12f29c`, so the outcome is the same at every live revision. The prediction is that no row moves on any route.

## Candidates

| Function | Model (module) | Form at `1a9b0d532` | Decision |
|---|---|---|---|
| `rd_kafka_q_destroy_final` | `librdkafka/queue_destructor.qv` (also the destructor of `typed_queue.qv`'s `KafkaQueue`) | function, `src/rdkafka_queue.c:57-78`; prototype `rdkafka_queue.h:152` | omitted: conditional free, reference drop, callback cascade |
| `rd_refcnt_add0` | `librdkafka/refcount.qv` | macro `rd.h:351` (`HAVE_ATOMICS_32`); `static RD_INLINE` `rd.h:343-349` under `RD_REFCNT_USE_LOCKS` | omitted: macro (inline on the other arm); reference count |
| `rd_refcnt_sub0` | `librdkafka/refcount.qv` | `static RD_INLINE`, `rd.h:354-366` | omitted: static inline; reference count |
| `rd_refcnt_destroy_final` | `librdkafka/refcount.qv` (destructor of `KafkaReference`) | absent: no file under `lib/`, `src/`, `include/` or `plugins/` names it | omitted: no such function |
| `rd_kafka_q_enq0` | `librdkafka/typed_queue.qv` | `static RD_INLINE`, `rdkafka_queue.h:398-409` | omitted: static inline; transfer into a queue |
| `rd_kafka_q_deq0` | `librdkafka/typed_queue.qv` | `static RD_INLINE`, `rdkafka_queue.h:513-521` | omitted: static inline; transfer out of a queue |

`memory.qv` and `client.qv` name these functions only in comments. They hold
no declaration of any of the six.

## Why each is omitted

- **`rd_kafka_q_destroy_final`.** The body takes the queue lock and frees
  `rkq_qio` when it is set (`:60-63`). It calls `rd_kafka_q_disable0`, then
  `rd_kafka_q_fwd_set0(rkq, NULL, 0, 0)`. That call drops the forward
  queue's reference through `rd_kafka_q_destroy` when `rkq_fwdq` is set
  (`rdkafka_queue.c:179-182`). It then calls `rd_kafka_q_purge0(rkq, 0)`,
  which runs `rd_kafka_op_destroy` on every queued op (`:233-238`). It
  destroys the mutex and the condition (`:72-73`). Last, it calls
  `rd_free(rkq)` **only when `rkq->rkq_flags & RD_KAFKA_Q_F_ALLOCATED`**
  (`:76-77`). Queues built by `rd_kafka_q_init` in place are not freed. An
  example is the stack `localq` of `rdkafka_queue.c:567`, initialised at
  `:614` and destroyed through `rd_kafka_q_destroy_owner` at `:647`. That makes three
  separate omission grounds:
  - `resource_released(rkq)` is false for an embedded queue, and
    `resource_borrowed(rkq)` is false for an allocated one: a conditional
    free.
  - The drop of the forward queue's reference is a reference count.
  - The op cascade reaches `rk_conf` callbacks; the model itself names
    `rk_plugin_callback_closure`.

  The model reads the queue as discharged on every path (`queue_is_discharged`,
  `live_queues - 1`). That is a statement about the logical queue, not about
  the heap object, so it does not entail a v1 release.
- **`rd_refcnt_add0`.** In the prepared production build
  `generated/config.h:5` sets `HAVE_ATOMICS_32 1`, so `RD_REFCNT_USE_LOCKS`
  is not defined (`rd.h:288-290`). The name is then the macro
  `rd_atomic32_add(R, 1)` (`rd.h:351`), and after preprocessing no call keeps
  it. On the other arm it is a `static RD_INLINE` (`:343-349`). Neither form
  can be declared. The function is also a reference keep: `memory.qv` and
  `client.qv` record that reference operations are declared only on named
  wrappers whose bodies show the object (card REFCOUNT-RESOURCE-KIND), and
  `refcount.qv` states custody in terms of the count, not unconditionally.
- **`rd_refcnt_sub0`.** A `static RD_INLINE` on both arms (`rd.h:354-366`):
  a locked or atomic decrement, then an assertion when the count goes below
  zero. It is also a reference drop, and its model's
  `final_release_iff_reference_count_zero` makes custody depend on the count.
- **`rd_refcnt_destroy_final`.** No such function or macro exists in
  librdkafka 2.15.0 at `1a9b0d532`, nor at the three live revisions, whose
  `rd.h` is byte-identical. The library has `rd_refcnt_destroy` (`rd.h:314-327`:
  a `static RD_INLINE` under `RD_REFCNT_USE_LOCKS`, otherwise an empty macro)
  and `rd_refcnt_destroywrapper`/`2` (`:384-398`, macros). `refcount.qv`
  names it only as the destructor of its abstract `KafkaReference` type.
- **`rd_kafka_q_enq0`.** A `static RD_INLINE` (`rdkafka_queue.h:398-409`).
  It links `rko` into `rkq->rkq_q` (at the tail, at the head, or sorted by
  priority) and updates the queue's counters, with no lock. Custody of the
  op moves into the queue on every path. That is the move into a container
  that v1 cannot name (compare `cmt_decode_opentelemetry_create`, queue row
  #44). The declared `rd_kafka_q_enq` (`header_inlines.qv`) can use
  `resource_consumed` only because its caller loses the op on every exit;
  `rd_kafka_q_enq0`'s only caller, `rd_kafka_q_enq1` (`:456`), is itself an
  inline.
- **`rd_kafka_q_deq0`.** A `static RD_INLINE` (`rdkafka_queue.h:513-521`).
  It unlinks `rko` from `rkq->rkq_q` and updates the counters. Its result is
  `void`; the op comes back to the caller through the `rko` pointer the caller
  already holds. The model's `result<own<KafkaQueueEntry>, QueueEmpty>` has
  no counterpart in the C signature, and v1 has no mode for "this argument
  becomes owned by the caller".

## Call sites at `1a9b0d532`

[scripts/probe.sh](scripts/probe.sh) -> [run/probe.txt](run/probe.txt).
Calls/files, definitions, prototypes and macro heads excluded:

| Function | `src/` + `plugins/` | bundled `lib/librdkafka-2.15.0/src/` |
|---|---|---|
| `rd_kafka_q_destroy_final` | 0/0 | 1/1 (inline `rd_kafka_q_destroy0`, `rdkafka_queue.h:238`) |
| `rd_refcnt_add0` | 0/0 | 4/1 (`rd.h` macros) |
| `rd_refcnt_sub0` | 0/0 | 4/1 (`rd.h` macros) |
| `rd_refcnt_destroy_final` | 0/0 | 0/0 |
| `rd_kafka_q_enq0` | 0/0 | 1/1 |
| `rd_kafka_q_deq0` | 0/0 | 6/2 |

None of the six had a `resource_contract_v1` declaration before this card.

## Live revisions

[scripts/revisions.sh](scripts/revisions.sh) ->
[run/revisions.txt](run/revisions.txt). `rd.h`, `rdkafka_queue.h` and
`rdkafka_queue.c` of librdkafka 2.15.0 are byte-identical at `1a9b0d532`,
`66910c10`, `046accf6` and `6d12f29c`. So every decision above holds at each
live revision. No declaration exists, so there is nothing to pin and no
`pin --check` to run.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`290496dbd`) after the probe. With no provider change, no unit's
input changes, so no row can move on any route. No route was run: the batch
brief leaves the system route and opt-in current to the integrator, and
`measure --declared` cannot run on this host. Behaviour parity is not
required, because no existing model or declaration changes.

## Provider checks

The card does not touch `providers/`. It runs no pin, `contracts.py sync` or
`views --sync`, and it adds no entry to `contracts.json` (this crate's
module list form) or `cycle19-resource-contracts.json`.

## Files likely to conflict

- the "Existing detailed `.qv` models not yet projected" section of
  `missing-contracts-queue.md` (this card edits only its librdkafka bullet);
- `docs/reports/INDEX.md` (regenerate).

## Follow-ups

- **`refcount.qv` names a destructor that does not exist.** `KafkaReference`
  declares `destructor: rd_refcnt_destroy_final`, and the module declares
  `extern fn rd_refcnt_destroy_final`. librdkafka 2.15.0 has no such symbol.
  The model is not edited here (no withdrawals; it is not this card's task).
  The user may decide whether to rename the destructor to an existing
  operation or mark the model as abstract.
- **Header inlines.** This crate already declares header `static RD_INLINE`
  functions (`header_inlines.qv`, `client.qv`'s `rd_kafka_q_keep`), recorded
  under `W46-HEADER-INLINE-DECLARED-UNCHECKED`. The batch brief rules static
  inlines undeclarable, so this card followed the brief. Even under the crate's
  precedent, `rd_kafka_q_enq0` and `rd_kafka_q_deq0` would still lack a v1
  mode (a move into or out of a queue), and `rd_refcnt_sub0` would still be a
  reference count. So the precedent would not change any outcome here.
- **`rd_kafka_q_destroy_final`** would need a flag-conditional release (the
  release depends on `RD_KAFKA_Q_F_ALLOCATED`) and a reference-count rule for
  `rkq_fwdq`. Both are v1 vocabulary questions. Its only caller is the inline
  `rd_kafka_q_destroy0`, which `client.qv` already declares as a reference
  drop.

## Gate

Every step ran through `private/toolchain/env.sh`. Logs are in the worktree's
`private/gate/` and `private/gate-logs/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 9e1ef771a --out private/gate` (scoped; tree of `e92a51ee0`) | 0 | 3 steps passed: submodules (1 checked out), root fmt, Python suite (861 tests OK, 0 skipped, 136 s). The scope selected no crate, no Lean and no provider gate. |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md` and `README.md` regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The first gate attempt exited 1 before any step ran, because its `--out`
directory already existed (`FileExistsError`). It was rerun with a fresh
directory. The scoped gate was not rerun for the records-only commit after it
(this table and the amendments' `measured_tip`).

Not run, and why:
- the crate's tests, `contracts.py sync`/`check`, `views --check`, pin and
  `pin --check`: the card changes no file under `providers/`;
- the fluent-bit-system route, opt-in current and `measure --declared`: per the
  batch brief, and nothing can move;
- behaviour parity: no existing model or declaration changes;
- Windows-target Clippy, the LLP64 scan and Lean: no Rust code, fixture or Lean
  change.
