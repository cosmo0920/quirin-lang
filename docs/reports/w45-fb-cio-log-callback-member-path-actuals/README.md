# W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS

Card for the matrix follow-up of that name, registered by r105
(W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH,
[report](../w45-fb-backlog-cio-neutral-log-reach/README.md)). USER DECISION
2026-12-01: launch this card. Base main `e1b96cd04` (r106), no extra merge.
Fluent Bit 046accf6 (`private/fb-046accf6`). Gateway rule 12k is amended in
place. No contract, provider, schema or vocabulary changes. The new Lean
module is `QCore.CallbackMemberAttribution`.

## 1. Probe

**Corpus calls.** The four declarations are `cio_chunk_up_force`,
`cio_chunk_down`, `_cio_file_up` and `cio_chunk_lock`, each
`resource_borrowed(ch)` plus `resource_callback_member_invoked(ch,
cio_options.log_cb, …)`. At base, every caller row whose actual is a member
path or sits in a branch condition is Unknown. Lines below are prepared-unit
lines:

| Row (both variants) | Line: call | Base leaf |
|---|---|---|
| `flb_input_chunk_down` | 20034 `return cio_chunk_down(ic->chunk)` | access |
| `flb_input_chunk_set_up_down` | 20019 `cio_chunk_down(ic->chunk)` | access |
| `flb_input_chunk_destroy` | 19776 `cio_chunk_up_force(ic->chunk)` | access |
| `get_input_chunk_record_count` | 18020 up_force, 18041 down | access |
| `input_chunk_get` | 19855, 19879 up_force; 19894, 19905 down | access |
| `input_chunk_append_raw` | 20169 up_force; 20235, 20263, 20277 down; 20244 lock | access |
| `flb_input_chunk_flush` | 20492 `cio_chunk_lock(ic->chunk)` | access |
| sb.c `cb_queue_chunks` (system only) | 18215 up_force, 18249 down (`chunk_instance->chunk`) | access |
| `flb_storage_chunk_restore_state` (system only) | 18935 `if (cio_chunk_down(src) != CIO_OK)` | branch |
| `flb_storage_quarantine_chunk` (system only) | 18995 `if (cio_chunk_up_force(src) != CIO_OK)` | branch |

"access" is `indirect memory access is outside the resource projection`;
"branch" is `unmodeled call, aggregate or indirect access in branch
condition`. Both branch rows pass a plain name, so the condition, not a member
path, hides the refusal there.

**What the existing rules admit.** The gateway probe (`tests/neighbours.rs`,
§3) ran Fluent Bit's shapes against the production `chunk_residency.qv`:

- **Closed identity set.** Every shape is `Safe` already:
  - W44's typed member read with rule 38b's minted-name match (statement,
    assignment, whole-call and guarded return, `_cio_file_up(ic->chunk, 0)`,
    `cio_chunk_lock(ic->chunk)`);
  - the B02 condition call and rule 5h (both branch forms).
  
  These routes keep their own obligations. Each base must be unbound or
  resolve to one live identity. A pointer actual whose own place is bound, or
  whose base owns sub-custody, refuses. A custody position refuses.
- **Open set.** Every shape is `Unknown`. The re-classification is rule 12n's
  own refusal, so W44's probe and the condition routes decline, and the older
  refusal stood.
- **Borrowed-only control** (the log clause removed). `Safe` over the open
  set, as r105 measured.

