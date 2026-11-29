# LIBC-CALLBACK-DECLARATIONS: the callback-actual premise at the libc callees

Card LIBC-CALLBACK-DECLARATIONS (user decision of 2026-11-28: write more
contracts), covering matrix follow-ups W43-LIBC-CALLBACK-RETAIN and
W44-BSEARCH-UNDECLARED. Base `1e7b9a0f1` (integrate/r91). Gateway rule 10j
amended in place; no gateway code; new `QCore.LibcCallbackPremise`. The
[prediction](PREDICTION.md) was committed (`3489d9991`) before the
declaration.

## 1. What the probe found

**Both matrix entries were partly stale.** CG22-CALLBACK-REGISTRY-CONTRACT
(after both entries were written) had already declared `bsearch`
(`resource_callback_invoked(compar, key, _)`,
`resource_return_interior(base, nullable)`), `qsort`
(`resource_callback_invoked(compar, _, _)`) and `pthread_once`
(`resource_callback_invoked(init_routine)`) in `quirin-provider-libc`, with
rule 13u reading the clause at each call. That is the reading the brief
asks for. Only `call_once` and `sigaction` were undeclared.

**Corpus call sites at base** (opt-in `current --monkey-linked`, Fluent Bit
`046accf6`; [corpus-sites-base.json](probe/corpus-sites-base.json), written
by [callee_sites.py](scripts/callee_sites.py)): 14 rows, all `Unknown`.

| callee | rows | leaf at base |
| --- | --- | --- |
| `bsearch` | 4 (5 sites) | `callback-uncontracted`: `rd_kafka_metadata_broker_cmp`, `rd_kafka_metadata_broker_internal_cmp` (x2), `rd_strcmp3` (x2), each defined in another unit (CG22-CALLBACK-CANDIDATE-LINK-PREMISE's twelve-home premise imports them on that corpus route only) |
| `qsort` | 3 (4 sites) | `callback-undecided` for chunkio's `qsort_stream` (a formal: correct); `callback-uncontracted` for `rd_kafka_assignor_topic_cmp`, `rd_kafka_group_member_cmp`, `rd_qsort_r_trampoline` |
| `pthread_once` | 2 | `callback-undecided` (an implicit BitCast from a K&R `void ()` routine; CG22-CALLBACK-OPEN-ACTUALS) in `mk_http_thread_initialize_tls`, `mk_server_create` |
| `call_once` | 2 | `call to uncontracted function`, the **only** leaf of `rd_kafka_global_init` and of `rd_kafka_thread_srand` |
| `sigaction` | 2 | `call to uncontracted function` in `rd_kafka_new` (170 leaves) and `rd_kafka_background_thread_create` (13) |

The W44 entry's "7 `call to uncontracted function bsearch` leaves" no longer
exist: every corpus `bsearch` leaf is already the callback premise's refusal.
Both `call_once` initialisers are `Unknown` in `rdkafka.c`:
`rd_kafka_global_init0` (uncontracted `mtx_init`, `rd_crc32c_global_init`,
`rd_kafka_ssl_init`, ...) and `rd_kafka_srand` (`srand(rd_seed())`, the
nested call outside the projection; `rd_seed` lives in `rdrand.c`).

**Fixtures at base** ([fixtures-base.txt](probe/fixtures-base.txt), route G
over the production `stdlib.qv`, `threads.qv`, `memory.qv`): for `qsort`,
`bsearch` and `pthread_once`, an identity callback (its W4 summary reads its
formals only) makes the caller `Safe`; a releasing one is
`callback-effectful`; one that keeps its argument in a static, bumps a
counter, publishes an allocation into a static or releases a static has no
contract in force (`callback-uncontracted`); a formal is
`callback-undecided`; an external declaration is `callback-uncontracted`; a
member read refuses before the call (indirect access). Every `call_once`
row was `call to uncontracted function`, and so was `sigaction`. `bsearch`'s
result: a NULL-checked use with `base` live is `Safe`, an unchecked use
`Unknown`, a use after `base`'s release `Unsafe` (`UseAfterRelease`).

## 2. The decision (rule 10j, amended in place)

A borrowed `fnptr` parameter the callee invokes **during the call only** and
keeps nowhere may be declared, with `resource_callback_invoked`. The clause is
a premise on the call's actual, not a benign reading, and rule 13u already
discharges it fail-closed:

* discharged only by a directly named function whose contract in force (a
  validated W4 summary, or a declaration) is the identity at every position;
  since the identity borrows every position (or puts a `resource_owned`
  requirement on the call, met by the callee at `_`), it holds for whatever
  the callee passes, here interior pointers into `base` and the key, so the
  brief's example question (effects for any argument, or only the ones the
  callee passes) does not arise: the contract is checked for all of them;
