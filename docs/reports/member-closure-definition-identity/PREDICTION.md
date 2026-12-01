# MEMBER-CLOSURE-DEFINITION-IDENTITY prediction

Committed after the probe and before the semantic commit. Base `e1b96cd04`
(r106) with MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (`520898a7a`, landing
as r116) merged (`05d04a153`). Fluent Bit 046accf6 (`private/fb-046accf6`).

**Probe: the candidates.** The tree defines `log_cb` 12 times, every one
`static`: `src/flb_storage.c:508`, `src/flb_fstore.c:27`,
`lib/chunkio/tools/cio.c:185`, `tests/internal/input_chunk.c:486` and eight
in `lib/chunkio/tests/` (`stream.c:34`, `metadata_update.c:34`,
`fs_fragmentation.c:63`, `fs_windows.c:59`, `fs_perf.c:44`, `context.c:28`,
`memfs.c:38`, `fs.c:45`). The production compile database holds six units
defining one: `flb_storage.c` and `flb_fstore.c` twice each (two build
variants), `tools/cio.c` and `tests/internal/input_chunk.c` once. The
`flb_storage.c`, `flb_fstore.c` and `input_chunk.c` bodies log `str` through
`flb_error`/`flb_warn`/`flb_info`/`flb_debug` (`flb_log_check` and
`flb_log_print`) by level and return 0; `tools/cio.c`'s reads `*file` and
`ctx->options.log_level` and `printf`s.

**Probe: `flb_log_print`'s reach.** `flb_log_print` (`src/flb_log.c:1242`)
calls `cmt_counter_inc(config->log->metrics->logs_total_counter, …)`, whose
failure arm (`lib/cmetrics/src/cmt_counter.c:110`) is
`cmt_log_error(counter->cmt, …)`, the macro for `cmt_log_print`, which calls
`cmt->log_cb` (`cmt_log.c:56`). No unit of the tree stores into `cmt.log_cb`
(only `cmt_log.c:40` and `:56` read it; `cmt_create` allocates with
`calloc`). The object is reached through a global, never a parameter of
`flb_log_print`, and `flb_log_print` states a variadic tail. The existing
member-invocation clause takes a depth-one pointer parameter (or the
supplied object) as its object, and the loader refuses a variadic tail
beside any callback clause (VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES), so the
reach cannot be stated with the existing clause.

**Probe: r105's 12 rows.** Per MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL's
rows at the merged revision: system `flb_input_chunk_down`,
`flb_input_chunk_set_up_down`, `flb_storage_chunk_restore_state` (two
variants each); opt-in `cio_file_up`, `cio_file_up_force`,
`flb_input_chunk_down`, `flb_input_chunk_set_up_down` (two variants each).
Each is Unknown. `cio_file_up` and `cio_file_up_force` are refused on
`cio_options.log_cb` (`log_cb` names a static function of 6 units); the
`ic->chunk` rows read `indirect memory access`, and
`flb_storage_chunk_restore_state` reads `unmodeled call … in branch
condition` (W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS).

**Expected.** Candidates name their definition: `cio_options.log_cb` closes
over the qualified definitions of the units storing it, and a deciding unit
reads by name only its own static. Every deciding unit then still meets at
least one other unit's `log_cb`, which no contract is keyed to, so every
`cio_options.log_cb` refusal changes from `callback-member-open` (the
static-name reason) to `callback-uncontracted` naming a qualified `log_cb`,
and no status moves. Base `e1b96cd04` (r105's code, before r116) refused the
same calls with `callback-member-open` (a formal that is not a function
pointer), and r116 moves no status, so base to tip moves none either.

```measure-prediction
route system
none
route optin
none
```
