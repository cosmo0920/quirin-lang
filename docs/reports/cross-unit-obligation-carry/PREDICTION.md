# CROSS-UNIT-OBLIGATION-CARRY: prediction

Frozen before any tip measurement. Base `af33ab17f` (r108) plus the supplied
review `b19d4e728`.

**Disclosure.** The gateway, schema and audit changes, the Lean module and the
fixture tests were drafted in the worktree before this file was committed.
They were run only on the card's fixtures
(`crates/qcore-c-gateway/tests/cross_unit_summary/obligation_carry.rs`, whose
base verdicts the probe commit `b9458f099` pins). Nothing has been measured
on a native route at the tip. Both base routes were queued for an audit slot
and had not run.

## Probe at base

* Acceptance case 3 (CFL -> CTraces -> span setter), one environment, one
  build input. Direct (the wrapper's body inlined) and local-wrapper variants
  agree: a checked array is `Safe` with no rule-package premise; an unchecked
  one is `Unknown` at the wrapper's in-force `nonnull` (`nullable resource
  'array' used by a non-null contract`). The cross-unit variant has nothing to
  export. The wrapper's home row is `Safe` with **no** obligation, but its
  summary is rule 12s's relational disposition, which is not a W4 record. So
  the review's reading that this chain stops at the obligation slot is stale
  for this chain. It stops at the missing relational import channel, which
  this card does not add.
* A premised home (rule 37's checked `rd_strdup` under the real provider
  manifest, forwarded by `dup_name`) is `Safe` carrying
  `37:asserted_allocation`, and the exporter withholds it. Its caller in
  another unit stays `Unknown` (uncontracted call).

## Mechanism

The export carries a `Safe` home row's named premises. The caller's
environment holds them per import (`cross_unit_import_obligations`, absent
when empty, so every environment without one serializes, digests and formats
as before). The certificate check compares them exactly with the replayed
home. Each unit analysis carries them into its frame attributed to the
imported name, so the caller rows reaching the import list them.

## Predicted moves

* **opt-in current** (`--monkey-linked`, no link map): no cross-unit import is
  selected, the slot is empty and the carriage carries nothing. No row moves,
  and no row's `rule_obligations` changes.
* **fluent-bit-system** (eight-home link map): a status can move only if one
  of the eight homes (`cio_file_hash`, `cio_file_is_up`, `LZ4_sizeofState`,
  `LZ4_sizeofStateHC`, `LZ4_compressBound`, `rd_kafka_error_code`,
  `rd_kafka_error_destroy`, `mk_fifo_send`) is `Safe` at base with a residual
  premise. None is expected to be: each is a constant, accessor, free or FIFO
  write whose unit-grain admissions are not expected to carry a premise. The
  report records the measured base rows. Prediction: no status move,
  and the same home export count at base and tip.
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
