# FIX-MAIN-TESTS: main's suites pass again after the owner's ADDRINFO commits

Base `fa9134b1e`. The owner pushed three commits after the last landing:
`2f25d035c` (canonical LF SHA-256 in `providers/contracts.py`), `d4dfa8f5e`
(DECLSPEC-PREFIX-PAREN-SKIP, LLP64 `__stdcall` gating and
ADDRINFO-RESOURCE-KIND) and `fa9134b1e` (rustfmt). The full gate on
`fa9134b1e` failed in the Rust suite (6 tests) and in the provider package
steps. Python (938), Lean (704 audits), fmt, clippy and both reevaluation
probes passed.

Every failure traces to one change: `d4dfa8f5e` added
`ensures normal resource_kind(res, addrinfo);` to `getaddrinfo` and
`freeaddrinfo` in `providers/quirin-provider-libc/contracts/libc/socket.qv`.
No code was changed. No verdict moved, and nothing moved toward `Safe`.

## Failures

| Failure | Cause | Class | Action |
|---|---|---|---|
| `providers/contracts.py check`: stale `contract-inventory.lock` (libc/socket.qv `sha256`) | The committed lock records a socket.qv hash that does not match the committed file; the file's comment changed after the owner's sync. Counts, kinds and the `contracts.lock` per-function hashes were already right | (a) pin | `providers/contracts.py sync`; the diff is that one `sha256` line |
| `qcore-compiler` `qcore_contract_corpus::every_contract_inventory_lock_equals_its_tree` | Same stale lock | (a) pin | Fixed by the sync |
| `provider-package-build`, `provider-package-verify-all`, `provider-package-verify` | `package.py build` runs `contracts.py check` first | cascade | Fixed by the sync |
| `provider-test` `call_use_capability::real_package_proposes_call_use_readings_without_admitting_false_contracts` | The package directory was never built, and the test refuses to fall back | cascade | Fixed by the sync |
| `qcore-contract` lib `descriptor_contract_binding::tests::the_address_lookup_section_is_refused` | `freeaddrinfo`'s released parameter now has the kind `addrinfo` instead of the default `heap`. The binding still refuses it, because `observed_kind(AddrInfo)` is `None`. Only the kind word in the error changed | (a) pin | Expected text changed to `a addrinfo release cannot be bound`. The refusal is unchanged |
| `verdict_lock_matches` in `libc_gap_declarations` (86 cases), `bare_connective_null_leaf` (13), `loop_null_store_after_release` (16) and `scalar_flag_loop_replay` (6) | These suites load socket.qv, so the recorded contract-set hash moved | (a) pin | `gateway_verdicts.py sync --suite <s>`. The diff is 121 `contracts_sha256` lines; no verdict, reason or input changed |

## Fail-closed check

The verdict-lock diffs contain only `contracts_sha256` changes. The
address-lookup test still expects an error. No `Unknown` or `Pending` became
`Safe`.
