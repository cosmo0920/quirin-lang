# ADDRINFO-RESOURCE-KIND: address lists have their own resource kind

Base `8d1b6b17a`. Follow-up registered by
[FIX-WIN-UCRT-GATE](../fix-win-ucrt-gate/README.md).

## State at the base

The kind itself was already on main. `d4dfa8f5e` (2026-12-19) added
`ResourceKind::AddrInfo`, the loader's placement rule for return-code
dispositions, the Lean kind and both `resource_kind(res, addrinfo)` clauses in
`libc/socket.qv`; [FIX-MAIN-TESTS](../fix-main-tests/README.md) resynced the
pins. The matrix entry stayed open, and three things were missing:

1. `descriptor_contract_binding::observed_kind` mapped `addrinfo` to no
   recorded kind, so `freeaddrinfo` was still refused.
2. The binding looked callees up in the function map only. `getaddrinfo` is
   declared by return code, which that map does not hold, so its recorded
   executions were profiled as if undeclared: a silent pass, against the
   module's own rule that a shape it cannot check is an error.
3. No test ran the production declarations in the gateway, and the contract
   specification and the grammar did not list the kind.

`socket.qv` and `contract_loader.rs` are unchanged by this card.

## What changed

- `crates/qcore-contract/src/descriptor_contract_binding.rs`: `addrinfo`
  binds the recorder's `addrinfo` identity. A relational declaration is read
  at the disposition its recorded result selects; when none decides (a
  withdrawn disposition), the binding errors. A nonnull out slot must receive
  exactly one nonnull, not yet live identity of its kind. A heap, nullable or
  descriptor out slot is an error.
- `crates/qcore-contract/tests/unit/descriptor_contract_binding.rs`: every
  binding test, the pinned real runs included, loads the whole `socket.qv`.
  `the_address_lookup_section_is_refused` is replaced by positive and negative
  controls.
- `crates/qcore-contract/tests/resource_kinds_cg25.rs`: the loader's placement
  rule for a kind on a return-code disposition, both ways.
- `crates/qcore-c-gateway/tests/addrinfo_custody.rs` (new, locked): 16 bodies
  over the production `libc/socket.qv` and `libc/memory.qv`.
- `proof/QCore/DescriptorOutBinding.lean` (new, audited) and
  `descriptor_out_binding.vectors.json`.
- Contract specification C04.6, the implemented grammar and gateway rule 11v
  (8) name the kind.

## Controls

Failing at the base and passing now (`descriptor_contract_binding::tests`):
`pinned_real_runs_contradict_no_landed_contract` and
`pinned_address_lookups_bind_to_the_whole_socket_module` (base error:
`record 80: freeaddrinfo: a addrinfo release cannot be bound to descriptor
records`), `an_address_lookup_that_breaks_its_exit_class_contradicts`,
`an_address_list_release_binds_to_its_own_kind` and
`an_unbindable_exit_class_is_an_error`. Bound now: 2 lookups (one failing) and
1 release in `probe_libc.jsonl`, 2 and 2 in `monkey_bind_in_use.jsonl`; no
contradiction.

Gateway, over the production modules:

| Body | Verdict |
|---|---|
| `getaddrinfo`, test, `freeaddrinfo` (two spellings) | Safe |
| `free` of a `getaddrinfo` list | Unsafe, `addrinfo<-heap` |
| `freeaddrinfo` of a `malloc` result | Unsafe, `heap<-addrinfo` |
| the list is never released | Unsafe, leak |
| the list is released twice | Unsafe, double release |
| the failure return owns nothing | Safe |
| `freeaddrinfo` on the failure edge; untested status | Unknown |

`without_the_kind_both_mismatched_releases_are_accepted` removes the two kind
clauses and shows both mismatches verifying `Safe`, so the kind alone refuses
them.

## Other declarations of the same shape

| Declaration | Object | Action |
|---|---|---|
| `flb_net_getaddrinfo` (`fluent_bit/flb_network.qv`) | writes `*res`; states no custody | none |
| `flb_net_translate_ares_addrinfo` (same) | list of `flb_calloc`/`flb_malloc` nodes | heap is right |
| `flb_net_free_translated_addrinfo` (same; on main in `b92dbc4de`, after this base) | frees those nodes with `flb_free` | heap is right |

