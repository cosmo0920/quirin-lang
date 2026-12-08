# R133-58: librdkafka client configuration, poll and topic lifecycle

USER DECISION 2026-12-04: work the remaining queue rows five at a time (this
is batch r133). This card is queue row **#58** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `035b4637c` and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e` (bundled
`lib/librdkafka-2.15.0/src/`). The card adds one provider contract module and
updates the crate's premise-census pin: no analyser code, no rule and no Lean.

## Increment

**R133-58** (USER DECISION 2026-12-04; batch r133; queue row #58; [report](README.md)). The new provider module `qcore-provider-librdkafka:librdkafka/conf_poll_topic.qv` is flat, because every candidate is defined directly in the bundled `lib/librdkafka-2.15.0/src/`. It declares seven of the ten row-58 candidates in resource contract v1, each against its body at `1a9b0d532`. `rd_kafka_err2str` returns a static table entry or a thread-local buffer, `resource_return_none()` as `strerror`; `rd_kafka_last_error` returns a thread-local integer. `rd_kafka_name` returns the interior array `rk_name` of `rk` (nonnull); `rd_kafka_topic_name` returns a string borrowed from `app_rkt` (nullable) and is a `quant #view_of librdkafka/null_deref.qv` projection beside the bounds view. `rd_kafka_conf_set_opaque` retains `opaque` in `conf`. `rd_kafka_conf_destroy` releases `conf` (nonnull), the first declared release of `rd_kafka_conf_new`'s owned result. `rd_kafka_poll` borrows `rk` and states the callbacks of `rd_kafka_q_serve_maybe_consume` with `rd_kafka_poll_cb` in the place of `callback`: the application's rk_conf callbacks, the share consumer's acknowledgement callback and the op members `rko_serve`, `rko_op_cb`, `rko_u.offset_commit.cb` and `rko_u.terminated.cb`. The two that may run callbacks name `rk_plugin_callback_closure` (the crate's premise census 221 -> 223, `src/main.rs`). Three are omitted fail-closed: `rd_kafka_conf_set` (the hidden `_RK_C_PTR` property `ut_handle_ProduceResponse` is settable by string and stores `value` itself: a retention keyed on `name`'s content), `rd_kafka_destroy` (it frees `rk` after a consumer close that runs rk_conf callbacks on `rk` through `rd_kafka_poll_cb`; C04.19.3 admits an invocation through a released parameter only for an opaque slot; new vocabulary follow-up RDKAFKA-MEMBER-INVOKED-ON-RELEASED) and `rd_kafka_topic_destroy` (a reference drop on `rkt_app_refcnt` or `lrkt_refcnt`, freeing at zero). Call sites re-measured at `1a9b0d532` equal the queue's; all ten are real external functions. The defining files are byte-identical at `66910c10`, `046accf6` and `6d12f29c`. The prediction rests on the probe: no fluent-bit-system unit calls a candidate, so no system row moves. The card ran the scoped gate only; the integrator runs the full gate on `integrate/r133`.

## Declarations

Module `qcore-provider-librdkafka:librdkafka/conf_poll_topic.qv`, flat under
`librdkafka/` like the crate's other modules: every function is defined in
`lib/librdkafka-2.15.0/src/` (`rdkafka.c`, `rdkafka_conf.c`,
`rdkafka_topic.c`). The module header cites each fact by file and line and
carries the NOT CLAIMED list.

| Function | Body (`1a9b0d532`) | Parameters | Result | Loader table |
|---|---|---|---|---|
| `rd_kafka_err2str` | `rdkafka.c:800-811` | `err` borrowed | `resource_return_none()` (static or TLS string) | functions |
| `rd_kafka_last_error` | `rdkafka.c:830-832` | none | none (`i32`) | functions |
| `rd_kafka_name` | `rdkafka.c:6291-6293` | `rk` borrowed | `resource_return_interior(rk, nonnull)` | functions |
| `rd_kafka_topic_name` | `rdkafka_topic.c:733-738` | `app_rkt` borrowed; `quant #view_of librdkafka/null_deref.qv` | `resource_return_borrowed_from(app_rkt, nullable)` | functions |
| `rd_kafka_conf_set_opaque` | `rdkafka_conf.c:3170-3172` | `conf`, `opaque` borrowed; `resource_retained_by(opaque, conf)` | none | retaining |
| `rd_kafka_conf_destroy` | `rdkafka_conf.c:2826-2830` | `resource_released(conf, nonnull)`; premise `rk_plugin_callback_closure` | none | functions |
| `rd_kafka_poll` | `rdkafka.c:6098-6105` | `rk`, `timeout_ms` borrowed; 13 callback-member clauses; premise `rk_plugin_callback_closure` | none (`i32`) | retaining |

The readings that decide custody:

- **`rd_kafka_err2str`.** A known code returns the static table's `desc`;
  any other is formatted into `static RD_TLS char ret[32]`. No allocation
  for the caller, no pointer into an argument: the `strerror` precedent
  (`libc/errno.qv`) for a pointer result with no custody.
- **`rd_kafka_topic_name`.** The lightweight arm returns `lrkt_topic`, which
  points past the struct into the same allocation (`rdkafka_topic.c:251`);
  the full arm returns `rkt_topic->str` of the `rd_kafkap_str_t` the topic
  owns (`:353`, `:621`). Both die with the topic: borrowed from `app_rkt`
  (C04.3.4). `rd_kafkap_str_new` has a NULL arm (`rdkafka_proto.h:313-328`),
  so the result is nullable. The bounds declaration in
  `librdkafka/null_deref.qv` stays; the `#view_of` clause registers the pair
  as `null_deref_beside` (views lock: 79 -> 80 multi-module functions, 83 ->
  84 checked relations).
- **`rd_kafka_conf_set_opaque`.** `rd_kafka_anyconf_set_internal` finds the
  `opaque` property (`_RK_C_PTR`, no setter, no destructor,
  `rdkafka_conf.c:758-759`); `rd_kafka_anyconf_set_prop0` skips the
  interceptors for a pointer property (`:2039-2047`) and stores the pointer
  itself (`:2087-2088`). Failures are `assert`s. `conf` keeps `opaque`.
- **`rd_kafka_conf_destroy`.** `rd_kafka_anyconf_destroy` runs the
  interceptors' `on_conf_destroy` (plugin code: the premise, as
  `rd_kafka_topic_destroy0` reaching the same call) and clears every global
  property (`rdkafka_conf.c:2748-2809`), then `rd_free(conf)`. `conf` is
  read first (`conf->interceptors`), so nonnull. Pointer properties such as
  `opaque` are not freed. NOT CLAIMED: the OpenSSL frees of the conf's own
  certificate objects (`rd_kafka_conf_cert_dtor`), which exist only after
  `rd_kafka_conf_set_ssl_cert` (no call in Fluent Bit `src/` or `plugins/`)
  or a conf copy.
