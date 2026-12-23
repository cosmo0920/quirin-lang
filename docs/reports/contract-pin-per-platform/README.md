# CONTRACT-PIN-PER-PLATFORM: one review pin per declaration

Base `2f54ba710`. A function may have a default contract and
`[[quant #platform ...]]` overrides, but pins were stored and checked by
function name. This card gives each declaration its own pin.

## The defect

- `9e85079a5` and `9b4b620dc` added Windows declarations. Re-pinning kept one
  entry per name, the last declaration's, so 7 Fluent Bit and 14 libc default
  entries were replaced.
- The audit's own map also kept the last declaration per name. It compared the
  Windows text with the Windows entry, then left the **default** contract in
  force for Linux. A changed default text was not noticed.
- A failing test on the base shows it: [test](evidence/base_failing_test.rs.txt),
  [output](evidence/base-failing-test.log) ("a changed, unreviewed default is in
  force", with one lock entry for two declarations).

## The key

**Function plus platform scope** (`DeclarationKey`), not the module:

- The scope is what lets two declarations of a name stand together. The loader
  refuses overlapping scopes, so the key is unique, also inside one module.
- Moving a declaration to another file keeps its review, as before.
- The text digest does not cover the scope attribute, so the key must. Changing
  `Windows` to `Linux` now needs a new review.

In a lock, a scoped entry carries `platform_scope`, spelled as the inventory
lock spells it; a default entry has no new field. Locks without scoped
declarations are byte-identical. The version stays 4: a tool older than the
field refuses a lock that has one. An older lock's entry without a scope is
read as the default's review only, so its scoped declarations are withheld with
a detail that says to run `pin`.

## What changed

- `crates/qcore-schemas/src/contract.rs`: `DeclarationKey`, scope labels,
  per-variant revision markers and hold, `withhold_platform_for_pin_mismatch`.
  `specialize_for_target` applies the override's own standing. A name in no
  table is still never put back by an override.
- `crates/qcore-contract`: `declared_texts` lists every declaration with its
  own mode (before, a sibling loaded later took the first one's mode). The
  source recheck accepts a held variant and refuses a forged one. Supersession
  no longer treats a default and its override as rivals. Its cut now removes
  the platform attribute too. `target_identity` covers all siblings.
- `crates/qcore-audit`: evaluation, `pin`, `--check`, `--verify-contracts`,
  tips, stamps, report section and `compare` all use the key. New
  `pin --platform SCOPE` and `pin --restore-from FILE`.
- `providers/contracts.py`: `lock_digest` computes the same target identity.
- Locks of `quirin-provider-fluent-bit`, `quirin-provider-libc` and
  `qcore-provider-libevent`, written by the tool.
- `proof/QCore/ContractRevisionMode.lean`: seven theorems (below).

`2f54ba710` kept a withheld name withheld under every target. That was safe but
coarse, and it hid that the override's pin admitted the default.
`winsock2_custody.rs` now checks all four combinations under both targets.

### Other holds keyed by name

| Hold | Result |
|---|---|
| Library version range, dependency link, return-correlated write | One table entry per name. A platform-scoped sibling stating one is now refused (it used to be dropped silently). No shipped module does |
| Declared dependency | Recorded by function, so a failed one withholds every declaration of the dependent. A target's identity covers all siblings; no shipped link names such a target |
| Refutation | Kept while any declaration of the name is in force, dropped where the applicable one is withheld |
| Contract conflict | Withholds the whole name; only overlapping scopes compete |
| Checkpoint identity | Already covers the lock files' digests; the restricted environment digest covers the variants with their holds |

## Restored reviews

`pin --restore-from` took each entry from the lock before the replacement, only
where its contract digest equals the current text's. It copies identities,
revisions and stamp. No revision was added.

| Declaration (default) | Contract digest | Revisions covered |
|---|---|---|
| `flb_net_accept` | `5cbdcd8c` | `26af7778b`, `da48bebbd` |
| `flb_net_socket_address_info` | `533275df` | `26af7778b`, `da48bebbd` |
| `flb_net_socket_nonblocking` | `40af2128` | `26af7778b`, `da48bebbd` |
| `flb_net_socket_set_rcvtimeout` | `af908e2e` | `26af7778b`, `da48bebbd` |
| `flb_net_udp_connect` | `7df1d420` | `26af7778b`, `da48bebbd` |
| `flb_pipe_close` | `af3038b7` | `26af7778b`, `da48bebbd` |
| `flb_pipe_set_nonblocking` | `a17c41a1` | `26af7778b`, `da48bebbd` |
| libc `accept bind connect getpeername getsockname getsockopt listen recv recvfrom send sendto setsockopt shutdown socket` | as in `9b4b620dc^` | flexible: no source revision |

`pin --check --revision` found all seven recorded identities equal to the
source at both recorded revisions. The seven bodies were also read at
`da48bebbd` against their contracts. At `e7117a6d3`, `1a9b0d532`, `046accf6a`
and `ce0a03aee` the sites are equal, so the pins are in force there **through**
the recorded reviews; those revisions are not claimed as reviewed.

The Windows entries keep their identities (`e7117a6d3`) and stamps; the tool
only added the scope (17 Fluent Bit, 67 libc, 3 libevent).

## Effect on the contract evaluation

`cargo run -p qcore-audit --example contract_standing_by_target -- ROOT`, over
the prepared sources of `1a9b0d532`, Linux and Windows targets
([list](evidence/standing-fb-1a9b0d532.txt)):

- **Base against this card: no declaration's standing changes**, at `1a9b0d532`
  or `046accf6`. No Linux contract is withheld for want of a review.
- **This code with the base's locks** withholds 20 names: the seven above under
  Linux (`contract-changed`) and under Windows (`not-in-lock`), and 13
  Windows-only ones (`evutil_*` 3, `flb_wsa_get_last_error_print`, `winevtlog_*`
  9) under both. This is what the base wrongly admitted or a lock not yet
  rewritten gives.

## Lean and controls

`QCore.ContractRevisionMode`: `a_target_admits_only_its_own_reviewed_declaration`,
`an_unreviewed_applicable_declaration_is_withheld`,
`an_override_decides_nothing_where_it_does_not_apply`,
`the_base_decides_nothing_where_an_override_applies`,
`two_matching_overrides_admit_nothing`,
`a_pin_kept_by_name_admits_an_unreviewed_declaration` and
`platform_vectors_hold`. `contract_pin_per_platform.rs` reads the nine
`platformVectors` rows and evaluates each on a real tree and lock under both
targets.

| Mutant | Tests failing |
|---|---|
| Entries keyed by name | 5 of 11 |
| A held override left in force | 3 of 11 |

The guard is `every_shipped_declaration_has_its_own_review`. It counts the
declarations from the inventory locks, module by module, and requires one entry
for each of the 1,615.

## Findings, not fixed here

- A Windows-only declaration with no default sits in the function map under
  every target, so under Linux `winevtlog_open` is in force by its own pin. The
  loader always did this. `specialize_for_target` should drop a base whose
  scope does not match.
- A report's `contract_dependencies` rows are not split by target. They name the
  default declaration; its siblings are now listed beside it
  (`platform_declarations`).
- Held-call counts are per name, so two withheld siblings show the same counts
  (`platform_meaning` says so).

## Files likely to conflict

The three `contracts.lock` files (regenerate: merge main's lock, then run
`pin --restore-from` with the earlier locks of the table), `contract_pin.rs`,
`contract_revision.rs`, `contract.rs`.

## Gate

Scoped gate on `e8644c2c4` ([gate.json](evidence/gate.json)), exit 0:

| Step | Result |
|---|---|
| fmt, Clippy (root and provider workspaces) | exit 0 |
| Rust suite | exit 0: 11,927 passed, 0 failed, 27 ignored |
| Provider package build, verify, tests | exit 0: 237 passed, 1 ignored |
| Python suite | exit 0: 938 |
| Lean (scoped) | exit 0: 2 audits; the whole `check_lean_audits.py` run passed 716 |
| Reevaluation probes | exit 0 |
| `providers/contracts.py sync` and `check` | exit 0, nothing else changed |
| Clippy 1.100.0, four changed crates, Linux and `x86_64-pc-windows-msvc` | exit 0 |
| Six suites with a Windows default target (`clang-win`) | exit 0: 29 passed |

A first run on `a0ac022f7`'s successor failed in two places. The new example did
not refuse `QCORE_GATEWAY_RULES_OFF` (`rule_switch_entry_points`), which
`e8644c2c4` fixes. That fix was edited in while the run was still going, so the
provider package check saw a changed tree. The run above is on the clean commit.
Windows CI itself was not run.