* refused otherwise, naming the failed part: an indirect pointer
  (`callback-undecided`), no contract in force (`callback-uncontracted`),
  any custody effect (`callback-effectful`).

The existing vocabulary fits exactly (C04.19, rules 13u and 15w, the
`callback_contracts::decide` the probe exercised), so nothing new was
invented. The C15 callee-effect module (`libc/callee_effects.qv`) states
task/defer facts, not custody, and is not needed here; QL010 is untouched
(no task/defer declaration was added).

**W37's precedent and the difference.** W37 declared
`rd_kafka_topic_partition_list_sort` with `cmp` `resource_borrowed` and no
invocation clause: the comparator was read benign, and rule 13z had to
correct its two `Safe` callers. Here every call is decided by the actual's
own contract.

**`call_once`.** C11 7.26.2.1: `func` runs at most once across all calls with
the same flag, by one of them, and every other call returns after it
completed. From one caller's view that is zero or more invocations during
the call, with no actual: `pthread_once`'s clause. The once-semantics premise
on the init function is the identity requirement itself: an identity routine
leaves the caller's custody unchanged whichever call, on whichever thread,
runs it; an initialiser that allocates into or releases a static refuses.
WITH_C11THREADS=1 in the audited librdkafka configuration, so `rdkafka.c`
calls glibc's `call_once` (`/usr/include/threads.h:173`); `tinycthread.c`
defines it only under `_TTHREAD_WIN32_`, so no analysed unit defines it.

**`sigaction` stays undeclared.** Its handler is a member of `*act`, not a
parameter, so no invocation clause can name it, and the kernel keeps it past
the call and runs it asynchronously at any later point of any thread: an
unbounded-lifetime, asynchronous registration, a different effect class from
a synchronous invocation. No clause states it, and a declaration borrowing
`act` would read the handler benign. Registered separately as
LIBC-SIGACTION-ASYNC-HANDLER.

## 3. Changes

* `providers/quirin-provider-libc/contracts/libc/threads.qv`: `call_once`
  declared (flexible; `flag`, `func` borrowed,
  `resource_callback_invoked(func)`, `resource_return_none()`); the module's
  not-declared note updated for `call_once` and `sigaction`.
  `contract-inventory.lock` (`providers/contracts.py sync`): `libc/threads.qv`
  24 -> 25 declarations, 114 -> 120 clauses, digest `ee99b55d…` ->
  `016d3492…`; no other lock changed.
* Rule 10j amended (summary and an amendment paragraph); `gateway.md` and
  the router regenerated.
* `proof/QCore/LibcCallbackPremise.lean`, `proof/AuditLibcCallbackPremise.lean`:
  `discharged_only_by_a_proved_actual`,
  `a_proved_actual_discharges_every_declared_callee`,
  `an_undischarged_call_is_refused`, `refusal_names_the_actual_class`,
  `sigaction_is_never_discharged`, `bsearch_result_is_interior_of_base`,
  `an_interior_use_is_safe_iff_checked_and_live`,
  `a_use_after_the_base_release_is_refused`, `site_vectors_hold`,
  `interior_vectors_hold`, over `QCore.CallbackContracts.decide`.
* `crates/qcore-c-gateway/tests/cg22_callback_registry/libc_callbacks.rs`
  (a module of the existing `cg22_callback_registry` binary, no new root
  binary): the probe's fixtures as tests over the production declarations,
  `SITE_VECTORS` and `INTERIOR_VECTORS` matching the Lean vectors.

## 4. Measurement

Opt-in `current --monkey-linked` over Fluent Bit `046accf6`
(`private/fb-046accf6`), base `1e7b9a0f1` and tip `c3f55e81c`, each from its
own `git archive` tree and its own release `quirin-audit`
([run.sh](measure/run.sh), [opt-in-current.sh](measure/opt-in-current.sh):
the fb-retry-or6-element-identity scripts with this worktree's paths and the
archived `opt_in_providers.py` path; digests in [sha256.txt](measure/sha256.txt)).
Both exit 0; base 16:39-17:35 UTC, tip 18:04-18:43 UTC. A first base attempt
exited 1 in seconds (the script's pre-archive `opt_in_providers.py` path,
so no provider was selected); it is kept in `private/` and discarded.

