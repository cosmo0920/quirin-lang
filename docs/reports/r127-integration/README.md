# R127-INTEGRATION: integration decisions for batch r127

This page records what the integrator changed while assembling
`integrate/r127`, beyond merging the cards. The landing gate record is added
when the batch lands.

## Contents

The missing-contract cards #32-#36 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
(`docs/reports/missing-contracts-32-…` to `…-36-…`), on main `27f1d9c55`,
then main `96282b7af` merged in. USER DECISION 2026-12-04: the queue is
worked five rows per batch, each batch merged onto one tip and evaluated by
one full gate on that tip; no card ran the full gate.

## Decisions

- **Module placement** (USER DECISION 2026-12-04, given while the cards ran):
  a module mirrors the Fluent Bit source directory of the functions it
  declares. #32 lands at `fluent_bit/aws/aws_client_sigv4.qv` and #36 at
  `fluent_bit/multiline/multiline_lifecycle.qv`; #33, #34 and #35 declare
  only functions defined directly in `src/` and stay flat. Modules already
  landed are not moved.
- **Hand-maintained lists.** Every card first failed its scoped gate because
  `cycle19-resource-contracts.json` (and, for pin, the provider's `src/lib.rs`
  `CONTRACTS` table) must list a new module by hand; `providers/contracts.py
  sync` writes neither. Each card fixed it on its branch; the merge keeps all
  five lines.
- **Pin lock.** `providers/quirin-provider-fluent-bit/contracts.lock`
  conflicted between #35 and #36 (adjacent sorted insertions). It was resolved
  as the union of both sides' `pinned` entries (every shared entry identical,
  no base entry changed), sorted as `quirin-audit pin` writes it; `contracts.py
  sync` and `check` then exit 0 with no change.
- **Queue rows and report index.** The row conflicts were resolved by taking
  each card's own row; `docs/reports/INDEX.md` and `README.md` were
  regenerated with `scripts/build_docs_index.py`.
