# MISSING-CONTRACTS-43-CFL-CONSTRUCTORS prediction

Written after the probe (`a9538eab8`) and before the semantic commit, on base
`10716d0c9`. This is a prediction, not a measurement.

The card adds one provider module, `cfl/cfl_constructors.qv`, with four
`resource_contract_v1` declarations: `cfl_array_resizable`,
`cfl_variant_create_from_null`, `cfl_sds_alloc` and `cfl_object_create`.
It omits six arena-taking `*_in` constructors fail-closed:
`cfl_variant_create_from_bytes_in`, `cfl_kvlist_create_in`,
`cfl_variant_create_from_null_in`, `cfl_variant_create_from_bool_in`,
`cfl_variant_create_from_double_in` and `cfl_array_create_in`. The card
changes no analyser code, and a declaration can only change a row that calls
one of these functions.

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
caller row blocked only by one of the four declared calls could move from
Unknown to Safe. Those units are `src/config_format/flb_config_format.c`,
`src/config_format/flb_cf_yaml.c`, `src/opentelemetry/flb_opentelemetry_*.c`,
`src/flb_mp.c`, `src/flb_http_client*.c`, `src/flb_http_common.c`,
`src/http_server/flb_http_server_http2.c`, and the plugin units listed in
the probe. Two of the declarations create owned results:

- `cfl_variant_create_from_null` returns an owned, nullable variant. Its
  release, `cfl_variant_destroy`, is already declared.
- `cfl_object_create` returns an owned, nullable object. Its release,
  `cfl_object_destroy`, is already declared.

A caller that drops either result on some path without releasing it, or
without handing it to a declared consumer, can therefore show a new leak
candidate there.
