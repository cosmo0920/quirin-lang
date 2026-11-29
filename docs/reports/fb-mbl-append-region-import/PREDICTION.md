# FB-MBL-APPEND-REGION-IMPORT prediction

Committed after the probe (`787a43f3a`) and the merge of the FB-MBL
path-bound rerun (`dcc3dbd8d`, queued as r102) onto integrate/r101
(`0da0e95c9`), before the semantic change. Base for the gate and the
measurement: `0da0e95c9`.

**What changes.** Route T gains an opt-in region reading, which only a new
rule 92 entry point asks for. It stores a function's paths factored at its
top-level statements: the continuing paths at each statement boundary are
grouped by a canonical key of their state, each group runs the next
statement once with route T's own executor, and a whole path is a chain of
those segments, expanded by renaming its symbols. Nothing is merged or
truncated, and the expansion is the explicit enumeration. A new Lean module
proves that. Under the same entry point only, three narrow lifts apply:
floating conversions (`IntegralToFloating` value-neutral,
`FloatingToIntegral` obligation-bearing), floating and character literals
and `binary >=` in the consumer's node admission, block-scope array compound
literals as aggregates, and memory reads of out-parameters where the local
is defined (the body writes it first, or the callee's one body writes that
out-parameter before any return). Rule 92's `mem_buf_limit` tests then read
r88's gate, write and finish rows from the whole pinned append.

**Can a verdict route move? No.** No production code calls rule 92's ledger
import (FB-LEDGER-ROUTE-WIRING), so no production code calls the region
entry point. The hooks in `typed_source.rs` do nothing unless a region
import is running on the thread, and the `derive` and importer refactor
keeps every other import's enumeration byte for byte. So no corpus row can
move in either direction.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**The runs.** Opt-in `current --monkey-linked` and the fluent-bit-system
route, base `0da0e95c9` against the tip, each from its own `git archive`
tree and release binary. Function rows and unit statuses should be
identical, apart from identity fields (build identity, digests, side-tree
paths).
