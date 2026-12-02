# HANDOFF-STORED-RETURN-OBJECT-TYPE: prediction

Written and committed after the probe (`33445a48d`) and before the semantic
commit. Base main `7a151e783` (r116) plus RELATIONAL-STORED-RETURN-OBJECT-TYPE's
tip `7a3ad3a94` (merge `6f2a04642`).

## The change being predicted

Rule 12m (amended in place): the direct-call hand-off reading's test of
`(NAME = f(…))` (written, or made by the stored-return rewrite shared with
rule 11r(2)) is read as a test of `f`'s result only when rule 11r(11)'s
Clang reader finds, at the call's line, every store of the call into `NAME`
(at least one) typed as an object holding every value of the call's type:
rule 11r(11)'s predicate or the identical type. Otherwise the plan refuses
`callback-handoff-direct`, naming both types. It runs before the calling
body's reading (`direct_admission`), which is unchanged.

The probe (1,386 real-Clang rows) found **no** false `Safe` at the merged
base: `Site::result_converted` already refused every store Clang writes a
conversion into, and a hand-off result is always an enumeration, so only an
object of the result's own type was ever admitted. With the change the same
1,386 verdicts hold; only the refusal text of 240 rows changes (it now names
both types).

## Census (lexical, over the 046accf6 source)

The provider declares four hand-off callees (`rd_kafka_poll_cb`,
`rd_kafka_txn_op_send_offsets_to_transaction`, `rd_kafka_admin_worker`,
`rd_kafka_topic_partition_list_query_leaders_async_worker_op_cb`). Their
direct calls whose result is stored are four, all of `rd_kafka_poll_cb`, each
into a local declared `rd_kafka_op_res_t res;`, the callee's own result type
(no conversion):

* `rd_kafka_q_serve_rkmessages` (`rdkafka_queue.c`), tested `res == KEEP ||
  res == HANDLED` (two comparisons: rule 12m's reader reads no test there);
* `rd_kafka_consume0` (`rdkafka.c`), tested `res == RD_KAFKA_OP_RES_PASS`;
* `rd_kafka_consumer_close0` (`rdkafka.c`), tested `res ==
  RD_KAFKA_OP_RES_PASS`;
* `rd_kafka_background_queue_serve` (`rdkafka_background.c`), tested `res ==
  HANDLED || res == YIELD` (two comparisons).

No site stores a hand-off result in a narrower, differently signed,
`_Bool`, plain integer or other enumeration object. The two single-test
sites store into the identical type, which the change admits.

## Prediction

1. **No function status moves** on the opt-in current route or the
   fluent-bit-system route (block below), at the tip against both the base
   `7a151e783` and the merged base `6f2a04642`.
2. No leaf changes at the tip against the merged base: no route site's
   object differs from its hand-off result's type, and every single-test
   site's store is on the call's line as Clang reports it.
3. Should a row move against this prediction, it moves `Safe -> Unknown`
   only, its new leaf naming the object and result types: a store the
   reader does not find at the call's line (a fail-closed refusal to be
   named), or an object the lexical census missed (never an upstream
   defect). No row moves to `Safe`.

```measure-prediction
route current
none
route system
none
```
