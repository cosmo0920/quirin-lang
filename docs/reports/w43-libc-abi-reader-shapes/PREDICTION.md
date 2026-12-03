# W43-LIBC-ABI-READER-SHAPES prediction

Committed after the probe and before the semantic commit. Base `6912ac342`
(r122). Fluent Bit 046accf6 (`private/fb-046accf6`), opt-in `current
--monkey-linked` and the fluent-bit-system route.

**Probe: the shapes.** Under `_GNU_SOURCE` the preprocessed glibc
`<sys/socket.h>` on this host defines `__SOCKADDR_ARG` and
`__CONST_SOCKADDR_ARG` as untagged unions of thirteen
`[const] struct sockaddr_* *__restrict` members with
`__attribute__ ((__transparent_union__))`. Clang 21's AST for such a unit
shows, under `-ast-dump-filter NAME`, the `TypedefDecl NAME` owning one
`RecordDecl` (`tagUsed: union`, `completeDefinition`) whose children are one
`TransparentUnionAttr`, the thirteen `FieldDecl`s (`const struct sockaddr
*restrict`, …) and, in `__SOCKADDR_ARG` only, the bare tag declarations
(`RecordDecl sockaddr_at`, …) its members introduce. At the base the reader
records neither typedef (the attribute after the name falls outside every
typedef shape it reads), so `getpeername` is withdrawn
(`abi-unreadable-declaration`) in every `_GNU_SOURCE` unit, and `bind`,
`connect`, `sendto`, `recvfrom`, `accept`, `accept4` and `getsockname` are
undeclared. `strtoll`/`strtoull` are declared and withdrawn in every unit:
glibc writes `__extension__ extern long long int strtoll (…)`, and the
reader takes `__extension__` as a specifier word it cannot read.

**Probe: the call sites.** Fluent Bit's tree calls `connect` in
`flb_network.c` (`flb_dns_ares_connect`, `net_connect_sync`,
`net_connect_async`, the UDP and Unix paths), `plugins/out_forward/forward.c`,
`plugins/in_docker_events/docker_events.c` and monkey's `mk_socket.c`;
`bind` in `flb_net_bind`, `flb_net_bind_udp`, `flb_net_server_unix` and
`mk_socket_bind`; `accept4` in `flb_net_accept` and `mk_socket_accept`;
`recvfrom` in `flb_dns_ares_recvfrom` and `flb_io.c`; `sendto` in `flb_io.c`;
`getsockname` in `flb_downstream_worker.c` and `in_event_test`;
`getpeername` in `net_socket_get_peer_address` and monkey's
`mk_socket_ip_str`; `strtoll`/`strtoull` in about 30 functions across
`src/` and `plugins/` (the OpenTelemetry, HTTP client/server, parser,
config-format, `in_kmsg`, `in_disk`, `in_podman_metrics` and
`in_kubernetes_events` units). Most of those bodies have other blockers
(msgpack, SDS, upstream and event-loop calls).

**Expected.** The opt-in route moves **Unknown → Safe** only rows whose sole
blocker at the base is one of these calls: certainly the two c-ares
callbacks that only forward their arguments (`flb_dns_ares_connect`,
`flb_dns_ares_recvfrom`), `flb_net_bind_udp` and `flb_net_bind` (a bind,
a listen and `flb_error`), `net_socket_get_peer_address` (getpeername
un-withdrawn) and `mk_socket_accept` (`accept4`'s owned descriptor returned
to the caller). Further Unknown → Safe rows among the `strtoll`/`strtoull`
callers are possible where those calls were the last blocker; every such row
is credited in the report to the `__extension__` reading, and every socket
row to the reader widening (getpeername) or to a declaration (the seven new
names). An accepted descriptor a caller neither returns nor closes would
read as a provisional leak candidate (Unknown → Unsafe), which is never an
upstream defect claim; no such caller is expected in Fluent Bit's tree
(`flb_net_accept` and `mk_socket_accept` return it). No Safe → non-Safe
move. The system route's eight units call none of these functions: no row
moves.

```measure-prediction
route optin
move flb_network.c::flb_dns_ares_connect Unknown -> Safe
move flb_network.c::flb_dns_ares_recvfrom Unknown -> Safe
move flb_network.c::flb_net_bind_udp Unknown -> Safe
move flb_network.c::flb_net_bind Unknown -> Safe
move flb_network.c::net_socket_get_peer_address Unknown -> Safe
move mk_socket.c::mk_socket_accept Unknown -> Safe
route system
none
```
