# Card GATE-THROUGHPUT: provider-test package reuse and concurrent full-gate lanes

- **Branch:** `card/gate-throughput`
- **Base:** `fe5bb676505e8de33a9ad69a7a8df0eba7c89c7b`
- **Measured tip:** `21f5c64eb721b845c44f811ec9615ef67379759c`

## 1. Probe and diagnosis

From the full gate at `private/ci-fix-gates/full-4` (commit `3c2a20cb0`), `provider-test` took **5,936 s** out of ~7,450 s total, while `rust-suite` took 932 s, `provider-package-build` 414 s, and `python` 129 s. Inside `provider-test.log`, 14 integration test binaries under `providers/conformance/tests/` each took **402.8 s – 456.4 s** because each invoked `python3 providers/package.py build --output <temp> --target-dir providers/target/conformance-artifacts` (with `composed_five_providers.rs` calling it twice and `packages.rs` calling it four times).

To determine why `--target-dir` reuse did not make the second and subsequent builds cheap, we timed each phase of `providers/package.py build` on `fe5bb6765` under `gate_slot.py build`, once with a cold target directory and once immediately afterward reusing the same target directory (`private/probe-package-build/probe-results.json`, receipt `private/gate-slot/20261210T184640Z-221838-build.json`, exit 0):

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

## 2. Changes and soundness

### Part 1: build provider packages once and verify before reuse

- **`providers/package.py`**:
  - Factored `workspace_inputs(repo, env, skip)` and added `inputs_digest(files, rustc_version, repo)` (SHA-256 over repository-relative paths, file bytes, `providers/package.py`, `providers/contracts.py`, `providers/contract-load-path.json`, and `rustc -vV`). Because it reads only relative paths, file bytes, and `rustc -vV`, `packages.json` remains byte-identical across checkouts under `package.py reproduce`.
  - Recorded `"inputs_sha256"` in `packages.json`.
  - Added `verify_dir(directory)` (CLI `verify-dir <dir>`): fail-closed verification of a full built package directory — refuses symlinks, missing/malformed `packages.json`, `lock_sha256` mismatch against `providers/Cargo.lock`, `rustc` mismatch, `inputs_sha256` mismatch against the current source tree, plugin set mismatch against `templates()`, or any per-package `package.py verify` or index digest mismatch.
  - Added `ensure_shared(cache_dir, target_dir)` (CLI `ensure-shared --cache-dir ...`) and `inputs-hash`: acquires an exclusive `fcntl.flock` on `<cache-dir>/<inputs_hash>.lock`, verifies an existing `<cache-dir>/<inputs_hash>` (failing closed if invalid), or builds into `<cache-dir>/.staging-<inputs_hash>-<pid>`, verifies, and atomically renames into place. Never writes under `build/`.
- **`providers/conformance/src/shared_packages.rs` & `providers/conformance/src/lib.rs`**:
  - Added `shared_packages::verified_packages_dir()` (process-cached via `OnceLock`) and `resolve_packages_dir(env_override, cache_dir)` (directly unit-tested).
  - If `QCORE_PROVIDER_PACKAGES` is set, runs `package.py verify-dir` on it and panics fail-closed on any empty, missing, unverified, or stale directory — never falling back to building.
  - Otherwise calls `package.py ensure-shared` into `providers/target/conformance-packages`.
  - Added 4 fail-closed unit tests in `shared_packages::tests` (empty override, missing dir, missing `packages.json`, stale `inputs_sha256`), each asserting the fallback cache dir is never created.
