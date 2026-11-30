# MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL prediction

Committed after the probe and before the semantic commit. Base `49f268f62`
(r104) with W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH (`9e180db10`, landing as
r105) merged (`96c31c041`). Fluent Bit 046accf6 (`private/fb-046accf6`).

**Probe: the setter's calls.** In the 046accf6 tree, `cio_set_log_callback`
(`lib/chunkio/src/chunkio.c:316-319`, storing its `void (*log_cb)` formal into
`ctx->options.log_cb`) is called twice: `cio_create`'s
`cio_set_log_callback(ctx, options->log_cb)` (`chunkio.c:148`, a read of the
function-pointer member `cio_options.log_cb` itself) and
`lib/chunkio/tests/context.c:111`'s `cio_set_log_callback(ctx, log_cb)` (a
directly named function; that unit is not in the production compile
database). No unit takes the setter's address. The member's other stores are
`options->log_cb = NULL` (`chunkio.c:78`) and `opts.log_cb = log_cb` in four
units of the production compile database: `src/flb_storage.c:709`,
`src/flb_fstore.c:492`, `lib/chunkio/tools/cio.c:598` and
`tests/internal/input_chunk.c` (:573, :691, :1030, :1185).

**Probe: the candidates.** Every one is a static function named `log_cb`. The
tree holds 12 definitions of that name (`src/` 2, `lib/chunkio/tools` 1,
`lib/chunkio/tests` 8, `tests/internal` 1); four are in the production
compile database. `flb_storage.c:508` and `flb_fstore.c:27` (and
`tests/internal/input_chunk.c:486`) log `str` through `flb_error`/`flb_warn`/
`flb_info`/`flb_debug`, that is `flb_log_check` and `flb_log_print`, whose
body (`src/flb_log.c:1242-1300`) calls `cmt_counter_inc`, whose failure arm
logs through `cmt_log_error` into the configurable member `cmt.log_cb`
(`lib/cmetrics/src/cmt_log.c:56`). They reach another configurable callback,
so the brief leaves them undeclared. `tools/cio.c:185` only `printf`s. A
contract is keyed by the function's name and pinned over every site of that
name, so it cannot be declared without declaring the other three.

**Expected.** The setter's store closes: its actuals are the member's own read
(a self-loop) and, in test units only, a directly named function. The run's
set of `cio_options.log_cb` becomes `{log_cb}` where no unread unit opens it.
`log_cb` has no contract, so every `cio_log_print` reach refusal changes from
`callback-member-open (a formal that is not a function pointer)` to
`callback-uncontracted` (or stays open where an unread unit opens the member),
and no status moves through this card. Base `49f268f62` against the tip
therefore shows only r105's moves.

```measure-prediction
route system
move src/flb_input_chunk.c::flb_input_chunk_down Safe -> Unknown
move src/flb_input_chunk.c::flb_input_chunk_set_up_down Safe -> Unknown
move src/flb_storage.c::flb_storage_chunk_restore_state Safe -> Unknown
delta Safe -6
delta Unknown +6
```

**Opt-in current.** Predicted: base to tip shows r105's six `Safe -> Unknown`
moves (`cio_file_up`, `cio_file_up_force`, `flb_input_chunk_down` x2,
`flb_input_chunk_set_up_down` x2); merged base `96c31c041` to tip moves no
status, with leaf changes only on the `cio_options.log_cb` refusals. No
`Unknown -> Safe` move.
