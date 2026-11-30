# NULL-COUNT-GUARD, round 1 prediction (as OTEL-PROTO-NULL-CONDITIONAL-READING)

Committed before the semantic commit. Base `1c948fa14` (integrate/r91). User
decisions: 2026-11-27 "Phase it, accept 7" (B2+B3 as one analyzer card);
2026-11-29, launch this card.

## What was known when this was written

* **Probe at base** (`9faac49ff`, `conditional_reading_probe` in
  `crates/qcore-c-gateway/tests/fluent_otel_proto_contracts.rs`): an element
  below its tested count, a member under its tested case and a guarded array
  formal below a positive count are candidates; so are the near misses.
* **The 17 predicted rows at base** ([evidence/base-pins.json](evidence/base-pins.json),
  opt-in `current --monkey-linked` with the null property over the five OTLP
  codec units): all null `Unknown`; `request_data_point_count` custody `Safe`,
  combined `Unknown`. Their open checks fall in two classes:
  * `ctr_span_set_links` and `span_set_events` (ctraces): one candidate each,
    the array formal (`links`, `events`) read as `links[i]` below
    `i < n_links`, after `if (n_links > 0 && links == NULL) return -1;`. The
    count and the array are formals whose address is never taken; no
    protocol fact is needed, only the correlation of the guard with the
    bound.
  * the other 15: an array or sub-message read from **memory**
    (`source->values`, `metrics->metrics`, `exemplars[index]->...`,
    `source->.array_value`, `request->resource_metrics`, ...), or a formal
    the base cannot infer (`clone_array`'s `source`, tested only behind
    `result == SUCCESS`). Reading them needs the protobuf-c well-formed facts
    of a message, and in every one of these bodies except `clone_variant` a
    call lies between the fact's last establishment and the read (the loop
    body's callee, or a `cfl_*_create` before the first element read), so
    the fact must survive calls. That is the semantic decision this card
    hands back (README section 4); it is not implemented here.
* **The implementation's fixtures** were observed in the working tree before
  this commit: the guarded shapes (`if (n > 0 && p == NULL) return;`, the
  nested `if (n) { if (!p) return; }`, a direct `if (n)`) are proved; a write
  to the count before the bound, a write to the pointer, a signed count,
  `i <= n`, an address-taken count and a guard on another count stay
  candidates.

## Planned change

Gateway rule 105: count facts on unsigned, never address-taken locals and
formals (`n > 0`, `n == 0`) and the guard `n == 0 || p != NULL` a join keeps
when every joined state entails it; a positive count makes a guarded,
possibly-null tracked pointer non-null. A write forgets the variable's facts.
Null property only; custody is not read.

## Predicted movements (base `1c948fa14` vs tip, each from its own tree and binary)

* **otel route** (opt-in current over the five OTLP codec units, null on):
  null `Unknown -> Safe` exactly `ctr_decode_opentelemetry.c`
  `ctr_span_set_links` and `span_set_events`; combined unchanged (custody
  `Unknown`); custody unchanged; no other row.
* **whole opt-in current route** (null on): the same two, and possibly null
  `Unknown -> Safe` in other units' rows whose only open checks are guarded
  pointer variables below a positive count (not enumerated in advance; each
  is listed and justified in the report). No `Safe -> non-Safe`, no new
  `Unsafe`, custody unchanged.
* **system route**: no OTLP unit; the expected value is no move, a row of
  the same guarded shape excepted (reported if it occurs).
* The other 15 predicted rows of OTEL-PROTO-AUDIT do not move.

```measure-prediction
route corpus
move ctraces::ctr_decode_opentelemetry.c::ctr_span_set_links Unknown -> Safe
move ctraces::ctr_decode_opentelemetry.c::span_set_events Unknown -> Safe
route twelve-home
move ctraces::ctr_decode_opentelemetry.c::ctr_span_set_links Unknown -> Safe
move ctraces::ctr_decode_opentelemetry.c::span_set_events Unknown -> Safe
route system
none
route slice
none
```

The two moves are null-property rows (`c.null.deref.v1`); their custody and
combined rows stay `Unknown`. **Pinned routes** (`quirin-audit measure
--declared`) cannot run on this host (no `build/cycle19` inputs or
baselines). For the integrator: a pinned null row of the same guarded shape
in another unit would move `Unknown -> Safe` too and is to be reported as
unpredicted.
