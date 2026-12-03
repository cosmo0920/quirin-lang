# CROSS-UNIT-RELATIONAL-IMPORT: prediction

Frozen before any tip measurement. Base `28c7684c6` (r121); probe commit
`82f7c062d`.

**Disclosure.** The gateway, schema and audit changes, the Lean module and
the fixture tests were drafted in the worktree before this file was
committed. They were run only on the card's fixtures
(`crates/qcore-c-gateway/tests/cross_unit_summary/relational_import.rs`,
whose base verdicts the probe commit pins, and the module's unit tests).
Nothing has been measured on a native route at the tip. The base routes and
the census routes (the probe commit built with the off-by-default
`relational-home-census` feature) were running in audit slots and had not
finished.

## Probe at base (commit `82f7c062d`)

Three homes whose summary is a relational disposition, each under one
environment and one set of build inputs, with a local variant (home and
caller in one unit) and a cross-unit variant (caller holds only the
prototype):

| Home | Route | Home row | Export | Local caller | Cross-unit caller |
|---|---|---|---|---|---|
| `ctr_span_set_attribute_array` (acceptance case 3) | rule 12s forwarding | `Safe`, no premise, no W4 record | none | checked `Safe`; unchecked `Unknown` (`nullable resource 'array' used by a non-null contract`) | `Unknown` (uncontracted), both |
| `ctr_release_if` | rule 11r exit-specific | `Safe`, no W4 record | none | `Safe` | `Unknown` |
| `x_read` | rule 11r(7) premised out slot | `Safe` with `11r:effective-type: ...` | none | `Safe` with the premise | `Unknown` |

The direct variant of acceptance case 3 is CROSS-UNIT-OBLIGATION-CARRY's
probe, unchanged: it agrees with the local variant.

## Mechanism

The export carries a validated relational home's whole disposition, the
standing in its environment of every declaration its row calls (the base it
forwards, for rule 12s), and its premises (the row's and the name's) in the
existing obligation slot. The caller's environment holds it in a new table
(`cross_unit_relational_imports`, absent when empty, so every environment
without one serializes, digests and formats as before). The certificate
check replays the home and compares the record whole; the caller's standing
of each base, its refutation table and its declarations are checked. The
caller's analysis installs each held import as an in-force disposition
unless the caller declares the name.

## Predicted moves

* **opt-in current** (`--monkey-linked`, no link map): no cross-unit import
  is selected, so the new table is empty, nothing is installed, and no
  check runs. No row moves, and no row's `rule_obligations` changes.
* **fluent-bit-system** (eight-home link map): CROSS-UNIT-OBLIGATION-CARRY
  measured that none of the eight homes has a definition in the route's
  units, so nothing is exported at base or tip; the new table stays empty.
  No row moves.
* **Census** (the population a link map could now export): the probe
  commit's census build records every inferred relational disposition of a
  selected definition. It is reported, not predicted; no link map in this
  repository names such a home, so the fixture comparison is the evidence
  for the channel.
* **slice, corpus:** not runnable on this host. Pinned routes (`quirin-audit
  measure --declared`) need inputs this host does not have.

```measure-prediction
route system
none
route slice
none
route corpus
none
```
