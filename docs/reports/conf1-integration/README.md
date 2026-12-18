# CONF1-INTEGRATION: CONF-04, CONF-05, CONF-03, CONF-02, CONF-01 and FIX-WIN-UCRT-GATE

This page records what the integrator did while assembling `integrate/conf1`,
beyond merging the cards, and the landing gate.

## Contents

Six branches merged with `--no-ff` onto main `243d6bb1b`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [CONF-04](../conf-04-conf-r05-all-axis-errors/README.md) | `CONF-R05-ALL-AXIS-ERRORS` | `StaticEnvironment::check_all` names every invalid axis or dimension declaration with one `Q016` at its own span (V04-F3 repaired); the accepted set is unchanged |
| [CONF-05](../conf-05-conf-q020-q021-split/README.md) | `CONF-Q020-Q021-SPLIT` | One driver gate refuses every inline source `contract { … }` block at `Q021` on every route, the empty block included; nine routes that admitted a block unread now refuse |
| [CONF-03](../conf-03-conf-diagnostic-goldens/README.md) | `CONF-DIAGNOSTIC-GOLDENS` | A diagnostic golden corpus pins 122 of 167 §L21 codes over all 20 source routes, checked against the emission sites and `QCore.DiagnosticOwnership`; registers `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES` |
| [CONF-02](../conf-02-conf-ct-sanitized-gating/README.md) | `CONF-CT-SANITIZED-GATING` | Task-route CT native runs are rerun under ASan/UBSan (LSan on Linux); gated sanitized-native 10/50 → 21/50; appends to `CT-FIXTURE-IDENTITY-BYTE-SCOPE` |
| [CONF-01](../conf-01-conf-probe-matrices-gated/README.md) | `CONF-PROBE-MATRICES-GATED` | The archived V04, V05, V06, V07, D01 and O00 probe matrices replay as workspace tests; amends `CONF-R07-LITERAL-ROUTES` and `CONF-O00-RECENSUS` |
| [FIX-WIN-UCRT-GATE](../fix-win-ucrt-gate/README.md) | (base gate repair) | The standing gate, red at `243d6bb1b` after the owner's Windows commits, is green again; registers `ADDRINFO-RESOURCE-KIND` and `DECLSPEC-PREFIX-PAREN-SKIP` |

## Decisions

- **Merges.** Every conflict was in the generated `docs/reports/INDEX.md` and
  `docs/reports/README.md` (regenerated). No source conflict.
- **Integration commit `744ca7b6a`** (records only). On the merged tip, eight
  CONF-01 probe rows no longer reproduced the outcome CONF-01 pinned when
  measured alone, because sibling cards moved them: V04 row 20 (CONF-04's
  second `Q016`), V07 `a07` (CONF-05 refuses the empty-contract control at
  `Q021`) and V07 import-adapted `c05`, `c06`, `c07`, `a09b`, `a10c` and `a15`
  (CONF-05 moves the task route's `Q020` at the function to `Q021` at the
  clause or block; `a15` was already a D01 drift). Each now carries a drift
  attribution in `build_probe_manifest.py`, and `probe-matrices.json` is
  re-pinned from observed outcomes: 261 rows, **84** attributed drifts (77 at
  CONF-01's tip). Every move is toward refusal or a more precise refusal. The
  CONF-01 report, its amendments' increment text and its
  `observation_cells.py` notes now state the integrated counts.
- **Amendments.** All six `integration-amendments.json` files applied in merge
  order with `--profiles-base origin/main`. Six registers were dropped, by
  applying filtered copies (`private/amend/`), because FIX-WIN-UCRT-GATE fixed
  each of them in this batch:
  - from CONF-05: `LOAD-PATH-CRLF-PINNED-DIGEST`, `WIN32-CONTRACTS-PYTHON-GATE`,
    `BASE-243D6BB1B-GATEWAY-RUST-FAILURES`;
  - from CONF-03: `LOAD-PATH-INSTANCE-REGISTRY-DIGEST`;
  - from CONF-01: `PROVIDERS-LOAD-PATH-STALE-INSTANCE-REGISTRY`,
    `BASE-243D6BB-WIN32-PYTHON-SUITE`.

  Five follow-ups retired (`CONF-R05-ALL-AXIS-ERRORS`, `CONF-Q020-Q021-SPLIT`,
  `CONF-DIAGNOSTIC-GOLDENS`, `CONF-CT-SANITIZED-GATING`,
  `CONF-PROBE-MATRICES-GATED`), three registered
  (`CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES`, `ADDRINFO-RESOURCE-KIND`,
  `DECLSPEC-PREFIX-PAREN-SKIP`), one appended (`CT-FIXTURE-IDENTITY-BYTE-SCOPE`)
  and two amended (`CONF-R07-LITERAL-ROUTES`, `CONF-O00-RECENSUS`); the matrix
  holds 1,143 follow-ups before and 1,141 after. STATUS's registered
  follow-ups are re-derived as `len(named_followups)`: 1,141. CONF-02's STATUS
  edit (gated sanitized-native 10/50 → 21/50) was applied by its amendments.
- **Requirement rows.** The amendments schema has no operation for them, so
  the cards' stated edits were made by hand in
  `docs/reviews/r0_3/acceptance_matrix.json` and their mirrors in
  `docs/reviews/r0_3/acceptance.json`:
  - CONF-01's `scripts/observation_cells.py`: `--check` exit 0, then
    `--write`. Six observation cells (R05, R06, R07, R09, W06, W07) move to
    `executed`; the recorded_not_gated sentences of R05, R09 and W06 and R07's
    stale arithmetic sentence are replaced; the rank-1 queue entry closes.
  - CONF-04: R05's F3 sentence, test stage, mechanized note and entry point;
    W06's V04-F3 sentence deleted and entry point added; the rank-4 queue entry
    closes.
  - CONF-05: R09's Q020/Q021 sentence replaced; W06's V07 sentence dropped;
    the rank-5 queue entry closes.
  - CONF-03: R04's Q500 sentence and R09's golden-corpus sentence replaced.
  - **Reconciliation.** No CONF-01 edit found its expected text already
    changed. Three cards edit R09 and three edit W06, on disjoint sentences,
    so each row keeps all of them. CONF-03's R09 text ended "Q020/Q021 and the
    ungated probes still stand"; both were discharged in this batch (CONF-05,
    CONF-01), so that clause is not carried. CONF-01's R05 and R09 cell notes
    state the integrated counts (17 V04 moves; nine import-adapted V07 moves).
    The rank-3 queue entry is replaced by its successor
    `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES` (rows R09, R04), and
    `CONF-DIAGNOSTIC-GOLDENS` is closed with it as residual tracker.
  - CONF-02's own edits to both files survived the merge unchanged.