- **`rd_kafka_poll`.** It is `rd_kafka_q_serve_maybe_consume(rk->rk_rep,
  timeout_ms, 0, RD_KAFKA_Q_CB_CALLBACK, rd_kafka_poll_cb, NULL)`. Its
  clauses are the union of the two declared callees' clauses (`client.qv`):
  the served queue's `rko_serve` and `rko_op_cb` on each op, and
  `rd_kafka_poll_cb`'s rk_conf members on `rk` (`rebalance_cb`, `error_cb`,
  `dr_msg_cb`, `dr_cb`, `throttle_cb`, `stats_cb`, `log_cb`, `consume_cb`),
  `rk_share_consumer.share_acknowledgement_commit_cb`, and the op's
  `rko_u.offset_commit.cb` and `rko_u.terminated.cb`. No parameter names the
  op, so it is `supplied_owned`, as in `rd_kafka_op_req2`. Under rule 12n a
  call is decided only where each member's run set is closed and every
  candidate has a contract; otherwise it is refused by name.

## Omissions

| Function | Body | Reason |
|---|---|---|
| `rd_kafka_conf_set` | `rdkafka_conf.c:2619-2640` | Copies `value` for every visible property, but the hidden `_RK_C_PTR` property `ut_handle_ProduceResponse` (`:1310`) is settable through the string interface (`rd_kafka_anyconf_set_prop`, `:2244-2254`) and stores `value` itself (`:2087-2088`). The retention is keyed on the content of `name`; `src/flb_kafka.c:86` passes user-supplied names. No v1 guard states it, and an unconditional retention would be false for every other name. |
| `rd_kafka_destroy` | `rdkafka.c:1292-1294`, `rd_kafka_destroy_app` `:1149-1287` | With flags 0 it frees `rk` (`rd_kafka_destroy_final`), but first closes a consumer through `rd_kafka_consumer_close` (`:1219-1229`), whose close queue is served with `rd_kafka_poll_cb` (`:5292`): rk_conf callbacks run on `rk` before its release. C04.19.3 admits an invocation through a released parameter only for an opaque slot (`resource_callback_slot_invoked`), not for `resource_callback_member_invoked`, and a release without the clauses would hide the callbacks. The bounds view keeps its `quant null-deref #rk`. |
| `rd_kafka_topic_destroy` | `rdkafka_topic.c:133-139` | A reference drop: the lightweight topic's `lrkt_refcnt` (`rd_kafka_lwtopic_destroy`, `:225-233`) or the application count `rkt_app_refcnt` (`rd_kafka_topic_destroy_app`, `:80-89`, which drops one `rkt_refcnt` reference through `rd_kafka_topic_destroy0` at zero). A conditional free in the reference-count class; its keep partner `rd_kafka_topic_new` is undeclared. |

