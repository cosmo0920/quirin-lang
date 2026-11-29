# FB-MBL-PINNED-BODIES: route T over the pinned mem_buf_limit bodies

Card FB-MBL-PINNED-BODIES, the follow-up FB-LEDGER-MEM-BUF-LIMIT-BOUND (r88)
registered. It ran in two parts:

* **Probe** (2026-11-28, base `431700364`, queued as r98). It stopped for a
  user decision at the log calls (Part II below, unchanged).
* **Path-bound rerun** (2026-11-29, base `56ef503c0`, main after r96). USER
  DECISION 2026-11-28 chose option A: FB-LEDGER-LOG-ARGUMENT-ORDER landed
  first (r96), and this card reruns for the path bound only. That is
  Part I.

Rerun commits:
* `915b918f0`: merge of main `56ef503c0`;
* `dd6357367`: [PREDICTION.md](PREDICTION.md);
* `d70d60a01`: the semantic change, and the measured tip;
* records after it.

# Part I: the path-bound rerun

## 1. Where r96 left it

r96 lets rule 92's import read the log calls' `flb_input_name(..)` arguments.
After it, route T stops on the verbatim `flb_input_chunk_set_limits` only at
*callback path limit exceeded*, with 525 paths against 64. That stop is
pinned at base by `ledger_log_order.rs`
`set_limits_gets_past_the_log_arguments_to_the_path_bound`, and that test
still passes unchanged. `flb_input_chunk_protect` already reads whole (8
paths, `protect_vectors` row for row). `input_chunk_append_raw` belongs to
FB-MBL-APPEND-REGION-IMPORT and is out of scope.

## 2. The representation: a per-import path budget, proved exact

Route T enumerates paths explicitly. After each continuation it adds, it
checks the frontier against the budget, and it refuses once the frontier is
over. It never truncates, drops, deduplicates or merges a path. Every
statement continues every path at least once:
* an `if` continues both arms;
* the short-circuit expansion gives at least one path per arm;
* returned, terminated and jumping paths pass through unchanged.

So the budget only decides whether an import succeeds. A larger budget
returns exactly the list that any budget at least the list's size returns.
That makes the path budget safe to raise per consumer, and the card does
that rather than adding a merge or a factored representation. A merge
would change what rule 92's readers see (they read whole paths, event by
event).

* **Code** (`crates/qcore-c-gateway/src/typed_source_budget.rs`, a new child
  module of `typed_source.rs`). A thread-local budget defaults to
  `MAX_PATHS` (64). `PathBudget::new` accepts only 64..=1,024.
  `import_source_functions_ordering_getters_budgeted` sets the budget for
  the import it runs on its own thread, and a drop guard restores it, a
  panic included. The nine `> MAX_PATHS` checks in `typed_source.rs` and
  `typed_source_control.rs` read `budget::max_paths()`. Rule 92 gains
  `ledger_transition::import_ledger_functions_budgeted`. Nothing else calls
  a budgeted entry: the production import sites keep 64, byte for byte.
* **Lean** (`proof/QCore/TypedSourcePathBudget.lean`, audit
  `proof/AuditTypedSourcePathBudget.lean`). A statement is a function from a
  path to its continuations. `run b` is the budgeted run and `runAll` the
  unbudgeted one. The theorems:
  * `run_exact`: a success is `runAll`;
  * `frontier_grows` and `run_complete`: under `Continues`, a run succeeds
    whenever `runAll` fits;
  * `run_mono`: a larger budget never changes a success;
  * `run_fits` and `run_exceeded`: past the budget, the run is `none`;
  * `exceeded_never_safe`: the outcome is then `unknown`;
  * the budget bounds (`default_valid`, `max_valid`,
    `below_default_invalid`, `above_max_invalid`);
  * `set_limits_paths` (`(1+4)·(1+4)·(2·4+13) = 525`), with
    `set_limits_past_default` and `set_limits_fits_max`.

  The audit prints only `propext` and `Quot.sound`: no `sorry`, no project
  axiom. `the_budgets_are_the_lean_ones` binds `defaultPaths` and
  `maxConsumerPaths` to the Rust constants. The importer also checks inside
  nested blocks and at every push. Those partial frontiers are sublists of
  later whole ones, so the extra checks can only refuse earlier. They never
  accept more than `run`, and `run_exact` is unaffected. The Rust test
  checks the exact threshold: 525 succeeds and 524 refuses.
  `QCore.MemBufLimitBound` is untouched and still builds in the gate's
  Lean step.
