# FQ-58 prediction

Written before any route measurement. The card changes no status on the
pinned routes. The 10 `callback-undecided` leaves of
CG22-CALLBACK-REGISTRY-CONTRACT's AFTER corpus trade as follows:

- The 6 null comparators of `rd_kafka_topic_partition_list_sort`
  (`rdkafka_assignment.c`, `rdkafka_sticky_assignor.c`) leave: the call reads
  as its remaining custody clauses. None of their functions was decided by
  that leaf alone, so none moves status.
- The 2 `pthread_once` calls over a K&R routine (`mk_http_thread.c`'s
  `mk_http_thread_initialize_tls_once`, `monkey.c`'s `mk_set_up_tls_keys`;
  `flb_engine.c` and `flb_lib.c` on the system and slice routes) leave
  `callback-undecided` for the candidate's own reason. Each routine creates
  thread-local keys (`MK_TLS_INIT`, `pthread_key_create`), so it is not the
  identity: `callback-uncontracted` or `callback-effectful`. Their callers
  stay `Unknown`. `mk_http_thread_initialize_tls` was decided by that leaf
  alone, and the new leaf decides it alone again.
- The 2 formals stay `callback-undecided`.

```measure-prediction
route corpus
none
route system
none
```
