# LIBC-CALLBACK-DECLARATIONS: prediction

Committed before the implementation commit. Base `1e7b9a0f1` (integrate/r91).

## What was known when this was written

* **The matrix entries are partly stale.** `bsearch` and `qsort`
  (`libc/stdlib.qv`) and `pthread_once` (`libc/threads.qv`) were declared by
  CG22-CALLBACK-REGISTRY-CONTRACT with one `resource_callback_invoked` clause
  each (rule 13u), after W43-LIBC-CALLBACK-RETAIN and W44-BSEARCH-UNDECLARED
  were written. Their call sites already refuse by the callback actual's
  class (`callback-undecided`, `-uncontracted`, `-effectful`), not as
  uncontracted calls. Only `call_once` and `sigaction` are undeclared.
* **Fixture probe at base** (`probe/fixtures-base.txt`): with the production
  declarations, an identity comparator or initialiser makes the caller
  `Safe` at `qsort`, `bsearch` and `pthread_once`; an effectful one refuses
  `callback-effectful`; a keeping, counting, allocating or releasing one has
  no contract in force (`callback-uncontracted`); a formal is
  `callback-undecided`; an external one `callback-uncontracted`. Every
  `call_once` row is `call to uncontracted function`, and so is `sigaction`.
  `bsearch`'s interior nullable result: an unchecked use is `Unknown`, a
  use after `base`'s release `Unsafe` (UseAfterRelease).
* **Corpus `call_once` sites** (librdkafka `rdkafka.c`, WITH_C11THREADS=1):
  `rd_kafka_thread_srand` (initialiser `rd_kafka_srand`, which calls
  `srand(rd_seed())`; `rd_seed` is defined in `rdrand.c`, another unit, and
  declared unprototyped) and `rd_kafka_global_init` (initialiser
  `rd_kafka_global_init0`, which calls the undeclared `mtx_init`, an in-place
  lifecycle). Neither initialiser can have a validated identity summary in
  its unit.
* Not known when this was written: the Fluent Bit runs at base (queued).

## Planned change

Declare `call_once` in `quirin-provider-libc` exactly as `pthread_once`
(`resource_callback_invoked(func)`, both parameters borrowed, no result).
Keep `sigaction` undeclared. Rule 10j amended in place; no gateway code.

## Predicted movements (opt-in `current --monkey-linked`, base vs tip)

* **anything -> Safe: 0.** Neither corpus initialiser is an identity in force,
  so each `call_once` site trades `call to uncontracted function `call_once``
  for `call to `call_once`: callback ... (callback-uncontracted)`.
* **Safe -> non-Safe: 0**, no `Unsafe` added or removed.
* Leaf-only changes: the `call_once` leaves of `rd_kafka_thread_srand` and
  `rd_kafka_global_init` (and any other row reporting a `call_once` call),
  one leaf for one leaf.
* `bsearch`, `qsort`, `pthread_once`, `sigaction` rows: unchanged (no
  declaration of theirs changes).

The system route has no librdkafka unit selected, so it predicts no move.

```measure-prediction
route corpus
none
route system
none
```

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host
(no `build/cycle19` inputs or baselines). The block declares no move on them;
a pinned row with a `call_once` leaf would trade it as above.
