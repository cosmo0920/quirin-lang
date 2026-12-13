# FQ-09: USER-LOAD-PATH-CHECKER-ORDER

Card for matrix follow-up `USER-LOAD-PATH-CHECKER-ORDER` (registered by
LIBCURL-PROVIDER-PLUGIN; triaged by FT-4, Batch C, effort S, area tooling).
USER DIRECTION 2026-12-13: one card per remaining named follow-up. Base
`bfdd25118`.

## Increment

**FQ-09.** Records-only retirement under the common brief's "Check before you
build" stop case: the follow-up was already discharged on the base. Commit
`7cfc81496` ("quirin-provider-plugin: sort user load-path checkers and
overrides by crate name (USER-LOAD-PATH-CHECKER-ORDER)") makes
`quirin-plugin load-path` emit crate records, checker bindings and overrides
in crate-name order whatever the argument order, and adds an
unsorted-argument test. It landed without retiring the matrix entry, so the
entry stayed open and FT-4 triaged it. No code, contract, lock or verdict
changes.

## Evidence

- The follow-up's DISCHARGE line: "the generator sorts bindings by crate (or
  the check compares as sets), with a test generating from unsorted
  arguments."
- `git merge-base --is-ancestor 7cfc81496 d861b75a6` and
  `... 7cfc81496 bfdd25118` both succeed. The fix predates both the triage
  revision and the base.
- `providers/quirin-provider-plugin/src/load_path.rs::user_load_path`, lines
  82-88 at the base, collects `crates` into `sorted_crates`, sorts by `name`,
  and runs the single emission loop over that list. Records, `checkers` and
  `overrides` are therefore all in crate order. The earlier records-only
  `sort_by` was removed.
- `providers/quirin-provider-plugin/tests/sdk.rs::unsorted_crate_arguments_emit_sorted_checkers_and_overrides`
  instantiates `quirin-provider-zeta` and `quirin-provider-alpha`. It generates
  from `[zeta, alpha]` and from `[alpha, zeta]`, asserts that the two documents
  are equal, and asserts that both the crate names and the checker bindings'
  crates come out alpha first.
- Re-measured at the base: `sh private/toolchain/env.sh python3
  scripts/gate_slot.py build -- cargo test --manifest-path providers/Cargo.toml
  -p quirin-provider-plugin --test sdk` exit 0, 7 passed, 0 failed, including
  that test.
- `providers/README.md` already states that "`quirin-plugin load-path` sorts
  crates and their bindings by crate name regardless of argument order".
- The checker side is order-independent by construction. The repository
  catalog `providers/user-crates-load-path.json` is now rendered by
  `providers/contracts.py` (`maintain_user_load_path`) from
  `user_load_path_packages`, which returns `sorted(users)`.

## What changed

- `docs/reports/fq-09-user-load-path-checker-order/README.md`: this report.
- `docs/reports/fq-09-user-load-path-checker-order/integration-amendments.json`:
  retires `USER-LOAD-PATH-CHECKER-ORDER` with the evidence above.
- `docs/reports/INDEX.md`: regenerated.

There are no changes under `crates/*/src`, `compiler/src`, `providers/` or
`proof/`. No theorems were added.

## What stays open

Nothing for this follow-up.

## Findings

- A direct commit on main (`7cfc81496`) discharged a named follow-up without
  retiring it, and the triage on `d861b75a6` ranked it ACTIONABLE. Any other
  follow-up whose id appears in a commit subject before `d861b75a6` may be
  stale in the same way. A check is
  `git log --oneline d861b75a6 --grep <ID>`.

## Files likely to conflict

None beyond the generated `docs/reports/INDEX.md`.

## Gate

| Command | Exit | Notes |
| --- | --- | --- |
| `cargo test -p quirin-provider-plugin --test sdk` (providers workspace, build slot) | 0 | 7 passed; log `private/fq09-sdk-test.log` |
| `python3 scripts/apply_amendments.py <amendments> --check` | 0 | retires the follow-up |
| `python3 scripts/check_report_hygiene.py` | 0 | passed |
| `python3 scripts/gate_scope.py --base bfdd25118 --out private/gate` | 0 | scoped, 3 steps (submodules, fmt, Python 922 tests, 0 skipped); no Rust, Lean or provider step planned; log `private/gate-scope.log` |
