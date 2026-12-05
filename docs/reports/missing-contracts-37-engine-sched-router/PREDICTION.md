# MISSING-CONTRACTS-37-ENGINE-SCHED-ROUTER prediction

Written after the probe (`f10dcf4cf`), before the semantic commit. Base
`99e33064a`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/engine_sched_router.qv` (every
candidate is defined directly in Fluent Bit `src/`), with four
`resource_contract_v1` declarations: `flb_router_match` (every argument
borrowed), `flb_env_destroy` (`env` released, non-NULL), `flb_callback_destroy`
(`ctx` released, non-NULL) and `flb_sched_destroy` (`sched` released,
nullable). It omits six fail-closed: `flb_config_exit` (invokes every
registered plugin's `cb_destroy` through `flb_plugins_unregister`, joins the
log worker, `dlclose`s DSO plugins), `flb_engine_flush` (dispatches chunks
into tasks and starts output flushes and test-formatter callbacks),
`flb_notification_cleanup` (calls the notification's `destructor` function
pointer, then frees only when `dynamically_allocated`), `flb_sched_timer_invalidate`
(a deferred transfer of the timer to `sched->timers_drop`, freed later by
`flb_sched_timer_cleanup`; `flb_sched_request_destroy` already models it as
`#moved`), and `flb_engine_evl_get` / `flb_engine_evl_set` (a thread-local
pointer, row-11 precedent `flb_sched_ctx_get`). It changes no analyser code.
A declaration can only change a row that calls one of the four, or, in the
defining unit, the row of the declared function itself.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)). Of the eight
fluent-bit-system units, three call candidates:

| System unit | Calls (line) | Enclosing function | Candidate declared? |
|---|---|---|---|
| `src/flb_engine.c` | `flb_engine_evl_set` (:1338), `flb_engine_flush` (:1100, :1122, :1697), `flb_notification_cleanup` (:1847, :2021) | `flb_engine_manager` (:1100), `flb_engine_handle_event` (:1122), `flb_engine_start` (:1338, :1697, :1847), `flb_engine_shutdown` (:2021) | no, all three omitted |
| `src/flb_scheduler.c` | `flb_sched_timer_invalidate` (:346) | `flb_sched_request_destroy` (already declared in `teardown_destroy.qv`) | no, omitted |
| `src/flb_scheduler.c` | `flb_sched_destroy` (:799) | `flb_sched_create`, the event-channel failure arm | yes |
| `src/flb_output.c` | `flb_callback_destroy` (:1024) | `flb_output_instance_destroy` (already declared) | yes |
| `src/flb_output.c` | `flb_callback_destroy` (:1435, :1479) | `flb_output_new`, two failure arms | yes |

`src/flb_scheduler.c` also defines `flb_sched_destroy` and
`flb_sched_timer_invalidate`, and `src/flb_engine.c` defines
`flb_engine_evl_get`, `flb_engine_evl_set` and `flb_engine_flush`;
`plugins/in_storage_backlog/sb.c`, `src/flb_input_chunk.c`,
`src/flb_storage.c`, `src/flb_task.c` and `src/flb_engine_dispatch.c` name no
candidate. `flb_router_match` and `flb_env_destroy` have no system caller.

So the rows a declaration could reach on the system route are
`flb_sched_create`, `flb_output_instance_destroy` and `flb_output_new` (as
callers), and `flb_sched_destroy` (its own row, in its defining unit). None is
predicted to move: `flb_sched_create` keeps its event-loop registration exit
(`mk_event_timeout_create` retains the frame timer's event in `evl`; recorded
as a system refusal in [FB-EVENT-LOOP-LIFETIME-S3](../fb-event-loop-lifetime-s3/PREDICTION.md))
and an undeclared `flb_pipe_event_channel_create`; `flb_output_new` keeps its
plugin, property and processor paths; `flb_output_instance_destroy` keeps its
flush-list, TLS and processor teardowns; and a declaration of the callee does
not by itself change the verdict of the callee's own body. The calls the
engine's event loop makes into the omitted candidates stay as they are.

```measure-prediction
route system
none
```

This is the probe's reasoning, not a measurement, and it is the place a miss
would show: if any of the four rows above was blocked only by the newly
declared call, it moves Unknown -> Safe and the comparison names it as
unpredicted. No row can move to Unsafe except through a validated double or
use-after release of `sched`, `ctx` (callback) or `env` by a caller; the
probe found none (every system caller guards or frees once on a failure arm
and returns).

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit (`src/flb_config.c`,
`src/flb_input_thread.c`, `src/flb_output_thread.c`, `src/flb_record_accessor.c`,
`src/flb_cfl_record_accessor.c`, `src/flb_router.c`, `src/flb_routes_mask.c`,
`src/flb_filter.c`, `src/stream_processor/flb_sp.c`, `src/wasm/inspect.c`,
`src/aws/flb_aws_util.c`, `plugins/out_calyptia/calyptia.c`,
`plugins/in_windows_exporter_metrics/we.c`), a caller row blocked only by one
of the four calls could move Unknown -> Safe. The record accessors'
`flb_env_destroy(env)` releases a result of the undeclared `flb_env_create`
and refuses (Unknown), never accuses.
