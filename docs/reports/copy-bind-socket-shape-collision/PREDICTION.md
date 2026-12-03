# `COPY-BIND-SOCKET-SHAPE-COLLISION` — prediction before implementation

Prepared at `6912ac342` (r122), after the probes and before any product
change. These are predictions, not measurements.

**What the probes found at the base** (eleven-plus synthetic modules, none in
the tree, run through the base release `quirin check`). The collision is not
only a property of dispatch order: it is live today. A statement
`let q = tcp;` is classified as `source.socket.v1`'s creation form by
`source_socket::socket_uses` (so the `Q015` gate demands `#import std.socket;`)
and, in the same module, read as a **copy of a binding named `tcp`** by three
other readers when the module also binds `tcp` and selects their route:

* `source.buffer.v1`'s copy bind (`let tcp = 5; let b = bytes(1); let c = tcp;`) — admitted;
* the scoped-task route's value bind (`let tcp = p; let q = tcp;`) — admitted;
* `source.scalar-calls.v1`'s value bind, from a `let` and from a parameter
  named `tcp` — admitted.

**Chosen discharge: (a), a structural guard**, because the token already
exists (`tcp`/`udp` are reserved by `QUIRIN-SOCKET-V1`) and the guard is two
small checks rather than a test that samples dispatch order:

1. A route-independent refusal before any route lowers the module: a module
   that spells the creation form `let NAME = W;` (`W` a transport word) and
   also spells `W` anywhere else is refused at `Q020` (the route-selection
   band of `ambiguous_selector_use`, condition extended). In every admitted
   module a created transport word is therefore bound nowhere, so no reader on
   any route can resolve it as a copy source.
2. The buffer route's copy bind does not read a transport word as its source;
   the statement falls to a `Q051` shape refusal naming the creation form
   (condition extension of the buffer route's `Q051` shape band).

**Predicted movements.**

* Source programs: every tracked `.qr`/`.qv` file (814) keeps its selected
  profile, its verdict, its diagnostics and its emitted C byte for byte; the
  census's 42 `let NAME = NAME;` occurrences include no creation word spelled
  elsewhere in its module and no buffer-route copy of a transport word.
* Synthetic probes only: the four admitted collision modules above become
  `Q020` refusals; a buffer-route module whose copy source is an unbound
  transport word changes from `Q052` to `Q051`; every other probe is unchanged.
* Fluent Bit (opt-in current, monkey-linked): nothing in the C gateway or the
  contract loader changes, so no row moves. The pinned routes are not run on
  this host.

```measure-prediction
route corpus
none
route system
none
route slice
none
```
