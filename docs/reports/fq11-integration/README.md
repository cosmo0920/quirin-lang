# FQ11-INTEGRATION: FQ-45 to FQ-49 and the loader_abi LLP64 fixture

This page records what the integrator did while assembling `integrate/fq11`,
beyond merging the cards, and the landing gate.

## Contents

Six branches merged with `--no-ff` onto main `448d9daaf`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-45](../fq-45-fb-ledger-signedness-sites/README.md) | `FB-LEDGER-SIGNEDNESS-SITES` | Both backlog signedness premises read against the pinned bodies; Lean `LedgerSignedness` |
| [FQ-46](../fq-46-call-frames-no-source-fixture/README.md) | `CALL-FRAMES-NO-SOURCE-FIXTURE` | Locked C-source fixture for the call-frame allow-list with mutation controls |
| [FQ-47](../fq-47-refuted-table-fixpoint-unchecked/README.md) | `REFUTED-TABLE-FIXPOINT-UNCHECKED` | Phase two must refute only inside the applied table, or the run is refused; composed with FQ-40 below |
| [FQ-48](../fq-48-borrow-created-inserted-child/README.md) | `BORROW-CREATED-INSERTED-CHILD` | Rule 13a admits a fetched or created-and-inserted child; `get_or_create_external_metadata_kvlist` declared |
| [FQ-49](../fq-49-fb-thread-pool-flush-signature-drift/README.md) | `FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT` | `flb_output_thread_pool_flush` re-declared for its one-formal signature and re-pinned |
| `card/llp64-loader-abi-fixture` | — | `loader_abi.rs` withdrawn-declaration fixture spells `__SIZE_TYPE__` (USER DECISION 2026-12-16: "Fix the unsigned long to __SIZE_TYPE__") |

USER DECISIONS 2026-12-13/15: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "Next 25 from
queue".

## Decisions

- **Integration fix (FQ11) — FQ-47 × FQ-40.** `current_route.rs` keeps
  FQ-40's `checkpoint_run::two_phases` branch; inside `two_phases`,
  `refuted_contracts::settled` runs just before the second phase's staged
  publication, so a refused phase two drops its staging and publishes nothing.
  New test `an_unsettled_second_phase_publishes_no_report`; rule 10g keeps
  both amendments with one clause naming where the check runs.
- **No other hand resolution** beyond regenerated files; the cmetrics and
  Fluent Bit provider files are byte-identical to the cards' tips,
  `contracts.py sync` is a no-op, `quirin-audit pin --check` reports the new
  identities in force, and `contracts.py check` exits 0. No `bindings.json`
  digest moved; no verdict moved across cards. The LLP64 scan of the merged
  `loader_abi.rs` counts 0.
- **Lean count.** 685 → 687; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `185aed421`:

- Rust: 792 units, 11,428 passed, 0 failed, 25 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 687 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
