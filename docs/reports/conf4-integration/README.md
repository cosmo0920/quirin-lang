# CONF4-INTEGRATION: CONF-16, CONF-17, CONF-18, CONF-19 and CONF-20

This page records what the integrator did while assembling `integrate/conf4`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `9fc134bad`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [CONF-16](../conf-16-member-prepass-source-location-fallback/README.md) | `MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK` | The member-facts pre-pass (rule 12n) and the outer selection's record graph (rule 31) refuse a fallback `-E -P` text naming any of the four source-location builtins, so the unit is unread (`member_prepass::read_unit_text`, `QCore.MemberPrepassSourceLocation`, 4 decision-vector rows); registers none |
| [CONF-17](../conf-17-conf-gateway-file-transport-marked-frontend/README.md) | `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND` (first slice) | `__builtin_FILE_NAME` against a spelled input with a directory part is answered with the portable last component when the text names only it, and the analysed source context's own Clang reads carry the request's input identity (rule 11ab amended, `QCore.SourceLocationBuiltins`, 32 decision-vector rows); registers `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND` |
| [CONF-18](../conf-18-conf-scalar-call-recursion/README.md) | `CONF-SCALAR-CALL-RECURSION`, `W48-QR-SCALAR-CALLS-FIELD-WRITE` | `source.scalar-calls.v1` admits recursion under the closed-run budget rule and scalar field writes of record locals under `mut` (`QCore.ScalarCallRecursion`, `QCore.ScalarCallsFieldWrite`); registers `SCALAR-CALL-RECURSION-TERMINATION-MEASURE` |
| [CONF-19](../conf-19-conf-r07-literal-routes/README.md) | `CONF-R07-LITERAL-ROUTES` | R07's 14 fixed-width and float literal positions over seven reading sites are inventoried and pinned at each extremum and one past (`compiler/tests/r07_signed_literal_routes.rs`); registers `EXTERN-FLOAT-BINDING-DIRECT-RENDER` |
| [CONF-20](../conf-20-conf-o00-recensus/README.md) | `CONF-O00-RECENSUS` | O00's 38-row premise inventory is re-censused at `ee7b6e8ae` (`premises-recensus.json`, held to the tree by `o00_premise_recensus.rs`); registers `O00-CHUNK-BACKEND-CONSTRUCTORS` and `O00-CALLER-SUCCESS-EXIT-RESIDUALS` |

## Decisions

- **Merges.** Every conflict was in the generated `docs/reports/INDEX.md` and
  `docs/reports/README.md` (regenerated). No source conflict. One integration
  commit, `f503aeb6b`, adds the `LegacyInstruction::OffsetReturn` arm that
  main's rule-124 fix (`0edd2f505`) left uncovered in the exhaustive match of
  `compiler/examples/alias_aggregate_probe.rs`; it is display-only, and
  `clippy --all-targets` failed for `qcore-compiler` without it.
- **Amendments.** All five `integration-amendments.json` files applied
  unchanged in merge order with `--profiles-base origin/main`; each retired id
  was present and each registered id absent beforehand, so no filtered copy
  was needed. Six follow-ups retired
  (`MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`,
  `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND`, `CONF-SCALAR-CALL-RECURSION`,
  `W48-QR-SCALAR-CALLS-FIELD-WRITE`, `CONF-R07-LITERAL-ROUTES`,
  `CONF-O00-RECENSUS`), five registered
  (`CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`,
  `SCALAR-CALL-RECURSION-TERMINATION-MEASURE`,
  `EXTERN-FLOAT-BINDING-DIRECT-RENDER`, `O00-CHUNK-BACKEND-CONSTRUCTORS`,
  `O00-CALLER-SUCCESS-EXIT-RESIDUALS`) and three amended
  (`CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`, `W48-QR-CLOSURE-VALUES`,
  `W48-QR-RECORD-FIELD-WHOLE-WRITE`); the matrix holds 1,146 follow-ups
  before and 1,145 after. STATUS's registered follow-ups are re-derived as
  `len(named_followups)`: 1,145.