## Call sites at `1a9b0d532`

[scripts/probe.sh](scripts/probe.sh) writes [run/probe.txt](run/probe.txt)
(calls/files in Fluent Bit `src/` and `plugins/`, each site listed, each
definition and `RD_EXPORT` prototype, existing declarations). The figures
equal the queue's.

| Function | Calls/files | Declared |
|---|---|---|
| `rd_kafka_conf_set` | 9/3 | omitted |
| `rd_kafka_err2str` | 8/3 | yes |
| `rd_kafka_last_error` | 5/2 | yes |
| `rd_kafka_poll` | 5/2 | yes |
| `rd_kafka_topic_name` | 5/2 | yes (projection) |
| `rd_kafka_name` | 4/1 | yes |
| `rd_kafka_conf_set_opaque` | 3/3 | yes |
| `rd_kafka_conf_destroy` | 3/2 | yes |
| `rd_kafka_destroy` | 3/2 | omitted |
| `rd_kafka_topic_destroy` | 3/1 | omitted |

Each has one definition in `lib/librdkafka-2.15.0/src/` and an `RD_EXPORT`
prototype in `rdkafka.h`: none is a macro or static inline. Before this card
only `rd_kafka_topic_name` and `rd_kafka_destroy` were declared, both in the
bounds view `librdkafka/null_deref.qv`; none had a resource declaration.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`14e93557c`) after the probe (`b8b61195c`) and before the module
commit (`6f4833416`). [scripts/system_refs.sh](scripts/system_refs.sh)
writes [run/system-refs.txt](run/system-refs.txt): none of the eight
fluent-bit-system units calls a candidate. Per the batch brief this card does
not run the system route, opt-in current or the full gate; the integrator
measures the batch on `integrate/r133`. No moved row is claimed.

## Pin and provider checks

