# FB-MBL-PINNED-BODIES prediction (path-bound rerun)

Committed after the probe (`777274184`, with r96's pin
`set_limits_gets_past_the_log_arguments_to_the_path_bound`) and the merge of
main `56ef503c0` (r96), before the semantic change. Base for the gate and
the measurement: `56ef503c0`.

**What changes.** Route T's path budget becomes a per-import value. It stays
64 for every importer except one that asks for more through a new budgeted
entry point, up to a ceiling of 1,024. Rule 92's ledger import gets a
budgeted variant, and the `mem_buf_limit` tests use it to read
`flb_input_chunk_set_limits` whole (525 paths). Enumeration stays exact: the
importer never truncates, and an exhausted budget is still `Unknown`. A new
Lean module proves that a budgeted run that succeeds returns the
unbudgeted path list, that it succeeds whenever that list fits, and that
raising the budget never changes a successful result.

**Can a verdict route move? No.** No production code calls rule 92's
ledger import (FB-LEDGER-ROUTE-WIRING), so no production code calls the
budgeted entry either. Every production importer keeps the default budget
of 64, and its enumeration is unchanged byte for byte: the hook reads 64
unless a budgeted import is running on the thread. So no corpus row can move
in either direction.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**The runs.** Opt-in `current --monkey-linked` and the fluent-bit-system
route, base `56ef503c0` against the tip, each from its own `git archive`
tree and release binary. Function rows and unit statuses should be
identical, apart from `evidence_version`, which carries the checkout's HEAD.
