# FQ-63: W45-SUBCOMMAND-HOST-REPORT-TRUST

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `04699617c`, branch `card/fq-63-w45-subcommand-host-report-trust`.
Follow-up `W45-SUBCOMMAND-HOST-REPORT-TRUST` (source
[w45-audit-subcommand-plugins](../archive/waves-40-47/w45-audit-subcommand-plugins/README.md);
triage [FT-2](../ft-2-followup-triage/README.md) row 9, effort S, area tooling,
no `depends_on`).

## Increment paragraph

**FQ-63 W45-SUBCOMMAND-HOST-REPORT-TRUST** (2026-12-16; base `04699617c`).
A `quirin-audit` subcommand joins host verdicts from `--audit-report` as given
only when the report is bound to what the audit wrote. Every route that writes
a report now writes `report_sha256` (the report's SHA-256) into the
`<report>.invocation.json` it writes after it (`current_route::write_invocation`),
so the invocation binding exists for real reports. Before, no route wrote it,
so no real report was ever bound that way. The `.qo` binding now
requires every unit row of the report to equal, member for member, a row the
verified `--qo` checkpoints record. Before, it compared only the report's
`source_revision` with the checkpoint's, so a hand-edited row kept its forged
`Safe`. The decision is `classify_host_report_trust`. Any contradicting record
makes the report tampered: an unusable sibling record, another digest, or a
checkpoint that records a row's file only by other rows. A matching digest or
full row coverage binds the report, and anything else leaves it unbound. A
tampered or unbound report joins every host row with `Unknown`, with a named
reason (`host-report-tampered:` / `host-report-unbound:`).
`QCore.SubcommandCertificateRoute` gains `InvocationEvidence`,
`CheckpointEvidence` and `classifyHostTrust`, with five audited theorems. The
main one is `safe_host_row_requires_binding`: a host row stays `safe` only if the
host said `safe`, no record contradicts the report, and a matching digest or
full checkpoint coverage binds it. A 20-row `decision-vectors/1` table binds
the Lean decision to Rust. No pinned verdict, lock or vector moves; the change
only lowers host rows of unbound reports. The follow-up is retired, and two
residuals are registered: `HOST-REPORT-AUTHENTICATION` and
`SUBCOMMAND-HOST-REPORT-SCOPE`.

## 1. Check before building

At base the entry was open in `named_followups` with the triage's text.
Commit `8eac80eab` (W45 subcommand certificate replay and host-report trust)
had added `HostReportTrust`, `verify_host_report_trust` and
`apply_host_report_trust`, the Lean `applyHostTrust` theorems, and controls
that wrote the sibling record by hand. It did not retire the entry. Measured
against the DISCHARGE line, two gaps remained:

1. **The invocation binding never bound a real report.** The check reads
   `report_sha256` from `<report>.invocation.json`. Of the four writers of that
   record (`current_cli.rs`, `no_build.rs`, `lib.rs`, and the subcommand
   route itself), only the subcommand route wrote `report_sha256`, and only
   for its own record. A report from `quirin-audit current`, `contracts` or a
   configured run was therefore always `Unbound`. That fails closed, but it
   makes the binding the follow-up asks for unreachable. Only a hand-written
   sibling record could bind.
2. **The `.qo` binding was forgeable.** `verify_host_report_trust` returned
   `BoundByCheckpoint` when the report's top-level `source_revision` equalled
   a verified checkpoint's revision. The configured route writes that key
   (`AuditReport::write`). A report whose unit rows were edited, for example a
   `status` changed to `Safe`, kept its revision and bound, so the forged
   `Safe` was published. The loop also returned on the first checkpoint
   carrying a revision.

## 2. What changed

- `crates/qcore-audit/src/current_route.rs`: `write_invocation` reads the
  report it sits beside and adds `report_sha256` unless the caller already
  named one, as the subcommand route does for its record. All callers write
  the record after the report.
- `crates/qcore-audit/src/subcommand_plugins.rs`:
  - New `InvocationEvidence`, `CheckpointEvidence` and `HostTrustClass`, and the
    pure decision `classify_host_report_trust`.
  - `checkpoint_unit_rows` reassembles a verified checkpoint's unit rows from
    its preparation, lowering and verdict members. These are the rows
    `compose` writes into the report.
  - `checkpoint_row_evidence` marks each report row as recorded (an equal
    checkpoint row exists), contradicted (its file is recorded, but by no equal
    row) or unrecorded.
  - `verify_host_report_trust` gathers both kinds of evidence and maps the
    class to `HostReportTrust` with its reason. `BoundByCheckpoint` now names
    every checkpoint digest (`checkpoints_sha256`).
  - `prepare` keeps each `--qo` file's rows with its digest
    (`VerifiedCheckpointRows`).
  - `apply_host_report_trust` and `compose_audit_report_rows` are unchanged.
- `crates/qcore-audit/src/linker_parity.rs`: its `#[path]` module
  `decision_vectors` becomes `pub(crate)`. A second `#[path]` module of the
  same file is `clippy::duplicate_mod`, so the new binding uses this one. No
  behaviour change.
- `crates/qcore-audit/tests/vectors/subcommand_host_report_trust.vectors.json`
  holds the 20-row table: every invocation and checkpoint evidence pair.
  `proof/QCore/Vectors/SubcommandCertificateRouteVectors.lean` is generated
  from it.
- `proof/QCore/SubcommandCertificateRoute.lean` and
  `proof/AuditSubcommandCertificateRoute.lean` hold the model and its audit;
  `proof/QCore.lean` is regenerated.
- `crates/qcore-audit/tests/current_cli.rs` and `tests/no_build_cli.rs`: the
  real `current` and `contracts` runs record the report's digest.
- `docs/development/audit-subcommand-plugins.md`: a paragraph on which host
  verdicts are trusted.

Nothing under `compiler/src` changes. The `crates/*/src` changes are those
above: a stricter trust decision and one added key in invocation records.

## 3. Theorems

All are in `QCore.SubcommandCertificateRoute` and printed in
`AuditSubcommandCertificateRoute.lean`. None depends on a project axiom.

| Theorem | Statement |
|---|---|
| `contradiction_is_tampered` | a contradicting record always makes the class `tampered` |
| `bound_requires_binding_record` | `boundByInvocation` implies `digestMatches` and no contradiction; `boundByCheckpoint` implies `allRowsRecorded` and no contradiction |
| `safe_host_row_requires_binding` | `applyHostTrust host (classifyHostTrust i c) = safe` implies `host = safe`, no contradiction, and `i = digestMatches ∨ c = allRowsRecorded` |
| `no_record_is_unbound` | no record, a digest-less record, or unrecorded rows give `unbound` |
| `bindings_reachable` | both bindings are reachable |
| `classify_host_trust_vectors_hold`, `_count` (generated) | the 20 vectors agree with `classifyHostTrust` |

## 4. Rust binding and controls

- `host_report_trust_decision_vectors_hold` runs the 20 vector rows through
  `classify_host_report_trust`.
- `host_report_trust_binds_by_invocation_digest_or_checkpoint_rows` writes real
  `.qo` files (`Checkpoint::to_bytes`, then `CheckpointReader::verify`) and
  reads them back as `prepare` does. It also checks that the read-back rows
  equal the written ones, including a float member.

  | control | class | host `a.c` |
  |---|---|---|
  | rows recorded by the checkpoint, no sibling record | `BoundByCheckpoint` | `Safe` |
  | report says `Safe`, checkpoint records `a.c` `Unknown` | `Tampered` | `Unknown` |
  | the same, with a matching sibling digest | `Tampered` | `Unknown` |
  | checkpoint of other files only | `Unbound` | `Unknown` |
  | sibling record without `report_sha256` | `Unbound` | `Unknown` |
  | malformed sibling record | `Tampered` | `Unknown` |

- `host_report_trust_distinguishes_bound_unbound_and_tampered` (base) covers
  no record (`Unbound`), a matching digest (`BoundByInvocation`, `Safe` kept)
  and another digest (`Tampered`).
- `written_invocation_records_bind_their_report` checks that a record written by
  `write_invocation` binds its report, and that a digest named by the caller is
  kept.
- The integration tests `current_cli` (the `current` run's
  `out/report.invocation.json`) and `no_build_cli` (the `contracts` run) assert
  `report_sha256` equals the written report's SHA-256.
- The `tests/subcommand_plugins.rs` and `user_contract_plugins.rs`
  route tests already bound their host reports with a sibling digest
  (`5a354c2f2`), and they pass unchanged.

Not enrolled in `adversarial_never_safe.json` or `rule_entry_points.rs`.
Those hold C gateway shapes, and this is an input-trust decision of the audit
command line, not a gateway rule.

## 5. Verdict movement

No pinned verdict, lock, vector or corpus expectation moves. The change only
lowers host rows: a report that was bound by revision alone, and now has an
unrecorded or contradicted row, is `Unbound` or `Tampered`. No Fluent Bit
audit was run: production audits publish no subcommand join, and the
invocation key is provenance beside the report. The new `report_sha256`
member changes the bytes of every `*.invocation.json`. No test or record pins
those bytes. They carry `cwd`, timings and job counts, and
`quirin-audit-plugin-measure` classes its sides' `invocation.json` and
`resource-diagnostics.invocation.json` as records, not compared outputs.

## 6. What stays open

- **`HOST-REPORT-AUTHENTICATION`** (registered). The invocation record and a
  `.qo` file are integrity records, not signatures. A report edited without
  its record is refused, but a report rewritten together with its record (or
  with a re-sealed `.qo`) is not detected. Telling that apart needs a key or a
  trusted store, which is a design decision. The
  [gate-time plan](../../plans/gate-time-reduction/README.md) R10 reads this
  follow-up as "authenticated host report bindings". That reading is now
  tracked by this entry.
- **`SUBCOMMAND-HOST-REPORT-SCOPE`** (registered).
  [STABILITY-REEVAL-5](../archive/language-and-tooling/stability-reeval-5/README.md)
  §3.2 proposed widening this follow-up, but that was never applied. A bound
  report that covers a subset of units still gives an aggregate verdict over
  that subset. The joined rows also carry none of the host's profile, scope or
  assumptions from the verdict tuple. Binding does not address either.

## 7. Files likely to conflict

`crates/qcore-audit/src/subcommand_plugins.rs`,
`crates/qcore-audit/src/current_route.rs` (`write_invocation`),
`crates/qcore-audit/src/linker_parity.rs` (one line), `proof/QCore.lean`
(generated), `docs/development/audit-subcommand-plugins.md`, and
`docs/reports/INDEX.md` (generated).

## 8. Gate

Scoped card gate on tip `0dbd476a9` (code `ca9a57379`):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 04699617c --out private/gate`,
exit 0, 10 steps passed (log `private/gate/`, worktree-private).

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (qcore-audit, qcore-compiler, qcorec, libcurl and openssl plugins; all targets) | 0 | |
| clippy qcore-verification / quirin-audit-plugin-measure (read-census targets) | 0 / 0 | |
| lean (`check_lean_audits.py`, whole: a proof root changed) | 0 | 693 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests, 0 skipped |
| rust-suite (`run_test_binaries.py`, scoped packages and targets) | 0 | 239 units, 2,915 passed, 0 failed, 9 ignored |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | |

Before the gate, outside it: `cargo clippy -p qcore-audit --all-targets
--target x86_64-pc-windows-msvc -- -D warnings` exit 0, and the LLP64 fixture
scan (`llp64_fixture_scan.py --stdin` over the changed files) exit 0 with 0
hazards (no C fixture added).
