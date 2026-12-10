# Card TEST-ARCH-4-MANIFEST-RELATIONS: Relations Instead of Literals (Plan §2.4 Rows 1–6)

- **Branch:** `card/test-arch-4-manifest-relations`
- **Base:** `3c2a20cb089fec8d5f28471b9b185ceb5c0fe15c`
- **Measured tip:** `a136fc52d6c88831d9b1ac34cb582578ca578391`
- **Scope:** Tests and test tooling only (no production behaviour change, no CI or push-policy change). Plan §2.4 rows 1–6; row 7 (matrix Lean count) is Card 5 and untouched.

## Increment paragraph

**`TEST-ARCH-4-MANIFEST-RELATIONS` (2026-12-11).** Replaced fragile hardcoded crate lists, section counts, and unguarded static relation checks across six test and manifest sites (plan §2.4 rows 1–6) with structural relations derived from owning manifests, each paired with a fail-closed drift self-test: `libc_gap_declarations.rs` derives `W43-LIBC-ABI-READER-SHAPES` names from `socket.qv` and relates them to `quirin-provider-libc/contract-inventory.lock` and `READER_SHAPES_CALLERS`; `providers/contracts.py` derives `contract/corpus.json` roots canonically from `providers/contract-load-path.json` on `sync` and fails closed on drift on `check`; `contract_inherit_adoption.rs` and `contract_inherit_qcore_provider.rs` relate loaded crates, derived namespaces, and dependencies to `contract-load-path.json` and assert zero overlap with `user-crates-load-path.json`; `quirin-provider-shared/src/lib.rs` partitions executable (`bin`) and linked library (`lib`) crates from `providers/` Cargo manifests instead of a 3-element literal; `current_cli.rs` partitions `library-providers.json` scopes dynamically against both load-path manifests and asserts shipped transitive closures plus fail-closed refusal of user-crate scopes against `contract-load-path.json` alone; and `crates/qcore-contract/tests/contract_views.rs` plus `providers/contracts.py` assert that every `REGISTERED_RELATIONS` and `contract-views.lock` module belongs to an active `contract-load-path.json` crate, naming stale relations and retired user-load-path crates on failure. Zero verdict movements; scoped card gate passed 14/14 steps (9,410 root Rust tests, 216 provider tests, 864 Python tests, 0 failed), `providers/contracts.py check` exited 0, Windows-target Clippy (`x86_64-pc-windows-msvc`) exited 0, and LLP64 fixture scan counted 0 hazards. [Report](docs/reports/test-arch-4-manifest-relations/README.md).

## What changed

1. **Row 1 — `crates/qcore-c-gateway/tests/libc_gap_declarations.rs`:**
   - Removed the hardcoded `READER_SHAPES_DECLARED: [&str; 8]` array and numeric count in the test name (`..._eight_names` -> `the_reader_shapes_section_agrees_with_inventory_lock_and_callers`).
   - Added compile-time `include_str!` of `providers/quirin-provider-libc/contract-inventory.lock` and pure relation helpers (`reader_shapes_section_names`, `socket_inventory_lock_names`, `check_reader_shapes_relations`) asserting every `extern fn` under `READER_SHAPES_SECTION` in `socket.qv` is locked in `contract-inventory.lock` and has a matching `c_<name>` caller in `READER_SHAPES_CALLERS`.
   - Updated the `_GNU_SOURCE` admission and withdrawal tests to iterate over the derived names.
2. **Row 2 — `providers/contracts.py`, `contract/corpus.json`, `scripts/tests/test_contract_corpus.py`:**
   - Added `corpus_index_document` and `maintain_corpus_index` to `providers/contracts.py`, wired into `main()` so `sync` writes `contract/corpus.json` directly from `contract-load-path.json` in canonical sorted order and `check` fails closed on missing, extra, or out-of-order roots.
   - Regenerated `contract/corpus.json` in canonical sorted order (ordering-only diff; same 10 roots).
   - Added `test_corpus_index_roots_equal_contract_load_path` and `test_maintain_corpus_index_syncs_and_refuses_drift` in `scripts/tests/test_contract_corpus.py`.
