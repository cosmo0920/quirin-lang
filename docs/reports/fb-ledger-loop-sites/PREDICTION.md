# FB-LEDGER-LOOP-SITES: prediction

Frozen before any semantic change or tip measurement. Base `1c948fa14`
(integrate/r91, with r96's log-argument reading). The probe commit
`8190cbf69` pins route T's refusal on the whole
`sb_remove_chunk_from_segregated_backlog` and on the loop fixtures
(`ledger_loop_sites.rs`, `probe_route_t_refuses_the_list_iteration_at_base`).

## What can move

The planned change is a list-iteration reading for rule 92 only: a new
entry beside `import_ledger_functions` that reads one top-level safe list
iteration's body as a region and a checker that composes its paths. Route
T's existing entry points are not changed: every other consumer keeps the
`loop for` back-edge refusal byte for byte. Rule 92 has no product
consumer at this base: no native route, verdict or audit reads a ledger
reading (`check_ledger_transitions` and `import_ledger_functions` are
called from unit tests only), and the custody gateway does not consult it.
So no row of any measured route can move.

## Predicted moves

* opt-in current (`--monkey-linked`): none.
* system (fluent-bit-system): none.
* slice, corpus, twelve-home: none (pinned routes; not runnable here).
* No Safe -> Unknown, no Unknown -> Safe, no Unsafe added or removed, no
  leaf text change.

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
route slice
none
```

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have; the card records the refusal and measures the opt-in current
and system routes from `git archive` trees of base and tip, each with its
own release binary.
