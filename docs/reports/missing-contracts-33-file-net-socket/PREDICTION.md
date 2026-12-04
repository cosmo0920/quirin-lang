# MISSING-CONTRACTS-33-FILE-NET-SOCKET prediction

Written after the probe (`8e1050c18`), before the semantic commit. Base
`27f1d9c55`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/file_net_socket.qv`, with nine
`resource_contract_v1` declarations (`flb_net_socket_nonblocking`,
`flb_socket_error`, `flb_file_fopen_safe`, `flb_file_open_safe`,
`flb_connection_reset_io_timeout`, `flb_net_socket_set_rcvtimeout`,
`flb_file_rename_safe`, `flb_file_unlink_safe`, `flb_net_udp_connect`) and
omits `flb_net_dns_lookup_context_cleanup` fail-closed. It changes no analyser
code. A declaration can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): of the eight
fluent-bit-system units only `src/flb_engine.c` calls a candidate, and the one
it calls (`flb_net_dns_lookup_context_cleanup`, `:1703`, `:1867`) is the
omitted one. No system unit calls any declared function. So no system row
can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit (`src/flb_io.c`,
`src/flb_network.c`, `src/flb_http_client.c`, `src/flb_upstream.c`,
`src/flb_downstream.c`, `src/tls/*.c`, `src/flb_utils.c`, `in_tail`,
`in_blob`, `in_calyptia_fleet`, `out_file`, `out_gelf`, `out_udp`,
`out_syslog`, ...), a caller row blocked only by one of the nine calls could
move Unknown -> Safe. The three owned results (`flb_file_fopen_safe`'s
stream, `flb_file_open_safe`'s and `flb_net_udp_connect`'s descriptors) can
also expose a provisional leak candidate in a caller that drops the result on
some path, or turn a row Unknown where the descriptor is stored into a
field (C04.6 point 4 refuses such stores).
