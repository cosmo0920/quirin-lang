# CB-2: prediction

Committed before the semantic change. Base `31a4bc13c`.

## Sites (evaluation rows 2-5)

Fluent Bit `26af7778b95`,
`plugins/processor_cumulative_to_delta/cumulative_to_delta_core.c` (lines
equal at the evaluation's HEAD `11b1abf9c`):

- `series_state_update_histogram`: `new_buckets = flb_calloc(...)` at :380
  under `if (resize_buckets == FLB_TRUE && bucket_count > 0)` (:379);
  `state->last_hist_buckets = new_buckets;` at :391 under
  `if (resize_buckets == FLB_TRUE)` (:386); reported leak at `return 0;`
  :404 <- :380.
- `series_state_update_exp_histogram`: `new_positive_buckets` at :440 under
  `resize_positive == FLB_TRUE && positive_count > 0` (:439), stored at :461
  under `resize_positive == FLB_TRUE` (:456); the negative pair :447 / :470
  under :446 / :465; reported leak at :497 <- :440.

`resize_*` is a local written once, before both tests; `*_count` is a
formal; neither is address-taken, and nothing between the two tests writes
either. The four reported entries are two distinct leaves (rows 2/4 and 3/5
are duplicates).

## Reproduction and attribution

**Route.** The sites are in `contract/profiles/fluent-bit/plugin-selection.json`
(the `--fb-plugin` preset of `quirin-audit prepare --run`), the route the
evaluated report came from. The narrow corpus reproduction
(`quirin-audit current --selection` over this file, the two control units
and the plugin preset's library providers, through `gate_slot.py audit`) was
queued behind the host's rust-suite jobs when this was written; its rows are
recorded in the README, not here.

**Fixture reproduction at base** (`private/cb2/probe-1.log`, route G over
the CG00 fixture contracts, `q_maybe_alloc` nullable owned,
`q_nullable_free` nullable release):

| shape | base |
|---|---|
| `nb = 0; if (flag == 1 && n > 0) { nb = alloc; if (!nb) return -1; } if (flag == 1) free(nb); return 0;` | Unsafe, `Leak` at the acquisition |
| `if (flag) {alloc} if (flag) {free}` | Unsafe, `Leak` |
| the measured shape with the member store `s->buf = nb` under the second test | Unsafe, `Leak` + `indirect memory access is outside the resource projection` (the store) |
| the same with the store unconditional (`nb = alloc; if (!nb) return -1; s->buf = nb;`) | Safe (rule 38k admits the hand-off) |

**Attribution.** The leak leaf is part (a) of the card: route G joins the
two arms of the first `if`, so at the second `if` the identity is possibly
live on both of its edges, and the false edge (`resize == FLB_TRUE` false)
carries it to `return 0`. No execution takes that edge with the identity
acquired. The leaf is not part (b): on the true edge the store is refused
(rule 38k declines it; the measured bodies also release the place's old
value through `flb_free(state->last_hist_buckets)` before the store, rule
38i's `member-release-through-formal`, and read the place after it,
`memcpy(state->last_hist_buckets, ...)`), and the refused hand-on rule
already withdraws a leak whose witness passes that refused store. With the
store unconditional the same body is Safe, so the member store is not what
produces the leaf.

**Existing follow-ups.** `CG20-SWITCH-AND-CORRELATION-PRECISION` ("branch
correlation ... stays unimplemented") and `LEAK-PATH-SCALAR-CORRELATION`
cover the mechanism; `CG10-MEMBER-STORE-RETAINED-BY` and
`W45-SUB-OBJECT-STORE-FORMAL-VALUE` are about formals stored into members,
not this shape; part (b)'s remaining refusals are
`MEMBER-EFFECT-STORES-BORROWED-USE-AFTER` (the place used after the store)
and rule 38i's member release through a formal.

## Planned change

New gateway rule 11qc (`crate::correlated_guard`, route adapter
`legacy_correlated_guard.rs`): for two `if` statements of the function's
outermost block, the first's conjuncts entailing the second's (token-equal
pure atoms over frame-protected names), no operand of the second written
between them, no `goto`/`setjmp`/`volatile`/`__block`/`asm`, neither test on
a CFG cycle, and every producer of a site reachable from the entry only
through the first test's true edge: the second test's false edge drops the
site, where the state mentions it only in its resource, pointer and
nullable maps. Lean module `QCore.CorrelatedGuard`.

## Predicted movement

- `series_state_update_histogram`, `series_state_update_exp_histogram`:
  provisional Unsafe -> Unknown; the leak leaves (:404 <- :380, :497 <- :440,
  and :497 <- :447 if reported) withdrawn; the refusals stay (no Safe).
- Controls unchanged: `metrics_add_kvlist` (otel_envelope.c, `tmp_kvlist`
  leaked when `cfl_kvlist_insert_kvlist()` fails) and
  `process_label_modification_kvlist_setting` (labels.c, `kv_node` leaked
  when `flb_ra_create()` fails) keep their leak leaves: neither has a second
  outermost test entailed by the acquisition's guard (labels.c's acquisition
  is inside `flb_config_map_foreach`, otel_envelope.c's guard operand `var`
  is rewritten in the arm).
- Fixtures: the four shapes above, first two Unsafe -> Safe, the member
  store shapes Unsafe -> Unknown; every declined premise keeps the base
  verdict.
- Pinned routes (corpus, system at 046accf6): no move predicted; the
  integrator's arbiter decides.

```measure-prediction
route corpus
none
route system
none
```