- `python3 providers/contracts.py sync` before the pin: exit 1, asking for
  the pin (as designed; `stale lock: rd_kafka_poll`, `rd_kafka_topic_name`).
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  qcore-provider-librdkafka`: exit 0, 256 pinned, 0 flexible; the seven
  entries were added and the `contracts.lock` diff is insertions only (203
  lines). No existing entry changed.
- `contracts.py sync` after the pin: exit 0. `contract-inventory.lock`
  records `librdkafka/conf_poll_topic.qv` with 7 declarations and 39
  clauses; `contract-views.lock` gains the `rd_kafka_topic_name` pair.
  `contracts.py check`: exit 0. `quirin-audit views --check`: exit 0 (80
  multi-module functions, 84 checked relations).
- Live routes' revisions (USER DECISION 2026-12-05), `quirin-audit pin
  --source-root <tree> --check --crate qcore-provider-librdkafka` (read
  only). The defining files are byte-identical at all three
  ([run/revisions.txt](run/revisions.txt)):

  | Revision | This card's 7 | Crate-wide line | Exit |
  |---|---|---|---|
  | `66910c10` | 7 in force through the `1a9b0d532` identity | 241 recorded, 15 in force via another revision, 0 not in force, 0 stale | 1 |
  | `046accf6` | 7 in force through the `1a9b0d532` identity | 240 recorded, 16 via another, 0 not in force, 0 stale | 1 |
  | `6d12f29c` | 7 in force through the `1a9b0d532` identity | 0 recorded, 256 via another, 0 not in force, 0 stale | 1 |

  Only "not recorded" lines are reported, the expected result; no
  `--function` pin and no revision-specific omission was needed.
- Registered by hand in the crate's `contracts.json` (its module list form;
  sorted) and `cycle19-resource-contracts.json` (end of the librdkafka
  group). No host path under `providers/`.
- `src/main.rs`: `every_premise_is_a_formula` pins the crate's premise
  census; the two new `rk_plugin_callback_closure` clauses move it from 221
  to 223 (the test reads tracked files, so it passes only once the module is
  committed).

Logs: worktree `private/logs/` (`build-audit.log`, `sync1.log`, `pin.log`,
`sync2.log`, `views-check.log`, `check.log`,
`check-{66910c10,046accf6,6d12f29c}.log`, `crate-test.log`,
`clippy-windows.log`) and `private/gate/`.

## Files likely to conflict

No other r133 card is in `qcore-provider-librdkafka`. Shared files:

- `providers/contract-load-path.json` and `providers/contract-views.lock`:
  rerun `contracts.py sync` (which runs `views --sync`).
- `cycle19-resource-contracts.json`: keep every card's line.
- `docs/reports/INDEX.md`: regenerate.
- `missing-contracts-queue.md`: only the row #58 line.

## Follow-ups

- **RDKAFKA-MEMBER-INVOKED-ON-RELEASED** (new vocabulary follow-up): admit
  `resource_callback_member_invoked(OBJ, ...)` on a parameter declared
  `resource_released(OBJ, ...)`, with C04.19.3's restrictions for released
  slots (invocations evaluated before the release). It would cover
  `rd_kafka_destroy` (3/2: `plugins/in_kafka/in_kafka.c:452`, `:493`,
  `plugins/out_kafka/kafka_config.c:343`), stated with
  `rd_kafka_poll_cb`'s rk_conf members.
- **String-keyed retention** (vocabulary): a retention guarded on a string
  argument's content (`rd_kafka_conf_set`, 9/3, where `name` selects the
  hidden pointer property). Alternatively the user may decide that the
  unit-test property is out of scope and the copy reading holds.
- **Application topic references**: a reference family for
  `rd_kafka_topic_new` / `rd_kafka_topic_destroy` (`rkt_app_refcnt`,
  lightweight `lrkt_refcnt`) would cover `rd_kafka_topic_destroy` (3/1,
  `plugins/out_kafka/kafka_topic.c`).
- **Base rust-suite failure** (for the integrator):
  `every_parser_field_is_classified_in_declaration_order` needs
  `declared_non_local_exit` in its classified list on `integrate/r133`
  before the full gate.
- `rd_kafka_new` (undeclared) consumes its `conf` only on success; until it
  is stated, `rd_kafka_conf_destroy` and `rd_kafka_conf_set_opaque` decide
  only paths that do not pass a conf to it.

## Gate

Every command ran through `private/toolchain/env.sh`; builds and the gate
ran under `scripts/gate_slot.py`. Logs are in the worktree's `private/logs/`
and `private/gate/`.

**USER DECISION 2026-12-09** ("don't run the full gate on each of the
implementation cards. If you want to run the test cases on each cards, you
just need to run provider and quirin-audit related tests and sync the custody
task. After merging the r133 tip branch, you're finally able to run the full
gate."): the scoped gate was **stopped** at the coordinator's request, by its
captured task, while the provider workspace tests were still queued for their
slot. Its finished steps are recorded below; it ran on tree `6f4833416`
plus the then-uncommitted queue row and amendments (records only).

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 035b4637c --out private/gate` (scoped; **stopped by user decision**) | n/a | finished before the stop: submodules (1), root fmt 0, the six Clippy steps 0, both reevaluation probes 0, Python suite 861 tests OK, provider packages built and verified (5 packages, `qcore.librdkafka` exit 0); rust-suite **exit 101** (281 units, 1 failed, below). Not run: provider workspace tests (queued), provider fmt/Clippy. Lean: none in scope. |
| `cargo test --manifest-path providers/Cargo.toml -p qcore-provider-librdkafka --locked --offline` | 0 | 3 passed (after the module commit; before it, 1 failed because the test reads tracked files only) |
| `providers/contracts.py sync` (before pin / after pin) / `check` | 1 / 0 / 0 | before-pin exit asks for the pin, as designed |
| `quirin-audit views --check` | 0 | 80 multi-module functions, 84 checked relations |
| `quirin-audit pin --crate qcore-provider-librdkafka` at `1a9b0d532` | 0 | 256 pinned, 0 flexible, +7, insertions only |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | the 7 in force at each; 0 not in force, 0 stale crate-wide |
| `cargo clippy --manifest-path providers/Cargo.toml -p qcore-provider-librdkafka --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | Windows-target Clippy for the `src/main.rs` test edit |
| LLP64 fixture scan | n/a | no test path changed since the base (the scan's diff input is empty) |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` / `build_docs_index.py` | 0 / 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

**The rust-suite failure is not this card's.** The one failed unit is
`qcore-c-gateway::lib::qcore_c_gateway` (1,706 passed, 1 failed, 2 ignored):
`legacy_c::probe_state::tests::every_parser_field_is_classified_in_declaration_order`
(`crates/qcore-c-gateway/tests/unit/legacy_probe_state.rs:47`). The parser
now has the field `declared_non_local_exit`, from the base's split of
`resource_non_local_exit()` / `resource_no_return()` (`c17951915`), and the
test's classified list lacks it. This card changes no gateway code; it is a
base failure at `035b4637c`, left to the integrator (follow-up above).

No Lean change; the system route, opt-in current and the full gate were not
run (batch brief and the user decision above).
