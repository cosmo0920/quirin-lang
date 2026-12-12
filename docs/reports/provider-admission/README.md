# Admission of external contract providers

Base `d7f3f5f1c`. [Operator workflow](../../../providers/quirin-provider-plugin/README.md#admit-external-providers) · [Architecture review](../provider-architecture/README.md) · [Contract specification](../../QCORE_CONTRACT_SPEC_r0_3.md#c111-user-defined-contracts-and-checker-plugins).

## Trust boundary

The operator owns the extending catalog and the shipped base. A string in
`includes` explicitly trusts a repository settings path. An object authorizes
one reviewed third-party release. The [reader](../../../crates/qcore-contract/src/load_path_manifest/admission.rs)
compares the settings digest before accepting its class and independently
checks every module, including unpublished ones, the presence and bytes of
`contracts.lock`, checker IDs, versions and executable digests. A change of
class cannot turn an object into a trusted path. The [preview](../../../crates/qcore-audit/src/plugin_cli.rs)
verifies checker packages without executing them. The operator checks the
candidate against a trusted release before installing it. Neither this
command nor a provider's own settings grants permission.

The scope is resource contracts with exact module/function checker coverage.
The shipped and workspace catalogs are unchanged. No registry search, Cargo
dependency on a provider or host source change is required for another
compatible crate. Cross-crate links still require explicit dependency
identities. The standalone SDK cannot derive them from a single crate.
The admission reader refuses a shared root, ambiguous user owner, duplicate
external plugin ID, traversal, symlink, shipped namespace replacement or
unresolved collision. Only the operator may authorize a shipped function
override. Other providers consuming an admitted crate must also be admitted.

A provider selection or a schema-2 manifest must name qualified modules.
Both check the actual owners and report the operator's overrides. The
extension is checked again against the selection before loading with its lock
owners. Library slices can only reuse links from the same extension. Bare
manifest and published-selection loaders refuse extending catalogs. The
explicit audit adapter requires the expected extension. Its caller is
responsible for running and joining the bindings. Pin preparation and view
probes issue no verdict. The pinned and function-linker routes refuse
unhandled checker bindings. Standalone link-audit resolves its manifest
against its actual path.

## Evidence and failures

A valid package always passes through the host's existing executable digest,
embedded-template and request checks. Dispatch compares the approved identity
on that same verified provider before registration. Invalid catalogs are
refused. A package that fails verification or a checker that fails during
execution contributes Unknown. The operator catalog digest is a compile-task
dependency and part of the checkpoint's checker record. Out-of-tree taint,
absent-lock taint and unverified extension taint join the provider's own flags.
The audit still checks revision pins separately. Protect the catalog and
release trees throughout use. Filesystem checks are snapshots. The default
process profile provides no OS sandbox or publisher authentication.

An exact echo of a request can name every obligation without checking a C
body. The [firewall](../../../crates/qcore-verifier-host/src/plugin_firewall.rs)
keeps the identity and coverage checks and reserves a valid user v1 echo
or subcommand v1 check record for human review (`Pending`, `QP016`).
Stale or partial evidence fails with `Unknown`. An empty core inventory
cannot become Pending through that code. An Unsafe witness with a mismatched
envelope fails before counterexample-checker lookup. Explicit trusted
replay of other witness forms remains available. Contributor records and
the verdict join remain in force. No shipped contract, inventory pin, source
route or profile baseline changed.

[Admission](../../../proof/QCore/ProviderAdmission.lean),
[witness binding](../../../proof/QCore/UserContractWitnessReplay.lean) and
[subcommand claims](../../../proof/QCore/SubcommandCertificateRoute.lean)
model the decisions. Parsing, digest integrity, filesystem observations,
dispatch and model-to-Rust correspondence remain premises. The tests exercise
two external providers together, a malformed response, independent removal,
catalog drift, replacement by another valid executable, checker taint,
collisions, missing coverage and direct library refusal. See the
[CLI tests](../../../crates/qcore-audit/tests/user_contract_plugins.rs) and
[host tests](../../../crates/qcore-verifier-host/tests/plugin_firewall.rs).

## Follow-ons

The direct loader, manifest override and misbound-Unsafe gaps are discharged
by the named tests and refusals above. The [amendments](integration-amendments.json)
record the retired identifiers. Keep both W45 certificate routes open.
Certifying an external claim needs versioned, independent semantic replay
over host-owned inputs. The prior review's dependency regeneration,
immutable multi-file installation and distribution steps remain separate.
No external crate was published or added to the shipped catalog.

## Validation

Private logs are in `private/provider-admission/` in the landing checkout.
The development run of `cargo test --locked --offline --no-fail-fast` on
the three changed root crates' libraries and the user-contract, firewall,
composable settings and library-version route targets passed 393 tests with
one ignored (exit 0, `admission-tests.log`). The two-provider and operator
override additions each passed in a separate filtered run (exit 0,
`two-providers.log`, `operator-override.log`). Targeted Cargo check and
Clippy exited 0 (`check1.log`, `clippy-dev.log`). The first Lean build
exited 1 on a projection and namespace error in the new model
(`lean-dev.log`). The corrected module built with exit 0 (`lean-dev-2.log`).

## Landing results

Upstream advanced after the first passing gate on `565e2ffaa`
(`private/provider-admission/gate/gate.json`). The rebase includes the
gateway proofs from `d7f3f5f1c`.
The [integration record](integration/gate.json) covers `f9b96e328`.
The [gate runner](../../../scripts/gate_scope.py) ran with
`--base d7f3f5f1c --full --landing --out private/provider-admission/landing-glp/gate`
and exited 0. All 14 steps exited 0. Full arguments and logs are in
`private/provider-admission/landing-glp/gate/gate.json` and its sibling files.

| Command or step | Result | Log under `private/provider-admission/landing-glp/gate/` |
|---|---|---|
| Submodule update and status | libevent d82464a2 | `submodules.log` |
| `python3 scripts/run_test_binaries.py` | 760 units, 806 summaries, 11,051 passed, 0 failed, 25 ignored, 0 measured, 152 filtered | `rust-suite.log`, `rust-suite/` |
| Provider package build, verify-all, verify libevent and locked offline provider tests | Five bundles, 82 summaries, 223 passed, 0 failed, 1 ignored | `provider-*.log` |
| Root and provider fmt and Clippy, both reevaluation probes | All passed | `*fmt.log`, `*clippy.log`, `probe-*.log` |
| `python3 scripts/check_lean_audits.py` | 650 audits | `lean.log` |
| `QUIRIN_LANDING_GATE=1 python3 -m unittest discover -s scripts/tests` | 922 tests passed | `python.log` |

The LLP64 fixture scan found no hazards (exit 0, `fixtures.log`). On the initial base
`python3 scripts/land.py check` exited 1 on two obsolete ignored bytecode
directories whose names shadowed archived reports (`pre-check.log`).
Moving those caches to `stale-bytecode/` in `private/provider-admission/` cleared
the check (`pre-check-clean.log`, exit 0). The post-gate generation logs
and the records-commit Python run are under `private/provider-admission/landing-glp/`.

The prepared benchmark input root is missing and local compile databases
do not match the pinned identities (`private/provider-admission/inputs.log`). Live baseline publication
remains outstanding. This landing makes no corpus measurement claim.