- **Intended verdict moves.** CONF-05 moves twelve source route rows from
  admission to refusal and six change code only, all toward refusal. CONF-04
  adds diagnostics to programs already refused. No pinned verdict moves toward
  Safe in the conformance cards.
- **Lean count.** 702 → 704: CONF-03's `AuditDiagnosticOwnership` and CONF-05's
  `AuditSourceContractGate`. The STATUS row now cites this gate.

## Owner flags (from FIX-WIN-UCRT-GATE)

The owner's Windows commits `c6975ec6b` and `fe9087ae6`..`243d6bb1b` moved
these readings toward Safe. FIX-WIN-UCRT-GATE updated the pins and added Lean
parity, but did not introduce the moves. They are flags for the owner's
review, not upstream defects:

1. `__stdcall`/`__fastcall` declarations read as `Agreed` (formerly
   `Withdrawn(UnreadableDeclaration)`), so a contract binds where it was
   withdrawn; discharged by the 64-bit-only admission and
   `MsvcAbiReader.one_x64_ignored_convention_preserves`.
2. LLP64 units are admitted (formerly refused as Unknown); new Safe rows
   `balanced_heap` and `balanced_winevtlog` in
   `win32_llp64_contracts.verdicts.lock` rest on the Win32 contracts (trust
   boundary 28) and `readPlainLong`.
3. `c6975ec6b`: a `for` initializer's write reaches the post-loop use on the
   source-review row, Unknown → Safe on that row; discharged by
   `for_exit_sound`.
4. getaddrinfo/freeaddrinfo are contracted with the default heap kind, so
   `free` and `freeaddrinfo` are interchangeable on a getaddrinfo list
   (`ADDRINFO-RESOURCE-KIND`); no verdict in `libc_gap_declarations` moved.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `6cbd75cbb`, overall exit 1:

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt, Clippy | 0 | |
| rust-suite | 0 | 818 units, 11,692 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |
| Lean | 0 | 704 audits |
| Python | 1 | 938 tests; one failure, `test_build_matrix_sections.test_the_derived_facts_are_recomputed_rather_than_carried` (committed matrix 702 Lean audits, 704 on disk), fixed by this records commit |
| provider package build, verify-all, verify, fmt, Clippy | 0 | |
| provider-test | 0 | 237 passed, 0 failed, 1 ignored |

Python is rerun on the records commit with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/conf1-gates/full/gate.json` and the gate's stdout
`private/conf1-gate.stdout.log`. `land.py publish` is owed.
