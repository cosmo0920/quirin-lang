# MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL

Card for matrix follow-up MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (registered
by LOG-PRINT-BODY-CONTRACTS). USER DECISION 2026-11-30: launch this card. Base
`49f268f62` (r104) with W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH (`9e180db10`,
landing as r105) merged (`96c31c041`). Fluent Bit 046accf6
(`private/fb-046accf6`). Rule 12n is amended in place; no new rule id, no
provider change, one new Lean module.

## 1. Probe

**The setter and its calls.** `cio_set_log_callback(struct cio_ctx *ctx, void
(*log_cb))` (`lib/chunkio/src/chunkio.c:316-319`) stores its `void *` formal
into `ctx->options.log_cb`. It is called twice in the tree:

* `cio_create`'s `cio_set_log_callback(ctx, options->log_cb)` (`chunkio.c:148`),
  a read of the same function-pointer member `cio_options.log_cb`;
* `lib/chunkio/tests/context.c:111`, a directly named `log_cb` (not in the
  production compile database).

No unit takes the setter's address. The member's other stores are
`options->log_cb = NULL` (`chunkio.c:78`) and `opts.log_cb = log_cb` in
`src/flb_storage.c:709`, `src/flb_fstore.c:492`, `lib/chunkio/tools/cio.c:598`
and `tests/internal/input_chunk.c` (:573, :691, :1030, :1185). All four units
are in the production compile database.

**The candidates.** Every candidate is a static function named `log_cb`. The
tree holds 12 definitions of that name (`src/` 2, `lib/chunkio/tools` 1,
`lib/chunkio/tests` 8, `tests/internal` 1); the system route's pre-pass reads
six units that define one.

| Definition | Body |
|---|---|
| `src/flb_storage.c:508` | `flb_error`/`flb_warn`/`flb_info`/`flb_debug` of `str` by level; `return 0` |
| `src/flb_fstore.c:27` | the same, `[fstore]` prefix; no `return` (the caller ignores the result) |
| `tests/internal/input_chunk.c:486` | the same as `flb_fstore.c`'s |
| `lib/chunkio/tools/cio.c:185` | reads `*file` and `ctx->options.log_level`, `printf`s; `return 0` |

The `flb_*` macros expand to `flb_log_check` and `flb_log_print`.
`flb_log_print` (`src/flb_log.c:1242-1300`) calls `cmt_counter_inc`, whose
failure arm (`lib/cmetrics/src/cmt_counter.c:110`) logs through
`cmt_log_error` into the configurable member `cmt.log_cb`
(`cmt_log.c:56`). So three of the four reach another configurable callback,
and the brief leaves them undeclared. (The shipped `flb_log_print`
declaration is borrowed-only and does not state that reach; see the
follow-ups.) A contract is keyed by the function's name, and `quirin-audit pin`
records every site of that name, so `tools/cio.c`'s `printf`-only `log_cb`
cannot be declared without declaring the other eleven. No candidate is
declared, and `providers/` is unchanged.

**Base verdicts.** At base `49f268f62` (before r105) the system route reads
126 / 0 / 318 / 4 and opt-in current 1,223 / 2 / 3,572 / 7. The `cio_log_print` reach
is refused wherever it is stated: at r105's merged base every refusal reads
`callback-member-open (a formal that is not a function pointer)` where the
actual is a plain name (`flb_input_chunk_create` :19623/:19668,
`sb_segregate_chunks` :18078/:18117/:18118, `cb_queue_chunks` :18257,
`cio_file_content_copy`, `cio_file_up`, `cio_file_up_force`), and `indirect
memory access` or `unmodeled call … in branch condition` at member-path and
branch-condition actuals (W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS).

## 2. The rule: a `void *` setter formal (12n, amended)

`crates/qcore-c-gateway/src/member_erased_formal.rs` (new) with small hooks
in `callback_member_closure.rs` and `member_run_facts.rs`:

* A store of a formal whose type is a pointer to (qualified) `void` is
  `Flow::ErasedFormal`. Its values are every actual recorded at that
  position of every call (`erased_calls`, beside the function-pointer
  `calls`, both read).