- **14 conformance test files under `providers/conformance/tests/`**:
  - Replaced per-binary `package.py build` calls and teardown `remove_dir_all` deletions of the shared directory with `qcore_provider_conformance::shared_packages::verified_packages_dir()`. Every test assertion is unchanged.
  - Kept `packages.rs::real_packages_preserve_unknown_and_reject_mutations` building fresh with `package.py build` into its own temp dir (exercising `package.py build` end-to-end and performing in-place tamper mutations).
  - In `packages.rs::the_spawn_time_identity_recheck_is_measured_on_the_shipped_packages` (which removes and rewrites `provider` to test inode-replacement refusal), copied the verified package directory into a private temp directory by reading `contracts.json` (no `read_dir`, satisfying constraint 29) and `process_fixture::copy_executable(..., 0o755)` (satisfying constraint 16), then removed the private copy on exit.
  - Updated `scripts/gate_scope_walkers.json` to remove the now-stale `composed_five_providers.rs` `"providers"` literal entry.
- **`scripts/gate_scope.py`**:
  - Passes `QCORE_PROVIDER_PACKAGES=<out>/provider-packages` in `provider-test`'s environment so `provider-test` verifies and reuses the gate's own already-built and verified package directory.
- **`.github/workflows/ci.yml`**:
  - In `providers-test`, added one explicit step `python3 providers/package.py build --output "$RUNNER_TEMP/provider-packages"` before `scripts/run_provider_tests.py` and passed `QCORE_PROVIDER_PACKAGES: ${{ runner.temp }}/provider-packages` to `run_provider_tests.py`.
  - **Justification (per-shard single build vs `needs: providers-package` artifact):** Keeping `providers-test` independent of `providers-package` avoids serializing the 3 shards behind `providers-package`'s `package.py reproduce` (2x build) + `package.py checkers`, avoids cross-job artifact upload/download executable-bit stripping, and exercises the exact `QCORE_PROVIDER_PACKAGES` fail-closed verification path in CI. `timeout-minutes` left unchanged pending GHA measurements.

### Part 2: concurrent full-gate lanes in `scripts/gate_scope.py`

- Added `plan_lanes(steps, serial=False)`, `serialize_lanes(phases)`, `describe_lanes(phases)`, `--serial`, and phase-barrier concurrent execution in `run_steps(...)`.
- **Soundness proof from `scripts/gate_slot.py` and `docs/agents/validation.md`:**
  1. `preflight` (serial): `submodules`, `provider-lock`.
  2. `build-and-checks` (concurrent across 5 lanes, serial within each lane):
     - `root-lint` (`fmt`, `clippy*`, slot `build`): root `target/`.
     - `provider-build` (`provider-package-build` -> `provider-package-verify-all` -> `provider-package-verify`, slot `build` then `None`): `providers/target/packaging` + `<out>/provider-packages`.
     - `provider-lint` (`provider-fmt`, `provider-clippy`, slot `build`): `providers/target/`.
     - `lean` (`lean`, slot `lean`): `proof/.lake/`.
     - `python` (`python`, slot `None`): temp dirs + read-only `cargo metadata`/`git`.
     - Lock disjointness: `build` takes `build/admission` (shared) + `build/running` (shared) and no legacy lock; `lean` takes legacy lock (shared) + `lean/<n>` (exclusive) and no build lock; `None` takes no slot lock. No deadlock is possible. Cargo's own `.cargo-lock` serializes the brief root-target probe builds inside `provider-package-build` against root `clippy`.
  3. `rust-suite` (serial, alone): slot `rust-suite` (holds all `audit` and `short` slots; closes `build` during `EXCLUSIVE`). Never co-schedules with `provider-test`, any build, Lean, or Python.
  4. `provider-test` (serial, alone): slot `rust-suite --close-builds`. Runs strictly after `provider-package-build` + verification; never co-schedules with `rust-suite`, any build, Lean, or Python.
  5. `post-suite-probes` (serial): `probe-reevaluation_probe`, `probe-reevaluation_followup` (slot `build`), reusing `rust-suite`'s `test_config` units.
  - Any unrecognised future step name fails closed into a non-concurrent phase of its own.
