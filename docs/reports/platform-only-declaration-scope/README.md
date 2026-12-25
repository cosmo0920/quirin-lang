# PLATFORM-ONLY-DECLARATION-SCOPE: a scoped declaration applies only in its scope

Base `8d1b6b17a`. A `[[quant #platform Windows]]` declaration whose function
has no default declaration was in force under every target. Now it applies only
under targets its scope admits; elsewhere the function has no contract.

## The defect

- The loader put the first declaration of a name in the function map, whatever
  its scope, and did not record the scope. `specialize_for_target` replaced
  that entry when an override matched. It never removed one that did not apply.
- The same held for return-code dispositions, retention clauses, and every fact
  read from a declaration's text: no-return, variadic tail, premise, C ABI.
- So a Linux unit could be `Safe` by a Windows contract. The new controls show
  it on the base: 8 of the 9 tests it then had fail
  ([output](evidence/base-failing-tests.log)), `pairs` with `Safe` where
  `Unknown` is due.
- A real row was affected: `get_server_port`, below.

## The rule

Both loaders keep a scoped declaration in `platform_functions`, with its scope,
and in no table that puts a contract in force. Only
`specialize_for_target(triple)` puts one in force:

| Situation | Contract |
|---|---|
| One scoped declaration admits the target | that one, by its own pin |
| None does, and there is a default | the default |
| None does, and there is no default | none: `Unknown` |
| Several do | none |
| No target chosen | the default only, never a scoped one |
| Target unknown, or the environment belongs to another target | none, the default included |

The ways back into force that the card names, and what stops each:

- **Union and second provider:** a union carries scoped declarations as scoped
  ones, in any order. A cross-unit import does not replace a name that has one.
- **Callers without a target:** they see no scoped declaration. A unit whose
  target cannot be read uses `ResourceContracts::UNKNOWN_TARGET`.
- **Certificates:** replay refuses contracts that are not those of the unit's
  own target. The unspecialised environment used to pass.
- **Cross-unit homes:** a home was analysed with no target, so a Windows home
  used the default declaration. It is now specialised, and its replay checks.
- **Null projection:** it read the environment with no target. It now uses the
  unit's.
- **Reuse digests:** the function linker's digests covered the function map
  only. They now cover scoped declarations.
- **Reports:** a unit's rows and folds use the unit's target. The run's premise
  section stays an inventory of every declaration.

A scoped declaration may not state what is read before a target is chosen: a
library version, a dependency, a review marker, an owned-unless result, a
`#c_ffi` marker, a callback, a constructed result or a descriptor cell. Such a
module is refused. No shipped module states one.

## What changed

- `crates/qcore-schemas/src/contract.rs`: the scoped record also holds
  return-code, retention and write clauses; `specialize_for_target`; the union;
  `UNKNOWN_TARGET`.
- `crates/qcore-contract/src/contract_loader.rs`: both loaders, and the readers
  of declared texts. `contract_revision.rs`: the base is the unscoped
  declaration only.
- `crates/qcore-c-gateway/src`: `legacy_c.rs` (target, certificate check),
  `legacy_cross_unit.rs`, `null_deref.rs`, `function_fragment.rs`; four passes
  that rebuild an environment carry its target over.
- `crates/qcore-audit/src`: `projection.rs`, `contract_dependencies.rs`,
  `cross_unit_links.rs`.
- Lock readers (`tests/support/contract_locks.rs`, `scripts/contract_corpus.py`,
  two `compiler/tests` files, `contract_inventory.rs`): a scoped declaration
  counts as a platform override and in no other table. The inventory locks are
  byte-identical. No provider file changed.
- `proof/QCore/ContractRevisionMode.lean`: the default is optional.
- Contract specification C06.2.

## Standings that change

`contract_standing_by_target` over the prepared sources of `1a9b0d532` and
`046accf6`, base against this card. Both give the same
[list of 66](evidence/standing-changes.txt), all losing their contract:

- **Linux, 64 names:** 51 were in force: 49 plain, `NtCreateFile`
  (return-code) and `GetFullPathNameW` (retention). 13 were already withheld
  there because the source had changed: nine `winevtlog_*`, three `evutil_*`,
  `flb_wsa_get_last_error_print`.
