# FQ-08: LIBEVENT-CORE-PROFILE-CONTRACT-SPELLING

Card FQ-08 (follow-up queue, batch C; triaged by
[FT-4](../ft-4-followup-triage/README.md), row 28, effort S). Base
`56f0bf31b`; the fix and its tests are `021b053df`. Source of the follow-up:
[LIBEVENT-CORE-CENSUS-GUARD-CORRELATION](../archive/language-and-tooling/libevent-core-census-guard-correlation/README.md).

## Increment

The increment paragraph is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

At the base the follow-up was still open as worded:
`contract/profiles/libevent-core/contracts.json` listed
`libevent_memory.qcore`. That is the only profile `contracts.json` in the
tree. `f4018a925` renamed the module to `.qv` and edited other profile files,
but it missed this one. No test loaded the manifest, so nothing failed.

## What changed

* `contract/profiles/libevent-core/contracts.json`: the module is now
  `libevent_memory.qv`. The file is byte-identical (`6e91d799…`) to the
  corrected per-run copy the earlier card measured with. Its
  [digests.txt](../archive/language-and-tooling/libevent-core-census-guard-correlation/artifacts/digests.txt)
  records the same hash for `runs/base-3/libevent-core/contracts.json`.
* `compiler/tests/profile_loader.rs`, two tests:
  * `every_bound_resource_contract_manifest_loads_as_committed`. It finds
    every profile through the git index (`tests/support/tracked_files.rs`,
    not a working-tree walk) and loads each with `load_profile_directory`.
    Every profile that binds a `resource_contract_manifest` must load through
    `load_resource_contract_manifest` exactly as committed. For libevent-core,
    the five `event_mm_*` contracts must be declared. The set of bound
    profiles is pinned to chunkio-core, cmetrics-counter, fluent-bit and
    libevent-core, so the check cannot pass by finding nothing.
  * `a_manifest_naming_the_retired_qcore_spelling_refuses` is the negative
    control. A scratch copy whose manifest names `libevent_memory.qcore`
    makes the whole load fail, and the error names the missing module.
    Restoring the one name makes the same scratch manifest load.

There is no change under `crates/*/src` or `compiler/src`, and no Lean,
provider contract, lock, rule or pinned-verdict change. The change fixes a
data path and adds no semantics, so it has no Lean parity obligation. Some
historical reports' frozen input manifests record the old file's digest
(`cd2ea1cb…`). Those are evidence of their own runs and nothing checks them
against the tree, so they are left as they are (constraint 21).

**Mutation.** I set the profile back to `.qcore` and ran
`cargo test -p qcore-compiler --test profile_loader every_bound`. It exited
101 with `libevent_memory.qcore: No such file or directory (os error 2)`.
After the bytes were restored, the full test file passed (20 of 20). The
mutation was measured once; the log is `private/logs/profile_loader-mutant.log`.

## The route as committed

The steps (logs under `private/`):

1. `cargo build --release --locked -p qcore-audit -p quirin-audit-plugin-libevent`.
2. `target/release/quirin-audit --plugin-path target/release --output private/libevent-prep libevent prepare`
   with LLVM 21 `clang`/`clang++` (exit 0; 55-entry compile database).
3. `target/release/quirin-audit private/libevent-prep/libevent-clang-build/libevent-core-audit.json.config`
   in an `audit` gate slot (`--memory-budget 7G`). The configuration is the
   one the plugin generated, with `profile_directory` set to the committed
   `contract/profiles/libevent-core`. Exit 0, 36 s, peak RSS 283 MiB.

Before the fix this step stopped at once with
`audit rejected: …/libevent_memory.qcore: No such file or directory`.
[run-summary.json](artifacts/run-summary.json) holds the per-unit figures
and the digests of the binaries, inputs and report files.

