# MISSING-CONTRACTS-60-CTRACES-BUILDERS-OTEL prediction

Written after the probe (`9764083e5`), before the semantic commit. Base
`035b4637c`. A prediction, not a measurement.

The card adds one module to `qcore-provider-ctraces`,
`ctraces/builders_otel.qv`, mirroring `lib/ctraces/src/` (the landed modules'
directory). It declares all ten row-60 candidates plus
`ctr_instrumentation_scope_destroy` (the release the newly owned
instrumentation scope needs), each body read at `1a9b0d532`:

- `ctr_resource_span_create(ctx)` and `ctr_scope_span_create(resource_span)`:
  the new node is linked into the parent's list, so the result is
  `resource_return_borrowed_from(parent, nullable)` (the landed
  `ctr_link_create` / `ctr_span_event_add_ts` reading);
- `ctr_resource_span_get_resource`: `resource_return_borrowed_from(resource_span, nullable)`;
- `ctr_resource_span_set_schema_url`, `ctr_span_set_attribute_string`: all
  borrowed (copies), `resource_return_none()`;
- `ctr_scope_span_set_instrumentation_scope`: `scope_span` borrowed,
  `resource_consumed(scope, nullable)` (stored into the scope span on every
  path);
- `ctr_instrumentation_scope_create`: under
  `resource_literal_argument(attr, 0)` (the attribute transfer happens only
  on the non-NULL result), name/version copied, `resource_return_owned(nullable)`;
  `ctr_instrumentation_scope_destroy`: `resource_released(ins_scope, nonnull)`;
- `ctr_id_create_random`: `resource_return_owned(nullable)` (released by the
  landed `ctr_id_destroy`);
- `ctr_encode_opentelemetry_create`: `ctr` borrowed,
  `resource_return_owned(nullable)`; `ctr_encode_opentelemetry_destroy`:
  `resource_released(text, nullable)`.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-unit-refs.txt](run/probe-unit-refs.txt)): the 43 Fluent Bit call
sites are in `src/opentelemetry/flb_opentelemetry_traces.c`,
`src/opentelemetry/flb_opentelemetry_otlp_proto.c` and six plugin units
(`in_event_type`, `processor_sampling`, `processor_content_modifier`,
`processor_fts`, `out_vivo_exporter`, `out_opentelemetry`). None of the eight
r128 lifecycle-census units and none of the eight r129 system units calls a
candidate. The system route therefore reads no call of a declared function,
and no system row can move.

```measure-prediction
route system
none
```

Outside the system route (not run by this card): on a route that analyses
the calling units, rows whose only uncontracted leaves are these calls could
move Unknown -> Safe; the encoder create/destroy pairs (`fts_traces.c`,
`vivo_otlp.c`, `out_opentelemetry`) are the likeliest. A borrowed builder
result is ended by any later call naming its parent (rule 12y), and three of
the four `ctr_instrumentation_scope_create` sites pass a non-literal `attr`
and stay uncontracted, so the builder chains in `event_type.c`,
`sampling_tail.c` and `flb_opentelemetry_traces.c` mostly keep a blocker. A
row could move to Unsafe only on a validated reachable leak of an owned
result (an encoder buffer, a random ID or a NULL-attribute instrumentation
scope) or a use after `ctr_scope_span_set_instrumentation_scope` consumed the
scope.
