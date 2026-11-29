# FB-MBL-APPEND-REGION-IMPORT: route T's region reading of the pinned append

Card FB-MBL-APPEND-REGION-IMPORT, 2026-11-29/30, the matrix follow-up the
FB-MBL-PINNED-BODIES probe registered (r98). User decision of 2026-11-29:
launch it. Base `0da0e95c9` (integrate/r101), plus a merge of `dcc3dbd8d`,
the FB-MBL path-bound rerun queued as r102 (`992aa63b9`; the only conflict
was `docs/reports/README.md`'s directory count, resolved to the base's
299).

Commits:
* `787a43f3a`: the probe (tests only);
* `85c177ca8`: [PREDICTION.md](PREDICTION.md);
* `1623fbdb5`: the semantic change, and the measured tip;
* records after it.

**Outcome.** Route T reads the pinned `input_chunk_append_raw` whole and
exactly, except for one refusal that stays: the reads of `c_data` and
`c_size` after `cio_chunk_get_content`. That callee writes them only on its
success returns, and the append ignores its result, so the storage may be
indeterminate. Lifting that refusal is a semantic decision the card hands
back (§6). With those two locals initialised (one edit, standing for that
decision), the whole append reads 1,590,868,483 paths, and r88's gate, write
and finish rows hold on it.

## 1. Probe (at base, pinned before any change)

`probe_route_t_refuses_the_whole_append_at_base_in_order`
(`crates/qcore-c-gateway/tests/unit/ledger_append_region.rs`) imports the
verbatim append through r102's budgeted rule 92 import at 1,024 paths. It
then removes one cause at a time and pins the next refusal:

| Order | Cause | Route T's refusal at base |
|---|---|---|
| 1 | `cmt_counter_add`'s `double` argument (all four calls) | `unmodeled callback expression ImplicitCastExpr` |
| 2 | `memchr(tag, '\0', tag_len)` | ``typed-source node `literal character` is not classified by the rule 92 ledger consumer`` |
| 3 | `min = (2048000 * 0.01)` | `unmodeled callback expression ImplicitCastExpr` |
| 4 | `real_size >= 0` | ``typed-source node `binary >=` is not classified by the rule 92 ledger consumer`` |
| 5 | out-parameter reads (`dropped_*` first executed) | `uninitialized, escaped, or out-of-scope local read` |
| 6 | the path count, with no address escaping | `callback path limit exceeded` (past 1,024) |

Against the brief's list:
* `flb_plg_debug`'s expansion and the log arguments (brief items 3 and 7) no
  longer refuse. r96's ordering reading lifted them, and the probe keeps
  them verbatim at every step. The matrix entry's text is stale on these
  two.
* One refusal was masked at base: the `(char *[]) {..}` label arrays
  (`CompoundLiteralExpr`). They sit behind (1) and surfaced once the casts
  were lifted.

## 2. The lifts (rule 92, region import only)

Each applies only in a region import (`import_ledger_regions`), through
thread-scoped hooks that are inert for every other import.

* **Node admission.** `LEDGER_REGION_ADMISSION` is `LEDGER_ADMISSION` plus
  three entries:
  * `binary >=`, obligation-bearing. The ledger checker reads a ledger guard
    only as `>`, so a `>=` guard on a ledger leaves its write unadmitted.
  * `literal floating` and `literal character`, custody-neutral: no fault,
    no store, and a ledger write of either is an unadmitted form.
* **Floating conversions** (`CAST_TABLE`).
  * `IntegralToFloating` from a promoted integer type is read as a
    value-neutral cast. It has no fault, because every 64-bit value is in
    `double`'s range.
  * `FloatingToIntegral` is read as an obligation-bearing cast. Its
    out-of-range fault is kept, never discharged, and no reader uses `min`.
* **Array compound literals.** A block-scope `(T[]){..}` of a complete array
  type, with exactly as many elements and no implicit fill, is read as an
  ordered aggregate. Layout and lifetime stay the consumer's obligations.
  These are the metric label arrays.
* **Out-parameter reads.** A read of an address-taken local whose value a
  call invalidated becomes a memory `Read` of its storage, a fresh symbol
  each time. This happens only where the local is defined on the path:
  * the body wrote it first (an initializer or an assignment: `dropped_*`,
    `set_down`, `filtered_data_buffer`); or
  * it was passed to a callee whose one definition writes that
    out-parameter (`*p = e`) before any statement that can call or return
    (`written_out_parameters`).

  `flb_filter_do`'s pinned body
  (`tests/fixtures/fb_046accf6/filter_do_body.c`, re-derived byte for byte
  by [scripts/pinned_text.py](scripts/pinned_text.py), SHA-256 `79d6d39b…`)
  writes `*out_data` and `*out_bytes` first, which defines
  `filtered_data_size`. Without that body, the read refuses. A mutant that
  moves the writes after `flb_malloc` proves nothing.
