# Windows CI: one host-target unit left; CI job bounds raised (integrate/r121)

USER DECISION 2026-12-03: two CI logs after integrate/r120: the `providers`
job cancelled in `teardown_capability` and Windows failing
`ledger_route::tests::transitions_certify_the_helper_and_refuse_its_bare_update`.
Base main `2cc30f1af`.

## Windows

integrate/r116 made `ledger_route.rs`'s `read_with` read under Fluent Bit
`046accf6`'s recorded target and spell `size_t` as that target does
(`unsigned long`). `transitions_certify_the_helper_and_refuse_its_bare_update`
builds its primary unit with `unit()` directly, which still read under the
host target; on Windows Clang spells `size_t` `unsigned long long` there, and
route T refused ("callback parameter type outside selected Unix profile").
r116's check forced only the Rust host model, so it could not see a
host-target Clang unit.

* `unit()` now applies the recorded target, so no unit of the module falls
  back to the host's.
* `ledger_append_region.rs` read `flb_filter_do`'s pinned body
  (`fixtures/fb_046accf6/filter_do_body.c`) under the host target in three
  places; it now reads under the recorded target like the append beside it.

**Windows simulation.** A `QCORE_CLANG` wrapper adds
`--target=x86_64-pc-windows-msvc` to every Clang call that names no target
(how Windows Clang reads a host-target unit), together with `Model::HOST`
forced to `Llp64` (a temporary mutation on a scratch tree). The ledger tests
under it:

| Tree | Result |
|---|---|
| main `2cc30f1af` | 49 passed, 1 failed: `transitions_certify_the_helper_and_refuse_its_bare_update` (CI's failure) |
| fix `3b7b91da9` | 50 passed |

Over the whole gateway library at the fix: 1,675 passed, 2 failed, both tests
that choose their fixture by `cfg!(windows)`, which the simulation cannot
flip (`c_frontend_identity::routes_g_and_t_read_the_identity_clang_prints`,
`legacy_derived_summary::checked_indexed_child_lookup_keeps_borrowed_result_summary`;
both pass on Windows in CI). No other Windows-only failure.

## CI job bounds

integrate/r118 set `timeout-minutes` without measured run times. The
`providers` job overran its 120: here
`real_package_proposes_teardown_readings_without_admitting_false_contracts`
alone takes 6 min 49 s (3.2 GB peak, not a memory failure) and the provider
tests took 76-127 minutes in this host's landing gates. Every bound r118 added
is raised to a ceiling a healthy run stays far below, still under GitHub's
360-minute default: `rust-lint` 90, `rust` 300, `providers` 300, `windows`
330, `macos` 240 (`lean` keeps its own 15).

No analyser, rule, contract or Lean change; no verdict can move.