| run | Safe / Pending / Unknown / Unsafe |
| --- | --- |
| base | 1,221 / 2 / 3,574 / 7 |
| tip | **1,221 / 2 / 3,574 / 7** |

**Against the prediction: matched.** No status move (`moved.py`: `{}`), so
no `Unknown -> Safe` to justify. Exactly two rows change, one leaf each
([changed-rows.txt](measure/changed-rows.txt)):

| row | base leaf | tip leaf |
| --- | --- | --- |
| `rdkafka.c::rd_kafka_global_init` | call to uncontracted function `call_once` | call to `call_once`: callback `rd_kafka_global_init0` has no contract in force (callback-uncontracted) |
| `rdkafka.c::rd_kafka_thread_srand` | call to uncontracted function `call_once` | call to `call_once`: callback `rd_kafka_srand` has no contract in force (callback-uncontracted) |

Each stays `Unknown`, now blocked by its initialiser rather than by the
callee. Every other site in the probe table keeps its leaf
([corpus-sites-tip.json](measure/corpus-sites-tip.json)).

**System route: not affected, not run.** Its selection
(`system-selection.json`) holds no librdkafka unit and no selected unit
calls `call_once`; no other declaration changed. **Pinned routes**
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs or baselines); nothing about them is claimed. The
reports' `evidence_version` names the enclosing worktree's `HEAD` on both
sides (the side trees have no `.git`), the artifact earlier cards recorded.

## 5. Gate

Scoped card gate, `python3 scripts/gate_scope.py --base 1e7b9a0f1 --out
private/gate` through `private/toolchain/env.sh` (Clang 21, Lean 4.35), on
`c3f55e81c`; exit **1**, with three failing legs, each fixed and rerun:

| step | first run | rerun |
| --- | --- | --- |
| submodules, fmt, 6 Clippy legs, both reevaluation probes | exit 0 | |
| rust suite (48 targets + 7 packages) | exit 0: 283 units, 5,089 passed, 0 failed, 11 ignored | |
| Lean (`check_lean_audits.py`) | exit 0, 543 audits | |
| Python suite | exit 1: 834 tests, 1 failure (`docs/reports/INDEX.md` stale: this report was not yet indexed) | `scripts/build_docs_index.py`, then `QUIRIN_CARD_GATE_BASE=1e7b9a0f1 python3 -m unittest discover -s scripts/tests`: exit 0, 834 tests |
| provider package build, verify-all, verify libevent | exit 1 (`contracts.py check`: libc `contracts.lock` lacks the flexible `call_once`) | `quirin-audit pin --crate quirin-provider-libc --function call_once` at the 046accf6 checkout (commit `ac92b52c1`), `contracts.py check` exit 0; build exit 0, verify-all 0, verify 0 |
| provider tests | exit 101 (`call_use_capability`, the same stale-lock refusal) | exit 0: 54 summaries, 187 passed, 0 failed |
| provider fmt, Clippy | exit 0 | |

Logs: `private/gate/` (first run, `gate.json`) and `private/gate2/`
(reruns). No base failure was seen. The measurement ran on `c3f55e81c`,
before the lock entry; `libc` declarations are flexible (C06.2: bound by name
and signature), and the tip run's leaves show `call_once` in force there, so
the entry records the identity and changes no verdict. The LLP64 fixture scan
over the changed tests exits 0 (0 counted); `check_report_hygiene.py` passes.

## 6. Follow-ups

* **LIBC-SIGACTION-ASYNC-HANDLER** (registered): `sigaction` stays undeclared.
* The remaining corpus refusals at these callees are owned elsewhere: the
  cross-unit comparators (the twelve-home link premise of card
  CG22-CALLBACK-CANDIDATE-LINK-PREMISE, then CG22-COMPARATOR-CALLER-RESIDUALS),
  the K&R BitCast `pthread_once` actuals (CG22-CALLBACK-OPEN-ACTUALS), and
  the `call_once` initialisers' own blockers (`mtx_init`, an in-place
  lifecycle: CG25-IN-PLACE-RESIDUAL-PAIRS; `rd_seed` nested in a modeled
  call). No new follow-up for them.
