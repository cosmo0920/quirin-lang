# Publisher authentication for external providers

Base `9b36d51bb` · Source `bf4cde675` · [Operator guide](../../../providers/quirin-provider-plugin/README.md#admit-external-providers)

## Authority and format

For each reviewed provider, the extending catalog pins the raw 32-byte
Ed25519 public key against the exact crate name in `publisher_keys`.
The [loader](../../../crates/qcore-contract/src/load_path_manifest.rs)
rejects missing, duplicate or malformed keys for the provider. Unsigned
approvals require a new signed release and review. Bare repository paths and
inline entries remain operator-controlled. The release cannot declare its own
trusted key. Verify key ownership independently and protect the catalog.

The [CLI](../../../crates/qcore-audit/src/plugin_cli.rs) verifies checker
packages before emitting exact signing bytes or an admission candidate.
The [message](../../../crates/qcore-contract/src/load_path_manifest/publisher.rs)
is the compact UTF-8 JSON array below, without whitespace or final newline.
The field names stand for their values.

```text
["quirin.provider-release.ed25519/v1",owner,version,settings_sha256,modules_sha256,lock_sha256,packages]
```

The module and package maps use ascending names. The module map includes
unpublished modules. An absent lock encodes as `null`. A checker identity
has fields `plugin_id`, `package_version`, `package_digest` in that order.
The installed manifest is also checked against the executable's embedded
template on preview and dispatch. Local paths to the release and the
operator's reason stay outside the signature.

Admission recomputes the payload at every catalog read, then uses
`ed25519-dalek` strict verification against the pinned key. It compares the
entire reconstructed include, including the detached signature and SHA-256
of the raw key, with the approved object. These fields also reach the
selection record. Removing or rotating a key invalidates approvals on
subsequent reads. Publisher authority conveys no semantic verdict. Existing
checker identity checks, taint and claim validation still apply.

## Evidence and limits

The [encoding test](../../../crates/qcore-contract/src/load_path_manifest/publisher.rs)
pins the bytes and changes each signed field independently. The
[CLI tests](../../../crates/qcore-audit/tests/user_contract_plugins.rs)
compose two providers signed by different keys and cover an unsigned approval,
a false fingerprint, malformed, weak and substituted keys, a signature under
a different valid key, withdrawal and duplicate bindings, and refreshed local
hash pins without a fresh publisher signature.

The [Lean model](../../../proof/QCore/ProviderAdmission.lean) requires the
verified release to equal the observed snapshot and the key selected for its
owner. An absent key or a stale signed release refuses admission. Parsing,
hashes, signature verification and filesystem observations remain premises.
An operator who can change the pinned key and admission controls this policy.
Keep the reviewed catalog and package trees protected throughout use. There
is no automatic key discovery, registry provenance or remote revocation.
No production contracts, inventory locks or live profiles changed.

## Validation

Logs reside under `private/provider-launch/auth/` in the card worktree.
The sandbox denied writes when initializing the submodule and Cargo's
metadata request exited 101 on DNS resolution. Both succeeded with the
worktree and network permissions required (`submodule.log`, `cargo-info.log`).
The locked Cargo checks and targeted publisher CLI test passed (one case,
15 filtered). The initial Clippy run returned 101 on argument pairing.
Using fixed-size pairs resolved it (`dev-clippy-2.log`, exit 0). The targeted
Lean build passed and the LLP64 fixture scan found zero hazards.

The [card gate](gate.json) ran via `python3 scripts/gate_scope.py --base
9b36d51bb --out private/provider-launch/auth/gate` on `bf4cde675`.
It selected the full Rust suite because the change reaches `qcore-contract`
and the workspace lock. All 14 steps and the command exited 0.
The [Clang recording](clang-version.txt) is from that checkout.

| Step | Result | Private log under `gate/` |
|---|---|---|
| Submodule status | libevent `d82464a2` | `submodules.log` |
| `python3 scripts/run_test_binaries.py` | 760 units, 806 summaries, 11,053 passed, 0 failed, 25 ignored, 152 filtered | `rust-suite.log`, `rust-suite/` |
| Package build, verify-all, verify libevent | Five verified | `provider-package-*.log` |
| Locked offline provider tests | 82 summaries, 223 passed, 0 failed, 1 ignored | `provider-test.log` |
| Root and provider format, Clippy, both reevaluation probes | Passed | `*fmt.log`, `*clippy.log`, `probe-*.log` |
| Scoped Lean | 1 audit | `lean.log` |
| `python3 -m unittest discover -s scripts/tests` | 922 passed | `python.log` |