- **Determinism:** `gate.json` retains `"schema": "quirin-gate-scope/1"`, identical per-step log paths, and canonical `steps_for()` step order regardless of lane completion order. Added additive `"execution"` and `"planned_lanes"` keys.
- Updated `docs/agents/validation.md` to document the lane phases, `--serial`, and `QCORE_PROVIDER_PACKAGES`.
- Added unit tests in `scripts/tests/test_gate_scope.py` (5 new tests covering `QCORE_PROVIDER_PACKAGES`, load-sensitive isolation, `--serial`, unknown-step fail-closed, and canonical record ordering under concurrent execution) and `scripts/tests/test_package_reproducible.py` (2 new tests covering `inputs_digest` and `verify_dir` refusals).

## 3. Before / after measurements

### Per-binary conformance timings (`full-4` before vs `private/gate-4` after)

| Test binary (`providers/conformance/`) | Tests | Before (`full-4`, s) | After (`gate-4`, s) | Speedup |
|---|---:|---:|---:|---:|
| `tests/call_use_capability.rs` | 2 | 416.67 | 3.45 | 120.8x |
| `tests/cleanup_replay_capability.rs` | 2 | 404.06 | 3.13 | 129.1x |
| `tests/cmetrics_unit.rs` | 1 | 402.79 | 1.51 | 266.7x |
| `tests/composed_five_providers.rs` | 2 | 433.34 | 22.73 | 19.1x |
| `tests/composition_capability.rs` | 2 | 406.14 | 3.38 | 120.2x |
| `tests/counter_effect.rs` | 1 | 406.46 | 3.36 | 121.0x |
| `tests/file_close_composition_capability.rs` | 2 | 410.79 | 8.23 | 49.9x |
| `tests/filesystem_chunk_close_composition_capability.rs` | 2 | 410.27 | 7.06 | 58.1x |
| `tests/memory_close_composition_capability.rs` | 2 | 408.64 | 3.74 | 109.3x |
| `tests/packages.rs` *(keeps 1 fresh `package.py build`)* | 6 | 456.40 | 440.48 | 1.0x |
| `tests/reactor_callback_capability.rs` | 2 | 409.13 | 2.33 | 175.6x |
| `tests/source_effect.rs` | 1 | 410.12 | 5.32 | 77.1x |
| `tests/teardown_capability.rs` | 2 | 407.87 | 3.24 | 125.9x |
| `tests/unsupported_close_composition_capability.rs` | 2 | 409.95 | 6.24 | 65.7x |
| **Subtotal (14 binaries)** | **29** | **5,792.63** | **514.20** | **11.3x** |
| **Whole `provider-test` step** | **215 -> 219** | **5,936.0** | **652.8** | **9.1x** |

Provider test counts in `gate-4`: **219 passed** (all 215 existing tests + 4 new `shared_packages::tests` unit tests), **0 failed**, **1 ignored**, **77 summaries**.

### Expected full-gate and CI times

- **Full gate on landing host:**
  - `full-4` (serial, before): ~7,450 s (~124 min): `provider-test` 5,936 s + `rust-suite` 932 s + `provider-package-build` 414 s + `python` 129 s + fmt/clippy/probes/verify ~39 s.
  - With `GATE-THROUGHPUT` (measured in `gate-4`):
    - `build-and-checks` (concurrent): `max(provider-build 421.8 s, python 129.3 s, root-lint 15.1 s, provider-lint 7.2 s, lean ~60–120 s)` = **~422 s** (saving ~152–270 s over serial).
    - `rust-suite`: **~900 s**.
    - `provider-test`: **~653 s** (saving ~5,283 s).
    - `post-suite-probes`: **~1 s**.
    - **Expected full-gate wall time: ~1,976 s (~33 min)** vs ~124 min before (**~3.7x faster**, ~91 min saved per landing).
- **CI (`providers-test`, 3 shards):**
  - Before: each shard ran 4–5 conformance binaries * ~405 s = ~27–34 min of redundant package builds alone, plus test compilation and execution.
  - After: each shard runs `package.py build` once (~7 min) and reuses it across all conformance binaries (~0.5–8 min; the shard with `packages.rs` pays one extra fresh build inside `real_packages_preserve_unknown_and_reject_mutations`). All 3 shards stay parallel with `providers-package`. Expected `providers-test` wall time drops by **~20–25 min per shard**.

