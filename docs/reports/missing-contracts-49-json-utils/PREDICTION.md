# MISSING-CONTRACTS-49-JSON-UTILS prediction

Written after the probe (`8410b9ad6`), before the semantic commit. Base
`79563be2f`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/pack_json_utils.qv` (every
candidate is defined in `src/`: `src/flb_pack.c` and `src/flb_utils.c`),
with `resource_contract_v1` declarations for the sound remainder of the
row-49 candidates. Planned: `flb_pack_json`, `flb_pack_json_recs`,
`flb_pack_json_state`, `flb_msgpack_expand_map`, `flb_utils_read_file` and
`flb_utils_url_split` as return-code dispositions (C04.13: an owned out slot
on a `0` return, the slot unwritten otherwise), and `flb_utils_error` as a
borrowing call. `flb_utils_set_plugin_string_property` is planned as a
fail-closed omission (conditional transfer of `new_value`, conditional
release of the slot's old string). No analyser code changes. A declaration
can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)), over the union of
the r128 lifecycle-census units and the eight fluent-bit-system units:

- Census callers: `flb_utils_set_plugin_string_property` only
  (`src/flb_output.c` 18, `src/flb_input.c` 14, `src/flb_filter.c` 2). It
  is the planned omission, so these calls stay uncontracted and no census
  row moves through this card.
- System units: `src/flb_engine.c` calls `flb_utils_error` once, in the
  static `flb_engine_flush_timer_reset` (also at `046accf6`, `:332`). That
  row was Unknown with several leaves in the r126 retry-lifecycle census;
  the card expects the other leaves to keep it Unknown. `src/flb_output.c`
  calls only the omitted function. No other system unit calls a candidate.

```measure-prediction
route system
none
```

If `flb_engine_flush_timer_reset` was blocked only by the undeclared
`flb_utils_error` call, it can move Unknown -> Safe; the arbiter would then
name it as unpredicted, and that move is explained by this declaration.
`flb_utils_error` may call `exit` (for `err <= FLB_ERR_FILTER_INVALID`); the
declaration keeps the fallthrough edge, a sound path over-approximation
(C04.3.3), so a leak candidate may appear on a path that really exits.

Opt-in current is not run by this card (the integrator measures the batch).
Where a calling unit is read, a caller that tests the return code directly
gets the delivered buffer as fresh custody on the `0` edge, released by the
declared `flb_free`; a caller that drops it can become a provisional Unsafe
leak candidate, and a caller that does not test the code in the C04.13 form
refuses (`relational-untested`, Unknown). No Unknown -> Safe move is claimed.
