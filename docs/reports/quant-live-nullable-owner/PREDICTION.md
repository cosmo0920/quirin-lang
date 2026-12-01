# QUANT-LIVE-NULLABLE-OWNER: prediction

Frozen before any tip measurement. Base `af33ab17f` (r108) with the ATS2
review branch `b19d4e728` merged (records only).

**Disclosure.** The Lean module (`QCore.QuantLiveNullableOwner`), the spec,
grammar and rule 14q text were drafted in the worktree before this file was
committed; the gate change in `deref_parts.rs` was not. Nothing had been
measured on a native route; the base side of the measurement was in flight.

## Census at base

* Every tracked file (`git ls-files`, `third_party/` excluded) that states a
  bare formal `quant live #B;` or `quant deref #B;`: test sources, Rust
  doc comments, the two Lean models and specification prose. **No provider
  contract and no profile states either form** (`providers/*/contracts`,
  `contract/`), so no declaration on any route pairs a liveness part with
  `resource_owned(B, nullable)`, or with any owner.
* The other liveness binders already need a non-NULL owner:
  `quant live #result` (`resource_return_owned(nonnull)`,
  `contract_constructed_state.rs`), the hand-off binder
  (`resource_owned(P, nonnull)`, `contract_handoff.rs`), a member path
  handed by a hand-off (`contract_member_path.rs`) and a `#result` holder
  (`contract_retained_by.rs`). The bounds-route gate `check_live_backing`
  is the only reader that matched `Owned { .. }`.

## Mechanism

`check_live_backing` admits a liveness part only at
`resource_owned(B, nonnull)`; a `resource_owned(B, nullable)` position
refuses the route (`quant-live-nullable-owner`), as the unbacked and
contradicting cases already do. No consumer reads the liveness part
(`for_bounds` removes it, the null property reads the existence part,
resource v1 refuses the form), so the change can move a route from admitted
to refused and nothing else.

## Predicted moves

None on any route: no declaration in force states the part.

```measure-prediction
route system
none
route slice
none
route corpus
none
```

The opt-in current route (`--monkey-linked`), the one this host can run
beside the fluent-bit-system route, likewise has no moved row and the same
totals. **Pinned routes** (`quirin-audit measure --declared`) need inputs
this host does not have; the card records the refusal and measures the
opt-in current and fluent-bit-system routes base against tip.
