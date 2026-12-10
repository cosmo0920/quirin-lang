# Card GATE-THROUGHPUT: provider-test package reuse and concurrent full-gate lanes

## 1. Probe and diagnosis

From the full gate at `private/ci-fix-gates/full-4` (commit `3c2a20cb0`), `provider-test` took **5,936 s** out of the full gate's ~7,450 s total, while `rust-suite` took 932 s, `provider-package-build` 414 s, and `python` 129 s. Inside `provider-test.log`, 14 integration test binaries under `providers/conformance/tests/` each took **402.8 s – 456.4 s** because each invoked `python3 providers/package.py build --output <temp> --target-dir providers/target/conformance-artifacts` (with `composed_five_providers.rs` calling it twice and `packages.rs` calling it four times).

To determine why `--target-dir` reuse did not make the second and subsequent builds cheap, we timed each phase of `providers/package.py build` on this worktree (`fe5bb6765`) under `gate_slot.py build`, once with a cold target directory and once immediately afterward reusing the same target directory (`private/probe-package-build/probe-results.json`, receipt `private/gate-slot/20261210T184640Z-221838-build.json`, exit 0):

| Phase inside `package.py build` | Cold target-dir (s) | Warm target-dir (s) | Share of warm build |
|---|---:|---:|---:|
| `contracts.py check` | 490.75 | 406.76 | 99.58% |
| `rustc_identity` | 0.02 | 0.02 | 0.00% |
| `stage` | 0.16 | 0.13 | 0.03% |
| `cargo build --release` (5 provider binaries) | 26.24 | 0.04 | 0.01% |
| Copy package files | 0.02 | 0.02 | 0.00% |
| `verify` (5 packages) | 0.64 | 0.60 | 0.15% |
| `archive` (5 `.tar.gz`) | 0.95 | 0.93 | 0.23% |
| **Total** | **518.78** | **408.48** | **100.00%** |

Per-package `verify` times (warm): `qcore.chunkio` 0.08 s, `qcore.libevent` 0.08 s, `qcore.librdkafka` 0.28 s, `qcore.cmetrics` 0.09 s, `qcore.ctraces` 0.07 s (total 0.60 s).

### Why `--target-dir` reuse did not help

`--target-dir providers/target/conformance-artifacts` caches only the release build of the five provider executables, which drops from 26.24 s (cold) to **0.04 s** (warm). It does **not** cache `providers/contracts.py check`, which runs unconditionally at the start of every `package.py build` invocation and executes four debug-profile root-workspace Rust probes (`provider_resource_views`, `contract_inventory`, `quirin-audit pin --verify-contracts`, `quirin-audit views --check`) plus `source_extension_modes` over the contract corpus. Even with a warm root `target/` (avoiding the ~84 s cold probe compilation), those debug-mode contract elaboration runs take **~406.8 s** every time — matching the ~405–410 s per binary observed in `full-4`.

In `full-4`, `provider-package-build` already ran `contracts.py check`, built the five packages, and verified all five (`provider-package-verify-all` + `provider-package-verify`) before `provider-test` started. Reusing the verified package directory across conformance binaries eliminates 13+ redundant ~408 s builds in `provider-test` (and 4–5 redundant builds per shard in CI's `providers-test` job).

*(Implementation, measurements, and gate records will be appended after implementation.)*
