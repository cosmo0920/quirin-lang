# FQ-82 measurement

**Route.** `quirin-audit contracts` (contracts only, no build settings), the
default load path (`providers/contract-load-path.json`), run from the card
worktree. Source: `git archive` of the pinned Fluent Bit
`da48bebbd878116853252914d9766491449e770f` (the pin main declares), limited to
`lib/librdkafka-2.15.0/src`, `lib/cmetrics`, `lib/monkey/mk_core` and
`lib/monkey/include`, read-only from the sibling checkout. `-I` was set to
`lib/cmetrics/include`, `lib/monkey/include` and `lib/monkey/mk_core/include`.
Both sides ran in one `gate_slot.py audit` slot, one after the other, with
`providers/package.py checkers` run first.

| Side | Binary | sha256 |
|---|---|---|
| BASE | release `quirin-audit` built at `482b74789` | `2e847800d706d532fbe4db5143f470c4b4ec2b2b61785e869b5d0daa23a277e7` |
| TIP | release `quirin-audit` built at `464b17e23` | `e72957c111bc1b317d974b9cd89a68783820eaf34f97ec3853e5ac93d542a620` |

**Units.** Five units were selected: `rdxxhash.c`, which holds the follow-up's
rows, and four that hold source-level `return (T) f(…->…)` candidates
(`rdkafka_header.c`, `rdkafka_queue.c`, `cmt_metric.c`, `mk_rconf.c`). The
four candidates are refused before analysis on both sides
(`environment-unavailable`: missing configure output such as `config.h`, which
no build-free route supplies). Only `rdxxhash.c` is analysed.

**Result.** Both exits were 0. The two reports are **byte-identical**
(sha256 `d0017ccaef1980f51cba766deed0add280b444aaccc0b96082cf99f81adf43c0`):
46 rows, 32 Safe / 2 Pending / 12 Unknown on both sides, and no moved row.

| Row | BASE | TIP |
|---|---|---|
| `XXH32_digest_endian` | Pending: ``call to `XXH32_finalize` whose pinned contract is not in force … (contract-pin-mismatch)`` | same |
| `XXH64_digest_endian` | Pending: the same for `XXH64_finalize` | same |

**Reading.**

- The follow-up's leaf (`indirect memory access is outside the resource
  projection` at the `return XXH*_finalize(…, state->mem*, …)`) is absent on
  both sides. The decayed `uint32_t`/`uint64_t` member is read (rule 66). The
  only blocker left is the review hold on the finalizer's pinned declaration.
  That hold is `Pending`, a named human-resolvable reason. On this build-free
  route the audited source identity does not match the lock's.
- The pinned-corpus and `--fb-*` production routes were not run. Neither
  needs this card: the rows' movement on the corpus is round 4's
  (`cg10-indirect-access-sole-residuals-r4` §4, Unknown → Safe). The cast form
  touches only `return (T) f(…)` statements whose bare call the gate refuses.
  No unit of this slice that holds one could be analysed on this route.
  Production movement of the cast form is therefore **not measured** here.
  The integrator's full-gate corpus run is where it would show.
