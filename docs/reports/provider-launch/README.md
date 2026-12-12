# Launch safeguards for external contract providers

Base `9b36d51bb`. The [operator guide](../../../providers/quirin-provider-plugin/README.md#admit-external-providers)
walks through staging, signing, composing, revoking and checking a release.
The [admission rules](../provider-admission/README.md) still apply. This
landing changes the requirements on external includes and adds a way to
certify a specific resource claim. Adding another compatible provider
requires no host rebuild or edit to the shipped catalog.

## From publication to verdict

1. The SDK packages a checker. The publisher signs the release payload.
   The operator obtains the public key independently, verifies the signature
   and approves that exact release. The [reader](../../../crates/qcore-contract/src/load_path_manifest/publisher.rs)
   verifies the signature on every load against the operator's key for that
   crate. Earlier unsigned approvals require a fresh review. Repository
   paths and inline entries continue to designate operator-trusted code.
2. Before execution the audit matches the approved identity to the verified
   package. The [host](../../../crates/qcore-verifier-host/src/admitted_isolation.rs)
   applies the fixed `linux-admitted-v1` policy. Failure to isolate a checker
   gives Unknown. The [audit adapter](../../../crates/qcore-audit/src/user_plugins.rs)
   requires an enforcement receipt for any answer. It records the publisher,
   profile, enforcement outcome and limits alongside the binding.
3. For each admitted module the operator may pin an independently obtained
   [implementation](../../../crates/qcore-contract/src/load_path_manifest/replay.rs)
   and state how the audited build resolves the symbols to it. The reader
   captures the file outside all release trees. The exact catalog, including
   this premise, the implementation and the signed declarations determine
   the task. A checker cannot select the source or the obligations.
4. The [SDK](../../../providers/quirin-provider-plugin/src/checker.rs)
   can propose parameter and result modes for each symbol. The
   [trusted checker](../../../crates/qcore-verification/src/user_contract_replay.rs)
   requires the exact sorted inventory, task and source digests. It derives
   a whole-unit certificate using the C gateway with no provider contracts,
   rechecks it against an independently derived context and compares each
   function's ABI and validated inferred modes with both the declaration
   and the proposal. No provider implementation is linked into the host.
5. The binding records the replay task, input identity and accepted witness.
   A caller or unit retains its own obligations, joined verdict, contributor
   records and taint. A certified contribution cannot lower a host verdict.

## Compatibility

`qcore-schemas` moves from 30.0.0 to 31.0.0 because the new property
and witness extend exhaustive Rust enums. Both workspaces and the
standalone fixture pin the new major. Protocol v1 and evidence v2 framing
are unchanged. Existing checkers need the new proposal helper or equivalent
support before the operator opts their module into body replay.

## What the result establishes

| Input or event | Effect |
|---|---|
| Missing or invalid authorization, stale source or ambiguous catalog | Selection refused (`QI014`) |
| Failed package, policy, process or evidence check | Unknown |
| Matching v1 user witness without semantic replay | Pending (`QP016`) |
| Body modes without matching independent inference | Unknown (`QP009`) |
| All v2 body obligations discharged | Safe contribution for the specified modes and implementation only |

`quirin.user-contract-body.v2` covers plain resource modes with one
`user_contract_body_modes` obligation per bound symbol, on an anonymous,
self-contained C11 unit with a single path per function. A missing definition,
unsupported preprocessing, an open premise, additional effects or a mismatched
ABI prevents certification. Link resolution in the deployed build is an
explicit operator premise. The checker does not establish compiler
equivalence, arbitrary contract clauses or an Unsafe counterexample.

The [Lean model](../../../proof/QCore/UserContractBodyReplay.lean) proves
scope and identity, exact nonempty coverage, independent agreement for each
obligation, rejection of missing summaries and preservation of non-Safe
contributions. It takes gateway validity, linkage, authentication, kernel
enforcement and implementation correspondence as premises.
[Publisher authentication](../provider-launch-auth/README.md) and
[isolation](../provider-launch-isolation/README.md) record the supporting
models, tests and limits. Require a protected installation and trusted host
runtime. The executable digest covers the executable and its embedded
template. Keep auxiliary files under operator control. The policy does not
hide metadata or timing, and build tools need their own isolation.

## Development evidence

Private logs in this checkout are under `private/provider-launch/`. The
focused SDK proposal test passed (1), as did the initial body replay tests
(3) before integration. Cargo check, the CLI build and development Clippy
checks exited 0 (`first-check.log`, `sdk-dev.log`, `replay-dev.log`,
`launch-build.log`, `*-clippy.log`). The initial Lean build exited 1 on
tuple arguments and a theorem binder. The corrected model built successfully
(`lean-dev.log`, `lean-dev-2.log`). The first residual sweep used comma-separated
names and exited 1. Passing separate card names corrected the invocation.
The [CLI fixture](../../../crates/qcore-audit/tests/user_contract_plugins/body_replay.rs)
covers matching declarations and incorrect inference, changed linkage,
missing and reordered modes, stale bytes, linked files, missing definitions,
ABI drift, opaque calls, unsupported preprocessing and caller propagation.

The combined CLI target passed all 20 tests (`cargo test --locked --offline
--no-fail-fast -p qcore-audit --test user_contract_plugins`, exit 0,
`integrated-plugins.log`). The first offline rehearsal exited 1 before
building the archives because only the yanked Serde 1.0.229 was cached for
a fresh resolution (`signed-sdk.log`). `cargo fetch` on that extracted
workspace supplied 1.0.230 (`sdk-cache.log`, exit 0). The repository lockfiles
retain their existing Serde pins.

Under the exclusive Rust slot, `python3 providers/check_sdk_release.py
private/provider-launch/sdk-2 --audit-bin target/debug/quirin-audit
--admission` exited 0 (`signed-sdk-2.log`). Four extracted archives built
offline with schema 31.0.0. Fourteen SDK tests passed and one was ignored.
Ten FLB SIMD declarations were pinned. An ephemeral OpenSSL key signed
the example release. The installed checker ran under Landlock ABI 8 and
seccomp. The operator-held pool implementation discharged both body
obligations (`sdk-2/replayed.contracts.json`). The rehearsal used the
integrated host binary built before the schema version number changed.

The authentication [scoped gate](../provider-launch-auth/gate.json) passed
all 14 steps. The [isolation gate](../provider-launch-isolation/scoped/gate.json)
exited 1 solely on the report index. Regeneration and the corrected Python
step passed 922 tests. The combined residual sweep before and after
retirement had the same 282 candidates and no new untracked name.

## Follow-ons

`W45-PLUGIN-CERTIFICATE-CHECKER` is discharged for this precisely scoped
profile. `W45-PLUGIN-OBLIGATION-PROPERTY` remains relevant to generic v1
claims. Counterexample validation, general linkage evidence, configurable
trusted execution profiles and the separate audit subcommand launcher
remain outside this admission route. Other platforms need independently
tested isolation policies. Existing providers and shipped inventory locks
are unchanged. This cycle makes no registry release or corpus coverage claim.

## Landing results

The initial non-fast-forward merge was `486599ef6` on `9b36d51bb`.
The [integration record](integration/gate.json) covers `e24f8560e`.
The [gate runner](../../../scripts/gate_scope.py) ran with
`--base 9b36d51bb --full --landing --out private/provider-launch/gate`
and exited 0. All 14 steps exited 0. Full arguments and logs are in
`private/provider-launch/gate/gate.json` and its sibling files.

| Command or step | Result | Log under `private/provider-launch/gate/` |
|---|---|---|
| Submodule update and status | libevent d82464a2 | `submodules.log` |
| `python3 scripts/run_test_binaries.py` | 760 units, 806 summaries, 11,062 passed, 0 failed, 25 ignored, 0 measured, 152 filtered | `rust-suite.log`, `rust-suite/` |
| Provider package build, verify-all, verify libevent and locked offline provider tests | Five bundles, 82 summaries, 224 passed, 0 failed, 1 ignored | `provider-*.log` |
| Root and provider fmt and Clippy, both reevaluation probes | All passed | `*fmt.log`, `*clippy.log`, `probe-*.log` |
| `python3 scripts/check_lean_audits.py` | 652 audits | `lean.log` |
| `QUIRIN_LANDING_GATE=1 python3 -m unittest discover -s scripts/tests` | 922 tests passed | `python.log` |

The LLP64 fixture scan found no hazards (exit 0, `fixtures.log`). The post-gate
generation logs and records-commit Python run are under `private/provider-launch/`.

The prepared benchmark input root is missing and local compile databases
do not match the pinned identities (`private/provider-launch/inputs-final.log`). Live baseline publication
remains outstanding. This landing makes no corpus measurement claim.
