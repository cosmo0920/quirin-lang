# MISSING-CONTRACTS-36-MULTILINE-LIFECYCLE prediction

Written after the probe (`64c0ffa82`), before the semantic commit. Base
`27f1d9c55`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/multiline/multiline_lifecycle.qv`,
with `resource_contract_v1` declarations for the row-36 candidates
(`flb_ml_parser_create`, `flb_ml_group_cat`, `flb_ml_destroy`,
`flb_ml_parser_init`, `flb_ml_register_context`,
`flb_ml_stream_group_purge_metadata`, `flb_ml_rule_destroy`) and changes no
analyser code. A declaration can only change a row that calls one of these
functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): every call site is in
`src/multiline/*.c`, `src/flb_parser.c`, `plugins/in_tail/tail_config.c` or
`plugins/filter_multiline/ml.c`. None of the eight fluent-bit-system units
names any `flb_ml_` symbol. So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Its selection decides whether any calling unit is read; where one
is, a caller row blocked only by one of these calls could move Unknown -> Safe.
`flb_ml_parser_create` carries a retention (`parser_ctx` retained by `ctx`), so
it is withheld from the ordinary function map and can move a caller only
through a retention-aware consumer (Route G discharges it where `parser_ctx` is
a literal `NULL`, as in the java/go/ruby/python/json built-ins); its result is
borrowed from `ctx`, so the failure-path `flb_ml_parser_destroy(mlp)` in the
built-ins refuses (Unknown), never accuses. No row can move to Unsafe except
through a validated misuse of `flb_ml_destroy`'s or `flb_ml_rule_destroy`'s
release.
