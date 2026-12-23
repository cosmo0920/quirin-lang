# UNIT-CFG-BUILD-REUSE: one CFG build for equal inputs

Base `61766de60`; prediction `906776ca8`; change `d6f89a992`. Follow-up:
UNIT-DERIVATION-REPEATS-CFG-BUILDS.

**Answer.** Most repeated CFG builds do have equal inputs: 72 % of the builds
of `rdkafka_admin.c` in the measured pass, 79 % by time. One pass now keeps up
to eight builds and answers a later build whose inputs are all equal. The unit
falls from 1,372 and 1,384 s to 387 and 401 s, with its reports byte-identical.

## Increment paragraph

**UNIT-CFG-BUILD-REUSE** (base `61766de60`, UNIT-DERIVATION-REPEATS-CFG-BUILDS; [report](../../reports/unit-cfg-build-reuse/README.md)). One pass over a unit now answers a CFG build whose inputs all equal an earlier one's by that build, and joins what the kept build recorded into the sinks open at the hit. The key holds the function, tokens, environment, own-body contract, admissions and the thread's ambient state, compared by value; a build that reads anything else is used once and not kept. A pass over `rdkafka_admin.c` makes 1,069 builds instead of 3,403 (`rdkafka_mock_handlers.c` 196 of 822, `rdkafka_metadata.c` 199 of 838), and on a quiet host the units take 387 and 401 s instead of 1,372 and 1,384 s, 146 and 139 s instead of 622 and 632 s and 118 and 127 s instead of 602 and 612 s, with report artifacts byte-identical apart from run names, host readings and timing lines. Test builds and `cfg-reuse-check` builds repeat every hit and compare it: 8,849 hits, no mismatch. The review-standing second pass keeps its own cache. No verdict, rule, contract or Lean change.

## Prediction (written before any code change)

A side tree of the base logged every CFG build of `rdkafka_admin.c` with a
digest of each input: function, token stream, resource environment, the two
return admissions, the contract given for the own body, and the slot under
validation. First pass over the unit, 3,403 builds of 414 functions:

| Inputs compared | Repeats | Share of build time |
|---|---:|---:|
| all of them | 2,458 | 79 % |
| all, and the `effective-type` premise scope | 2,136 | 65 % |
| all but the environment | 2,808 | 85 % |

Predicted for `rdkafka_admin.c`: 3,403 builds a pass to 945; about 1,287 s to
330-420 s, both passes; no report byte moves. A repeat is never more than three
distinct keys behind the build it repeats, so eight entries hold every one.

The other two units were still being measured when the prediction was
committed. They came out alike: `rdkafka_mock_handlers.c` 822 builds with 640
repeats (82 % of build time), `rdkafka_metadata.c` 838 with 640 (83 %).

**Outcome.** The time is in or near the predicted range. The build count is
not reached: 1,069, not 945, because 133 builds of that pass read state outside
the key and are used once (see below).

## What a build reads, and the key

`legacy_cfg_reuse.rs`. Every CFG build goes through `build_function_cfg_with`,
which now asks this module. Parts are compared by value, never by digest.

| Input | Part of the key |
|---|---|
| function name | equal |
| token stream (text, line, spacing of each token) | equal |
| resource environment: contracts, imports, summaries, targets, all 30 fields but the lookup recorder | equal (`same_declarations`, which destructures the struct, so a new field does not compile until it is compared) |
| where the environment's reads are recorded | the same recorder |
| contract given for the function's own body | equal |
| derived-return and reallocated-return admissions | equal |
| analysed source, dialect, frontend request, target, AST | the same entered source scope |
| out slot under rule-85 validation | equal |
| recording: open or not, hypothetical, primary stream digests | equal |
| attribution open; obligation frame open | equal |
| run-wide member facts; run-wide sync facts | the same installed value |

State that is not in the key is handled in one of four ways:

* **At rest, or no reuse.** The per-statement lowering, ABI-oracle, typed-import
  and path-budget cells must hold their resting value when a build starts.
* **Marked.** A build that reads the `effective-type` premise scope, a
  null-premise frame, the accepted retention reviews or the two summary-admission
  cells calls `unkeyed_read`; it is used once and not kept. The premise scope is
  marked and not keyed because keying it would lose 322 of the 2,458 repeats.
* **Marked, because what is recorded depends on earlier builds.** A build that
  fills a slot of the pass's scan cache, or asks the one-entry lifetime-source
  cache.
* **Constant** for the process or the pass: rule switches, the Clang
  resolution, environment variables. While a census, parity or IR-capture
  stream is on, nothing is reused, because those write one row per build.

**How it is known to be complete.** Three separate checks, none of them a proof:

1. `every_static_a_build_could_read_is_classified` lists every `static` and
   `thread_local!` of the gateway, contract, core, schema and rule-API crates
   (103 entries) with the class that covers it, and fails on a new one. Two more
   tests do the same for `QCORE_` variables and for the lazily filled slots.
   They prove that each piece of state was looked at, not that it was classified
   correctly.
2. The checking mode, below.
3. The identity comparison, below.

## What a hit records

