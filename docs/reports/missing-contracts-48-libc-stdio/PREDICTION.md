# R131-48 (MISSING-CONTRACTS-48-LIBC-STDIO) prediction

Written after the probe (`4b75ca452`) and before the semantic commit, on base
`79563be2f`. This is a prediction, not a measurement.

The card adds one provider module, `libc/stream_path_helpers.qv` in
`quirin-provider-libc`, with four flexible `resource_contract_v1`
declarations: `fputs`, `fputc`, `unlinkat` (every parameter borrowed, no
custody result) and `realpath` restricted by
`resource_literal_argument(resolved, 0)` to call sites passing a null pointer
constant, where it returns an owned nullable heap buffer released by `free`.
It omits `fgets`, `readdir`, `fscanf`, `strtok`, `getaddrinfo` and
`freeaddrinfo` fail-closed. The card changes no analyser code, so only a row
that calls one of the four declared functions can move.

The probe ([run/probe-system-refs.txt](run/probe-system-refs.txt)) found
that none of the eight fluent-bit-system units calls any of the ten
candidates. No system row can move:

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current reads a calling unit, a caller row
blocked only by one of the declared calls could move from Unknown to Safe:

- `fputs`: `src/fluent-bit.c` (19), `plugins/out_file/file.c` (9),
  `plugins/filter_geoip2/libmaxminddb-1.12.2/src/maxminddb.c` (1);
- `fputc`: `plugins/out_file/file.c` (11), `src/fluent-bit.c` (8),
  `src/flb_lua.c` (3), `plugins/out_stdout/stdout.c` (1),
  `plugins/in_calyptia_fleet/in_calyptia_fleet.c` (1);
- `unlinkat`: `plugins/in_unix_socket/unix_socket.c` (3),
  `plugins/in_forward/fw.c` (2), `plugins/in_syslog/syslog_server.c` (2),
  `plugins/in_calyptia_fleet/in_calyptia_fleet.c` (2), `src/flb_file.c` (1);
- `realpath(…, NULL)`: `src/flb_lib.c:736`, `src/fluent-bit.c:822`,
  `src/config_format/flb_cf_fluentbit.c:500`,
  `src/config_format/flb_cf_yaml.c:4087` and `:4139` (`:500` and `:4087`
  are inside `_WIN32`/`FLB_SYSTEM_WINDOWS` blocks, absent from the Linux
  build; `:4139` stores the result in a member of a local struct). The three
  calls with a
  caller buffer (`src/flb_file.c:136`, `:140`,
  `src/config_format/flb_cf_fluentbit.c:308`) stay uncontracted.

`realpath`'s NULL arm creates an owned result, so a caller that loses it on
some path without `free`/`flb_free` can show a new leak candidate (provisional
`Unsafe`, never an upstream defect). The five audited callers free it on the
paths read (`flb_lib.c:747`, `flb_cf_yaml.c:4094`, `:4149`/`:4162`/`:4177`,
`flb_cf_fluentbit.c:511`/`:520`). An `unlinkat` call on a tracked descriptor
after its `close` would be a `use_after_release` candidate. The census
lifecycle units are not callers (row #48: "Census-unit callers: none").