## 4. Dry-run full-gate lane plan

Command:
`sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/gate_scope.py --plan --paths crates/qcore-core/src/lib.rs proof/QCore.lean providers/package.py --out private/full-lanes-plan` (exit 0; `private/full-lanes-plan/gate.json`):

```text
execution phases (5):
  preflight (serial): preflight=[submodules]
  build-and-checks (concurrent): root-lint=[fmt, clippy]; provider-build=[provider-package-build, provider-package-verify-all, provider-package-verify]; provider-lint=[provider-fmt, provider-clippy]; lean=[lean]; python=[python]
  rust-suite (serial): rust-suite=[rust-suite]
  provider-test (serial): provider-test=[provider-test]
  post-suite-probes (serial): probes=[probe-reevaluation_probe, probe-reevaluation_followup]
```

## 5. Gate runs

| Run | Commit | Exit | Summary | Log / gate.json |
|---|---|---:|---|---|
| Probe (`probe_package_build.py`) | `fe5bb6765` | 0 | cold 518.78 s (`contracts.py check` 490.75 s), warm 408.48 s (`contracts.py check` 406.76 s, `cargo build` 0.04 s) | `private/probe-package-build/probe-results.json` |
| `gate_scope.py --base fe5bb6765` (attempt 1) | `250705fad` | 1 | `rust-suite` 10,938/10,938 ok; failed `python` (2: spurious `"providers"` literal in `.expect()`, stale `INDEX.md`) and `provider-test` (teardown `remove_dir_all` deleted shared dir) | `private/gate/gate.json` |
| `gate_scope.py --base fe5bb6765` (attempt 2) | `afa73ebd6` | 1 | `python` 867/867 ok, `rust-suite` 10,938/10,938 ok; failed `provider-fmt` (2 blank lines) and `packages.rs` (2 sibling tests hit inode change from `the_spawn_time_identity_recheck` mutating shared `provider`) | `private/gate-2/gate.json` |
| `gate_scope.py --base fe5bb6765` (attempt 3) | `163dba928` | 1 | `rust-suite` 10,938/10,938 ok; failed `provider-clippy` (`copy_executable` missing mode arg) and `python` (`test_tracked_files` flagged `read_dir` in `packages.rs`) | `private/gate-3/gate.json` |
| **`gate_scope.py --base fe5bb6765` (final)** | **`21f5c64eb`** | **0** | **13/13 steps passed in 33m 0s**: `submodules` 0.0 s; `fmt` 5.3 s; `clippy` 9.8 s; `provider-fmt` 5.6 s; `provider-clippy` 1.6 s; `python` 129.3 s (867 passed, 0 failed); `provider-package-build` 420.8 s; `verify-all` 0.9 s; `verify` 0.1 s; `rust-suite` 899.1 s (742 units, 10,938 passed, 0 failed, 25 ignored, 788 summaries); `provider-test` 652.8 s (219 passed, 0 failed, 1 ignored, 77 summaries); `probe-reevaluation_probe` 0.1 s; `probe-reevaluation_followup` 0.5 s | `private/gate-4/gate.json` |

## 6. Follow-ups

1. **`contracts.py check` debug-profile elaboration (~407 s per `package.py build`):** Building the four contract-check probes (`provider_resource_views`, `contract_inventory`, `quirin-audit pin --verify-contracts`, `quirin-audit views --check`) with optimization (e.g. a release/opt-level profile) or combining redundant contract parses would cut `provider-package-build` (and `packages.rs`'s single fresh build) from ~410 s to well under 60 s, bringing the full gate below ~20 min.
2. **`quirin-provider-openssl::test::user_crate` (~90 s):** The next-largest single binary in `provider-test` after `packages.rs`; worth profiling separately if further provider-test reduction is desired.
