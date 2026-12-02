# Windows CI: Linux-only test items and target spellings (integrate/r116)

USER DECISION 2026-12-02: "We need to address the failures on Windows" and
"these errors should be fixed" (two Windows CI logs after the integrate/r115
batch), then "land r116 and r117, clean up after". Base main `0ff3b6d9d`.

## Causes

Neither is visible to this host's Linux gates.

1. `crates/qcore-c-gateway/tests/cross_unit_summary/obligation_carry.rs`
   (CROSS-UNIT-OBLIGATION-CARRY, integrate/r115): `HOME`, `HOME_CALLER` and
   the `check_legacy_safety_certificate` import were used only by the
   `#[cfg(all(target_os = "linux", target_env = "gnu"))]` premised-home
   tests, so the Windows test target failed `-D warnings` (unused import,
   dead constants).
2. The ledger tests that read Fluent Bit `046accf6` text under its recorded
   target (`tests/fixtures/fb_046accf6/TARGET`, LP64) stated `size_t` in the
   host's spelling, `unsigned long long` on Windows. Route T refused the
   signature or a callback parameter ("outside the selected Unix profile")
   and rule 92 refused the ledger type, in eleven tests of
   `ledger_append_region.rs` (r109), `ledger_loop_sites.rs` (r103) and
   `ledger_route.rs` (r112).

## Fix

* `obligation_carry.rs`: the three items carry the same `cfg` as their users.
* `ledger_append_region.rs` shadows `SIZE_T` with `FB_SIZE_T` (LP64's
  spelling), as integrate/r110's `mem_buf_limit` module does.
* `ledger_loop_sites.rs` reads a local `backlog_spec` with `FB_SIZE_T`.
* `ledger_route.rs` reads every unit, pinned and synthetic (which spells
  `__SIZE_TYPE__`), under the recorded target and spells `size_t` as that
  target does, replacing its `cfg!(windows)` spelling and the separate
  `read_pinned` helper. `FB_SIZE_T` is `pub(crate)` for it.

No analyser, rule, contract or Lean change; no verdict can move.

## Checks on this host

* `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc
  --keep-going -- -D warnings` (the Windows Rust target is installed; check
  only, no link) reproduced the three CI errors and exits 0 after the fix.
* The 49 ledger unit tests and the 8 `cross_unit_summary` tests pass.
* With `Model::HOST` forced to `Llp64` in `tests/support/memory_model.rs`
  (a temporary mutation, reverted), none of the eleven tests that failed on
  Windows fails; the twelve that do read synthetic text under the host
  target, which is Linux here, and pass on Windows (none is in the CI log).
* The tests themselves run on Windows only in CI; the next Windows run is the
  confirmation.
