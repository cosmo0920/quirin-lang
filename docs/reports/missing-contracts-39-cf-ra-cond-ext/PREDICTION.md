# MISSING-CONTRACTS-39-CF-RA-COND-EXT prediction

Written after the probe (`e02901b0c`), before the semantic commit. Base
`99e33064a`. A prediction, not a measurement.

The card adds three provider modules, one per Fluent Bit source directory
(`fluent_bit/cf_ra_cond_ext.qv`, `fluent_bit/config_format/cf_ra_cond_ext.qv`,
`fluent_bit/record_accessor/cf_ra_cond_ext.qv`), with `resource_contract_v1`
declarations for the sound remainder of the row-39 candidates (planned:
`flb_cfl_ra_destroy`, `flb_condition_evaluate`, `flb_cf_create`,
`flb_cf_key_translate`, `flb_cf_group_create`, `flb_ra_parser_destroy`;
planned omissions: `flb_upstream_queue_get`, `flb_cf_create_from_file`), and
changes no analyser code. A declaration can only change a row that calls one
of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): the call sites are in
`src/config_format/*.c`, `src/record_accessor/flb_ra_parser.c`,
`src/flb_record_accessor.c`, `src/flb_cfl_record_accessor.c`,
`src/flb_conditionals.c`, `src/flb_mp.c`, `src/flb_processor.c`,
`src/flb_config.c`, `src/flb_reload.c`, `src/fluent-bit.c`,
`src/flb_upstream.c` and four plugins. None of the eight fluent-bit-system
units names any row-39 candidate. So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where a calling unit is read, a caller row blocked only by one of
the declared calls could move Unknown -> Safe. `flb_cf_group_create` returns a
group borrowed from its section, so a caller release of it would refuse
(Unknown), never accuse. No row can move to Unsafe except through a validated
misuse of the `flb_cf_create`/`flb_cf_key_translate` owned results or of the
`flb_cfl_ra_destroy`/`flb_ra_parser_destroy` releases.