* **Rules.** Rule 11l(7), route T's budgets, is amended in place. Rule 92's
  sentence on `set_limits` is amended in place. No new rule id is taken
  (100 stays unused).

## 3. The tests on the whole pinned bodies

In `crates/qcore-c-gateway/tests/unit/ledger_log_order.rs`:

* `set_limits_reads_whole_under_a_budget_and_matches_resume_vectors_row_for_row`
  reads the verbatim `set_limits` with `flb_input_name`'s body:
  * budget 524 refuses;
  * budget 525 gives 525 paths;
  * budget 1,024 gives the identical summary.

  `resume_rows` gives r88's `RESUME_VECTORS` row for row, and each row
  agrees with `QCore.MemBufLimitBound.resumes`. 200 paths
  (`5·5·2·4`) call `flb_input_resume`. Each log print follows its getter
  and `flb_input_resume`, as opaque calls.
* `a_mutated_whole_set_limits_reads_other_rows` applies r88's two mutation
  controls to the whole body:
  * the resume without the limit test loses the `(over, .., no resume)` row;
  * a stale snapshot is refused.

  It adds a third: a `mem_buf_status = 1` write in the collector resume is
  refused as *written after the memory half*.

`resume_rows` (in `ledger_transition.rs`, module `mem_buf_limit`) changed in
one respect. `QCore.MemBufLimitBound.setLimits` models the memory half, so a
row reads the events before the storage test's
`flb_input_chunk_is_storage_overlimit` call. It also refuses any write to
`mem_chunks_size` or `mem_buf_status` after that point. On r88's segmented
fixture there is no storage call, so its reading is unchanged, and the
segmented test still passes. On the whole body, the segmented fixture's
stated deviation ("the storage half and the collector resume write neither
the counter nor `mem_buf_status`") is now checked rather than assumed.

The protect vectors already run on the whole body
(`protect_reads_whole_and_matches_protect_vectors_row_for_row`, r96). r88's
Lean gate vectors (`entry_rows`, `append_entry`) are rows of
`input_chunk_append_raw`, which stays on its segments under
FB-MBL-APPEND-REGION-IMPORT. The segmented `set_limits` text in `MBL` is
kept, because r88's census reads it and its test still pins that reading.

## 4. Prediction against measured

[PREDICTION.md](PREDICTION.md) (`dd6357367`, before the semantic commit)
predicted no move on any route. The reason: no production code calls rule
92, so no production code calls a budgeted entry, and every production
import keeps 64.

**Measured.** Base `56ef503c0` and the tip `d70d60a01` were each built from
their own `git archive` tree (release `quirin-audit`, SHA-256 `76771470…`
and `d3c896cc…`). Inputs: `private/fb-046accf6`.
Scripts: [scripts/run.sh](scripts/run.sh), FB-RETRY-OR6-ELEMENT-IDENTITY's
`system.sh`, and this directory's
[opt-in-current.sh](scripts/opt-in-current.sh), [moved.py](scripts/moved.py),
[changed_rows.py](scripts/changed_rows.py) and [totals.py](scripts/totals.py).
Summary: [artifacts/measurement.json](artifacts/measurement.json).

| Route | Base exit | Tip exit | Safe / Pending / Unknown / Unsafe (base = tip) | Moved rows | Rows with changed leaves |
|---|---|---|---|---|---|
| fluent-bit-system | 0 | 0 | 124 / 0 / 320 / 4 (8 units) | 0 | 0 |
| opt-in `current --monkey-linked` | 0 | 0 | 1,223 / 2 / 3,572 / 7 (180 units) | 0 | 0 |

**Prediction against measured: met.** No row moved in either route, no
leaf changed, and no unit status changed. Every other report difference
is an identity field:
* `build_identity` and assumption digests;
* contract-source and inventory digests;
* plugin package digests;
* reading-site ids, environment digests and byte offsets. The side tree's
  path (`side-base` against `side-tip`) is in the preprocessed environment.

The first opt-in attempt exited 1 on both revisions before reading any
unit. The reused `opt-in-current.sh` names `opt_in_providers.py` at its
pre-archive path, so no provider was selected. The run was repeated with
this directory's copy, fixed to the archive path, on the same binaries.
The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. No pinned figure is claimed.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56ef503c0
--out private/gate` ran on the semantic commit plus the uncommitted records,
and **exited 1** at its last step (logs in this worktree's `private/gate/`;
the probe's earlier gate is in `private/gate-probe/`). Steps:

* submodules: exit 0.
* fmt: exit 0.
* clippy (`--all-targets -D warnings`): exit 0.
* Rust suite: exit 0 over 728 units, 10,532 passed, 0 failed, 24 ignored
  (`private/gate/rust-suite/summary.json`).
* The two reevaluation probes: exit 0.
* Lean (`check_lean_audits.py`): exit 0, 548 audits.
* Python: **exit 1**, 834 tests, 1 failure:
  `test_report_hygiene...test_real_repository_passes_hygiene_and_index_checks`,
  a stale `docs/reports/INDEX.md`. The cause was this report's own retitle,
  so the failure is this card's, not the base's. `build_docs_index.py`
  regenerated the index (`--check` passes). The Python suite was then rerun
  with `QUIRIN_CARD_GATE_BASE=56ef503c0`, as the gate sets it: **exit 0, 834
  tests** (`private/gate/python-rerun.log`).

The Rust suite took 3.6 hours behind other worktrees' audits, and it was not
rerun for the records-only change. No base failure was seen.

Other checks:
* The provider gate was not selected (no provider path changed).
* The LLP64 fixture scan over the card's test paths: exit 0 (0 counted,
  2 found).
* `check_report_hygiene.py`: passes.
* `apply_amendments.py --check --profiles-base 56ef503c0`: valid.
* `gen_rule_docs.py --check` (294 rule files) and `gen_lean_roots.py`
  leave nothing to commit.

## 6. Hook points (files likely to conflict)

* `crates/qcore-c-gateway/src/typed_source.rs`: the `mod budget` declaration
  after `mod ordering`, and the seven `budget::max_paths()` checks in
  `branch_condition` and `execute` (each a one-line change).
* `crates/qcore-c-gateway/src/typed_source_control.rs`: the `use super::`
  line (drops `MAX_PATHS`) and the two checks in `switch`.
* `crates/qcore-c-gateway/src/ledger_transition.rs`: the new
  `import_ledger_functions_budgeted` after `import_ledger_functions`.
* `crates/qcore-c-gateway/tests/unit/ledger_transition.rs`: `resume_rows`,
  `resumes`, `ResumeRow` and `RESUME_VECTORS` made `pub(super)`;
  `resume_rows`' memory-half cut; the fixture comment's 64-path bullet.
* `crates/qcore-c-gateway/tests/unit/ledger_log_order.rs`: imports, one
  comment in r96's pin, and two new tests before `definition`.
* `docs/agents/rules/11l.md` (7) and `docs/agents/rules/92.md` (one
  sentence), with the generated `docs/agents/gateway.md`; `proof/QCore.lean`
  (generated import).

FB-LEDGER-LOOP-SITES (rule 92 list iteration) is the likeliest neighbour,
in `92.md`, `ledger_transition.rs` and the ledger tests.

## 7. Increment paragraph

**FB-MBL-PINNED-BODIES** (path-bound rerun; rule 11l(7) and rule 92 amended in place; Lean QCore.TypedSourcePathBudget; [report](../../reports/fb-mbl-pinned-bodies/README.md)). After FB-LEDGER-LOG-ARGUMENT-ORDER (r96), route T stopped on Fluent Bit 046accf6's pinned flb_input_chunk_set_limits only at its 64-path bound (525 paths). Route T's path budget is now a per-import value: 64 for every importer unless a budgeted entry point asks for more, up to 1,024, for its own import on its own thread. The enumeration stays exact: route T never truncates or merges a path and every statement continues every path, so a successful import holds every path, the same list under any larger budget, and past its budget the import is still Unknown (run_exact, run_complete, run_mono, run_exceeded, exceeded_never_safe). Rule 92's import_ledger_functions_budgeted reads set_limits whole and verbatim: 525 paths, 524 refuses, and the memory half of every path gives r88's resume_vectors row for row, with no snapshot or mem_buf_status write after it, under three mutation controls. protect already read whole (8 paths, protect_vectors row for row, r96). No production import site calls a budgeted entry, so no row moves: opt-in current --monkey-linked and fluent-bit-system, base 56ef503c0 against the tip, moved no row. input_chunk_append_raw, and with it r88's gate, write and finish rows, stays on the segmented reproductions under FB-MBL-APPEND-REGION-IMPORT.

## 8. Follow-ups

* FB-MBL-PINNED-BODIES: retired
  ([integration-amendments.json](integration-amendments.json)). Its
  remaining scope was `set_limits`' path bound (discharged here) and
  `input_chunk_append_raw`.
* FB-MBL-APPEND-REGION-IMPORT (registered by the probe's amendments, r98)
  keeps `input_chunk_append_raw`, including r88's gate, write and finish
  rows. If r98 has not landed when this card lands, its registration must
  be applied first, or the retirement leaves the append untracked.
* FB-LEDGER-ROUTE-WIRING is unchanged: no audit route runs rule 92, so a
  budgeted import has no production caller yet.

# Part II: the probe (2026-11-28, base `431700364`)

Card FB-MBL-PINNED-BODIES, 2026-11-28, the follow-up FB-LEDGER-MEM-BUF-LIMIT-BOUND
(r88) registered. User decision of 2026-11-28: launch it. Base `431700364`
(main, r90). This card stopped after its probe, as its brief directs, at the
log calls: their ledger effect could not be proved nil from a contract or
from the bodies (P3). No crate source, rule, Lean module, provider
contract or route changed. What landed is the probe: a verbatim fixture of
the three pinned bodies, tests that pin route T's refusals on them, and two
checked scripts.

## P1. The fixture is the pinned text

`crates/qcore-c-gateway/tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c`
holds `flb_input_chunk_set_limits`, `flb_input_chunk_protect` and
`input_chunk_append_raw` as the pinned production build preprocesses them
(its own compile command from `private/fb-046accf6`, so `FLB_HAVE_METRICS`,
`FLB_HAVE_CHUNK_TRACE` and `FLB_HAVE_STREAM_PROCESSOR` are on). Blank lines
and line markers are dropped, and the trace log's `__FILE__` is spelled
`src/flb_input_chunk.c`. [scripts/pinned_text.py](scripts/pinned_text.py)
re-derives that text from the prepared checkout and compares it byte for
byte ([artifacts/pinned-text.json](artifacts/pinned-text.json): identical;
source `0fdf7af3…`, fixture `75c9e2c2…`). The test prelude declares only what
the bodies name, with the pinned headers' types (`size_t`, `ssize_t`,
`off_t` as Clang's predefined types, so the unit reads the same on LLP64).

## P2. Probe: route T's refusals, pinned

Route T, at base, under rule 92's node admission (`LEDGER_ADMISSION`, the one
r88's fixtures use), with every callee the bodies name listed. Each function
is reported by its first refusal. The deeper refusals were found by editing
a private copy of the preprocessed unit one cause at a time (probe build
only; `private/probe/` in this worktree, not evidence beyond this table).

| Function | Refusal, in order | Pinned by |
|---|---|---|
| `flb_input_chunk_set_limits` | (1) the `flb_info` arguments: `flb_input_name(in)` beside unsequenced field reads, *unsequenced call/read operands require an explicit ordering model* (FB-LEDGER-LOG-ARGUMENT-ORDER). (2) With the name argument a literal: *callback path limit exceeded*. The whole body has 525 paths, 425 without the two log statements; the bound is 64 (rule 11l(7)) | `route_t_refuses_each_pinned_body_whole_by_name`, `behind_the_log_arguments_set_limits_meets_the_path_bound_and_protect_reads_whole` |
| `flb_input_chunk_protect` | (1) the `flb_warn` arguments, the same refusal. (2) None: with the name argument a literal it reads whole, 8 paths. Deduplicated, its rows are `protect_vectors` row for row. Two rows are split again by their log statement's `flb_log_check` arm. Without the log statements it has 6 paths | the same two tests |
| `input_chunk_append_raw` | Before any path: (1) `cmt_counter_add`'s `double` argument, an `IntegralToFloating` conversion (*unmodeled callback expression ImplicitCastExpr*), at all four counter calls; their `(char *[]) {..}` label arrays were removed with the calls and not probed separately. (2) The character literal `'\0'` passed to `memchr`: *typed-source node `literal character` is not classified by the rule 92 ledger consumer*. (3) `flb_plg_debug`'s expansion: `in->p->name` and the `flb_log_check_level`/`flb_log_suppress_check` pair, then its log arguments. (4) The filesystem branch's `min = (2048000 * 0.01)`: an `IntegralToFloating` conversion and a floating literal. (5) `real_size >= 0`: *`binary >=` is not classified*. While executing: (6) *uninitialized, escaped, or out-of-scope local read*, for each out-parameter read after its call: `dropped_chunks`/`dropped_bytes`, `set_down` (`input_chunk_get`'s), `filtered_data_buffer`/`filtered_data_size` (`flb_filter_do`'s), and `c_data`/`c_size` (`cio_chunk_get_content`'s). (7) The log arguments. (8) The path count: with (1)-(6) edited away, the body exceeds 2^20 paths (probe build with the bound raised to 2^20) | the first test, for (1) |

So the path bound and the log arguments are not the only refusals. `protect`
needs only the log arguments. `set_limits` needs the log arguments and the
path bound. `input_chunk_append_raw` needs both, four more expression forms, a
reading of an out-parameter after its call, and a path representation that
is not one list of whole paths: its explicit path set is beyond any bound
that could be shown exact by enumeration.

## P3. Why the card stopped: the log calls' ledger effect

The brief allows routing around the log statements only if each log call's
ledger effect is proved nil, from a contract or from the body, without
discharging FB-LEDGER-LOG-ARGUMENT-ORDER. Otherwise the card stops with
options.

* **Contract.** `fluent_bit/logging.qv` (`flb_log_print`, a borrowed
  variadic tail) and `fluent_bit/input_chunk_name.qv` (`flb_input_name`,
  `ins` borrowed, result borrowed from `ins`) are custody contracts. No
  clause states that a call leaves `mem_chunks_size`, `mem_buf_status` or
  an input stream's content unchanged. A borrowed formal is read by
  custody, not framed for its scalar fields.
* **Body.** [scripts/log_closure.py](scripts/log_closure.py) computes the
  call closure of `flb_log_check`, `flb_log_print`, `flb_input_name`,
  `flb_log_check_level` and `flb_log_suppress_check` from Clang's typed AST
  of the pinned build ([artifacts/log-closure.json](artifacts/log-closure.json),
  with the SHA-256 of the 15 sources read). It reaches 115 functions: 69 in
  cmetrics, 18 in cfl, 16 in `flb_log.c` and 12 elsewhere, plus 28 libc,
  POSIX and builtin leaves. None writes a ledger field (`mem_chunks_size`,
  `mem_buf_status`, `mem_buf_limit`, `storage_buf_status`,
  `rate_gate_status`), and none is a chunk, storage, task, engine, filter,
  stream-processor, output or input-instance function other than
  `flb_input_name`. **But 8 calls in the closure are indirect**, so the
  closure is not closed: `cmt_log_print`'s `cmt->log_cb`, `cfl_arena`'s
  `malloc_fn`/`free_fn` allocator hooks (3 sites), and XXH3's
  accumulate/scramble/hash-long function parameters (4 sites). Their targets
  are runtime values. The script exits 1 on them, and no nil effect is
  claimed.

`flb_log_print` reaches cmetrics through its `logs_total_counter`
increment, and cmetrics reaches the hooks. Resolving them is a points-to
census of three function-pointer families. That is a new kind of evidence
(P4, option B), so it is the user's call, not this card's.

## P4. Options for the user

**A. Recommended: sequence FB-LEDGER-LOG-ARGUMENT-ORDER first, then rerun
this card for the path bound.** With the log arguments ordered, route T
keeps each log call as an ordinary opaque call, visible on its path like
`flb_input_rate_gate_maybe_resume`. Its ledger effect then rests on r88's
existing premises, as every other call's does (P-MBL-NO-REENTRY already
names the log calls). Nothing is elided, so no nil effect has to be proved.
`flb_input_name`'s whole body is two member reads with no call (closure
entry `flb_input_name`: no callees), so a read-only reading of it can be
checked from the body. That is what that follow-up's discharge asks for.
This card then raises the path bound only for its consumer, showing it stays
exact: `set_limits` 525 paths. `protect` reads whole already (8 paths,
`protect_vectors` row for row). No new trusted premise.

**B. Prove the nil effect from the bodies.** Extend `log_closure.py` with a
function-pointer target census:
* `cmt->log_cb` has no assignment anywhere in the tree;
* `cfl_arena`'s hooks come from `cfl_arena_create`'s options or the
  defaults `arena_default_malloc`/`arena_default_free`;
* XXH3's parameters are bound at their call sites to named static functions.

Then route T elides a log statement under this consumer's admission only.
The new premise is the syntactic one r88's census already uses: a function
pointer is written only where the source spells it. This census is bespoke,
and it must be redone whenever cmetrics or cfl moves.

**C. Declare it in a contract.** Add a frame clause (new contract
vocabulary) stating that `flb_log_print`, `flb_log_check` and
`flb_input_name` leave the input-instance ledger fields and stream content
unchanged. Section 3's closure would be its body-reading evidence. This
adds a trusted declaration, a contract-spec change and a provider lock
diff.

**D. Keep the reproductions** and only pin the refusals (this probe). This
is not recommended: the follow-up stays open with nothing advanced.

Whichever is chosen, `input_chunk_append_raw` needs more than this card's
two lifts. It needs:
* the expression forms P2 names (`IntegralToFloating`, floating and
  character literals, `>=`) and the compound-literal label arrays behind
  them (not probed);
* an out-parameter read after its call (as a memory read of the local's
  storage, under an admitting consumer);
* the metrics statements;
* a factored path representation (a region import), because its explicit
  path set exceeds 2^20.

I suggest a separate card for that (FB-MBL-APPEND-REGION-IMPORT, below).

## P5. Evidence for the probe commit

* No crate source changed (a `#[cfg(test)]` module, a fixture, scripts and
  this report), so the opt-in current `--monkey-linked` measurement was not
  run: base and tip build the same release binary from the same sources.
  The fluent-bit-system route was not run for the same reason. Pinned routes
  (`quirin-audit measure --declared`) cannot run on this host, and no
  pinned figure is claimed.
