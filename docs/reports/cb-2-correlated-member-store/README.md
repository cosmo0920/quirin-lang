# CB-2: member store under a predicate correlated with the allocation

Card CB-2 of the custody-breakage set (user direction 2026-12-14, "We have
some custody breakage paths so we need to fix them"), on the user-supplied
evaluation of 11 Fluent Bit processor leak findings, rows 2-5. Base
`31a4bc13c`. Gateway rule [11qc](../../agents/rules/11qc.md), Lean
`QCore.CorrelatedGuard`. The reproduction and attribution were committed
first in [PREDICTION.md](PREDICTION.md).

## Increment

Route G joined the arms of
`if (resize == FLB_TRUE && count > 0) { buf = flb_calloc(...); ... }`, so
the later `if (resize == FLB_TRUE) { ...; state->buf = buf; }` carried the
fresh buffer to `return 0` on its false edge and reported a leak no
execution has. Rule 11qc drops such an identity from that false edge when
both tests are outermost statements whose pure conjuncts (over
frame-protected slots) entail each other token for token, nothing between
them writes the second test's operands, the body has no jump, `setjmp`,
`volatile`, `__block` or `asm`, neither test is on a CFG cycle, and every
producer of the identity is reached only through the first test's true
edge. The leak leaf was the correlation (part (a)), not the member store
(part (b)): the store stays refused and both rows become `Unknown`, not
`Safe`.

Measurement, per-site table, gate and records: completed after the scoped
gate (see the sections below once filled).
