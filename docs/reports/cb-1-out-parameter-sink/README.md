# CB-1: out-parameter as ownership sink

**Increment.** Card CB-1 (USER DIRECTION 2026-12-14: "We have some custody
breakage paths so we need to fix them"; base `1e576b48c`). The external
evaluation's row 1, Fluent Bit's `cm_utils_variant_convert` (26af7778,
`plugins/processor_content_modifier/cm_utils.c:159-447`), was a false-positive
leak: every branch assigns a fresh variant to `tmp` and the success exit
stores it through `*output_value`. The leak leaf did not come from an
out-slot rule. The store is refused (`store through `*output_value` without
an out-parameter contract`), and rule 5l's refused hand-on, which withdraws
what a refused statement hands on, reads only the stored binding's targets.
The state join widens a binding past eight sites to `unknown` with its
targets cleared, so the refused store withdrew nothing and `return FLB_TRUE;`
was accused of the variants' leaks. New gateway rule 74q: at a refused
unsanctioned out-slot store, every live identity the value may be (its live
targets, or every live identity for an `unknown` binding) carries an
unresolved effect. It only withdraws: the row keeps its refusal and moves
`Unsafe` -> `Unknown`, never `Safe`. `QCore.UnsanctionedStoreSink` and its
generated vectors hold 13 audited theorems, bound to Rust by the
single-source decision vectors `unsanctioned_store_sink.vectors.json`; the new
locked suite
`tests/unsanctioned_store_sink.rs` has 17 cases, including both Fluent Bit
true-positive shapes, which keep their leaks. No existing suite or pin moves.

[Prediction](PREDICTION.md) (committed before the implementation, `e855c44f6`)
holds the reproduction and the attribution.

## Why a refusal and not a modelled transfer

The function declares a return-code disposition (`ne 0` ->
`resource_out(output_value, nullable)`, `eq 0` -> borrowed). Rule 12s(2)'s
class row would discharge the store into the caller's slot. It validates
only a restricted body that is `Safe` with no diagnostic, and this body keeps
three other leaves whatever the slot reads: the widening itself, the
`errno` indirect read (`(*__errno_location ())`) and `UnknownAlias
input_value/tmp`. Below the widening bound the same shape already validates:
the suite's `known_08_declared` case is `Safe`. So the sound move here is
preference 2 of the common brief: the leak leaf is withheld behind the
named refusal the row already carries, and the row is `Unknown`.

## Per-site table

Gateway, the verbatim preprocessed body at 26af7778 with the contracts it
calls restated (scratch probe, `private/cb1_probe.rs.txt`, not committed),
and the route's own rows (narrow `current --selection`, see
[Measurement](#measurement)):

| Site | Base verdict and leaf | Tip verdict and leaf | Reason |
|---|---|---|---|
| `cm_utils_variant_convert` (gateway, verbatim body) | `Unsafe`: 4 `Leak` at `return FLB_TRUE;` beside the store refusal, the widening, the `errno` read and `UnknownAlias input_value/tmp` | `Unknown`: the same four refusals, no leak | 74q withholds the widened `tmp` at the refused store |
| `cm_utils_variant_convert` with HEAD's `if (!tmp) return CFL_FALSE;` guard (gateway) | `Unsafe`: 24 `Leak` at the guard, 4 at the return | `Unsafe`: 24 `Leak` at the guard | The guard's null edge is read over the widened binding: CUSTODY-BREAKAGE-WIDENED-NULL-GUARD |
| callers (`w`, `leaky` in the probe) | `Unknown` (`relational-untested`) | unchanged | They read the declaration; `!= 1` reaches disagreeing classes |

The route's rows for the site and for the two true-positive controls
(`metrics_add_kvlist`, `process_label_modification_kvlist_setting`) are in
[Measurement](#measurement).

## Gateway suite: base and tip

`tests/unsanctioned_store_sink.rs` measured with the hook disabled (base
reading) and enabled (tip); lock `locks/unsanctioned_store_sink.verdicts.lock`
pins the tip.

| Case | Base | Tip |
|---|---|---|
| `widened_09_undeclared`, `widened_10_undeclared` | `Unsafe` (`leak`, widening, store refusal) | `Unknown` (widening, store refusal) |
| `widened_09_declared` (cm_utils.qv's disposition) | `Unsafe` (same) | `Unknown` (same) |
| `collateral_widened_other_live` (stated collateral) | `Unsafe` (`leak`) | `Unknown` |
| `control_double_release_kept` | `Unsafe` (`double_release`, `leak`) | `Unsafe` (`double_release`) |
| `control_leak_after_store`, `control_unstored_leak_off_the_store_path`, `control_known_binding_other_leak` | `Unsafe` (`leak`) | `Unsafe` (`leak`), unchanged |
| `caller_drops_delivery` (a caller of the declared disposition drops the object) | `Unsafe` (`leak`) | unchanged |
| `caller_releases_delivery`, `known_08_declared` | `Safe` | unchanged |
| `known_08_undeclared`, `known_02_undeclared`, `null_store`, `untracked_store` | `Unknown` (store refusal) | unchanged |
| `tp_otel_envelope_insert_failure`, `tp_labels_ra_create_failure` | `Unsafe` (`leak`) | unchanged |

`control_double_release_kept`'s base `leak` was the stored variants' (the
same accusation as the `widened_*` cases) and is withdrawn. Its
`double_release` of `z`, released twice before the store, stays, which is the
point of the control.

## What changed

- `crates/qcore-c-gateway/src/legacy_unsanctioned_store_sink.rs` (new):
  `stored_sites` (the live targets of a known binding, every live identity
  for an `unknown` one, nothing for an unbound value) and `withhold` (rule
  5l's `refused_operands::withdraw` cascade).
- `crates/qcore-c-gateway/src/legacy_transfer.rs`: the module declaration
  and one hook in `transfer_base`'s unsanctioned-destination arm. The stored
  sites are read before `reject_unsanctioned_store` poisons the bindings and
  are withheld after it. The refusal, its text and the poisoning are
  unchanged.
- `crates/qcore-c-gateway/tests/unit/legacy_unsanctioned_store_sink.rs`
  (new): the decision vectors against `stored_sites`, the widened whole-set
  case, and the check that withholding only adds unresolved sites.
- `crates/qcore-c-gateway/tests/vectors/unsanctioned_store_sink.vectors.json`
  (new, `decision-vectors/1`, 7 rows of the per-site decision) and the
  generated `proof/QCore/Vectors/UnsanctionedStoreSinkVectors.lean`.
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` (two
  cases citing 74q: `widened-out-slot-store-refused`, never `Safe`, and
  `widened-out-slot-store-later-leak`, `Unsafe` only) and
  `tests/support/rule_entry_points.rs` (rule 74q's entry,
  `unsanctioned_store_sink::stored_sites`).
- `crates/qcore-c-gateway/tests/unsanctioned_store_sink.rs` and its lock
  (new, 17 cases).
- `proof/QCore/UnsanctionedStoreSink.lean`, `proof/AuditUnsanctionedStoreSink.lean`
  (new); `proof/QCore.lean` regenerated.
- `docs/agents/rules/74q.md` (new); `docs/agents/gateway.md` and
  `docs/agents/README.md` regenerated.

No change under `compiler/src`; nothing under `providers/` (no contract
edit, so no lock sync).

## Theorems (`QCore.UnsanctionedStoreSink`)

- `stored_sites_are_live`, `a_known_binding_withholds_only_its_targets`:
  only live identities, and for a known binding only its targets.
- `agrees_with_the_hand_on_rule`: on a known binding the sites are rule 5l's.
- `the_rule_changes_no_status`, `the_rule_only_withdraws`,
  `an_unstored_site_keeps_its_report`: a withdrawal only, with precision.
- `a_widened_store_withholds_every_live_site`: the repair.
- `the_old_reading_withholds_nothing`, `the_old_reading_accuses`: the defect.
- `the_unknown_collateral`: the stated collateral, as an existence.
- `a_withheld_row_is_never_safe`: the rule fires beside the refusal.
- `withheld_site_agrees`: the per-site decision `withheldSite` is
  `storedSites`, for every binding shape.
- `QCore.Vectors.UnsanctionedStoreSinkVectors.site_vectors_hold` (generated):
  the 7 single-source rows, which the Rust unit test also runs against
  `stored_sites`.

All 13 are audited in `AuditUnsanctionedStoreSink.lean` (axioms: `propext`,
`Quot.sound` or none).

## Measurement

Pending the audit slot (the narrow route over the six units, base and tip).

## Gate

Scoped card gate on `33867676c` (`sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 1e576b48c --out private/gate-2`), exit 0, "8
steps passed" (log `private/gate-2/`, worktree-private):

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, a proof root changed) | 0 | 658 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 929 tests |
| rust-suite (`run_test_binaries.py`) | 0 | 765 units, 11,138 passed, 0 failed, 25 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

The first attempt (`private/gate/`, on `b11486650`) failed its Python step on
three enrollment tests: rule 74q had no adversarial case or entry point, and
the module declared a hand-copied `const SINK_VECTORS`. Commit `33867676c`
fixed both, and that run was stopped before its rust-suite started. Also
run: Windows-target Clippy (`cargo clippy -p qcore-c-gateway --all-targets
--target x86_64-pc-windows-msvc -- -D warnings`, separate target dir), exit
0; `gateway_verdicts.py check --base 1e576b48c`, OK (14 locks, 313 suites);
`gen_decision_vectors.py --check`, OK; `apply_amendments.py --check`, valid;
`check_report_hygiene.py`, passed; LLP64 fixture scan over the new test
files, 0 counted.

## Findings and follow-ups

- **CUSTODY-BREAKAGE-OUT-PARAMETER-SINK** (registered): the leak is
  withdrawn, but the transfer into the caller's slot is still not modelled
  for a body that widens. The declared row needs the whole restricted body
  `Safe`, and the widening, the `errno` read and the `UnknownAlias` remain.
- **CUSTODY-BREAKAGE-WIDENED-NULL-GUARD** (registered): at Fluent Bit HEAD
  (`dafdf395f` added `if (!tmp) return CFL_FALSE;`) the null edge of the
  guard is read over the widened binding, which cannot be refined, so every
  site `tmp` may hold is accused at the guard (24 leak leaves on the probe).
- **REFUSED-HAND-ON-WIDENED-BINDING** (registered): rule 5l's
  `handed_sites` reads only a binding's targets for every refused statement,
  so a refused call, return or member store that hands on a widened binding
  withdraws nothing. 74q repairs the out-slot store only.

## Files likely to conflict

`crates/qcore-c-gateway/src/legacy_transfer.rs` (module list near the top,
the unsanctioned-destination arm), the generated `docs/agents/gateway.md`,
`docs/agents/README.md` and `proof/QCore.lean` (rerun the generators).