| | 0f6e17118 (earlier card, corrected copy) | 021b053df (this card, as committed) |
|---|---|---|
| units (Safe / Pending / prov. Unsafe / Unknown) | 0 / 0 / 0 / 21 | 0 / 0 / 0 / 21 |
| unit reason codes | 18 `contract-pin-mismatch` | 18 `contract-pin-mismatch`, 2 `unsupported-syntax`, 1 `incomplete-obligation-coverage` |
| function rows (Safe / Pending / Unknown) | 80 / 2 / 596 | 85 / 2 / 591 |
| refused enumerations | 0 | 0 |
| `absent_from_raw_scan` | 21 | 21 |
| denominator / `not_projected` | 729 / 51 | 729 / 51 |

**The 18 `contract-pin-mismatch` units are now explained.** The earlier card
observed them but did not investigate. The `.assumptions.json` sidecar's
`contract_revision.pin_mismatches` lists all five `event_mm_*` contracts as
`not-in-force` with reason `no-lock`: "no contracts.lock covers
`…/contract/profiles/libevent-core/libevent_memory.qv`". As a result 110
call sites are held (`free` 72, `calloc` 17, `malloc` 11, `realloc` 8,
`strdup` 2), and the route never applies its own contracts. This is the
correct fail-closed behaviour of W45-CONTRACT-REVISION-MODE. Fixing it means
giving the module a reviewed lock, which changes contract identity and is
outside this card. It is registered as LIBEVENT-CORE-MEMORY-CONTRACTS-NO-LOCK.

**Drift since 0f6e17118 (finding, not attributed).** Five function rows are
Safe now that were Unknown in the earlier card's tip run. Of the earlier
card's per-unit figures, `buffer.c` went from 6 to 8 Safe, and
`bufferevent_sock.c` is unchanged at 1 Safe and 20 Unknown. This card's
change cannot reach any verdict, because it touches no compiled source and
only lets the route load. The two runs are 2,334 commits apart, and the
earlier per-row report was pruned, so the moved rows cannot be named from
committed evidence. No pinned expectation covers this route, which is why
nothing failed. This is registered as
LIBEVENT-CORE-SAFE-ROW-DRIFT-UNATTRIBUTED, to be attributed row by row.

## What stays open

* The follow-up's last clause is "decide (user) whether libevent-core becomes
  a measured route". That is a user decision, re-registered as
  LIBEVENT-CORE-MEASURED-ROUTE-DECISION. The measure plugin still has no route
  kind for the plain configured route.
* LIBEVENT-CORE-MEMORY-CONTRACTS-NO-LOCK and
  LIBEVENT-CORE-SAFE-ROW-DRIFT-UNATTRIBUTED, both described above.

LIBEVENT-CORE-PROFILE-CONTRACT-SPELLING is retired. `evaluation_profiles`:
none moved (`profiles` is absent).

## Files likely to conflict

`compiler/tests/profile_loader.rs` (additive: one import, one `#[path]`
module, two tests after `the_shipped_profiles_load_and_are_internally_consistent`).

## Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b
--out private/gate-2` on `e112fba72` (fix, records and rustfmt commits; the
commit adding this table is records-only): **exit 0**, scoped, 10 steps
passed, no Lean step planned (no proof change). Console:
`private/logs/gate-2.console.log`. An earlier run (`private/gate`) failed
`fmt` on the new tests and was stopped; `e112fba72` is the rustfmt fix.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | libevent at `d82464a2` (pin unmoved) |
| fmt | 0 | |
| clippy (6 packages, all targets) + 3 scoped clippy steps | 0 | |
| python | 0 | 922 tests, 0 skipped |
| rust-suite | 0 | 257 units, 3288 passed, 0 failed, 10 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 | |

Separately:

* `gate_slot.py lean -- python3 scripts/check_lean_audits.py`: exit 0,
  652 Lean audits (`private/logs/lean-audits.log`).
* Windows-target Clippy, `cargo clippy -p qcore-compiler --test
  profile_loader --target x86_64-pc-windows-msvc -- -D warnings`: exit 0
  (`private/logs/clippy-windows.log`).
* `cargo test -p qcore-compiler --test profile_loader`: 20 of 20 passed.
* `apply_amendments.py --check`: exit 0. `check_report_hygiene.py`: exit 0.
* No C fixture was added, so the LLP64 scan does not apply.