* **Kept refused.** `c_data` and `c_size`. `cio_chunk_get_content`
  (`lib/chunkio/src/cio_chunk.c:244-272`) writes `*buf` and `*size` on the
  memory path and on the filesystem success path, but not when
  `cio_file_read_prepare` fails or the store type is neither. The append
  ignores the result. No contract states the write
  (`grep -r cio_chunk_get_content providers/`: none). The verbatim append
  therefore refuses with `uninitialized, escaped, or out-of-scope local
  read`, pinned by
  `the_verbatim_append_stops_only_at_its_indeterminate_out_parameters`.

## 3. Paths: the region reading (rule 11l(7))

`crates/qcore-c-gateway/src/typed_source_region.rs` (a child of
`typed_source.rs`; entry `import_source_functions_regions`).

* **Representation.** Paths are factored at the function's top-level
  statements.
  * At each cut, the continuing paths are grouped by a canonical key: every
    local's slot and type; its value, when a later statement names it, with
    each symbol replaced by its first-occurrence number and its producer's
    content; the address-taken set, the next slot, the pending jump, and
    which address-taken locals are defined.
  * The key's first path runs the next statement once, with route T's own
    `execute`.
  * A whole path is a chain of segment paths. It is expanded by renaming:
    new symbols shift by the prefix difference, and prefix symbols map
    through the canonical numbering.
* **Why it is exact.** The executor never reads a symbol's index or a
  prefix operation. It reads locals' values, appends, and numbers by length.
  So two paths with one key continue identically up to that renaming. A node
  shares a computation, never a path: nothing is merged, deduplicated or
  truncated.
* **Budgets.**
  * The 512-operation budget is checked over the longest chain.
  * Each cut holds at most the import's path budget of nodes (r102's
    `PathBudget`, at most 1,024).
  * Past either budget, the import is Unknown.
* **Lean.** `proof/QCore/TypedSourceRegion.lean`, audit
  `proof/AuditTypedSourceRegion.lean`.
  * `expand_exact`: expanding every chain is the explicit `runAll`, in its
    order.
  * `region_exact`: under `Param`, the executor's parametricity, route T's
    concrete explicit run projects to the expansion, with equal operations.
  * `count_exact`: the chain count computed over the graph is the path
    count.
  * `region_ok_exact`, `region_exceeded`, `region_mono` and
    `exceeded_never_safe`: the budget behaviour above.
  * The append's figures and the lifts (`cast_vectors`,
    `integer_fits_double`, `defined_stays`, `admitted_defined`,
    `undefined_may_stay`, `writer_defines`).

  The audit prints at most `propext`, `Classical.choice` and `Quot.sound`:
  no `sorry`, no project axiom. `the_region_figures_are_the_lean_ones` binds
  the figures and `CAST_TABLE` to it. `QCore.MemBufLimitBound` is untouched.
* **Parametricity, checked.** `region_expansion_is_the_explicit_enumeration`
  compares the expansion with route T's explicit list under the same
  reading, byte for byte and in order, for:
  * `set_limits` (525 paths);
  * `protect` (8);
  * the append's entry prefix, cut before `input_chunk_get` (463 paths, with
    the metric calls, `'\0'` and the out-parameter reads).
* **The whole append** (with `c_data`/`c_size` initialised):
  * 60 segments and 1,590,868,483 paths;
  * at most 256 nodes at a cut;
  * 223 operations on the longest path.

  `the_node_budget_is_exact` shows a budget of 255 refuses (`region node
  limit exceeded`) and 256 succeeds.

The refactor in `typed_source.rs` splits `derive` into `prepare`, `execute`
and `finish`, and the shared importer into `import_each`. Every other
import runs the same code in the same order.

## 4. r88's vectors on the whole function

Readers over the region graph read *spans*. Each span is every chain
between two cuts, after its entry node's representative prefix. Each
reader's events are the span's own operations, with symbols resolved over
the whole path. The key includes each named symbol's producer content, so
the resolution is the same for every path in a node. The readers are r88's,
unchanged in what they classify:

* **Gate** (`whole_entry_rows`, from the entry to `input_chunk_get`): the
  admitted rows of `gate_vectors`, each with the three `memrb` arms. Every
  chain that ends there returns -1.
* **Write** (`whole_write_rows`, from `input_chunk_get` through the failed
  write's return): the exits are unwritten, failed and rolled back once, and
  one write of `buf_size` (`param6`) or of the filter's output (the memory
  read of `filtered_data_size`, slot 23). Span chains: 69,216, 55,296, 6,912
  and 6,912.
