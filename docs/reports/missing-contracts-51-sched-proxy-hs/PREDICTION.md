# MISSING-CONTRACTS-51-SCHED-PROXY-HS prediction

Written after the probe (`1ffca581e`), before the semantic commit. Base
`79563be2f`. A prediction, not a measurement.

The card adds two provider modules to `quirin-provider-fluent-bit`, mirroring
the Fluent Bit source directories: `fluent_bit/sched_proxy_hs.qv` (`src/`)
declares `flb_sched_timer_cb_destroy` (`timer` unpublished from its `_head`
list and released, non-NULL; the same clauses as the landed
`flb_sched_timer_destroy` it wraps), `flb_plugin_proxy_symbol` (both
arguments borrowed, `resource_return_none()`: the libc `dlsym` precedent),
`flb_lock_init` (`lock` borrowed, the landed `flb_lock_destroy` precedent) and
`flb_sqldb_last_id` (`db` borrowed, a scalar result); `fluent_bit/tls/sched_proxy_hs.qv`
(`src/tls/`) declares `flb_tls_get_config_map` (`config` borrowed, an owned
nullable result released by the declared `flb_config_map_destroy`; the landed
`flb_http_server_get_config_map` precedent). Three are omitted fail-closed:
`flb_sched_timer_cb_create` (stores the caller's callback and `data` in a
timer linked into `sched->timers`, with an out slot written only on success),
`flb_hs_register_endpoint` (stores the callback and `path` in a route linked
into `hs->routes`), `flb_upstream_get_config_map` (writes `config`-owned
strings into the file-static `upstream_net` table). No analyser code changes.
A declaration can change only a row that calls one of the five, or the row of
the declared function in its defining unit.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-unit-refs.txt](run/probe-unit-refs.txt)).

Lifecycle-census units (the rows' "census-unit callers"):

| Census unit | Calls (line) | Enclosing function | Declared? |
|---|---|---|---|
| `src/flb_input.c` | `flb_sched_timer_cb_create` :2789 | `static flb_input_rate_gate_timer_schedule` | no (omitted) |
| `src/flb_input.c` | `flb_upstream_get_config_map` :1456 | `flb_input_net_property_check` | no (omitted) |
| `src/flb_input.c` | `flb_tls_get_config_map` :2004 | `flb_input_instance_init` | yes |
| `src/flb_input.c` | `flb_sched_timer_cb_destroy` :2719 | `static flb_input_rate_gate_timer_cancel` | yes |
| `src/flb_output.c` | `flb_sched_timer_cb_create` :225 | `flb_output_throttle_wakeup_schedule` | no (omitted) |
| `src/flb_output.c` | `flb_upstream_get_config_map` :1883 | `flb_output_net_property_check` | no (omitted) |
| `src/flb_output.c` | `flb_tls_get_config_map` :2437 | `flb_output_init_all` | yes |
| `src/flb_output.c` | `flb_sched_timer_cb_destroy` :254 | `flb_output_throttle_wakeup_cancel` | yes |

System units: beside `src/flb_output.c` above, `src/flb_scheduler.c` calls
`flb_sched_timer_cb_destroy` at :615 (`flb_sched_event_handler`, after the
indirect `timer->cb(config, timer->data)`) and `flb_sched_timer_cb_create` at
:707 (`flb_sched_timer_coro_cb_create`, omitted callee) and defines both;
`src/flb_engine.c` (:1534, :1555) and `src/flb_storage.c` (:382) call only the
omitted `flb_sched_timer_cb_create`. The other system units name no candidate.

So the system rows a declaration can reach are `flb_output_throttle_wakeup_cancel`,
`flb_output_init_all`, `flb_sched_event_handler` and
`flb_sched_timer_cb_destroy`'s own row. None is predicted to move:

- `flb_output_throttle_wakeup_cancel` releases `timer`, a value loaded from
  `ins->throttle_wakeup`, which no declared constructor bound (the omitted
  `flb_sched_timer_cb_create` wrote it); a release of an unbound pointer
  refuses rather than accuses.
- `flb_output_init_all` keeps its plugin `cb_init`, worker and processor
  paths; the declared `flb_tls_get_config_map` result is stored into
  `ins->tls_config_map` among many other refused steps.
- `flb_sched_event_handler` keeps its indirect timer callbacks and the
  coroutine and request paths.
- A declaration of the callee does not by itself change the verdict of the
  callee's own body.

```measure-prediction
route system
none
```

This is the probe's reasoning, not a measurement, and the place a miss would
show is `flb_output_throttle_wakeup_cancel`: if the release of a
member-loaded timer were admitted as the only blocker, that row would move
Unknown -> Safe and the comparison names it as unpredicted. No row can move to
Unsafe except through a validated double or use-after release of a timer; the
probe found none (each caller clears its holder, or the timer is local, before
the single release).

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit of a declared function
(`src/flb_help.c`, `src/flb_input.c`, `src/wasm/http.c`, `src/flb_sqldb.c`,
`src/flb_blob_db.c`, `src/flb_oauth2.c`, `src/flb_http_client.c`,
`src/flb_plugin_proxy.c`, `src/proxy/go/go.c`, the `out_file`, `in_tail`,
`filter_checklist`, `in_kubernetes_events`, `in_blob` and `out_azure_blob`
plugin units), a caller row blocked only by one of the five calls could move
Unknown -> Safe.
