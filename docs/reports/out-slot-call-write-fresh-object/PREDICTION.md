# OUT-SLOT-CALL-WRITE-FRESH-OBJECT: prediction

Committed after the probe pins (`51d63bcb9`) and before the semantic commit.
Base `431700364` (main, r90).

## Planned change

Rule 11r(9), amending 11r(8) in place: at a call whose actual is the value
of a **clean fresh local**, that position does not reach caller memory when
the call's own contract releases it (`Released`, `Consumed`). A local is
clean when the frame's own flow proves that its object and everything its
members may designate hold no caller address:

* an automatic pointer local, address never taken, initialised and assigned
  (in statement position) only from a null pointer constant or a direct call
  of a callee whose every lowered call states a fresh heap result
  (`resource_return_owned`, heap kind), every actual of that call carrying
  no address (scalars, null, string literals, function pointers, the address
  of a pointer-free frame object; a `const` pointer is **not** exempt);
* every other mention a null test, a scalar member read, a member store of a
  value carrying no address, or an actual of a direct call with a `void` or
  scalar result whose other actuals carry no address.

Every other position keeps 11r(8)'s reading. The premise is 11r(8)'s own
frame, extended to the constructor's result: a callee reaches caller memory
only through what its actuals designate.

## What was known when this was written

* The fixtures (`fresh_object` in `tests/out_slot_call_write_aliasing.rs`,
  pinned at base in `51d63bcb9`): the five positive shapes refuse at base and
  validate under the uncommitted change; every near miss keeps its base
  outcome.
* **The two named rows cannot move under this reading.** `rko` is
  `rd_kafka_op_req2(rkcg->rkcg_ops, …)`, whose first actual is a member read
  of caller-reachable memory, and the body reads the pointer member
  `rko->rko_u.assign.partitions` / `rko->rko_u.subscribe.topics` into the
  slot. Either disqualifies `rko`. A contract-stated premise on
  `rd_kafka_op_destroy` is not part of this change (it would need a decision:
  the destroyer runs `rko_op_cb`, drops `rko_rktp`, `rko_error` and the reply
  queue, and reaches rk_conf callbacks through the toppar destroy). Their
  `!*out && !err` test and the indirect accesses (`rkcg->rkcg_ops`,
  `rko->rko_err`) block them besides.

## Predicted movements (opt-in route, base vs tip)

* `rdkafka_subscription.c::rd_kafka_assignment` and
  `rd_kafka_subscription`: stay `Unknown`, leaves unchanged.
* Elsewhere: a row moves only where an out-slot function's slot store is
  followed by the release of a clean fresh local and 11r(8)'s poisoning was
  its only blocker. A scratch buffer released after the slot store
  (`tmp = flb_malloc(n); … *out = buf; flb_free(tmp);`) is the likely shape,
  but such a buffer is usually filled by a call returning a pointer
  (`memcpy`, `strcpy`) or handed caller memory (`snprintf(tmp, n, "%s",
  name)`), either of which disqualifies it, and the 11r(8) census found few
  out-slot rows across calls at all. Expected: **none** (at most a few). Any
  move is `Unknown -> Safe` (the change only removes a poisoning), and is
  reported and justified row by row.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host
(no `build/cycle19` inputs or baselines). Expected there: none.
