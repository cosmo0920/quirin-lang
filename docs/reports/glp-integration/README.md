# GLP-INTEGRATION: integration decisions for the gateway Lean-parity batch

This page records what the integrator changed while assembling
`integrate/glp`, beyond merging the cards, and the landing gate.

## Contents

A census of the 268 `topic: gateway` rule files in `docs/agents/rules/`
found 20 that name no `QCore.*` Lean module. The three cards classified each
as a decision rule (D) or a process, measurement, declaration or fixture rule
(P), and gave every (D) rule Lean parity bound to the real Rust decision by
`decision-vectors/1` rows.

| Card | Rules | (D): Lean parity | (P): exempt |
|---|---|---|---|
| [GLP-1](../glp-1-gateway-lean-parity/README.md) | 5, 5a, 5d, 5e, 5f, 6, 7, 9 | 5, 5a, 5d, 5e, 5f, 6 | 7, 9 |
| [GLP-2](../glp-2-gateway-lean-parity/README.md) | 10, 10a, 11-series, 110, 12p, 12q, 15u | 10, 10a, 110, 12p, 15u | 11-series, 12q |
| [GLP-3](../glp-3-gateway-lean-parity/README.md) | 13c, 13i, 13y, 13z, 14g | 13c, 13i, 13y, 14g | 13z |

After the batch, the five (P) rules are the only gateway rules naming no
`QCore.*` module, and `scripts/tests/test_gateway_lean_parity.py` holds that
set: a gateway rule with neither a module nor an exemption fails, and an
exemption that goes stale fails. No card found a disagreement between a Lean
model and the Rust decision; no verdict, lock, vector or digest moved. Lean
audits move from 639 to 649.

USER DECISIONS 2026-12-12: "Launch a card for the gateway rules' Lean
parity"; "Land it when the gate passes and clean up".

## Decisions

- **Production code.** GLP-2 extracted `retain_memory_entry` from
  `Run::forget_mentions` in `crates/qcore-c-gateway/src/null_deref/witness.rs`.
  The old `None` arm called `forget_memory()`, which only clears `memory`; the
  new arm's `retain(.. false)` empties the same map, so behaviour is
  identical. GLP-3 added `#[cfg(test)]` module hooks only. GLP-1 changed no
  `src` file.
- **Merge repair.** GLP-1 and GLP-2 both appended tests at the end of
  `crates/qcore-c-gateway/tests/unit/legacy_c.rs`. The integrator's merge
  script committed that conflict with its markers; it was found before the
  gate and repaired in `a498cd87a` by keeping both blocks, and the six
  affected tests passed.
- **Exemption list.** GLP-1 created the meta-test with all 20 census ids
  pending; the integrator removed the nine ids GLP-2 and GLP-3 gave parity
  and recorded their three (P) reasons.
- **Generated files.** Rule pages, Lean roots and the report index were
  regenerated after each merge.

## Landing gate

Main gained provider-architecture commits after the cards' base, so the full
landing gate ran with `--base ffdbb3ca4` to select the provider gate:
`scripts/gate_scope.py --base ffdbb3ca4 --full --landing` through
`private/toolchain/env.sh` on `a498cd87a`. Thirteen of 14 steps exit 0 on the
first run:

- Rust: 760 units, 11,047 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 649 audits.
- Providers: build, verify-all, verify, fmt and Clippy exit 0; 223 passed,
  0 failed, 1 ignored.

Python ran 922 tests with 1 expected failure before these records existed:
the matrix's Lean count (639 against 649 on disk). The matrix was
regenerated with these records and Python rerun with
`QUIRIN_LANDING_GATE=1` on the records commit. The
[gate record](integration/gate.json) holds the figures.
