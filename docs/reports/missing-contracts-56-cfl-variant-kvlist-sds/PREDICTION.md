# MISSING-CONTRACTS-56-CFL-VARIANT-KVLIST-SDS prediction

Written after the probe (`27a7db501`) and before the semantic commit, on base
`36efb14d0`. This is a prediction, not a measurement.

The card adds one provider module, `cfl/variant_kvlist_sds.qv`, with seven
`resource_contract_v1` declarations: `cfl_variant_create_from_bytes` (under
`resource_literal_argument(referenced, 0)`), `cfl_kvlist_insert_kvlist_s`,
`cfl_arena_options_init`, `cfl_sds_increase`, `cfl_kvlist_contains`,
`cfl_kvlist_fetch_s` and `cfl_sds_avail`. It omits three fail-closed:
`cfl_variant_create_from_kvlist`, `cfl_variant_create_from_array` and
`cfl_kvlist_create_like`. The card changes no analyser code, and a
declaration can only change a row that calls one of these functions.

The probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)) found that none of
the eight fluent-bit-system units calls any of the ten candidates. No system
row can move:

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current's selection reads a calling unit, a
caller row blocked only by one of the seven declared calls could move from
Unknown to Safe. The calling units are listed in the probe:
`src/opentelemetry/flb_opentelemetry_utils.c`, and the `processor_fts`,
`processor_journald_otel`, `processor_sampling`,
`processor_content_modifier` and other plugin units. Three declarations can
also expose new findings:

- `cfl_variant_create_from_bytes` returns an owned, nullable variant on
  every call site (all nine pass `CFL_FALSE`), released by the already
  declared `cfl_variant_destroy`. A caller that drops it on some path can
  show a new leak candidate.
- `cfl_sds_increase` is a reallocation: a caller that keeps using the old
  pointer after a non-NULL result, or drops the old string after a NULL
  result, can show a new candidate.
- `cfl_kvlist_insert_kvlist_s` consumes `value` on 0 and leaves it with the
  caller otherwise: a caller that destroys `value` after a 0 return, or drops
  it after a nonzero return, can show a new candidate.
