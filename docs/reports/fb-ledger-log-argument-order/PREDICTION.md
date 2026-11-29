# FB-LEDGER-LOG-ARGUMENT-ORDER: prediction

Frozen before any semantic change or tip measurement. Base `431700364` (r90).
The probe commit `7fc717851` pins route T's refusal on every real log site
(`ledger_log_order.rs`, `probe_route_t_refuses_every_real_log_site_at_base`).

## What can move

The planned change is an operand-ordering reading in route T that only a
consumer which asks for it gets: the importer's existing entry points keep
the base refusal, byte for byte, and only rule 92's ledger import asks.
Rule 92 has no product consumer: no native route, verdict or audit reads a
ledger reading (`check_ledger_transitions` is called from its unit tests
only), and the custody gateway does not consult it. So no row of any
measured route can move.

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