* **Finish** (`whole_finish_rows`, from the content-size read to the end):
  emptied (destroy, then `set_limits`), unroutable (destroy), and stored
  (`set_limits`, then `protect` as the last call). Span chains: 256, 1,536
  and 138,240. Besides r88's premise calls, the reader admits only the calls
  r88's segmented fixture dropped as stated deviations: reads, the chunk
  lock, the filesystem-only branch's tests, the log calls under
  P-MBL-NO-REENTRY, and the trace.
* **Mutation controls on the whole body**
  (`a_mutated_whole_append_reads_other_rows`): no paused gate, a second
  write, `protect` before the snapshot refresh, and a skipped `protect`.
  Each makes its reader refuse.

r88's segmented fixtures (`mem_buf_limit::MBL`) and their tests stay, now as
mutation controls. Their comment says so.

## 5. Prediction against measured

[PREDICTION.md](PREDICTION.md) (`85c177ca8`) predicted no move on any
route: no production code calls rule 92, so none calls the region entry,
and the hooks are inert outside it.

**Measured.** Base `0da0e95c9` and the tip `1623fbdb5` were each built from
their own `git archive` tree (release `quirin-audit`, SHA-256 `2b0ab7a7…`
and `492295db…`) over `private/fb-046accf6`, with
[scripts/run.sh](scripts/run.sh) (FB-RETRY-OR6-ELEMENT-IDENTITY's
`system.sh` and this directory's [opt-in-current.sh](scripts/opt-in-current.sh)),
[moved.py](scripts/moved.py), [changed_rows.py](scripts/changed_rows.py) and
[totals.py](scripts/totals.py). Summary:
[artifacts/measurement.json](artifacts/measurement.json).

| Route | Base exit | Tip exit | Safe / Pending / Unknown / Unsafe (base = tip) | Moved rows | Rows with changed leaves |
|---|---|---|---|---|---|
| fluent-bit-system | 0 | 0 | 126 / 0 / 318 / 4 | 0 | 0 |
| opt-in `current --monkey-linked` | 0 | 0 | 1,223 / 2 / 3,572 / 7 | 0 | 0 |

**Prediction against measured: met.** No row moved, so no Unknown→Safe move
needs a justification. The report files differ only in identity fields
(build identity, digests, side-tree paths). The pinned routes
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs or baselines); no pinned figure is claimed.

## 6. The decision handed back: `c_data`/`c_size`

Fail-closed keeps this refusal, and the brief allows a memory read only
where a contract or the body states the write. So the verbatim append stays
Unknown, and the discharge needs a user decision. The options:

* **A (recommended): read indeterminate scalar out-parameters as
  indeterminate.** The local's address is taken, so C11 6.3.2.1p2's
  undefined read does not apply. Under the LP64 premise route T's readers
  already hold (rule 11y), `size_t` and `char *` have no trap
  representations, so the read yields an unspecified value, possibly
  different on each read (DR 451). Route T would read it as a fresh symbol
  per read, with a distinct marker (say, a `Read` of the local's storage
  tagged *indeterminate*) that any consumer deciding the value must refuse.
  r88's readers never use `c_data` or `c_size`, so the append would read
  whole and verbatim. Cost: a new trusted premise, scoped to LP64 scalars and
  pointers.
* **B: a premise on the callee's outcome.** Assume `cio_chunk_get_content`
  succeeds (memory chunks always do; filesystem chunks when
  `cio_file_read_prepare` succeeds). This is narrower in code but is an
  unproved premise about runtime state.
* **C: keep the refusal.** The append stays Unknown under rule 92. r88's
  rows stay proved only for the edited body here and for the segmented
  reproductions.

Under any option, the reading stays provisional: no row is presented as an
upstream defect, and nothing is filed upstream.