3. **Row 3 — `compiler/tests/contract_inherit_adoption.rs` & `compiler/tests/contract_inherit_qcore_provider.rs`:**
   - Replaced the hardcoded 10-element shipped crate arrays and 3-element `(name, namespace)` literal table with manifest-driven relation checks against `providers/contract-load-path.json` and `providers/user-crates-load-path.json` (including its composed `includes` settings manifests).
   - Asserts loaded crate set == manifest crate set, `derive_contract_namespace(name) == record.namespace`, zero overlap with `user-crates-load-path.json`, and executable `qcore-provider-*` dependency/published invariants. Preserves all existing `QI014` fail-closed tests.
4. **Row 4 — `providers/quirin-provider-shared/src/lib.rs`:**
   - Replaced the hardcoded 3-element `executables` literal array with `classify_provider_crate` and `partition_load_path_crates`, deriving the `Bin` vs `Lib` partition from `providers/Cargo.toml` membership and each crate's `Cargo.toml` / `src/lib.rs` / `src/main.rs` layout.
   - Note: `crates/qcore-contract/src/load_path_manifest.rs::CrateRecord` uses `#[serde(deny_unknown_fields)]`, so deriving the partition from Cargo manifests (as offered in plan §2.4 row 4) avoids any production code or schema change while remaining fail-closed.
5. **Row 5 — `crates/qcore-audit/tests/current_cli.rs`:**
   - Replaced hardcoded `.remove("cmetrics")` / `.remove("ctraces")` and the literal `library_closure` vector in `library_providers_resolve_dependent_library_closure_and_refuse_cycles_or_missing_libraries` with `partition_shipped_and_user_scopes` and `expected_transitive_closure` reading `providers/contract-load-path.json` and `providers/user-crates-load-path.json`.
   - Asserts (a) every shipped scope's resolved closure equals the dynamically computed transitive closure over shipped scopes, (b) `chunkio` module count < `fluent_bit` module count, and (c) every user-only scope fails closed when resolved against `contract-load-path.json` alone.
6. **Row 6 — `crates/qcore-contract/tests/contract_views.rs`, `providers/contracts.py`, `scripts/tests/test_contract_corpus.py`:**
   - Added `every_registered_relation_module_belongs_to_an_active_load_path_crate` to the existing `crates/qcore-contract/tests/contract_views.rs` test binary (no new root test binary added), checking every `detailed` and `view` module in `REGISTERED_RELATIONS` against `providers/contract-load-path.json` and naming the stale relation and retired `user-crates-load-path.json` crate on failure.
   - Added `check_views_lock_on_active_load_path` to `providers/contracts.py` (wired into `main()`) and a unit test in `scripts/tests/test_contract_corpus.py`.

## Parity evidence (before vs after sets on base `3c2a20cb0`)

