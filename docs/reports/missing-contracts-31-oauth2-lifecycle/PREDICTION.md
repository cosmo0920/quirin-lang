# MISSING-CONTRACTS-31-OAUTH2-LIFECYCLE prediction

Written after the probe (`d6a1acdbb`), before the semantic commit. Base
`53a2ad246`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/oauth2_lifecycle.qv`, with six
`resource_contract_v1` declarations (`flb_oauth2_create`,
`flb_oauth2_payload_clear`, `flb_oauth2_token_get`, `flb_oauth2_token_expired`,
`flb_oauth2_parse_json_response`, `flb_oauth2_jwt_destroy`) and changes no
analyser code. A declaration can only change a row that calls one of these
functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): every call site is in
`src/flb_oauth2.c`, `src/flb_oauth2_jwt.c` or six OAuth2-using output plugins
(`out_azure_logs_ingestion`, `out_azure_kusto`, `out_chronicle`,
`out_stackdriver`, `out_gcs`, `out_bigquery`). None of the eight
fluent-bit-system units calls any of them (`src/flb_output.c` names only
`flb_oauth2_get_config_map` and the header). So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Its selection decides whether any calling plugin or
`flb_oauth2*.c` unit is read; where one is, a caller row blocked only by one
of these six calls could move Unknown -> Safe, and none can move to Unsafe
except through a validated leak of the owned `flb_oauth2_create` result.