## 7. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 0da0e95c9
--out private/gate` ran on the semantic commit `1623fbdb5` and **exited 1**
at its last step (logs in this worktree's `private/gate/`). Steps:

* submodules: exit 0.
* fmt: exit 0.
* clippy (`--all-targets -D warnings`): exit 0.
* Rust suite: exit 0 over 731 units, 10,589 passed, 0 failed, 24 ignored
  (`private/gate/rust-suite/summary.json`; 4.7 hours, most of it queued
  behind other worktrees' audits).
* The two reevaluation probes: exit 0.
* Lean (`check_lean_audits.py`): exit 0, 554 audits.
* Python: **exit 1**, 834 tests, 1 failure, a **base failure**:
  `test_build_matrix_sections...test_each_derived_dimension_matches_the_section_it_counts`
  (`dimensions.named_followups is 1166 against a named_followups of 1168`).
  The base's committed matrix (`0da0e95c9`) already holds 1,166 against
  1,168 entries; this card does not touch the matrix (its ledger edit is in
  the amendments), so it is named here and not fixed.

Other checks:
* The provider gate was not selected (no provider path changed).
* The LLP64 fixture scan over the card's test paths: exit 0 (0 counted,
  2 found).
* `check_report_hygiene.py` and `build_docs_index.py --check`: pass.
* `apply_amendments.py --check --profiles-base 0da0e95c9`: valid.
* `gen_rule_docs.py --check` (296 rule files) and `gen_lean_roots.py
  --check` (610 modules): nothing to commit.

## 8. Hook points (files likely to conflict)

* `crates/qcore-c-gateway/src/typed_source.rs`:
  * the `mod region` declaration after `mod budget`;
  * the two hooks at the top of `extended_expression` (`floating_cast`,
    `array_literal`);
  * the out-parameter hook in `Path::read`;
  * the split of `import_with_getters` into `import_each` (with
    `FunctionRead` and `FunctionResult`) and of `derive` into `Prepared`,
    `prepare` and `finish`. That split is the largest shared edit, and a
    neighbour that edits `derive` or `import_with_getters` will conflict
    here.
* `crates/qcore-c-gateway/src/typed_source_budget.rs`: `with_budget`
  becomes `pub(super)`.
* `crates/qcore-c-gateway/src/ledger_transition.rs`:
  `LEDGER_REGION_ADMISSION` and `import_ledger_regions`, before
  `check_ledger_transitions`.
* `crates/qcore-c-gateway/tests/unit/ledger_transition.rs`: the
  `append_region` module line, nine `mem_buf_limit` helpers made
  `pub(super)`, and one fixture comment.
* `crates/qcore-c-gateway/tests/unit/ledger_log_order.rs`: five items made
  `pub(super)`.
* `docs/agents/rules/11l.md` (7) and `92.md` (a paragraph and the summary
  lines), with the generated `docs/agents/gateway.md` and
  `docs/agents/README.md`; `proof/QCore.lean` (generated import).

FB-LEDGER-LOOP-SITES (r103: rule 92 list iteration) is the likeliest
neighbour, in `92.md`, `ledger_transition.rs` and the ledger tests. The
OTEL count-guard rework and RUST-SIDE-CONTRACT-MIGRATION phase 2 do not
touch `typed_source*`.

## 9. Increment paragraph

**FB-MBL-APPEND-REGION-IMPORT** (rules 11l(7) and 92 amended in place; Lean QCore.TypedSourceRegion; [report](../../reports/fb-mbl-append-region-import/README.md)). Route T now has an opt-in region reading, whose only caller is rule 92's import_ledger_regions. It keeps every path of a function but stores them factored at its top-level statements: the continuing paths at each cut are grouped by a canonical key of their state (locals' slots, types and named values with symbols numbered by first occurrence and their producers' content, the address-taken set, the next slot, the pending jump, definedness), each key's representative runs the next statement once with route T's own executor, and a whole path is a chain of segment paths expanded by renaming its symbols. Nothing is merged or truncated: the expansion is the explicit enumeration in its order (expand_exact, region_exact under the executor's parametricity, count_exact), checked byte for byte on set_limits (525 paths), protect (8) and the append's entry prefix (463); each cut holds at most the import's path budget of nodes (up to 1,024), the 512-operation budget holds over the longest chain, and past either the import is Unknown (region_exceeded, exceeded_never_safe). Under that import only, route T also reads IntegralToFloating as a value-neutral cast and FloatingToIntegral as an obligation-bearing one, floating and character literals and binary >= (LEDGER_REGION_ADMISSION), block-scope array compound literals as aggregates, and the memory read of an address-taken local defined on the path (written first by the body, or by a callee whose one body writes that out-parameter before any call or return, as flb_filter_do's pinned body does). The probe pinned route T's refusals of Fluent Bit 046accf6's input_chunk_append_raw at base in order (the double argument, the character literal, 2048000 * 0.01, >=, the out-parameter reads, more than 1,024 paths); flb_plg_debug's expansion and the log arguments were already lifted by r96. The verbatim append still refuses at c_data and c_size, which cio_chunk_get_content writes only on success and whose result the append ignores, so their storage may be indeterminate: the card hands that decision back (recommended: read indeterminate LP64 scalars and pointers as marked fresh symbols). With those two initialised, the whole append reads 1,590,868,483 paths (at most 256 nodes at a cut, 223 operations on the longest path), and r88's gate, write and finish rows hold on it under four mutation controls; the segmented fixtures stay as mutation controls. No production code calls rule 92, so no row moves: opt-in current --monkey-linked and fluent-bit-system, base 0da0e95c9 against the tip, moved no row.

## 10. Follow-ups

* FB-MBL-APPEND-REGION-IMPORT: amended, not retired
  ([integration-amendments.json](integration-amendments.json)). What
  remains is the `c_data`/`c_size` decision (§6).
* FB-LEDGER-ROUTE-WIRING is unchanged: no audit route runs rule 92, so the
  region import has no production caller yet.
* Matrix staleness: the entry's `flb_plg_debug` expansion and log-argument
  refusals were already lifted by r96.
