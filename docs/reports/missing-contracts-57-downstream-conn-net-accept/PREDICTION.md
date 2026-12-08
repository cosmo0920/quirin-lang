# MISSING-CONTRACTS-57-DOWNSTREAM-CONN-NET-ACCEPT prediction

Written after the probe (`9db6ec54c`) and before the semantic commit, on base
`035b4637c`. This is a prediction, not a measurement.

The card adds one provider module, `fluent_bit/downstream_conn_net_accept.qv`
in `quirin-provider-fluent-bit` (all ten candidates are defined in `src/`),
with five `resource_contract_v1` declarations: `flb_net_accept`,
`flb_downstream_conn_pending_destroy`, `flb_downstream_pause`,
`flb_downstream_resume` and `flb_connection_unset_connection_timeout`. The
other five candidates are omitted fail-closed (see the report). The card
changes no analyser code, and a declaration can only change a row that calls
one of these functions.

The probe ([run/probe-system-refs.txt](run/probe-system-refs.txt)) found one
reference to a row-57 candidate in the eight fluent-bit-system units:
`src/flb_engine.c:1276` calls `flb_net_dns_ctx_set`, which this card omits
(a thread-local global store), so no system row can move. The
lifecycle-census units call no candidate (the queue row records none).

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Where opt-in current's selection reads a calling unit, a
caller row blocked only by one of the declared calls could move from Unknown
to Safe. The calling units are listed in
[run/probe-call-sites.txt](run/probe-call-sites.txt): `src/flb_io.c`,
`src/flb_downstream.c`, `src/http_server/flb_http_server.c`,
`src/flb_connection.c`, `src/flb_upstream.c` and the `in_forward`,
`in_tcp`, `in_udp` and `in_event_test` plugins. One declaration hands the
caller custody: `flb_net_accept` returns a fresh descriptor or `-1`
(`resource_return_owned(sentinel)` of kind `descriptor`, released by libc
`close`). A caller that drops the accepted descriptor on some path without
closing or storing it can show a new leak candidate there; the four other
declarations borrow every argument.
