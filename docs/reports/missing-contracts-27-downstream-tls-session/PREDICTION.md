# MISSING-CONTRACTS-27-DOWNSTREAM-TLS-SESSION: prediction

Frozen before any tip measurement. Base `53a2ad246`.

**Disclosure.** The contract module
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/downstream_tls_session.qv`
was drafted in the worktree before this file was committed; nothing had been
measured with it. The base side of the fluent-bit-system run was in flight.

## What the module declares

Three of the nine queue #27 candidates, read at Fluent Bit `1a9b0d532`:
`flb_downstream_create` (`resource_return_owned(nullable)`, every argument
borrowed), `flb_tls_session_create` and `flb_tls_set_alpn` (every argument
borrowed, `resource_return_none()`). The other six stay undeclared with their
reasons (conditional release, flag ownership, transport-dependent result,
plugin callbacks).

## Reach

The fluent-bit-system route analyses eight files
(`contract/profiles/fluent-bit/system-selection.json`): `sb.c`,
`flb_input_chunk.c`, `flb_storage.c`, `flb_task.c`, `flb_engine.c`,
`flb_engine_dispatch.c`, `flb_scheduler.c`, `flb_output.c`. None of them calls
any of the three declared functions at `1a9b0d532` (`grep` exit 1). The
declarations act only at call sites in analysed units, and the eight-home link
map joins only these eight files, so no row can consume them.

## Predicted moves

* system (both configurations): no status move; totals unchanged. Report
  strings that carry the loaded contract set's identity may differ.
* No Unknown -> Safe, no Safe -> Unknown, no Unsafe added or removed.

```measure-prediction
route system
none
```

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have; the card records the refusal and measures the system route
over the prepared `1a9b0d532` inputs. The opt-in current route is measured
once for the batch by the integrator.