* Tests: the existing six `mem_buf_limit` tests run unchanged on r88's
  segments. The two new `mem_buf_limit::pinned` tests pass. Gate: P6.

## P6. Gate

`python3 scripts/gate_scope.py --base 431700364 --out private/gate`, run
through `private/toolchain/env.sh` on the probe commit `777274184`: **exit 0,
9 steps passed** (logs in this worktree's `private/gate/`). The steps were
submodules 0 and fmt 0, then five Clippy runs, each 0
(`qcore-c-gateway --lib --profile test` among them). The Rust suite over
12 selected targets gave 1,614 passed, 0 failed and 2 ignored, and the
Python suite ran 834 tests with exit 0. Lean was not selected, because no
proof changed, and the provider gate was not run, because no provider path
changed. The LLP64 fixture scan over the card's test paths exits 0
(0 counted). `check_report_hygiene.py` passes, and
`apply_amendments.py --check --profiles-base 431700364` reports the file
valid. No base failure was seen. A later commit changes only this
section.

## P7. Probe increment paragraph (r98)

**FB-MBL-PINNED-BODIES** (probe; stopped for a user decision at the log calls; no rule, no Lean change; [report](../../reports/fb-mbl-pinned-bodies/README.md)). Route T over Fluent Bit 046accf6's pinned flb_input_chunk_set_limits, flb_input_chunk_protect and input_chunk_append_raw, read whole and verbatim (a fixture checked byte for byte against the pinned build's preprocessed unit by pinned_text.py), refuses each first on the log calls' unsequenced flb_input_name argument (set_limits, protect) or on cmt_counter_add's double argument (input_chunk_append_raw), pinned by two qcore-c-gateway unit tests. Behind the log arguments, protect reads whole (8 paths, protect_vectors row for row) and set_limits has 525 paths against route T's 64. input_chunk_append_raw also needs four more expression forms, out-parameter reads after their calls and a factored path representation (its explicit path set exceeds 2^20). The log calls' ledger effect is not proved nil. The custody contracts state no field frame, and the checked call closure of the log functions (log_closure.py: 115 functions, no ledger-field write, no chunk/storage/input function) has 8 indirect calls (cmetrics' log_cb, cfl_arena's allocator hooks, XXH3's function parameters). So the card stopped with options, recommending that FB-LEDGER-LOG-ARGUMENT-ORDER land first. No crate source changed, so no measurement was run. Follow-up: FB-MBL-APPEND-REGION-IMPORT.

## P8. Follow-ups

* FB-MBL-PINNED-BODIES: amended with this probe (not retired).
* Registered: FB-MBL-APPEND-REGION-IMPORT, for `input_chunk_append_raw`'s
  remaining refusals and its path representation.