While a build is recorded, the thread's sinks (consultation log, unit record,
attribution, obligation frames) are replaced by empty ones. When it ends, on
unwinding too, the enclosing sinks return and what was written is joined into
them. A hit joins the kept writes by the same code. An environment's lookup
record is a set that is never rolled back, and the key holds its identity.

Scope and memory: one cache per pass, opened and closed with the pass, at most
eight builds, four token streams and four environments. The review-standing
second pass opens its own and shares nothing with the first, so that soundness
check still derives everything itself.

## Checking mode

In test builds, and with the `cfg-reuse-check` feature, every hit is built
again and its result and writes are compared; a difference panics.

It found one real defect during this card. The lifetime-source cache looks
contracts up only when it reads, so the first build of a function recorded
lookups that an equal second build does not, and replaying the first would have
over-recorded. The state inventory had missed it, because the cache is a field
and not a static. Such builds are now never kept or skipped, and
`the_lazily_filled_slots_of_a_pass_are_the_known_ones` lists those fields.

Run over the three units with the final code, no mismatch
(`load1` 44 at the start, so it is not a timing):

| Pass | Asked | Built after | Hits, all checked | Built but not kept |
|---|---:|---:|---:|---:|
| `rdkafka_admin.c`, first | 3,403 | 1,069 | 2,334 | 133 |
| `rdkafka_admin.c`, second | 3,355 | 1,021 | 2,334 | 88 |
| `rdkafka_metadata.c` | 838 | 199 | 639 | 2 |
| `rdkafka_mock_handlers.c` | 822 | 196 | 626 | 2 |
| all 35 passes, Monkey units included | 12,932 | 4,083 | 8,849 | 702 |

"Asked" equals the number of builds before the change. The mutant
(`a_key_without_one_of_its_parts_is_caught_by_the_check`) drops the tokens, the
environment, the admissions, the own contract and the slot in turn; the check
catches each. The ambient parts are not mutated: `a_hit_needs_the_same_ambient_state`
covers recording, frame, member facts, sync facts and recorder instead.

## Timings and memory

`scripts/timings.sh`: one heavy unit at a time, base then change, each run
started with no gate slot held and the load under 2. The unit runs on one
thread; three workers shorten the pre-pass, and small Monkey units run beside
it. The load is the 1-minute average sampled through the run (own work
included). Peak is the process's largest resident set.

| Unit | Side | Round | Time | Load median, max | Peak |
|---|---|---:|---:|---|---:|
| `rdkafka_admin.c` | base | 1 | 1,371.5 s | 1.1, 3.3 | 5.10 GiB |
| `rdkafka_admin.c` | base | 2 | 1,383.9 s | 1.2, 3.2 | 5.06 GiB |
| `rdkafka_admin.c` | change | 1 | 386.8 s | 2.0, 3.8 | 5.14 GiB |
| `rdkafka_admin.c` | change | 2 | 470.5 s (not quiet) | 3.1, 8.8 | 5.09 GiB |
| `rdkafka_admin.c` | change | 3 | 401.2 s | 2.3, 3.3 | 5.09 GiB |
| `rdkafka_metadata.c` | base | 1 | 601.9 s | 1.8, 3.7 | 4.30 GiB |
| `rdkafka_metadata.c` | base | 2 | 611.6 s | 1.8, 3.4 | 4.30 GiB |
| `rdkafka_metadata.c` | change | 1 | 117.7 s | 2.8, 3.4 | 4.33 GiB |
| `rdkafka_metadata.c` | change | 2 | 127.4 s | 2.5, 3.2 | 4.27 GiB |
| `rdkafka_mock_handlers.c` | base | 1 | 760.1 s (not quiet) | 2.6, 38.6 | 4.27 GiB |
| `rdkafka_mock_handlers.c` | base | 2 | 733.9 s (not quiet) | 4.4, 28.8 | 4.27 GiB |
| `rdkafka_mock_handlers.c` | base | 3 | 621.5 s | 1.5, 3.3 | 4.30 GiB |
| `rdkafka_mock_handlers.c` | base | 4 | 632.3 s | 1.5, 3.1 | 4.31 GiB |
| `rdkafka_mock_handlers.c` | change | 1 | 146.5 s | 3.4, 5.3 | 4.30 GiB |
| `rdkafka_mock_handlers.c` | change | 2 | 138.9 s | 3.5, 4.4 | 4.37 GiB |

Quiet runs only:

| Unit | Base | Change | |
|---|---:|---:|---:|
| `rdkafka_admin.c` | 1,372 and 1,384 s | 387 and 401 s | -71 % |
| `rdkafka_mock_handlers.c` | 622 and 632 s | 146 and 139 s | -77 % |
| `rdkafka_metadata.c` | 602 and 612 s | 118 and 127 s | -80 % |

Three runs met other work on the host (load over 8) and were repeated; their
times are shown and not used. The change was built with line tables and the base
without; the optimisation level is the same. The peaks differ by less than 3 % either way. The process's peak
is the whole audit's, so it bounds the cache's cost and does not isolate it.

## Identity