So the "narrow sound reading" the follow-up asks for already exists. The
member-path actual is read as the plain-map route reads it, and nothing needed
admitting. Only the leaf was wrong: it named the access or the condition
while the open member set decided the call. The follow-up text ("read a typed
member-path actual … as the plain-map route does") was therefore stale in its
diagnosis. The rows did not need a new reading, only the right refusal.

## 2. The change: rule 12k amended

Rule 12k already re-attributes the gate's refusal of a call with no
function-map contract. A withheld declaration has none. It re-attributes only
when the reading (actuals at `Borrowed` positions) is refused for exactly
that callee, and until now only for `call to uncontracted function`. The
amendment
([rule text](../../agents/rules/12k.md)) adds one more answer, and one more
position.

- **The declaration.** It must be borrowed-only and carry member invocations
  only (`callback_member_attribution::member_only`):
  - every parameter is `Borrowed`, with no result and no other contract
    field;
  - every callback clause is a `MemberInvoked` through a parameter;
  - every other `RetainingContract` field is empty (compared against
    `custody_only`, so a later clause family is excluded by construction).
- **The reading.** It must be refused with rule 12n's own refusal of the same
  callee (`member_refusal_of`), for one of six reasons:
  - `callback-member-open`, `-uncontracted`, `-effectful`, `-undecided`,
    `-withdrawn`;
  - `callback-requirement-unfolded`.
- **Statement, assignment and whole-call return.** This is the hook in
  `legacy_uncontracted_access.rs::uncontracted_reading`. The gate's refusal
  keeps its writes and takes that description.
- **`if` condition.** This is the hook in `parse_statement`'s `if` arm,
  asked only where every condition route refused. The reading is
  `Parser::callback_condition_refusal` in
  `legacy_callback_member_attribution.rs`:
  - the condition holds one unconditional call, the B02 shape, of a callee
    with no body in the unit;
  - the residual with the call replaced by `0` is supported;
  - the call reads no tracked descriptor.
  
  The isolated call is classified. Where the gate refused it, the call is
  read again with its actuals at `Borrowed` positions. The branch node then
  carries rule 12n's refusal, with the condition's writes, instead of the
  generic text. It travels in the `condition_access` slot, which the CFG
  builder pushes exactly where it would have pushed the generic refusal.

Both are readings. The probe state is restored and the classified
instruction discarded.

**Fail-closed.** The older text stays in each of these cases:

- a custody-taking position;
- a result, container or counted-user effect;
- any other clause family;
- another callee's refusal, or another reason (`callback-beside-drop` …);
- an actual neither reader recognises.

The node stays `Unknown` with the same writes, so no verdict can move. Over a
closed set the existing routes decide first, so the amendment is never
reached.

## 3. Tests and Lean

**Unit tests** (`callback_member_attribution.rs`):

- `attribution_vectors_hold`;
- `the_member_refusal_is_read_by_callee_and_reason`.

**Integration tests** (`tests/neighbours.rs`, an existing target):

- `a_member_path_actual_names_the_open_member`. Eight shapes over the
  `void *` setter's open set are each `Unknown`, with the open-member leaf
  and neither older text.
- `a_closed_member_set_decides_the_member_path_actuals`. The same eight are
  `Safe` over a closed identity set. These are the existing routes, which
  confirms the amendment admits nothing.
- `a_custody_effect_or_an_unread_actual_keeps_the_older_refusal`. With
  `cio_chunk_down` declared releasing, the gate's and the condition's texts
  stay, and so does a nested-call actual.

**Lean.** `QCore.CallbackMemberAttribution`, audited in
`proof/AuditCallbackMemberAttribution.lean`, reuses
`QCore.UncontractedAccessAttribution`'s nodes and verdicts. It proves:

- `the_status_of_a_function_is_unchanged` and
  `the_verdict_of_every_node_is_unchanged` (the older refusal is never a
  held call's);
- `the_writes_are_kept` and `only_the_older_refusal_is_read`;
- that each premise left out keeps the older refusal;
- `the_attribution_is_idempotent`;
- `attribution_vectors_hold`, entry for entry with the Rust
  `ATTRIBUTION_VECTORS`.

There are no placeholders and no project axioms.

The LLP64 fixture scan over the changed tests exits 0 (`0 counted, 0 found`).

## 4. Measurement

The base is `e1b96cd04` and the tip `d2a9ccfa6`. Each side ran from its own
`git archive` tree and its own release `quirin-audit`, built and run through
`scripts/gate_slot.py` ([scripts/run.sh](scripts/run.sh), copied from r105
with only the report path changed and the build put in a slot). Digests are
in [measurement.json](measurement.json) and every changed row is in
[rows/](rows/) ([scripts/changed.py](scripts/changed.py)).
`quirin-audit measure --declared` cannot run on this host (no pinned inputs),
so it was not run.

**System route.** 120 / 0 / 324 / 4 at both base and tip, with no status
move, as predicted. 19 rows change leaves, and they are exactly the predicted
ones:

- In both variants of the seven `flb_input_chunk.c` rows, each member-path
  access leaf becomes `call to `F`: … (callback-member-open)`. There are 15
  leaves per variant.
- sb.c `cb_queue_chunks` changes at 18215 and 18249.
- `flb_storage_chunk_restore_state` (:18935) and
  `flb_storage_quarantine_chunk` (:18995) change their branch leaf in both
  variants.

Six rows now hold **only** the open-member refusal:
`flb_input_chunk_down`, `flb_input_chunk_set_up_down` and
`flb_storage_chunk_restore_state`, in both variants. These are exactly the
six r105 moved from Safe to Unknown. Closing the `cio_options.log_cb` set
(MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL) is now their only blocker. The
other rows keep other leaves: uncontracted callees, specifications and
unrelated accesses.

**Opt-in current (`--monkey-linked`).** 1,217 / 2 / 3,578 / 7 at both base
and tip, with no status move. 53 rows change leaves and 89 leaves are renamed
(87 access, 2 branch). That is wider than the prediction, which named only
the ChunkIO callers. The amendment applies to every borrowed-only
member-invocation declaration, and the opt-in selection holds three more
families:

| Callee | Leaves | Rows | Reason |
|---|---|---|---|
| `cio_chunk_down` / `_up_force` / `_lock` | 30 | 14 (`flb_input_chunk.c`, both variants) | `callback-member-open` |
| `cio_log_print` (chunkio `logging.qv`) | 32 | 14 ChunkIO rows (`cio_file.c`, `cio_scan.c`, `chunkio.c`, `cio_file_unix.c`) | `callback-member-open` |
| `cmt_log_print` (cmetrics `logging.qv`) | 18 | 17 CMetrics rows | `callback-member-open` |
| `SSL_shutdown`, `SSL_read`, `SSL_write`, `SSL_connect`, `SSL_do_handshake` | 7 | 6 librdkafka `rdkafka_ssl.c` rows, monkey `context_unset` | `callback-uncontracted` |
| `SSL_CTX_use_certificate_chain_file`, `SSL_CTX_use_PrivateKey_file` | 2 (branch) | monkey `tls_load_credentials` | `callback-uncontracted` |

Each of these is rule 12n's own refusal of a declaration the amendment
admits by its stated premise. Their callers' leaves now name the open member
or the uncontracted slot candidate instead of the access, still `Unknown`.
No ChunkIO home row of the four declarations moves.

**No row moves Unknown to Safe on either route**, so there is nothing to
justify.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base e1b96cd04
--out private/gate` ran on `d2a9ccfa6` and exited 0 (8 steps passed; record
`private/gate/gate.json`, logs under `private/gate/`). A first attempt exited
1 before any step ran, because the output directory already existed
(`private/logs/gate.log` of that attempt was overwritten by the rerun).

| Step | Result |
|---|---|
| submodules | exit 0 |
| fmt | exit 0 |
| Clippy | exit 0 |
| Rust suite | exit 0: 731 units, 10,606 passed, 0 failed, 24 ignored |
| both reevaluation probes | exit 0 |
| Lean (`check_lean_audits.py`, all modules) | exit 0, 556 audits |
| Python | exit 0, 834 tests |

The provider gate was not selected, because `providers/` did not change.
These were also run:

- `check_report_hygiene.py`;
- `apply_amendments.py --check --profiles-base e1b96cd04`;
- `gen_rule_docs.py` and `gen_lean_roots.py`, whose output is committed.

## Increment paragraph

The paragraph is in [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`).

## Follow-ups

- Retires W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS. Its premise was stale:
  the member-path reading already applied, and only the leaf was wrong.
- Unchanged and now the sole blocker of six system rows:
  MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (the open `cio_options.log_cb`
  set).
- No new follow-up.
