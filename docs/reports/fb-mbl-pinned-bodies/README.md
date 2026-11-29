# FB-MBL-PINNED-BODIES: route T over the pinned mem_buf_limit bodies (probe; stopped for a decision)

Card FB-MBL-PINNED-BODIES, 2026-11-28, the follow-up FB-LEDGER-MEM-BUF-LIMIT-BOUND
(r88) registered. User decision of 2026-11-28: launch it. Base `431700364`
(main, r90). This card stopped after its probe, as its brief directs, at the
log calls: their ledger effect could not be proved nil from a contract or
from the bodies (section 3). No crate source, rule, Lean module, provider
contract or route changed. What landed is the probe: a verbatim fixture of
the three pinned bodies, tests that pin route T's refusals on them, and two
checked scripts.

## 1. The fixture is the pinned text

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

## 2. Probe: route T's refusals, pinned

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

## 3. Why the card stopped: the log calls' ledger effect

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
(section 4, option B), so it is the user's call, not this card's.

## 4. Options for the user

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
* the expression forms section 2 names (`IntegralToFloating`, floating and
  character literals, `>=`) and the compound-literal label arrays behind
  them (not probed);
* an out-parameter read after its call (as a memory read of the local's
  storage, under an admitting consumer);
* the metrics statements;
* a factored path representation (a region import), because its explicit
  path set exceeds 2^20.

I suggest a separate card for that (FB-MBL-APPEND-REGION-IMPORT, below).

## 5. Evidence for the probe commit

* No crate source changed (a `#[cfg(test)]` module, a fixture, scripts and
  this report), so the opt-in current `--monkey-linked` measurement was not
  run: base and tip build the same release binary from the same sources.
  The fluent-bit-system route was not run for the same reason. Pinned routes
  (`quirin-audit measure --declared`) cannot run on this host, and no
  pinned figure is claimed.
* Tests: the existing six `mem_buf_limit` tests run unchanged on r88's
  segments. The two new `mem_buf_limit::pinned` tests pass. Gate: section 6.

## 6. Gate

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

## 7. Increment paragraph

**FB-MBL-PINNED-BODIES** (probe; stopped for a user decision at the log calls; no rule, no Lean change; [report](../../reports/fb-mbl-pinned-bodies/README.md)). Route T over Fluent Bit 046accf6's pinned flb_input_chunk_set_limits, flb_input_chunk_protect and input_chunk_append_raw, read whole and verbatim (a fixture checked byte for byte against the pinned build's preprocessed unit by pinned_text.py), refuses each first on the log calls' unsequenced flb_input_name argument (set_limits, protect) or on cmt_counter_add's double argument (input_chunk_append_raw), pinned by two qcore-c-gateway unit tests. Behind the log arguments, protect reads whole (8 paths, protect_vectors row for row) and set_limits has 525 paths against route T's 64. input_chunk_append_raw also needs four more expression forms, out-parameter reads after their calls and a factored path representation (its explicit path set exceeds 2^20). The log calls' ledger effect is not proved nil. The custody contracts state no field frame, and the checked call closure of the log functions (log_closure.py: 115 functions, no ledger-field write, no chunk/storage/input function) has 8 indirect calls (cmetrics' log_cb, cfl_arena's allocator hooks, XXH3's function parameters). So the card stopped with options, recommending that FB-LEDGER-LOG-ARGUMENT-ORDER land first. No crate source changed, so no measurement was run. Follow-up: FB-MBL-APPEND-REGION-IMPORT.

## 8. Follow-ups

* FB-MBL-PINNED-BODIES: amended with this probe (not retired).
* Registered: FB-MBL-APPEND-REGION-IMPORT, for `input_chunk_append_raw`'s
  remaining refusals and its path representation.
