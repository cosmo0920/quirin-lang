# RUST-SIDE-CONTRACT-MIGRATION prediction

Committed after the probe (`166a1344e`) and before the semantic change.
Base: `1c948fa14` (integrate/r96).

**What changes.** The condvar/join census (gateway rule 10q) stops naming
the C library's six thread-synchronization callees in Rust. It reads them
from the `resource_thread_sync` declarations of quirin-provider-libc's
`libc/pthread_sync.qv`, which already state each one (card
W47-CONDVAR-JOIN-PUBLICATION). The probe shows the declarations name exactly
the functions the Rust table named, at the argument positions the census
reads. No provider contract, lock, profile or route changes.

**Which routes can move? None.** No `current` route calls the census: only
`quirin-source-analysis`'s `condvar_join_census` example and its tests
reach `condvar_census::read_program`. The opt-in `current --monkey-linked`
route and the fluent-bit-system route therefore run unchanged code paths.
So no corpus row can move in either direction: no `Unknown -> Safe` and no
`Safe -> Unknown`.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Parity runs** (Fluent Bit `046accf6`; base and tip binaries, each built
from its own `git archive` tree):

- the condvar census, plain and under the declared lifecycle module: the
  JSON outputs are byte-identical between base and tip;
- the opt-in `current --monkey-linked` report: the same function rows with
  the same statuses;
- the fluent-bit-system route: the same function rows with the same
  statuses.

Any difference stops the item (hard invariant 3).