- **Requirement rows.** The amendments schema has no operation for them, so
  the cards' stated edits were made in merge order, each against the text
  left by the previous card and each asserting that its old text occurs
  exactly once in its field and in its file, in the cards' words. CONF-16,
  CONF-17 and CONF-18 ran first from one integrator script, then CONF-19's
  own `scripts/r07_row.py --write` (its dry run exited 0 first), then CONF-20
  and the R02 alignment:
  - CONF-16: R10's sentence after "(rule 11ab, CONF-11; answering
    __builtin_LINE from line-marked coordinates is
    CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND)." gains the pre-pass sentence.
    The card names `acceptance.json` only; the matrix copy carries the same
    boundary, so the insertion is mirrored there.
  - CONF-17: R10's `__builtin_FILE_NAME` clause (both files). The rank-7
    queue entry keeps its slot for the successor (user decision, as conf2
    did): `area`, `trackers` and `status` become
    `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND` and its title, `evidence` the
    card's report. A closed `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND`
    entry is recorded with that residual. In the closed
    `CONF-GATEWAY-FILE-TRANSPORT` entry's `residual_trackers`,
    `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND` is replaced with
    `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`.
  - CONF-18: R04's recursion/closure/mutation clause (both files) and the
    card's report in R04's `acceptance.json` `evidence` (as conf3 did for
    CONF-12; the matrix row's `wave_evidence` is unchanged). The rank-13
    entry closes with `SCALAR-CALL-RECURSION-TERMINATION-MEASURE` and
    `W48-QR-CLOSURE-VALUES` as residuals: the latter was one of the entry's
    trackers and stays open, amended to the task route.
  - CONF-19: its script edits R07's boundary (both files), implemented
    profile, entry points, source cell and evidence, and moves rank 14 to
    `closed_followups` with no residual. The script records that closure with
    `"recorded_by": "CONF-19"`; it was changed to `CONF4-INTEGRATION`, the
    value of every other closure this records step makes.
  - CONF-20 (matrix W07; `acceptance.json` has no W07 finding): the
    re-census entry point, the model note, a mechanized note (status stays
    `absent`), the observation test stage and the boundary's first and last
    sentences. The rank-15 entry closes with
    `O00-CHUNK-BACKEND-CONSTRUCTORS` and `O00-CALLER-SUCCESS-EXIT-RESIDUALS`
    as residuals.
  - **CONF-01's closed entry.** `CONF-PROBE-MATRICES-GATED` named
    `CONF-R07-LITERAL-ROUTES` and `CONF-O00-RECENSUS` as residuals; each is
    replaced by its own residuals (none, and CONF-20's two successors), as
    conf3 kept the T03 entry's residuals current.
  - **Reconciliation.** Every edit found its expected text exactly once and
    none had already been applied. CONF-16 and CONF-17 both edit R10's
    source-identity sentence, in disjoint clauses: CONF-17's old text was
    unchanged by CONF-16's insertion, so both applied verbatim and nothing
    was composed. The `reconciliation_2026_12_17` record is historical and
    left as written. No other queue entry is renumbered.
- **R02 alignment (user decision).** R02's `remaining_boundary` differed
  between the two files in one sentence since before conf2: the matrix still
  read "of the task route's 13 natively executed cases, 4 carry gated
  sanitized runs (CT03, CT07, CT17, CT49), 5 carry recorded_not_gated
  transcripts (CT14, CT16, CT20, CT37, CT50) and 4 carry no sanitized
  evidence (CT01, CT12, CT13, CT15)". `acceptance.json` carries the current
  text, written with [CONF-02](../conf-02-conf-ct-sanitized-gating/README.md)
  (`3981360d9`), whose manifest moves `recorded_not_gated` from 5 to 0 and
  adds the CT02 and CT19 positive controls, as STATUS's "0
  `recorded_not_gated` transcripts" also records. The matrix now carries the
  same sentence; every requirement row's boundary agrees between the files.
- **Intended verdict moves.** No pinned verdict, lock, digest or CT stage
  moves. CONF-17 moves its Clang control
  `builtin_file_name_answers_a_bare_spelling_and_a_directory` from refused to
  answered. CONF-18 moves bounded recursive modules and field writes under
  `mut` on `source.scalar-calls.v1` from refusal to admission, a run over
  100,000 invocations from admission to refusal, and the `usable_records`
  field-write row to a new refusal reason. CONF-20 adds its own verdict lock
  (four `Unknown` cases).
- **LLP64 scan.** Over the 10 test paths changed since `9fc134bad` the scan
  exits 0 (0 counted, 0 found).
- **Lean count.** 711 → 715: CONF-16's `AuditMemberPrepassSourceLocation`,
  CONF-18's `AuditScalarCallRecursion` and `AuditScalarCallsFieldWrite`, and
  `AuditOffsetReturnRefusal`, which main's `0edd2f505` added without
  regenerating the matrix (CONF-17 adds theorems to the existing
  `QCore.SourceLocationBuiltins`). The STATUS row now cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `f503aeb6b`, overall exit 1:

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt, Clippy | 0 | |
| rust-suite | 0 | 832 units, 11,887 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |
| Lean | 0 | 715 audits |
| Python | 1 | 938 tests; one failure, `test_build_matrix_sections.test_the_derived_facts_are_recomputed_rather_than_carried` (committed matrix 711 Lean audits, 715 on disk), fixed by this records commit |
| provider package build, verify-all, verify, fmt, Clippy | 0 | |
| provider-test | 0 | 237 passed, 0 failed, 1 ignored |

Python is rerun on the records commit with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/conf4-gates/full/gate.json` and the gate's stdout
`private/conf4-gate.stdout.log`. `land.py publish` is owed.
