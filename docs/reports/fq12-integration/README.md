# FQ12-INTEGRATION: FQ-50 to FQ-54

This page records what the integrator did while assembling `integrate/fq12`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `d549f7ea7`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-50](../fq-50-ct07-f02-premise-pin-is-error-blind/README.md) | `CT07-F02-PREMISE-PIN-IS-ERROR-BLIND` | CT07's F02 premise pin asserts the exact lease refusal instead of `is_err()` |
| [FQ-51](../fq-51-traversal-derived-exit-stepped-any-no-le/README.md) | `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN` | An `Any`-stepped exit is never published derived; Lean parity |
| [FQ-52](../fq-52-unbounded-depth-ast-readers/README.md) | `UNBOUNDED-DEPTH-AST-READERS` | The two unlimited Clang JSON readers are guarded at rule 13o's depth |
| [FQ-53](../fq-53-legacy-cfg-node-fixtures-spell-every-fie/README.md) | `LEGACY-CFG-NODE-FIXTURES-SPELL-EVERY-FIELD` | Hand-built `LegacyCfg` and `LegacyCfgNode` test fixtures get one home |
| [FQ-54](../fq-54-w44-b02-residual-descriptor-read/README.md) | `W44-B02-RESIDUAL-DESCRIPTOR-READ` | A B02 residual that reads a tracked descriptor is refused as custody |

USER DECISIONS 2026-12-13/15: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "Next 25 from
queue".

## Decisions

- **No integration fix.** The only cross-card join is FQ-53's shared fixture
  helper, which spells FQ-52's new `pass_guarded_sites` field as
  `Default::default()`. Regenerated files only otherwise; no verdict moved
  across cards.
- **Lean count.** Unchanged at 687; the STATUS row now cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `2d000f3dd`, 14 steps passed:

- Rust: 792 units, 11,436 passed, 0 failed, 25 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 687 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 938 tests OK; rerun on the records commit with
  `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
