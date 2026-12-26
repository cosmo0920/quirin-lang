# CG10-BOUND-ROOT-NULLABLE-OR-TRACKED: a null test of an untracked alias

Base `68ec4a45e`, measured tip `6df65d930`. New gateway rule **77a**. Amends
`CG10-BOUND-ROOT-NULLABLE-OR-TRACKED`; the tracked-root half stays registered.

- After a dominating null test, an alias read from an untracked object is read as
  non-null. The test itself used to be refused, which refused every access behind it.
- **Alone, the class is small.** No Unknown function is held only by refused
  *roots* that may be null. Two are held only by the refused *null test* of such an
  alias, and both become Safe.
- **No null dereference is proved absent.** The null-dereference property does not
  read this rule.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Measured first: what the class blocks alone

On the newest saved audit (`private/two-cards-audit/after`: 1,203 Safe, 3,705
Unknown, 39 Pending, 20 Unsafe rows), 41 Unknown functions have identity refusals
as their only leaves. No other function can be freed by this class alone. Five of
the 41 have a leaf at a null test ([`leaf_census.py`](scripts/leaf_census.py), which
reads the source line, so it sizes and does not decide).

All 41 are among the 1,361 function rows (47 units) audited on `1a9b0d532` with the
base and the new binary, same inputs and flags. This is not a full audit.

| Refused root leaves on Unknown functions, in those units | Base | After |
|---|---|---|
| all | 1,927 | 1,920 |
| a possibly-null binding | 343 on 96 functions | the same |
| ... on a path nothing refused | 0 | 0 |
| a tracked binding, eligible name | 114; one function held by it alone | the same |
| functions held by nullable roots alone | 0 | 0 |

Every nullable root leaf lies on a path that an earlier statement refused. Rule 14n
and rule 77, both newer than the old count of 988, already read the others. What was
left of the first half was the null test: an alias loaded from anything but a rule 5b
formal took rule 10b's refusal at its own test.

## Root cause and fix

Rule 10b narrowed such an alias, reported it at the test and marked both edges as not
modelled. Rule 11d then refused every access behind it. Rule 77 lifts this only for
loads from a formal that no contract position receives.

Rule 77a decides the test when, in the state entering it:

1. the name is an automatic pointer local, declared once, its address never taken;
2. its binding has no target;
3. no place rooted at it is bound;
4. no path reaching the test was refused;
5. no path reaching the test tracks any custody at all.

Condition 5 is the safety argument. A binding with no target may have *forgotten* an
identity, for example a pointer read back out of an owned object. Where nothing was
ever tracked there is nothing to forget, and an object acquired later is distinct from
a value already held.

## Moved rows

Before: 355 Safe, 991 Unknown, 7 Pending, 8 Unsafe, 9,330 leaves. After: 357, 989, 7,
8 and 9,304. 26 leaves go, none is added. The number of Safe rows carrying a null
premise stays 24.

**Unknown to Safe** (resource custody only):

| Function | Leaves gone |
|---|---|
| `metrics_check_label_value_existence` | `lib/cmetrics/src/cmt_filter.c:223` `label` |
| `rd_kafka_timers_next` | `lib/librdkafka-2.15.0/src/rdkafka_timer.c:297`, `:298` `rtmr` |

**Still Unknown, with fewer leaves.** These have several blockers, and this rule is one
of the steps they need. In `librdkafka-2.15.0/src` unless the path says otherwise:

| Function | Leaves | Gone at |
|---|---|---|
| `context_get_head` | 3 -> 1 | `lib/monkey/tls/tls_openssl.c:486`, `:490` `cur` |
| `mk_string_trim` | 6 -> 4 | `lib/monkey/mk_core/mk_string.c:531` `buf`, `:543` `left` |
| `mk_channel_write` | 12 -> 11 | `lib/monkey/mk_server/mk_stream.c:244` `iov` |
| `rd_buf_write_ensure_contig` | 3 -> 2 | `rdbuf.c:178` `seg` |
| `rd_kafka_poll_set_consumer` | 2 -> 1 | `rdkafka.c:5126` `rkcg` |
| `rd_kafka_consumer_poll` | 4 -> 3 | `rdkafka.c:5137` `rkcg` |
| `rd_kafka_consumer_close_q` | 13 -> 12 | `rdkafka.c:5161` `rkcg` |
| `rd_kafka_committed` | 17 -> 16 | `rdkafka.c:5387` `rkcg` |
| `rd_kafka_memberid` | 6 -> 5 | `rdkafka.c:6305` `rkcg` |
| `rd_kafka_commit0` | 7 -> 6 | `rdkafka_offset.c:363` `rkcg` |
| `rd_kafka_toppar_op_serve` | 39 -> 36 | `rdkafka_partition.c:2172`, `:2173`, `:2176` `rktp` |
| `rd_kafka_toppar_broker` | 4 -> 2 | `rdkafka_partition.c:2721`, `:2722` `rkb` |
| `rd_kafka_sasl_oauthbearer_term` | 12 -> 10 | `rdkafka_sasl_oauthbearer.c:1359`, `:1366` `handle` |
| `rd_kafka_timer_schedule_next` | 7 -> 6 | `rdkafka_timer.c:82` `first` |
| `rd_kafka_timers_destroy` | 3 -> 2 | `rdkafka_timer.c:388` `rtmr` |