| Row | Site | Before (literal set) | After (derived set on base) | Parity |
|---|---|---|---|---|
| 1 | `libc_gap_declarations.rs` (`READER_SHAPES_SECTION`) | `["accept", "accept4", "bind", "connect", "getsockname", "inet_pton", "recvfrom", "sendto"]` (8 names) | `["accept", "accept4", "bind", "connect", "getsockname", "inet_pton", "recvfrom", "sendto"]` (8 names) | Identical |
| 2 | `contract/corpus.json` (`roots`) | 10 roots (historical insertion order: `shared`, `libc`, `cfl`, `mpack`, `msgpack`, `fluent-bit`, `chunkio`, `libevent`, `librdkafka`, `fluent-otel-proto`) | Identical 10 roots in canonical sorted `contract-load-path.json` order (`qcore-provider-{chunkio,libevent,librdkafka}`, `quirin-provider-{cfl,fluent-bit,fluent-otel-proto,libc,mpack,msgpack,shared}`) | Identical set (ordering-only diff below) |
| 3 | `contract_inherit_adoption.rs` & `contract_inherit_qcore_provider.rs` | 10 shipped crates; 3 `qcore-provider-*` tuples `(chunkio, libevent, librdkafka)` | Same 10 shipped crates; same 3 `qcore-provider-*` crates with derived namespaces; 0 overlap with 11 user crates (`user-crates-load-path.json` + 7 composed `includes`) | Identical |
| 4 | `quirin-provider-shared/src/lib.rs` | 3 hardcoded executables (`qcore-provider-{chunkio,libevent,librdkafka}`), 7 linked libs | 3 `Bin` crates (`qcore-provider-{chunkio,libevent,librdkafka}`), 7 `Lib` crates (`quirin-provider-{cfl,fluent-bit,fluent-otel-proto,libc,mpack,msgpack,shared}`) | Identical |
| 5 | `crates/qcore-audit/tests/current_cli.rs` | Shipped scopes: `["chunkio", "fluent_bit", "librdkafka", "monkey-libevent"]`; `fluent_bit` closure: `["fluent_bit", "chunkio", "librdkafka", "monkey-libevent"]`; removed: `["cmetrics", "ctraces"]` | Shipped scopes: `["chunkio", "fluent_bit", "librdkafka", "monkey-libevent"]`; `fluent_bit` closure: `["fluent_bit", "chunkio", "librdkafka", "monkey-libevent"]`; user-only scopes: `["cmetrics", "ctraces"]` | Identical |
| 6 | `contract_views.rs` & `providers/contracts.py` | Unchecked static `REGISTERED_RELATIONS` / `contract-views.lock` | All 72 checked relations' `detailed` and `view` modules resolve to active `contract-load-path.json` crates | Additive guard (0 regressions) |

Exact `contract/corpus.json` diff (ordering-only):

```diff
   "roots": [
-    "../providers/quirin-provider-shared/contracts",
-    "../providers/quirin-provider-libc/contracts",
-    "../providers/quirin-provider-cfl/contracts",
-    "../providers/quirin-provider-mpack/contracts",
-    "../providers/quirin-provider-msgpack/contracts",
-    "../providers/quirin-provider-fluent-bit/contracts",
     "../providers/qcore-provider-chunkio/contracts",
     "../providers/qcore-provider-libevent/contracts",
     "../providers/qcore-provider-librdkafka/contracts",
-    "../providers/quirin-provider-fluent-otel-proto/contracts"
+    "../providers/quirin-provider-cfl/contracts",
+    "../providers/quirin-provider-fluent-bit/contracts",
+    "../providers/quirin-provider-fluent-otel-proto/contracts",
+    "../providers/quirin-provider-libc/contracts",
+    "../providers/quirin-provider-mpack/contracts",
+    "../providers/quirin-provider-msgpack/contracts",
+    "../providers/quirin-provider-shared/contracts"
   ]
```

## Fail-closed self-tests

| Row | Self-test | Drift simulated & proven failure |
|---|---|---|
| 1 | `libc_gap_declarations::reader_shapes_relation_refuses_missing_caller_or_unlocked_declaration` | (1) Appending `extern fn fake_sock_op` without a lock entry fails naming `fake_sock_op` and `contract-inventory.lock`; (2) adding it to lock without `c_fake_sock_op` fails naming `c_fake_sock_op`; (3) missing section marker fails naming `READER_SHAPES_SECTION`. |
| 2 | `test_contract_corpus.py::test_maintain_corpus_index_syncs_and_refuses_drift` | `sync` writes canonical `corpus.json` and `check` passes; dropping a root (`missing roots`), adding an extra root (`extra roots`), or reversing root order (`canonical contract-load-path.json order`) all raise `ValueError`. |
| 3 | `contract_inherit_adoption::shipped_load_path_relation_refuses_overlap_or_mismatch`, `contract_inherit_qcore_provider::qcore_provider_relation_refuses_bad_namespace_or_user_overlap` | Overlap with `user-crates-load-path.json`, mismatched crate set, or wrong derived namespace all fail closed naming the offending crate. |
| 4 | `quirin_provider_shared::tests::manifest_partition_refuses_unlinked_library_or_unknown_crate` | Omitting a `Lib` crate from `linked_names` fails naming `quirin-provider-shared`; injecting an unknown crate fails naming `quirin-provider-ghost`. |
| 5 | `current_cli::library_providers_resolve_dependent_library_closure_and_refuse_cycles_or_missing_libraries` | Requesting user-only scopes (`cmetrics`, `ctraces`) against `contract-load-path.json` alone fails closed (`not on the contract load path`); injecting a phantom provider crate `quirin-provider-nonexistent` fails closed naming it. |
| 6 | `contract_views::registered_relation_active_load_path_check_refuses_retired_or_missing_module`, `test_contract_corpus.py::test_check_views_lock_on_active_load_path_refuses_retired_crate` | Injecting retired `cmetrics` (`cmt_metric_set`, `cmetrics/metric_setters.qv`) fails closed naming both the stale relation and retired crate `quirin-provider-cmetrics`; injecting a nonexistent module fails naming `ghost_fn` and `ghost/missing.qv`. |

