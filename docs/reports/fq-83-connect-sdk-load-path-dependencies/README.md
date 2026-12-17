# FQ-83: CONNECT-SDK-LOAD-PATH-DEPENDENCIES

Card for matrix follow-up `CONNECT-SDK-LOAD-PATH-DEPENDENCIES` (registered by
QUIRIN-AUDIT-CONNECT; triaged by FT-4, Batch R, effort S, area tooling).
USER DIRECTION 2026-12-13: one card per remaining named follow-up. Base
`482b74789`, branch `card/fq-83-connect-sdk-load-path-dependencies`.

## Increment

**FQ-83.** `quirin-plugin load-path` writes no `contract_dependencies` entry.
The core manifest reader refuses (`QI014`) a user load path whose modules state
a `linkage_contract_v1` link or a cross-crate `contract inherit` that the entry
does not record. Only `quirin-audit plugin views --write` writes that entry.
The card takes the discharge line's second alternative: it documents the two
steps and has the SDK's `check` (and `load-path`) name every module that needs
the second step. A conformance test that links both the SDK and the core
cross-checks the SDK's reading against the core's clause reader, and runs the
refusal and the repair end to end. Tooling only: no verdict, contract, lock,
core-crate or Lean change.

## Check before building

The gap was still open at the base. `providers/quirin-provider-plugin/src/load_path.rs::user_load_path`
emits `name`, `namespace`, `version`, `contracts`, `dependencies`, `modules` and
`published` per crate, and no `contract_dependencies`. Before this card,
`quirin-plugin check` printed only module, checker and override counts. The
`load-path` command already printed "now run `quirin-audit plugin views
--load-path FILE --write`", but its documentation gave the resource view as the
only reason. The user's plugin-composition commits `85a2d7578` and `b8630d7a5`
do not touch `load_path.rs`, `main.rs` or the README. They add `semigroup.rs`
and make every provider crate depend on the SDK, and this card's paths do not
overlap with them.

## Why the second alternative

The entry's identity is the target declaration's lock digest (`sha256`) and its
crate's version (`since`). The core reads both from the load path that the user
load path extends (`plugin_cli::user_contract_dependencies`). If the SDK emitted
the entry, it would have to re-implement `contract_dependency::scan_module`
(link imports, grouped links, inherit directives, QL refusals), resolve
namespaces against the shipped manifest, and read the target crates' locks. It
links no core crate by design (`lib.rs`: "What stays in the core"). An SDK that
writes no entry is already fail-closed, because `load_path_manifest` refuses any
missing or stale entry with `QI014` before any audit. What was missing was
telling the user before that refusal, and checking that the hint cannot miss a
case the core records.

## What changed

- `providers/quirin-provider-plugin/src/dependencies.rs` (new):
  `may_declare_contract_dependencies(text, own_namespace)` is a lexical,
  over-approximate reading. It flags any `quant #link` (a link clause or a
  module-level link import), any `linkage_contract_v1`, and any `contract
  inherit` whose target is not `OWN::` (malformed ones included). Comments are
  not stripped. `dependency_modules` and `reminder` build the user-facing line.
  It has unit tests for positives (clause, grouped, import, marker alone,
  cross-crate and malformed inherit, comment) and negatives (plain module,
  own-namespace inherit, a bound variable spelled `#link` in a quantified
  condition).
- `providers/quirin-provider-plugin/src/main.rs`: `check` prints the reminder
  per crate with `USER.json` as a placeholder. `load-path` prints it after its
  "wrote" line with the real output path.
- `providers/quirin-provider-plugin/src/lib.rs`: `pub mod dependencies`.
- `providers/quirin-provider-plugin/src/load_path.rs`: the module doc names
  `contract_dependencies` beside `resource_view` as written by `views --write`.
- `providers/quirin-provider-plugin/README.md`: the "Two steps write the load
  path" paragraph, and a row in the module table.
- `providers/quirin-provider-plugin/tests/sdk.rs`:
  `check_and_load_path_name_the_modules_whose_dependencies_need_views_write`
  runs the built `quirin-plugin` binary on two template crates, one with a
  linking module. Only the linking crate gets the reminder, from both commands,
  and the written load path carries no `contract_dependencies`.
