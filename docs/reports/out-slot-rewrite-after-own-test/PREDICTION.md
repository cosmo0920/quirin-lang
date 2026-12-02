# OUT-SLOT-REWRITE-AFTER-OWN-TEST: prediction

Committed after the probe pins (`a1a48f009`) and before the semantic
commit. Base `e1b96cd04` (main, r106).

## Planned change

Rule 74l, amended in place. While rule 85 validates a body's one slot
`*NAME`, an `if` whose call-free controlling expression is a top-level
`&&`/`||` chain with an operand that is that slot's null test is lowered by
rule 5h's condition CFG, so the slot test leaf is the branch on the slot's
binding that rule 85 already reads for a whole-condition test. In `if (!*out
&& !err) *out = make();` the re-store's arm then knows the slot null. And
where such an `if` (or a whole slot test) has no `else` and directly precedes
the body's final `return`, each edge takes its own copy of that `return`
(a two-operand `&&` with a supported other operand nested first), so the
flow does not join the fresh object with the first object or with null
before the exit. Rule 85's two runs decide what is published, unchanged: a body whose every path
ends with one owned object or null in the slot publishes mode (b)
(`null_only`, the first store overwrote the caller's object); a re-store over
a live owned object fails the fully-`Safe` check and publishes nothing. The
reported run reads conditions as before.

## What was known when this was written

* The fixtures (`REWRITE_FILLS` and `REWRITE_UPSTREAM` in
  `tests/op_constructor_declarations.rs`, pinned at base in `a1a48f009`):
  none publishes anything at base, the whole-condition `if (!*out)` included
  (its one `return` joins the first object with the fresh one). Under the
  uncommitted change the three exact shapes and the upstream order (destroy
  first, moved member) publish mode (b); every near miss publishes nothing.
* **The two named rows cannot move.** The brief records it: the slot is bound
  before `rd_kafka_op_destroy(rko)`, which rule 11r(8) reads as possibly
  writing caller memory (decision (A), r93), so rule 85's null run is not
  fully `Safe`; `rd_kafka_op_req2(rkcg->rkcg_ops, …)` reads a member of the
  unresolved `rkcg`; and `rkcg->rkcg_ops` / `rko->rko_err` are indirect
  accesses. Their reported rows are built outside validation, so their leaves
  do not change either. Their only compiled caller forwards its slot.
* **The census** (lexical, over the prepared `046accf6` source): a null test
  of `*NAME` joined by `&&`/`||` occurs in 9 places; only the two named rows
  store an owned result through the slot after the test. The others test a
  string's first character (`!*s || *s == '#'`), a borrowed array
  (`rdkafka_feature.c`, `if (!*apisp && fallback)` storing a table pointer),
  or two slots (`rdkafka_sasl_oauthbearer_oidc.c`, which rule 85 refuses for
  having two stored-through formals).

## Predicted movements (base vs tip)

* `rdkafka_subscription.c::rd_kafka_assignment` and `rd_kafka_subscription`:
  stay `Unknown`, leaves unchanged; `rd_kafka_share_subscription` keeps `call
  to uncontracted function rd_kafka_subscription`.
* Elsewhere: none. A row could move only as a caller of a newly published
  mode-(b) summary passing a known-null `&NAME`, and the census finds no such
  callee. Any move would be `Unknown -> Safe` in a caller and is reported row
  by row.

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