* A direct call records each actual whose converted type is a `void`
  pointer, and every actual of an unprototyped callee.
* An actual joins only as a function designator (also through a cast to
  another pointer type, `(void *) fn`), a null pointer constant, or a read of
  a function-pointer member (that member's own set). Anything else opens:
  a formal, a variable, a data member, a call, a dereference, another cast.
* An address-taken setter opens it, and so does a formal its body writes
  (`=`, compound assignment, `++`, `--`) or takes the address of
  (`written_formals`).
* The pre-pass reads every unit naming the setter (its name is a closure
  token), and the run fold checks the run's set as before
  (P-CG22-MEMBER-CLOSED-WORLD).

**One reading beyond the brief's text.** The brief admits "a directly named
function", including a cast of one. This card also admits a read of a
function-pointer member, which contributes that member's own closed set. That
is rule 12n's existing reading of a member read in a store or at a
function-pointer formal, and it is the only way chunkio's own call
(`options->log_cb`) can close; a member whose set is open still opens the
store. A data member, which records no stores, opens.

**A candidate name of several static functions opens the member** (found by
the measurement). The first tip (`7a5a688bd`) closed `cio_options.log_cb` to
`{log_cb}` on the system route. In `flb_storage.c` the unit's own `log_cb` has
an in-unit summary, and it decided `flb_storage_chunk_restore_state` Safe
(both variants; merged base: Unknown). But the run's `log_cb` also names
`flb_fstore.c`'s, `tools/cio.c`'s and the test units' functions, which that
summary does not describe. Candidates are names, so this was a name collision
read as one function. `member_erased_formal::ambiguous_designator` now opens
the closure for a designator whose name another unit of the view gives a
static function. A single-unit view still closes over its own static. That
first tip was never handed back.

**Lean.** `proof/QCore/MemberVoidSetterFormal.lean`, audited by
`proof/AuditMemberVoidSetterFormal.lean` (12 theorems, axioms within
`propext`/`Classical.choice`/`Quot.sound`):

* `a_formal_actual_opens`, `an_other_actual_opens`,
  `an_open_member_read_opens`, `an_address_taken_setter_opens`,
  `a_written_formal_opens`;
* `closed_only_over_resolved_actuals`, `every_designator_is_a_candidate`,
  `every_member_candidate_is_a_candidate` (the closure over-approximates);
* `another_units_static_opens`, `closed_only_when_unique`;
* `vectors_hold` and `static_vectors_hold`, the Rust `ERASED_VECTORS` and
  `STATIC_VECTORS` (`member_erased_formal::tests`).

**Tests.** In existing targets:

* unit tests in `member_erased_formal` (spellings, both vector tables);
* `tests/log_print_member_contracts.rs`: Fluent Bit's shape closes over named
  functions (cast, null, member self-read) and an identity candidate decides
  while an uncontracted one is refused; six other actuals and a written
  formal keep it open; an unprototyped setter records every actual; two units'
  static `log_cb` open the member;
* re-pinned deliberately: that file's `void *` formal control now asserts an
  `ErasedFormal` store (its `any` actual still opens it), and
  `tests/cg22_op_callbacks.rs::an_open_member_set_refuses` hands `set_any` a
  data-pointer actual. With no call, a `void *` formal now contributes
  nothing, as a function-pointer formal always did.

## 3. Measurement

Each side from its own `git archive` tree and release binary
([scripts/run.sh](scripts/run.sh), copied from r105's with paths changed;
rows by [scripts/changed.py](scripts/changed.py)). Base `49f268f62`, merged
`96c31c041`, tip `279053371` (later commits change one test and this
report). `quirin-audit measure --declared` cannot run on this host (no pinned
inputs); it was not run and nothing is fabricated. Totals and digests are in
[measurement.json](measurement.json), changed rows in [rows/](rows/).

**System route.** Base 126 / 0 / 318 / 4 → tip 120 / 0 / 324 / 4. The six
`Safe -> Unknown` moves are r105's, exactly as the prediction block states:
`flb_input_chunk_down`, `flb_input_chunk_set_up_down` and
`flb_storage_chunk_restore_state`, two variants each. Merged → tip moves no
status. Four Unknown rows change their leaf from `(a formal that is not a
function pointer)` to `(`log_cb` names a static function of 6 unit(s), …)`.
These are `flb_input_chunk_create` ×2, `sb_segregate_chunks` and
`cb_queue_chunks`.

**Opt-in current.** Base 1,223 / 2 / 3,572 / 7 → tip 1,217 / 2 / 3,578 / 7.
The six `Safe -> Unknown` moves are r105's, as predicted: `cio_file_up` and
`cio_file_up_force` (each through `_cio_file_up`), plus `flb_input_chunk_down`
and `flb_input_chunk_set_up_down`, two variants each. Every other changed row
is Unknown and changes leaves only. Of those, the ChunkIO home rows that call
`cio_log_print` (`check_root_path`, `cio_set_realloc_size_hint`,
`cio_chunk_open`, `cio_chunk_delete`, `cio_file_open`, `cio_file_delete`,
`cio_scan_stream_files`, `check_stream_path`, `cio_stream_create`,
`cio_stream_delete`) trade the formal reason for the static-name reason; the
remaining leaf changes are r105's. Merged `96c31c041` (1,217 / 2 / 3,578 / 7) to the tip moves no
status. Fifteen Unknown rows change only the reason on their
`cio_options.log_cb` refusals: the ten ChunkIO home rows above,
`cio_file_content_copy`, `cio_file_up`, `cio_file_up_force` and
`flb_input_chunk_create` x2.

No row moves `Unknown -> Safe` on either route, so none needs justifying.
r105's rows do not come back. The set no longer opens on the formal, but it
does not decide: the candidates share a name across units, and none is
declared.

## 4. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 49f268f62
--out private/gate2` ran at `279053371`. Overall exit 1, from one Rust test:

| Step | Result |
|---|---|
| submodules, fmt, Clippy, both probes | 0 |
| Rust suite | 101: 731 units, 10,599 passed, **1 failed**, 24 ignored |
| Lean (`check_lean_audits.py`) | 0: 555 audits |
| Python suite | 0: 834 tests |
| provider package build, verify-all, verify libevent | 0 |
| provider tests | 0: 188 passed, 1 ignored |
| provider fmt, provider Clippy | 0 |

The failure was this card's own:
`tests/cg22_op_callbacks.rs::an_open_member_set_refuses` stored a `void *`
formal that nothing calls. That formal now contributes nothing, as an
uncalled function-pointer formal always has. Commit `1e6b7588a` re-pins the
control on a data-pointer actual, and that binary reruns green (11 passed,
`private/logs/cg22.log`). The whole gate was not rerun after that test-only
commit: on this host one gate takes about 12 hours in the slot queue. Logs are
in `private/gate2/` and `private/logs/`.

Also run:

* the gateway library and the four touched or neighbouring test targets
  (1,610 unit tests; `log_print_member_contracts` 9, `neighbours` 17,
  `reader_gaps` 7, `app_rk_callbacks` 8; `private/logs/itest2.log`);
* the LLP64 scan (`0 counted, 1 found`, exit 0);
* `check_report_hygiene.py`;
* `apply_amendments.py --check --profiles-base 49f268f62`;
* `gen_rule_docs.py` and `gen_lean_roots.py`, with their output committed.

## Increment paragraph

The paragraph is in [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`). The integrator prepends it.

## Follow-ups

* Amends MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL: the formal half is
  discharged. What remains is the candidates: a static candidate name shared
  by several units opens the member, and Fluent Bit's `log_cb` reaches
  `cmt.log_cb` through `flb_log_print`.
* `flb_log_print`'s shipped borrowed-only declaration
  (`quirin-provider-fluent-bit` `fluent_bit/logging.qv`) does not state its
  `cmt_counter_inc` → `cmt_log_error` → `cmt.log_cb` reach, which
  W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT refuses for its callers (recorded
  on that entry).
* Rule 12n's function-pointer formals do not check that the formal is unwritten
  before its store; the erased formals do. This is recorded on the amended
  entry rather than changed here.
* The comment in `chunkio/logging.qv` still says the set is open because of
  the `void *` formal. Editing it would change the pinned text, so it was left
  as it is.