Two callers lose the leaf "call to uncontracted function" for a function that is now
Safe: `metrics_map_drop_label_value_pairs` (`cmt_filter.c:253`, 2 -> 1) and
`rd_kafka_timers_run` (`rdkafka_timer.c:328`, 13 -> 12). The raw list is
[moved-1a9b0d532.txt](moved-1a9b0d532.txt).

**Fixtures.** Rows of older suites that move, each now with a refused twin that tracks
custody beside the test:

- `k5_local_origin_aliases`: "the root rebound" and "stepped", Unknown to Safe;
- `untracked_base_null_join`: the three "test of the joined binding" rows, Unknown to
  Safe. The local is null or the untracked formal, and the test dominates the read;
- `k5_builtin_expect_root_closure`: `keep_07_root_released_after` stays Unknown and
  loses only the leaf at the test, which comes before the release.

## Controls

[`tests/untracked_null_test.rs`](../../../crates/qcore-c-gateway/tests/untracked_null_test.rs):
32 locked rows. Before this card the admitted rows were Unknown at the test of `r`.

| Asked for | Row | Answer |
|---|---|---|
| a test that does not dominate | `one-arm-tests` | read only under rule 14n's recorded null premise on `r` |
| a `goto` around the test | `goto-around` | the same |
| the alias rebound between | `rebound-between` | the same |
| a loop back edge | `back-edge` | the same |
| the source rebound between | `source-rebound-after` | Safe: the alias keeps its value |
| a test joined by `\|\|` | `disjunction` | Unknown: a known null reaches the access |
| an early return on the wrong side | `wrong-edge` | Unknown |
| a call that may release or rewrite the owner | `free-`, `consume-`, `mutate-owner-between` | Unknown |
| an address-taken alias | `address-taken-before`, `-after` | Unknown |

So an undominated read can be Safe for custody, as it was before, but it always names
the null premise. Also refused: a release, transfer or `return` of the alias, a static,
a formal, a shadowed name, a load through a tracked owner, custody tracked beside.

[`mutations.py`](scripts/mutations.py) removes each check in turn: 11 of 11 caught
([mutations.log](mutations.log)). A first run missed two. One check repeated rule 11d's
own and was removed; the other lacked an isolating control and got one. The target-free
and rooted-place checks are caught by the unit vectors only, not by a C fixture.

## Lean

`QCore.UntrackedNullTest`, 16 theorems, 1 new audit, no placeholder, no project axiom.
32 decision vectors bind `decide` to the Rust table. This is a model of the decision,
**not** a refinement theorem about the C reader.

| Theorem | Statement |
|---|---|
| `the_test_is_decided_exactly_under_its_premises` | the five conditions, both ways |
| `a_refused_test_is_the_old_guard` | everything else keeps the old answer |
| `the_test_moves_no_obligation` | no custody obligation changes |
| `a_value_held_before_any_acquisition_is_never_tracked` | the argument for condition 5 |
| `a_tracked_start_admits_an_alias` | without condition 5 it fails |
| `a_join_with_an_untested_path_may_be_null`, `a_rebound_name_may_be_null` | no proof of non-null survives a join or a rebinding |

**Premises stated, not proved:** an acquisition is distinct from every pointer value the
frame holds; a statement the reader refuses is recorded on its path; Clang's extraction
is faithful.

## What remains

- `CG10-BOUND-ROOT-NULLABLE-OR-TRACKED`, amended: tracked roots, and the test of an
  alias where custody is tracked elsewhere (24 settled tests in these units).
- `CG10-UNTRACKED-ALIAS-RETURN`, new: `return cur` at `tls_openssl.c:488` is the only
  leaf left on `context_get_head`.
- Nullable roots on a refused path belong to `CG10-BOUND-ROOT-PATH-REFUSED`: 1,475
  settled null tests of an unknown binding in these units lie on one.

## Proposed sentence for `unrestricted_c_indirect_access`

For the integrator; the row's status does not change and `full_conformance` stays false.

> Rule 77a reads an untracked alias as non-null after a dominating null test (custody
> only, no null-safety claim); on 1,361 audited rows of `1a9b0d532` it moves two
> functions from Unknown to Safe and removes 26 leaves, and tracked roots stay refused.

Evidence: a source route with fixtures, a decision model in Lean, and the paired audit
above. No native run and no CT mapping was added.

## Changes, by file

| File | Change |
|---|---|
| `untracked_null_test.rs`, `legacy_untracked_null_test.rs` | new: the decision and its adapter |
| `legacy_borrowed_path_local.rs` | `guard_refinement` takes `TraversalNames` and also asks rule 77a |
| `legacy_c.rs` | one `mod`, the field `TraversalNames::null_tested`, one call |
| `legacy_transfer.rs` | one argument, one parity call |
| `legacy_leak_witness.rs`, `legacy_joined_leak_witness.rs` | the same argument |
| `lib.rs` | one `mod` |
| `tests/` | the new suite, vectors and lock; three older suites above; `adversarial_never_safe.json` (3 cases); `support/rule_entry_points.rs` |

**Likely to conflict:** the shared `legacy_*.rs` files above, `lib.rs`,
`adversarial_never_safe.json`, `rule_entry_points.rs`, `docs/agents/rules/10b.md`,
`77.md`; generated: `docs/agents/gateway.md`, `docs/agents/README.md`,
`proof/QCore.lean`, `docs/reports/INDEX.md`, `docs/reports/README.md`.

## Gate

See [gate.md](gate.md).