- **Windows, 2 names:** `basename` and `__xpg_basename`, declared for Unix
  targets.

No other standing changes under either target.

## Rows that move

No full audit was run. `quirin-audit current` ran on base and card over 21
source files (22 configurations) of `1a9b0d532` whose text calls one of the 64
names, chosen from 95 such files. That is 588 function rows:

| Row | Before | After | Why |
|---|---|---|---|
| `get_server_port`, `plugins/in_event_test/event_test.c:246` | Safe | Unknown | calls `ntohs`, which libc declares for Windows only |

The approval was unfounded: nothing reviewed covers `ntohs` on Linux. The fact
itself is true there, so precision is lost until libc has a declaration for it
(follow-up below). Totals go from 182 Safe, 403 Unknown, 2 Unsafe, 1 Pending to
181, 404, 2, 1. The two provisional Unsafe rows are the same. Ten other rows,
all `Unknown` before and after, have other diagnostics.

## Lean and controls

`QCore.ContractRevisionMode`:
`a_platform_only_function_is_admitted_only_in_scope`,
`a_platform_only_function_has_no_contract_elsewhere`,
`an_unknown_target_admits_no_scoped_function`,
`an_override_taken_for_the_base_is_admitted_elsewhere` (the old reading) and
`platform_only_vectors_hold`. `contract_pin_per_platform.rs` reads the
`platformOnlyVectors` rows and evaluates each on a real tree and lock under
Linux, Windows and an unknown target.

`crates/qcore-c-gateway/tests/platform_only_declaration_scope.rs` has eleven
tests and a verdict lock of six rows: three functions, `Safe` under Windows and
`Unknown` under Linux.

Two existing tests now expect the new rule. `platform_symbol_alias.rs` had
found `basename` with no target chosen. `certificate_context.rs` gets the
earlier refusal for an unspecialised certificate.

## What stays open

- `BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE`: the bounds loader accepts a scoped
  declaration and drops its scope. No shipped module has one.
- `FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET`: the linker analyses a component
  with no target, so a default can be used for a Windows component.
- `POSIX-NAMES-DECLARED-FOR-WINDOWS-ONLY`: twelve functions Linux also has are
  declared for Windows only. Registered, not edited.

## Files likely to conflict

`contract_loader.rs`, `contract.rs`, `legacy_c.rs`, `projection.rs`,
`contract_locks_cases.json`, the contract specification.

## Gate

Scoped gate on `e28d4d074` ([gate.json](evidence/gate.json)), exit 1. Every
failure is on the base too:

| Step | Result |
|---|---|
| fmt, Clippy | exit 0 |
| Rust suite | exit 101: 12,341 passed, 6 failed, 27 ignored |
| Python suite | exit 1: 939 run, 4 failed |
| Lean (scoped) | exit 0: 2 audits; the whole `check_lean_audits.py` run passed 733 |
| Reevaluation probes | exit 0 |
| `providers/contracts.py check` | exit 0, no lock changed |
| Clippy for `x86_64-pc-windows-msvc`, five changed crates | exit 0 |
| LLP64 fixture scan | exit 0: 0 counted |

- **Rust, five:** `verdict_lock_matches` in `cg22_callback_open_actuals`,
  `onigmo_user_crate_fixtures`, `openssl_nonnull_argument_premise`,
  `retention_descriptor` and `source_review_unknown_sweep`. The 63 drifting
  cases are the base's, line for line, and each differs only in
  `contracts_sha256`. This card moves none.
- **Rust, one:** `the_reserved_spellings_are_unused_by_tracked_contracts` in
  `bounds_contract`: a comment in `flb_opentelemetry_metrics.qv` says
  `result_set`. Run on the base, it fails the same way. The brief did not list
  it.
- **Python, four:** three tests of `test_gateway_verdicts.py` (five suites with
  no verdict lock) and `test_the_census_covers_the_suite`.

The whole Lean run is from before the later Rust commits; no Lean file changed
after it. Windows CI and a full Fluent Bit audit were not run.
