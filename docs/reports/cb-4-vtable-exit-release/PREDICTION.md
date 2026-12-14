# CB-4 prediction: inline setter into the plugin context, released by the vtable

Card CB-4 (USER DIRECTION 2026-12-14: "We have some custody breakage paths so
we need to fix them"), evaluation rows 10 and 11: `cb_init` in
`plugins/processor_sampling/sampling_probabilistic.c` (Fluent Bit
26af7778b95, lines 40-61: `settings = flb_calloc(...)` at 47,
`sampling_set_context(ctx, settings);` at 59, `return 0;` at 60). Base
31a4bc13c. Written before the implementation was committed.

## Reproduction

The unit is on the `fluent-bit-plugin` route
(`contract/profiles/fluent-bit/plugin-selection.json`, `prepare --run
--fb-plugin`); no committed report holds its rows at 26af7778. Two
reproductions:

1. **Gateway, synthetic body** (scratch probe, not committed): the shape of
   `cb_init` with the allocator, release and configuration call restated
   (`x_calloc` `resource_return_owned(nullable)`, `x_free`
   `resource_released(p, nullable)`, `x_map_set` borrowing every argument)
   and the setter verbatim as a `static inline` function
   (`ctx->plugin_context = plugin_context;`), analysed by
   `analyze_unrestricted_c11` with the base binary. Rows:
   * `cb_init` (the site's shape): **`Unsafe`**, leaves `Leak` (acquisition
     at the `x_calloc` line, reported at `return 0;`) and `a holder retaining
     `a pointer this body tracks` may outlive this function's frame
     (retention-undecided)` at the same exit;
   * the same body with the setter replaced by the direct store
     `ctx->plugin_context = settings;`: `Unknown` (rule 38k refuses the
     hand-off: `settings` is mentioned before the store as a call actual,
     H2), leaf `indirect memory access is outside the resource projection`;
   * the bare `alloc; set(ctx, p); return 0;`: `Unsafe` (same two leaves);
     its direct-store twin is `Safe` under rule 38k's premise
     `mes_caller_slot`;
   * the leak control (no setter): `Unsafe`, `Leak` only.
2. **The route itself**: `quirin-audit current --selection` over
   `sampling.c`, `sampling_conf.c`, `sampling_probabilistic.c`,
   `sampling_tail.c`, `labels.c` and `otel_envelope.c` (a 26af7778 `git
   archive` configured as `prepare` configures it), base and tip binaries,
   through `gate_slot.py audit`. Recorded in the report when the audit queue
   admits it.

## Attribution

The leak leaf is rule 12t's exit beside rule 70's retention, not a missing
contract:

* `sampling_set_context` is a same-unit `static inline` whose body is
  `ctx->plugin_context = plugin_context;`. Rule 70 reads it as
  `retained_by(plugin_context, ctx.plugin_context)` and withholds the derived
  summary from the function map (a retaining declaration).
* At the call in `cb_init`, rule 12t decides the retention: the retained
  actual is the tracked identity `settings`, the holder the path
  `ctx->plugin_context` below `cb_init`'s unrebound formal `ctx`; it records
  `(Site(settings), Path(ctx, [plugin_context]))`. A path record outlives
  the frame, so `report_exit` refuses `retention-undecided` at `return 0;`.
* Retention means the callee took no custody, so the identity is still live
  in `cb_init`'s state at that exit, and `report_leaks` (which knows nothing
  of the record) accuses it: the published `Unsafe`. The model never decided
  whether the context took custody, so the leak is not validated (hard
  invariant 2).

Why not preference 1 (model the transfer as discharged): reading the setter
call as the store it performs puts it under rule 38k, and the direct-store
form of this very body is `Unknown` (H2: `settings` is a call actual before
the store). So even a sound setter-as-store reading leaves the row
`Unknown`, and the vtable `cb_exit` release is not needed for that answer.
The card takes preference 2: the leak of a tracked identity a path holder
retains at an exit is withheld behind the refusal that record already
carries at that exit. Rule 12t amended; `QCore.RetentionPathExitLeak`.

## Predicted movement

* `sampling_probabilistic.c::cb_init`: `Unsafe` -> `Unknown`, the leak leaf
  removed, the `retention-undecided` refusal kept.
* `sampling_tail.c::cb_init` (same setter): its exits after
  `sampling_set_context` move the same way; the `return -1;` after
  `flb_sched_ctx_get()` fails (26af7778 line 847, `settings` not yet held,
  not freed) keeps any leak it has at base.
* True-positive controls unchanged: `metrics_add_kvlist`
  (`otel_envelope.c`) and `process_label_modification_kvlist_setting`
  (`labels.c`) keep their leaks and verdicts.
* No `Safe` row appears or disappears; the only possible movement anywhere is
  `Unsafe` -> `Unknown` for a row whose every leak sits on an identity a path
  holder retains at the exit.

The live routes do not read `processor_sampling`. The rule moves only a row
whose exit carries the refusal for a tracked identity (`a holder retaining
`a pointer this body tracks` may outlive ...`). The widest recent report on
this host, the opt-in `current --monkey-linked` run over Fluent Bit 046accf6
at main 2c60986b0 (`private/measure-main-2c60986b0/run/resource-diagnostics.json`
in the primary checkout), carries 28 path-exit refusals, every one for a
caller's object (`rk`), none for a tracked identity, so none would move:

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
```

## Existing follow-ups

FB-FILTER-PROCESSOR-CUSTOM-LIFECYCLE (no lifecycle contract for filter,
processor and custom plugins) and FB-PLUGIN-CB-INIT-EXIT-CUSTODY (cb_init /
cb_exit context custody needs a user decision) cover the lifecycle, not this
exit's accusation; CG10-MEMBER-STORE-RETAINED-BY is discharged for the
formal-into-formal store this setter is. Register
CUSTODY-BREAKAGE-VTABLE-CONTEXT (this card, retired by it) and
CUSTODY-BREAKAGE-SETTER-HANDOFF (a rule-70 setter call read as rule 38k's
hand-off, so the bare shape could reach `Safe` under `mes_caller_slot`);
amend FB-PLUGIN-CB-INIT-EXIT-CUSTODY to name the processor-sampling backend
vtable (`sampling_plugin.cb_init` / `cb_exit`).
