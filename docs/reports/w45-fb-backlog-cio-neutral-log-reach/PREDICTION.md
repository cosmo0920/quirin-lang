# W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH prediction

Committed after the probe (the body reading and the withdrawal measurement,
system route) and before the semantic commit. Base `6940d59db` with the
W45-FB-BACKLOG-CIO-RETURN-CODES tip `29aae3a63` merged (`3aa9315c1`). Fluent
Bit 046accf6 (`private/fb-046accf6`); `lib/chunkio` is byte-identical at
66910c10.

**What changes.** In qcore-provider-chunkio `chunkio/chunk_residency.qv`,
`cio_chunk_up_force`, `cio_chunk_down` and `_cio_file_up` keep their borrowed
custody and gain `resource_callback_member_invoked(ch, cio_options.log_cb, _,
_, _, _, _)`, and `cio_chunk_lock` is declared the same way. No gateway rule,
vocabulary, schema or route changes.

**Probe: the withdrawal, system route** (`3aa9315c1` against the scratch
commit `26e855256` that withdraws the three declarations; never landed).
124 / 0 / 320 / 4 → 118 / 0 / 326 / 4: six `Safe -> Unknown` moves, three
functions in each of the two `flb_input_chunk.c` / `flb_storage.c` variants:
`flb_input_chunk_down` (:20034), `flb_input_chunk_set_up_down` (:20019),
`flb_storage_chunk_restore_state` (:18935, in a branch condition), each
gaining `call to uncontracted function `cio_chunk_down``. Eleven Unknown rows
per variant change leaves only. The variant also had to drop sb.c's two
`#link chunkio::cio_chunk_{down,up_force}` lines, which moved
`sb_segregate_chunks`'s pinned text (so `flb_engine_start` reads
`contract-pin-mismatch`): an artifact of withdrawing, not of this card.

**Predicted, system route.** The same six rows move `Safe -> Unknown`, and
the same Unknown rows (except the sb.c and `flb_engine_start` artifacts)
change leaves, with `call to `X`: the callbacks stored in
`cio_options.log_cb` are not a closed set of functions (...)
(callback-member-open)` where the withdrawal read `call to uncontracted
function `X``: the run's set is open at 046accf6 (`cio_set_log_callback`'s
`void *` formal). `cio_chunk_lock`'s callers (`sb_segregate_chunks` :480,
`flb_input_chunk_flush`, `input_chunk_append_raw`) trade the uncontracted
leaf for the same `callback-member-open` refusal, with no status move.
`sb_segregate_chunks` and `cb_queue_chunks` keep only their specification
leaf. Totals 118 / 0 / 326 / 4.

```measure-prediction
route system
move src/flb_input_chunk.c::flb_input_chunk_down Safe -> Unknown
move src/flb_input_chunk.c::flb_input_chunk_set_up_down Safe -> Unknown
move src/flb_storage.c::flb_storage_chunk_restore_state Safe -> Unknown
delta Safe -6
delta Unknown +6
```

**Opt-in current.** The withdrawal's opt-in run had not finished when this
was committed. Predicted: every row the withdrawal moves there moves the same
way at the tip, with the open-member refusal in place of the uncontracted
call; additionally, in the ChunkIO home units, a Safe row resting on one of
the four declarations is demoted by the run fold (rule 12n: the run's set is
open), so the tip may move a few more ChunkIO rows than the withdrawal. No
Unknown -> Safe move.
