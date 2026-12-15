# FQ-32 (OPENSSL-CT-VALIDATION-LIBRARY-WRITER): prediction

Committed before any declaration, checker, gateway test or Lean change (base
`7990ad584`). The 3.5 and 1.1.1 pages of `SSL_CTX_set_ct_validation_callback`
were read first (`private/docs-read/`, not committed; 1.0.2 has no page).

## The plan

* **The slot.** `ssl_ctx_st.ct_validation_callback`, C04.19.3's opaque slot,
  one key for the context's and the connection's copy (SSL_new copies the
  context's through `SSL_set_ct_validation_callback`, `ssl/ssl_lib.c:952`).
* **Its writers.** `SSL_CTX_set_ct_validation_callback` and
  `SSL_set_ct_validation_callback`, declared in `ssl_handshake_setters.qv`:
  a registration of `callback`, keeping `arg` ("Ownership of this context
  remains with the caller"), range `documented "1.1.1"` (no HISTORY, no
  1.0.2 page).
* **The library's writers.** `SSL_CTX_enable_ct` and `SSL_enable_ct` set "a
  built-in CT validation callback" (`ct_permissive`, `ct_strict`, static in
  `ssl/ssl_lib.c`), through no function pointer formal. They are listed as the
  slot's library writers, never declared as registrations, and the page's
  other names (`ssl_ct_validation_cb`, the two disable macros, the two
  `ct_is_enabled` queries) are not-writers.
* **The library value.** A new named premise,
  `openssl_builtin_slot_callbacks`, states that every callback in a slot of
  the call's SSL objects and contexts that the library defines itself is
  inert: `quant all #f in #slots(#of(SSL, #args) | #ctx(#of(SSL, #args)) |
  #of(SSL_CTX, #args)): #f in #library -> #f |-> #inert`. The meaning of
  `#library` (C04.18.9) gains the built-in CT validation callbacks. The
  checker requires the premise on every declaration stating a slot with a
  library writer, and refuses it on a declaration stating none.
* **The invocation.** `SSL_write`, `SSL_read`, `SSL_connect` and
  `SSL_do_handshake` state `resource_callback_slot_invoked(ssl,
  ssl_ctx_st.ct_validation_callback, _, _, _)` (the policy context, the
  SCT list and the kept `arg`, all the library's): 79 slot invocations become
  80. `SSL_shutdown` is unchanged (CT validation runs only in a client
  handshake's certificate processing, `ssl/statem/statem_clnt.c:2989`).
* **The unstated premise.** Its formula is unchanged; its prose (the
  contract comments, the `UNSTATED_SLOTS_STATEMENT` documentation, rule 12n
  and C04.18) drops the certificate transparency phrase.
* **Lean.** Beside `QCore.OpensslHandshakeSlots`: a stated slot with a
  library writer is accepted only with the library-value premise, and what
  the premise's formula states; the formula is added to
  `QCore.PremiseFormula` with its well-formedness theorem.

## Lock

Expected `contracts.lock` diff: 2 entries added (the two setters); 4 changed
digests (`SSL_connect`, `SSL_do_handshake`, `SSL_read`, `SSL_write`: the
invocation and the premise); every other entry unchanged.

## What can move

No pinned route loads the OpenSSL crate (user load path only), and no
gateway code changes.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Opt-in `current` run.** No status move and no content change. Neither
setter nor `SSL_*enable_ct` is called in the pinned Fluent Bit sources, and
no unit names the token `ct_validation_callback` (searched over the
upstream checkout at `ce0a03aee`), so the new slot's set is the empty closed
one and the member pre-pass reads nothing new. Every I/O row of the
selection refuses first on its object operand, as at the earlier slot
cards. Bindings grow by 2, both `Pending`.
