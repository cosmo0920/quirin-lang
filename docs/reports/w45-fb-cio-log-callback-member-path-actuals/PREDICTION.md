# W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS prediction

Committed after the probe and before the semantic commit. Base main
`e1b96cd04` (r106), no extra merge. Fluent Bit 046accf6
(`private/fb-046accf6`).

**Probe.** A gateway probe over Fluent Bit's caller shapes (a member-path
actual `ic->chunk` in a whole-call `return`, a discarded call, an assignment,
a guarded return, `_cio_file_up(ic->chunk, 0)`, `cio_chunk_lock(ic->chunk)`,
and `if (cio_chunk_down(src) != 0)` / `if (cio_chunk_up_force(ic->chunk) !=
0)`), each against the production `chunk_residency.qv`:

* over a closed identity set of `cio_options.log_cb` every shape is already
  `Safe`: W44's member read with rule 38b's minted name, the B02 condition
  call and rule 5h decide them. Nothing about the member-path reading needs
  admitting;
* over an open set every shape is `Unknown`. The re-classification is rule
  12n's refusal, so W44's probe and the condition routes decline and the
  older refusal stands: `indirect memory access is outside the resource
  projection` or `unmodeled call, aggregate or indirect access in branch
  condition`;
* the borrowed-only control (the log clause removed) is `Safe` over the open
  set, as r105 measured.

So the gap is the leaf, not the reading. Rule 12k already re-attributes the
gate's refusal of a call with no function-map contract when the reading is
refused for exactly that callee, but only for `call to uncontracted
function`.

**What changes.** Rule 12k is amended in place. For a borrowed-only
member-invocation declaration, the gate's refusal (statement, assignment and
whole-call return forms) takes rule 12n's own refusal of the same callee. An
`if` condition that every route refused does the same. The node stays
`Unknown` with the same writes. No contract, provider, schema or vocabulary
change.

**Predicted, both routes.** No status move; totals unchanged. In the Unknown
rows r105 listed (`flb_input_chunk_destroy`, `flb_input_chunk_down`,
`flb_input_chunk_set_up_down`, `get_input_chunk_record_count`,
`input_chunk_append_raw`, `input_chunk_get` and `flb_input_chunk_flush`, both
variants; sb.c's `cb_queue_chunks` on the system route), the access leaf on
the line of a `cio_chunk_*` / `_cio_file_up` call with a member-path actual
becomes `call to `F`: … (callback-member-open)`. Access leaves on other lines
of those rows stay. On the system route, `flb_storage_chunk_restore_state`
(:18935) and `flb_storage_quarantine_chunk` (:18995) trade the branch leaf
for the same open-member refusal, both variants. A line holding both a
re-attributed call and another access may now show two leaves (rule 12k's
set-of-leaves note). No Unknown -> Safe move.

```measure-prediction
# Every measured route (system, opt-in current) predicts no status move;
# the changes are leaves only. A route the block does not name predicts none.
route system
none
```