## Gate evidence

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `python3 -m unittest scripts/tests/test_contract_corpus.py` | 0 | 12 tests, 0 failed | task-87 |
| `python3 -m unittest scripts/tests/test_gate_scope_census.py` | 0 | 5 tests, 0 failed | sync |
| `llp64_fixture_scan.py` (5 changed Rust test files) | 0 | 0 counted, 1 found (`llp64-scan: allow`) | sync |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-shared` | 0 | 64 passed, 0 failed | `private/gate-slot/20261210T181635Z-3831980-build.json` |
| `cargo test -p qcore-contract --test contract_views` | 0 | 25 passed, 0 failed | `private/gate-slot/20261210T181625Z-3831964-build.json` |
| `cargo test -p qcore-c-gateway --test libc_gap_declarations` | 0 | 16 passed, 0 failed | `private/gate-slot/20261210T181954Z-3906427-build.json` |
| `cargo test -p qcore-compiler --test contract_inherit_adoption --test contract_inherit_qcore_provider` | 0 | 10 + 10 passed, 0 failed | `private/gate-slot/20261210T182101Z-3913706-build.json` |
| `cargo test -p qcore-audit --test current_cli library_providers_resolve_dependent_library_closure` | 0 | 1 passed, 0 failed (18 filtered) | `private/gate-slot/20261210T182146Z-3916253-build.json` |
| `python3 providers/contracts.py check` | 0 | `corpus_roots: 10`, `views_active_relations: 72`, `total_contracts: 110` | `private/gate-slot/20261210T182218Z-3917809-build.json` |
| `cargo clippy --target x86_64-pc-windows-msvc` (changed root test targets, `-D warnings`) | 0 | 0 warnings | `private/gate-slot/20261210T183233Z-4176938-build.json` |
| `cargo clippy --manifest-path providers/Cargo.toml --target x86_64-pc-windows-msvc -p quirin-provider-shared --all-targets -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261210T183243Z-4177543-build.json` |
| `python3 scripts/gate_scope.py --base 3c2a20cb0 --out private/gate-ta4` | 0 | **14/14 steps passed**: `submodules` (1), `fmt`, `clippy` (root + measure), `rust-suite` (693 units, 724 summaries, **9,410 passed, 0 failed**, 24 ignored, 152 filtered), `probe-reevaluation_probe`, `probe-reevaluation_followup`, `python` (**864 tests**, 0 skipped), `provider-package-build`, `provider-package-verify-all`, `provider-package-verify`, `provider-test` (77 summaries, **216 passed, 0 failed**, 1 ignored), `provider-fmt`, `provider-clippy` | `private/gate-ta4/gate.json` |

## Files likely to conflict

- `providers/contracts.py` (if another card adds a new check step to `main()`)
- `contract/corpus.json` (if another card adds/removes a shipped provider crate — resolve by rerunning `python3 providers/contracts.py sync`)
- `docs/reports/INDEX.md` (generated by `python3 scripts/build_docs_index.py`; resolve by rerunning it)

## Follow-ups

- Plan §2.4 row 7 (`test_build_matrix_sections.py` Lean count relation and landing-gate exact-equality gating) is scoped to Card 5 (`card/test-arch-5-matrix-lean-and-parity`).