`scripts/cmp.py`, base against change, both rounds, all three units. The change
was built with the base commit embedded, because reports carry it.
`resource-diagnostics.json`, the components, the source effects, the chunk
contracts and the Monkey source are byte-identical. The contracts report is
identical once the run directory's name is masked. The invocation record
differs in seven host-memory readings and the console in its Clang timing line.

## Full audit

Run once with the change (`scripts/full.sh`: the whole opt-in route, sync
modules kept, 3 workers, exit 0), 1,433 s wall, load 1.09 -> 2.24. The previous
card's change took 3,872 s on the same route and worker count, on other
contracts. No full run of the base exists, so the comparison
(`scripts/rows.py`) is with the 22 December run at `8632e6a7f`: 4,967 rows on
both sides, the same verdicts (1,185 Safe, 39 Pending, 3,723 Unknown, 20
Unsafe), and the same diagnostics in all rows but one.

That row is `rd_kafka_mock_broker_new` in `rdkafka_mock.c`: `Unknown` on both
sides, with one `unsupported` diagnostic fewer (`rdkafka_mock.c:2077`). It moved
before this card. The base binary over that unit, sync modules kept, gives
exactly the full audit's row, and base and change give byte-identical reports
there (`scripts/moved_row.sh`, 508 rows). The commit that moved it was not
looked for.

The run's peak was 7.05 GiB against the slot's 7 GiB admission (two samples
over). Without a full base run it is not known whether the change adds to that.

## What changed, file by file

`crates/qcore-c-gateway/src`; no decision is added, removed or reordered, so
there is no Lean change.

* `legacy_cfg_reuse.rs` (new): the key, the scope, the replay, the checking mode.
* `legacy_c.rs`: `build_function_cfg_with` asks the module; its former body is
  `build_function_cfg_fresh`. A pass opens the scope; a scan-cache fill is marked.
* `contract_dependencies.rs`, `arm_obligations.rs`: set a sink aside, return
  what was written, join it.
* `typed_access_path.rs`: the source scope's identity; the lifetime cache marked.
* `legacy_effective_type.rs`, `member_store_retention.rs`,
  `neutral_init_summary.rs`, `null_premise.rs`, `retained_by.rs`: one
  `unkeyed_read` per reader.
* `audit_ir_capture.rs`, `legacy_enum_projection.rs`, `legacy_handoff_direct.rs`,
  `legacy_keep_or_deliver.rs`, `legacy_out_slot_rewrite.rs`,
  `legacy_transparent_union.rs`, `legacy_value_connective.rs`,
  `return_cast_view.rs`, `typed_source_budget.rs`, `typed_source_region.rs`,
  `value_connective.rs`: one accessor each.
* `legacy_tokens.rs`: `Token` compares by value.
* `Cargo.toml`: the `cfg-reuse-check` feature, off by default.

`crates/qcore-schemas/src`: `contract.rs` (`same_declarations`,
`shares_lookup_recorder`) and `contract_lookup_record.rs` (`same_recorder`).
Neither records a read. Tests: `tests/unit/legacy_cfg_reuse.rs`.

## What stays open

* `UNIT-FINAL-ROWS-REBUILD-CFG` (registered): in the measured pass, 338 of the
  354 final-row builds (72 s of 1,252 s, with timers) are the first with their
  environment, because the derivation has since added summaries. Reusing a
  derivation's build there needs a key restricted to what the build looked up.
* `REVIEW-STANDING-SECOND-PASS-WHOLE-UNIT`: unchanged. The second pass is now
  the larger opportunity in this unit: it asks for 3,355 builds and makes 1,021.
* `HEAVY-UNITS-SLOW-EACH-OTHER-IN-PROCESS`: still there. In the full run at
  3 workers `rdkafka_admin.c` takes 570.2 s and `rdkafka_mock_handlers.c`
  291.9 s, 1.4 and 2.0 times their time alone; `rdkafka_metadata.c`, beside
  lighter units, takes 133.5 s, 1.1 times.

## Gate

At `d6f89a992`. Logs are in this worktree's `private/`.

| Step | Exit | Counts | Log |
|---|---:|---|---|
| `gate_scope.py --base 61766de60` | 1 | one step failed, below | `gate.log`, `gate/gate.json` |
| - Rust suite | 0 | 11,967 passed, 0 failed, 27 ignored | `gate/rust-suite.log` |
| - Python suite | 1 | 939 tests, 1 failure: `docs/reports/INDEX.md` was stale | `gate/python.log` |
| - fmt, Clippy, submodules, provider lock, two probes | 0 | | `gate/` |
| Python suite again, index regenerated | 0 | 939 tests | `python-final.log` |
| `check_lean_audits.py` | 0 | 717 audits | `lean.log` |
| Clippy 1.100.0, Linux and `x86_64-pc-windows-msvc` (gateway, schemas) | 0 | | `clippy-*.log` |
| Clippy, `cfg-reuse-check` and `indirect-census` | 0 | | `clippy-features.log` |

Likely conflicts: `docs/reports/INDEX.md` (generated); `legacy_c.rs` near
`build_function_cfg_with`; and any branch that adds a `static` to the crates
above, which must add its class to the inventory test.
