# MISSING-CONTRACTS-54-PIPE-EVENT-CHANNEL prediction

Written after the probe (`a549082ed`), before the semantic commit. Base
`36efb14d0`. A prediction, not a measurement.

The card adds one provider module to `quirin-provider-fluent-bit`,
`fluent_bit/pipe_event_channel.qv` (the six candidates are all defined in
`src/flb_pipe.c`). It declares four functions:

- `flb_pipe_event_channel_create`: the clauses of the landed
  `mk_event_channel_create` (two slot cells fresh on 0, the event's `fd` a
  second name of the read end, `event` retained by `loop`);
- `flb_pipe_close`: a `valid` descriptor release (the libc `close` reading);
- `flb_pipe_set_nonblocking` and `flb_pipe_write_all`: borrows only.

Two are omitted fail-closed: `flb_pipe_create` and `flb_pipe_destroy` write
or close two descriptors through an `int[2]`, and a slot cell names element 0
only (FLB-PIPE-CREATE-CELL-DECLARATION). The card brief asked for a `quant
#view_of` projection of `flb_pipe_create` over `result_range.qv`. No custody
declaration of it is sound in this vocabulary, so no projection is added and
`providers/contract-views.lock` does not change. No analyser code changes.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-unit-refs.txt](run/probe-unit-refs.txt),
[run/probe-unit-refs-046accf6.txt](run/probe-unit-refs-046accf6.txt)).
The 1a9b0d532 call counts reproduce the queue row: 14/8, 14/6, 13/11, 12/7,
12/6 and 4/3.

Census-unit callers at 1a9b0d532 (the rows' "census-unit callers"):

| Census unit | Calls (line) | Enclosing function | Declared? |
|---|---|---|---|
| `src/flb_input.c` | `flb_pipe_event_channel_create` :1418 | `static input_instance_channel_events_init` | yes |
| `src/flb_input.c` | `flb_pipe_create` :2293 | `flb_input_channel_init` | no (omitted) |
| `src/flb_output.c` | `flb_pipe_event_channel_create` :2090 | `flb_output_init_all` | yes |
| `src/flb_output.c` | `flb_pipe_write_all` :886 | `flb_output_task_flush` | yes |
| `src/flb_output.c` | `flb_pipe_write_all` :942 | `flb_output_dispatch_post_result` | yes |

System units at 1a9b0d532 also call the declared functions in
`src/flb_engine.c` (`flb_pipe_event_channel_create` :1304, :1373, :1382 in
`flb_engine_start`; `flb_pipe_set_nonblocking` :1895 in `static
flb_engine_cancel_pending_dispatches` and :2017 in `flb_engine_shutdown`) and
`src/flb_scheduler.c` (`flb_pipe_event_channel_create` :794 in
`flb_sched_create`).

**The live routes measure other trees.**

- `flb_pipe_event_channel_create` does not exist at 66910c10, 046accf6 or
  90978ac6. The diff of `src/flb_pipe.c` against 1a9b0d532 is that function
  and its `mk_event.h` include; the other bodies are byte-identical.
- At 046accf6, the system route's eight units call none of the four declared
  functions ([run/probe-unit-refs-046accf6.txt](run/probe-unit-refs-046accf6.txt)).
- The corpus routes' Fluent Bit unit is `src/flb_input_chunk.c` alone, which
  calls none of them.
- The slice route (90978ac6) reads `plugins/in_tail/tail_config.c`.
  `flb_tail_config_create` calls `flb_pipe_set_nonblocking` (:154) after the
  omitted `flb_pipe_create` (:136, :146). `flb_tail_config_destroy` calls
  `flb_pipe_close` on four members (:601-604) among many other refused steps.

None of these rows is predicted to move:

- `flb_tail_config_create` still calls the undeclared `flb_pipe_create`.
- `flb_tail_config_destroy` releases member loads, which no declared
  creator bound. A release of an unbound value refuses rather than accuses,
  and its other teardown calls stay as they are.

```measure-prediction
route system
none
route slice
none
```

This is the probe's reasoning, not a measurement. A miss would show at
`flb_tail_config_destroy`: if a release of an untracked member were admitted,
the row could move, and the comparison would name that move as unpredicted.
No row can move to Unsafe through these declarations unless a descriptor that
a declared creator bound is closed twice, or used after `flb_pipe_close`. The
slice binds none.

Opt-in current at 1a9b0d532 (the integrator measures it once for the batch):

- `flb_output_dispatch_post_result` (`src/flb_output.c:933-947`) borrows
  the address of a local `uint64_t`. If `flb_pipe_write_all` was its only
  blocker, it can move Unknown -> Safe.
- `input_instance_channel_events_init` creates into `&ins->ch_events[0|1]`
  under the declared `flb_input_instance` cell protocol
  (`teardown_destroy.qv`). It stays Unknown unless rule 38f's live-set
  creation check can read the slots' value sets, and the wrapper declares
  no written set.
- `flb_output_task_flush` writes `&dispatch` (an owned
  `flb_output_dispatch_create` result) into the pipe. With `buf` borrowed,
  the success arm keeps `dispatch` owned. That is where a provisional leak
  candidate could appear, and it would not be an upstream defect: the
  engine frees the dispatch when it reads it. The other paths (thread pool
  flush, task users) keep it Unknown in any case.
- `flb_engine_start`, `flb_output_init_all`, `flb_sched_create` and
  `flb_engine_shutdown` keep their other blockers.