Nothing else under `providers/` or `contract/` declares one, at the base or at
`b92dbc4de`: `mk_socket.qv` and `flb_file.qv` only mention the calls in
comments, `win32/winsock2.qv` leaves both names to `socket.qv`, and c-ares,
librdkafka and libmaxminddb have no such declaration.

`flb_net_tcp_connect` releases one variable with either
`flb_net_free_translated_addrinfo` or `freeaddrinfo`, chosen by
`use_async_dns`. The analysis does not correlate the flag, so this caller was
the risk. The suite pins that shape two ways, a heap-or-libc and a
null-or-libc choice, and static wrappers that return, release or store a libc
list. All seven are `Unknown` with no kind mismatch.

## Lean

`QCore.DescriptorOutBinding`: `observed_kind_is_injective` (no recorded
identity binds two declared kinds), `only_addrinfo_binds_an_address_list` (the
heap kind does not), `a_bound_out_slot_received_one_identity`,
`an_out_slot_of_another_kind_is_not_bound`,
`the_recorded_result_selects_its_class`, `a_failed_lookup_owns_nothing`,
`a_successful_lookup_delivers_one_list`,
`a_delivered_list_is_released_only_as_an_address_list`. The kind table (one
row per declared kind) and the out-slot decision are bound to Rust by shared
decision vectors. The gateway direction was already audited
(`QCore.ResourceKinds.freeing_an_addrinfo_is_a_candidate`,
`freeaddrinfo_on_heap_is_a_candidate`).

## Production units

`quirin-audit current` over the six files at Fluent Bit `1a9b0d532` that call
either function ([run/selection.json](run/selection.json); 7 units, since
`flb_network.c` has two configurations; 262 function rows). One release binary,
three provider trees:

| Providers | Safe | Unknown | Unsafe | Kind mismatches |
|---|---|---|---|---|
| base `8d1b6b17a` (`addrinfo`) | 101 | 159 | 2 | 0 |
| base without the two kind clauses (heap) | 101 | 159 | 2 | 0 |
| `b92dbc4de` (adds `flb_net_free_translated_addrinfo`) | 101 | 159 | 2 | 0 |

No row changes status in any tree, and no diagnostic differs between the kind
and the heap tree. 20 rows consult the pair. `flb_net_tcp_connect` stays
Unknown, also with the wave AF release declared. The two Unsafe rows are
provisional leak candidates of ordinary heap objects (`get_http_auth_header`,
`kube_meta.c:195`; `mk_net_conn_create`, `mk_net.c:247`), the same in all three
trees; neither is an address list, and neither is an upstream finding.

Other callers in the prepared sources (tests, tools, WAMR, nghttp2, mbedtls)
are outside the selection and were not measured.

## Gate

Scoped gate at `69a73cf38`: fmt 0, clippy 0, Lean 0 (734 audits), both probes
0, Python 1 (939 tests, 4 failed), Rust suite 101 (12,338 passed, 6 failed, 27
ignored). Every failure is on the batch's list of failures already present at
the base: `verdict_lock_matches` in `cg22_callback_open_actuals`,
`onigmo_user_crate_fixtures`, `openssl_nonnull_argument_premise`,
`retention_descriptor` and `source_review_unknown_sweep`;
`bounds_contract::the_reserved_spellings_are_unused_by_tracked_contracts`;
three tests of `test_gateway_verdicts` and
`test_the_census_covers_the_suite`. Windows-target Clippy on `qcore-contract`
and `qcore-c-gateway`: 0. LLP64 fixture scan: 0.

## Findings

- Comments in `libc/socket.qv` (two passages before the address lookup
  section) and `libc/stream_path_helpers.qv` still say `getaddrinfo` and
  `freeaddrinfo` are undeclared and that no `addrinfo` kind exists. Correcting
  them changes module digests pinned by several verdict locks, so it is left
  as follow-up ADDRINFO-STALE-MODULE-COMMENTS.
