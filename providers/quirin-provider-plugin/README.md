# quirin-provider-plugin

The SDK for **user-defined contracts and checker plugins** (card
W45-USER-CONTRACT-PLUGINS; contract specification
[C11.1](../../docs/QCORE_CONTRACT_SPEC_r0_3.md#c111-user-defined-contracts-and-checker-plugins),
language specification
[§L21.2](../../docs/QCORE_SPEC_r0_3.md#l212-the-four-value-verdict-and-its-composition)).
It carries **no production contracts**. Its Quirin dependencies are
`qcore-schemas` and [quirin-plugin-runtime](../quirin-plugin-runtime/src/lib.rs).
It is a
member of the providers workspace but not a crate on
`providers/contract-load-path.json` (it is listed with the conformance harness
as a package that owns no contracts).

## The user workflow

A user keeps contracts in their own crate, outside this repository, laid out
like the `quirin-provider-*` crates:

```text
work/
  user-load-path.json            generated below
  quirin-provider-acme/
    Cargo.toml                   [package] name = "quirin-provider-acme"
    src/lib.rs                   pub const NAMESPACE: &str = "acme";  pub const PUBLISHED: &[&str] = &[];
    contracts/acme/pool.qv    resource-v1 contracts
    contracts.lock               `quirin-audit pin`, after review (pinned contracts)
    quirin-plugin.json           checker bindings and explicit overrides
    checkers/pool-check/         a checker package (optional)
```

```sh
mkdir -p work
quirin-plugin new work/quirin-provider-acme --name quirin-provider-acme
# write contracts under contracts/acme/, then:
quirin-plugin check work/quirin-provider-acme
# If you declare a checker, package it under the crate before probing views.
quirin-plugin load-path --extends /path/to/quirin/providers/contract-load-path.json \
    --output work/user-load-path.json work/quirin-provider-acme
quirin-audit plugin views --load-path work/user-load-path.json --write
quirin-audit pin --load-path work/user-load-path.json --source-root SOURCE
quirin-audit contracts --load-path work/user-load-path.json \
    --provider quirin-provider-acme --source-root SOURCE --report out/r.json
```

The template's one contract is held awaiting review
(`resource_review_pending`), so a new crate makes nothing `Safe` until a person
has written and reviewed a real contract. User contracts obey every rule of the
shipped ones: total-or-reject loading, bodies checked against their contracts,
pinned by default (the user's own `contracts.lock`), and the review marker. A
user contract for a function a shipped crate also declares is **refused**
unless `quirin-plugin.json` overrides it explicitly, with a reason; every
applied override is recorded in the audit's `user_load_path` record.

**Two steps write the load path.** `quirin-plugin load-path` writes each
crate's record, its checker bindings and its overrides. It does not write the
two entries the core decides: `resource_view`, and `contract_dependencies`,
the cross-crate dependencies a crate's modules state (`requires
linkage_contract_v1;` with `quant #link NS::NAME;` links, and `contract inherit
NS::NAME;` directives naming another crate; contract spec C15.2). Each entry
carries the target's lock digest and crate version, read by the core's own
clause reader. So always run `quirin-audit plugin views --load-path FILE
--write` after `load-path`, and again whenever a module changes. Without it the
audit refuses a load path whose modules state a dependency (`QI014`).
`quirin-plugin check` and `load-path` print a reminder naming each module that
may state one. That reading is lexical and over-approximate: it also flags a
`quant #link` inside a comment. The core reader alone decides; the providers
conformance test `sdk_load_path_dependencies` checks that every module the core
records a dependency for is flagged.

## Admit external providers

Use this workflow for code from another publisher. Keep the extending JSON
file under operator control. A bare string in `includes` means you trust that
path as repository content. Inline SDK entries above are also operator-owned.
Never put an external release in either position or use its own catalog as
your policy.

1. Stage each reviewed release in its own directory under `work/`. Verify the
   publisher and target independently. Review the contract assumptions, the
   revision lock where applicable and **the executable you will run**.
   Keep the entire release and trusted runtime immutable during audit.
   Build third-party code separately in an isolated environment. The audit
   sandbox applies only to installed checkers.
2. **Publisher.** Package the checker and bind each resource declaration in
   `quirin-plugin.json`. Give each package a distinct plugin ID. Run `plugin
   sync` for the default `third_party_user` settings. The repository
   generator requests `--provider-class repository_provider` explicitly.
   Generate the exact signing bytes and sign them with the publisher's
   Ed25519 private key. For example, with OpenSSL 3 and a key held on the
   signing host, run the following from the parent of the release directory.

   ```sh
   set -e
   quirin-audit plugin sync --crate-dir quirin-provider-acme
   quirin-audit plugin signing-payload \
     --settings quirin-provider-acme/quirin-provider-settings.json > acme.payload
   openssl pkeyutl -sign -rawin -inkey "$ACME_SIGNING_KEY" \
     -in acme.payload -out acme.sig
   ```

   Distribute `acme.sig` with the exact staged release. Keep the private
   key off the audit host. The payload covers the crate name and version,
   exact settings, all contract modules, lock contents or absence, and
   checker IDs, versions and executable digests. Re-sign after any change.
   Local staging paths and review reasons stay under operator control.
3. **Operator.** Obtain the raw 32-byte Ed25519 public key for each crate
   through an authenticated channel independent of the release. Set
   `ACME_KEY` and `BETA_KEY` to their 64-character lowercase hex encodings.
   From the directory that will hold the catalog, verify the detached
   signature and generate a candidate without executing a checker or
   writing approval. The following uses `od` to encode the 64-byte signature.

   ```sh
   set -e
   cd work
   signature=$(od -An -v -tx1 acme.sig | tr -d '[:space:]')
   quirin-audit plugin admission \
     --settings quirin-provider-acme/quirin-provider-settings.json \
     --publisher-key "$ACME_KEY" --signature "$signature" \
     --reason "Reviewed Acme pool 0.1.0 for this build" > acme.review.json
   ```

4. Compare the emitted owner, version, key fingerprint, settings, modules,
   lock and checker identities with the release you reviewed. Only after
   approval, put the **object** in the `includes` array and pin the key
   independently in `publisher_keys`. Repeat step 3 for Beta. For example,
   from `work/` compose two reviewed releases as follows.

   ```sh
   set -e
   jq -n --arg base /opt/quirin/providers/contract-load-path.json \
     --arg acme_key "$ACME_KEY" --arg beta_key "$BETA_KEY" \
     --slurpfile acme acme.review.json --slurpfile beta beta.review.json \
     '{schema_version: 1, extends: $base,
       publisher_keys: [{crate: "quirin-provider-acme", ed25519: $acme_key},
                        {crate: "quirin-provider-beta", ed25519: $beta_key}],
       includes: [$acme[0], $beta[0]]}' > candidate.json
   quirin-audit plugin views --load-path candidate.json
   mv candidate.json user-load-path.json
   quirin-audit contracts --load-path user-load-path.json \
     --provider quirin-provider-acme --provider quirin-provider-beta \
     --source-root SOURCE --report out/r.json
   ```

Each load checks the signature again against the one pinned key for that
crate. Removing or rotating the key invalidates prior approvals. For a
rotation, authenticate the replacement key separately and replace the key
and signed include together. Migrate unsigned approvals by repeating the
signing and review steps. A signature identifies a key holder. The operator
still decides whether to trust that publisher and the contract assumptions.

Use only reviewed, relative, slash-separated paths beneath the catalog.
No symlinks, traversal, nested extensions, standalone admission or
provider-authored overrides are allowed. This route handles resource modules
with complete checker coverage. Resolve each collision with a shipped
function in the operator catalog's `overrides` array using `function`,
`crate`, `shipped_crate` and a nonblank `reason`. The CLI reports the
approval and overrides in `provider_selection.user_load_path` and the actual
answers in `plugin_checks`. An out-of-tree provider always contributes
`out_of_tree_provider` taint. Without a lock it also contributes
`unpinned_contract`. The existing revision checks still apply.

For an upgrade, stage a separate directory, review a fresh object and check
a candidate catalog before switching. Revoke a provider by removing its
object, `replay_sources` entries and any dependent selections and overrides.
Remove the corresponding `publisher_keys` entry to revoke key authority. Every checker in the selected catalog runs,
including those outside a module subset. Keep a previous reviewed catalog and
its matching directories for rollback. Neither `sync` nor `views --write`
replaces an approval. See the [admission boundary](../../docs/reports/provider-admission/README.md).

## Run an admitted checker

The audit always selects `linux-admitted-v1` for external includes. Use a
native Linux x86-64 host with Landlock ABI 3 or later, seccomp and
`close_range` with `CLOSE_RANGE_CLOEXEC`. Each checker can read its dedicated
package and the host runtime grants. Keep secrets out of the package.
The policy blocks sockets, descendants and writes outside the protocol
pipes and `/dev/null`. It caps wall time at 30 seconds, CPU at 31 seconds,
address space at 512 MiB, open files at 64 and frames at 4 MiB. Unsupported
hosts and enforcement failures produce `Unknown`. Inspect
`plugin_checks.bindings[].isolation` for the outcome and enforced limits.
See [the fixed policy and assumptions](../../docs/reports/provider-launch-isolation/README.md).

## Replay resource modes

For a checker that proposes plain parameter and return modes, the operator
can add `replay_sources` to the reviewed catalog. Obtain the complete C11
implementation independently and record how the audited build links it.
For the [example](tests/fixtures/body-replay), place `implementation.c` next
to the catalog and run the following from its directory.

```sh
set -e
digest=$(sha256sum implementation.c | cut -d ' ' -f 1)
jq --arg digest "$digest" '.replay_sources = [{
  crate: "quirin-provider-acme", module: "acme/pool.qv",
  source: "implementation.c", sha256: $digest,
  linkage: "The test build resolves both pool symbols to implementation.c"
}]' user-load-path.json > replay.json
quirin-audit contracts --load-path replay.json --provider quirin-provider-acme \
  --source-root SOURCE --report out/replay.json
```

The file must be regular UTF-8, at most 4 MiB, beneath the catalog and
outside every admitted release. Use a self-contained unit with one path
per function, no preprocessing and no external premises. The checker uses
[`checker::user_contract_body_evidence`](src/checker.rs) on a
`quirin.user-contract-body.v2` request. The audit independently analyzes
the held source without provider contracts and checks its certificate,
ABI and inferred modes against the signed declarations and proposed modes.
The witness, task and linkage premise are recorded under the binding's
`replay` field on success. This proves only the resource modes relative to
that implementation. Confirm linkage separately. A stale source invalidates
the catalog. A false claim yields `Unknown`. Without a source, the v1
binding check alone leaves a `Safe` claim `Pending`.

## Checker plugins

`quirin-plugin.json` may bind an out-of-process checker to a module's
contracts:

```json
{ "schema_version": 1,
  "checkers": [ { "module": "acme/pool.qv",
                  "functions": ["acme_pool_get", "acme_pool_put"],
                  "package": "checkers/pool-check" } ],
  "overrides": [] }
```

A checker is a provider executable written against [`checker`](src/checker.rs)
(the shared provider transport, evidence-v2 requests) with its manifest
template compiled in; `quirin-plugin package --executable PATH --output DIR`
installs it with its digest, and `quirin-plugin verify DIR` checks the package
(the audit re-verifies every package it runs). The worked example is
[`src/bin/example_checker.rs`](src/bin/example_checker.rs).

What a checker says is a **claim**. The audit counts its `Safe` only with a
certificate the audit's own trusted checker replays, and its `Unsafe` only with
a witness the audit's own trusted checker validates; otherwise either is
**`Pending`** (`plugin-claim-uncertified`). A crash, timeout, quota breach,
protocol error, mismatch or refuted evidence is `Unknown`. The default user checker recognizes the
`quirin.user-contract-check.v1` witness for the bound module, profile and
function obligations. That check alone establishes no C-body correctness.
Each function applying a bound contract includes the binding in its verdict.

## Prepare a provider for distribution

1. Start with `quirin-plugin new`. The template sets `publish = false` and
   holds the example contract for review. Keep these defaults while drafting.
   An external crate needs no entry in Quirin's workspace or repository catalog.
2. For a checker, use the [example executable](src/bin/example_checker.rs)
   and declare versioned dependencies on the SDK and the matching schema
   release. This checkout uses SDK `0.1.0` and schema `32.0.0`. Check availability
   in the intended registry before depending on them there. Local path
   dependencies can be used during development.
3. Run `quirin-plugin check` on the crate. Inspect the source archive contents
   with `cargo package --list`. Include the contracts, plugin metadata and
   reviewed locks. Exclude built checker directories. Before a source release,
   select the intended registry, review the publication setting and license,
   and run `cargo publish --dry-run` against the released dependencies.
4. Build the checker for each supported target. Use `quirin-plugin package`
   and `verify`, and distribute the resulting directory with its digest.
   The operator installs it at the relative path declared in
   `quirin-plugin.json`, then generates and verifies the extended load path.
   A crate upload neither installs the executable nor grants trust.

## Rehearse an offline release

From the repository root with a built `quirin-audit` and cached Cargo
dependencies, choose a fresh output directory and run

```sh
python3 scripts/gate_slot.py rust-suite --close-builds -- \
  python3 providers/check_sdk_release.py private/sdk-release --audit-bin target/debug/quirin-audit
```

This exercises the working tree, including uncommitted edits. It creates
source archives for the schema, transport, SDK and FLB SIMD, resolves them
together locally, tests the unpacked SDK and verifies a separately packaged
checker, its views and its contract lock. Append `--admission` to the
Python command on a supported Linux host with OpenSSL 3 and Clang to sign
a fixture with an ephemeral key and exercise isolated execution and
independent replay. Neither command uploads a package.
See [release boundaries and remaining work](../../docs/reports/provider-architecture/README.md).

## Modules

| Module | What it does |
|---|---|
| [`user_crate`](src/user_crate.rs) | reads and validates a user crate and its `quirin-plugin.json` |
| [`load_path`](src/load_path.rs) | the user load path, extending a shipped one |
| [`dependencies`](src/dependencies.rs) | which modules state a contract dependency that `plugin views --write` must record |
| [`template`](src/template.rs) | a new crate from [`template/`](template/) |
| [`package`](src/package.rs) | build and verify a checker package |
| [`checker`](src/checker.rs) | the checker runtime and response builders |

**The first in-repository user crate** is
[`quirin-provider-openssl`](../quirin-provider-openssl/src/lib.rs) (card
OPENSSL-PROVIDER-PLUGIN), which depends on this crate for its checker. That
dependency found two gaps, now fixed: a `[dependencies]` key naming this SDK
(or another package that owns no contracts, `NON_CONTRACT_PACKAGES`) was read
as a contract dependency, and a dotted key (`NAME.workspace = true`) was
recorded as `NAME.workspace`; `[dependencies.NAME]` tables are now read too.

Tests: [`tests/sdk.rs`](tests/sdk.rs) on the example user crate
([`tests/fixtures/example-user-crate/`](tests/fixtures/example-user-crate/));
the audit's end-to-end tests run the same crate with real checker processes
(`crates/qcore-audit/tests/user_contract_plugins.rs`).