- `providers/conformance/tests/sdk_load_path_dependencies.rs` (new) and a
  `quirin-provider-plugin` dev-dependency in `providers/conformance/Cargo.toml`
  (with `providers/Cargo.lock`). The conformance crate already links core crates
  as dev-dependencies only, which `packages.rs` asserts.
  - `sdk_dependency_reminder_covers_the_core_scanner`: over every module of the
    shipped load path and of every in-repository user crate (read with
    `UserCrate::read`), a module that the core's `scan_module` records a
    dependency for (an own-namespace inherit excepted, as the loader does) must
    be flagged by the SDK. Measured: 22 crates (12 user), 320 modules; core
    records 6, SDK flags 6. A first version that flagged any `#link` also
    flagged `quirin-provider-cfl:cfl/intrusive_list.qv`, whose quantified
    conditions bind a variable `#link`. It was tightened to `quant #link`, which
    is the core's own introducer. The test also checks, per shipped crate, that
    the core scan agrees with whether the manifest records an entry.
  - `a_linking_user_crate_needs_views_write_and_the_sdk_says_so`: the SDK's
    example crate plus an `acme_calloc` declaration linking `libc::calloc`. The
    SDK names `acme/pool.qv`. The core refuses the SDK's load path with `QI014`
    naming `contract_dependencies`. After `qcore_audit::plugin_cli::views(path,
    true)` it loads, with one entry (`acme_calloc` to
    `quirin-provider-libc::calloc`, form link, `sha256` and `since` recorded).
    Regenerating with the SDK brings the refusal back.
  - `a_crate_without_dependencies_loads_from_the_sdk_load_path_alone`
    (control): an own-namespace `contract inherit acme::acme_pool_get` gives no
    reminder, and the SDK's load path loads with no entry.

There are no changes under `crates/*/src`, `compiler/src` or `proof/`, and no
provider contracts or locks change.

## Soundness and Lean

The change is advisory output in the SDK plus tests. Nothing it computes reaches
a load path, a selection or a verdict. The core reader remains the only
authority and keeps refusing a missing or stale entry. A false negative in the
SDK's reading would only cost a reminder, and the conformance test bounds even
that on the corpus. No gateway rule or semantic definition changes, so the card
adds no Lean module or theorem. No `Unknown` moves.

## Controls

| Case | Base | Tip |
|---|---|---|
| SDK load path, linking crate, core read | `QI014` | `QI014` (unchanged; now preceded by the SDK reminder) |
| Same, after `plugin views --write` | loads, 1 entry | loads, 1 entry |
| SDK load path, crate without dependencies | loads | loads, no reminder |
| `quirin-plugin check`, linking crate | counts only | counts plus reminder naming the module |

No production verdict was measured, because the change cannot reach one.

## What stays open

Nothing for this follow-up. The first alternative (the SDK emitting the entry)
is deliberately not taken, for the reason above. No new follow-ups.

## Files likely to conflict

`providers/quirin-provider-plugin/README.md` (module table),
`providers/quirin-provider-plugin/src/main.rs`,
`providers/quirin-provider-plugin/tests/sdk.rs`,
`providers/conformance/Cargo.toml` and `providers/Cargo.lock` (another card
adding a provider dependency), and the generated `docs/reports/INDEX.md`.

## Gate

Targeted runs (build lane): `cargo test --manifest-path providers/Cargo.toml -p
quirin-provider-plugin -p qcore-provider-conformance --lib --test sdk --test
sdk_load_path_dependencies` exited 0 (11 + 8 + 3 + 4 passed).
`cargo clippy --manifest-path providers/Cargo.toml -p quirin-provider-plugin -p
qcore-provider-conformance --all-targets --locked --offline -- -D warnings`
exited 0. The LLP64 fixture scan over the changed paths exited 0 (no C
fixtures). The scoped gate result is recorded below.

Scoped gate, `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base
482b74789` (never `--full`). The plan selected no Lean step, the provider gate,
the Python suite and 13 rust-suite targets reached through the providers tree.

| Run | Tip | Exit | Counts |
|---|---|---|---|
| first (`private/gate/`) | `90002d138` | 1 | python 938 tests, 1 failure: `test_tracked_files` rule-29 tripwire on the new test's `read_dir` copy of the SDK fixture; every other step 0 (rust-suite 363/0/1 ignored, provider-test 237/0/1) |
| second (`private/gate2/`) | `14c156bd1` | 0 | fmt, root clippy (5), provider fmt/clippy, package build and verify 0; python 938 ok; rust-suite 13 targets 363 passed, 0 failed, 1 ignored; provider-test 83 summaries, 237 passed, 0 failed, 1 ignored |

The fix between the two runs copies the example crate's three files by name
instead of walking the fixture directory. `python3 scripts/check_lean_audits.py`
(lean lane): exit 0, 696 audits passed (no proof change). None of the seven
tests broken on main by `fa88eb594` is in the scoped plan, so none ran.
