# FQ-16: RK-OP-ERR-DESTROY-CONTRACT

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-16, follow-up `RK-OP-ERR-DESTROY-CONTRACT` (effort S,
triaged by FT-4). Base `b5b08dea4`, semantic commits `930d9982c` and
`f01e19909` (measured tip). Fluent Bit
046accf6 (prepared tree `private/fb-046accf6`, read only).

**Increment.** `qcore-provider-librdkafka` now declares
`rd_kafka_op_err_destroy` (`contracts/librdkafka/client.qv`). The
declaration is read off its body (`rdkafka_op.c:903-911`), which is
byte-identical at 046accf6, 1a9b0d532 and 66910c10. The body tolerates a
NULL op. Otherwise it reads `rko_err` and hands the op whole to
`rd_kafka_op_destroy`. So the declaration copies that callee's custody
clauses exactly: the plugin premise (stated undecomposed), the type
switch's discriminant and arms, and the `rko_op_cb` invocation. It adds
`resource_released(rko, nullable)` and a scalar result
(`resource_return_none`). `quirin-audit pin` added one lock entry,
reviewed at the three revisions. No analyser or Lean code changes, so no
rule and no Lean parity is due. Five pinned test expectations move
deliberately with the declaration (§3). Measured on opt-in `current`, base to tip:
1,142 / 7 / 3,570 / 21 became 1,141 / 7 / 3,571 / 21. All 23 rows that
call the function now rest on the declaration. The eight mock setters
that the nested return blocks alone still keep the lexical gate's
indirect-access refusal (§4). The one status move is the function's own
body, Safe to Unknown. That body now meets the existing refusal on every
formal-handed `rd_kafka_op_destroy` (§4).

## 1. Check before building

- `git log --oneline b5b08dea4 --grep RK-OP-ERR-DESTROY-CONTRACT`: empty.
- `grep -rn rd_kafka_op_err_destroy providers/ contract/`: no declaration
  in any crate. The follow-up's text is current: the function is still
  undeclared, and the provider and file it names are the right ones.

## 2. Declared

`rd_kafka_op_err_destroy(rko: ptr<mut, u8>) -> i32`, in a block marked
`BEGIN/END FQ-16 RK-OP-ERR-DESTROY-CONTRACT`. The block sits after
`OP-CONSTRUCTOR-DECLARATIONS` in `client.qv`.

```c
rd_kafka_resp_err_t rd_kafka_op_err_destroy(rd_kafka_op_t *rko) {
        rd_kafka_resp_err_t err = RD_KAFKA_RESP_ERR__TIMED_OUT;
        if (rko) {
                err = rko->rko_err;
                rd_kafka_op_destroy(rko);
        }
        return err;
}
```

- **Release.** A NULL `rko` is touched nowhere. A non-NULL `rko` is
  released by `rd_kafka_op_destroy`. So the clause is
  `resource_released(rko, nullable)`.
- **Everything else is the callee's.** The function adds no effect of its
  own. Its non-NULL path is exactly one `rd_kafka_op_destroy(rko)` call, so
  every other clause of that declaration is copied verbatim. The copied
  clauses are the `rk_plugin_callback_closure` premise,
  `resource_discriminant(rko, rko_type, …)` with each arm, and the
  `rko_op_cb` member invocation. The copy keeps the
  premise, so a caller is at best Pending. It also keeps the arms, so
  linked members of the op are released as `rd_kafka_op_destroy` releases
  them, never read as staying. Leaving the arms out would state a shallow
  release (premise P-B08-SHALLOW): a member object the op frees would read
  as still live. That would be unsound.
- **Result.** `rd_kafka_resp_err_t` is an enumeration, so the result is
  scalar (`i32`). It owns nothing: `resource_return_none()`.
- **Rule 12o in the defining unit.** The body has no switch on `rko_type`.
  In `rdkafka_op.c`, the one unit defining the function, the arms are
  therefore withdrawn (`arm-withdrawn`, fail-closed). In other units they
  stand as `rd_kafka_op_destroy`'s arms do.
- **Premise undecomposed.** The premise is stated without
  `rd_kafka_op_destroy`'s `resource_premise_decomposition`, its flow and its
  seven `quant proposition` introductions. This is how `rd_kafka_conf_destroy`
  and `rd_kafka_poll` (`conf_poll_topic.qv`), `header_inlines.qv` and
  `log_caller_frame.qv` already state it. A decomposition is a refinement
  that needs a `qcore-premise-binding-manifest-v1` pin and a binding
  manifest (`production_symbolic_adoption` refuses a refinement without
  one). The first commit `930d9982c` copied the decomposition, and the
  gate refused it there. The premise itself, and so every caller's
  Pending ceiling, is unchanged. Only the callers' hypothesis dependencies
  narrow, to the premise's legacy atom.
- **Pins.** `quirin-audit pin --crate qcore-provider-librdkafka --function
  rd_kafka_op_err_destroy` was run at 046accf6, 1a9b0d532 and 66910c10. It
  recorded one identity: the definition in `rdkafka_op.c` and the
  declaration in `rdkafka_op.h:984`. The lock diff adds this one entry and
  changes no other. 26af7778, the lock set's tie, has no checkout on this
  host, so no identity is recorded at it. The three live route revisions
  are covered.
- **Inventory.** `contract-inventory.lock`: `client.qv` 128 → 129
  declarations, 2,477 → 2,653 clauses (+176: `rd_kafka_op_destroy`'s 192
  less the 16 decomposition clauses). The table is `retaining`, and the premise is
  `rk_plugin_callback_closure` (declared). `contracts.json` records the
  module's new digest. `contract-load-path.json` and the resource view are
  unchanged.

## 3. Controls and re-pinned expectations

The card adds no check and no gateway path, so no new fixture is due. The
scoped gate at `930d9982c` failed five pinned expectations. Each is a
deliberate consequence of the declaration and is re-pinned with its reason
in `f01e19909`:

| Test | Was | Now | Why |
|---|---|---|---|
| `qcore-contract` `production_symbolic_adoption` | refused: unregistered `client.qv` change; then a refinement with no binding pin | passes | the edit is recorded in [migration.json](migration.json) and unwritten first by `tests/support/sp2_premise_checkpoint.rs` (as OUT-SLOT-MEMBER-THEN-FRESH's), and the premise is undecomposed (§2) |
| `qcore-frontend` `premise_formula_librdkafka` | `closureFormula` 180, total 220 | 181, 221 | one more `rk_plugin_callback_closure` clause |
| `qcore-provider-librdkafka` `every_premise_is_a_formula` | 223 | 224 | the same clause |
| `qcore-c-gateway` `callback_member_released_effect_order` | shipped member releases `{mk_thread_destroy, rd_kafka_op_destroy}`, all non-null | `rd_kafka_op_err_destroy` added, released nullable | the one shipped nullable member release |
| `qcore-c-gateway` `callback_requirement_fold` | the fold keeps every shipped mode | a non-null candidate requirement folds `rd_kafka_op_err_destroy`'s nullable position non-null; a nullable one keeps it | rule 74j's stated fold, never dropping the requirement |

The fold is the fail-closed reading of the vocabulary's limit. The body
invokes `rko_op_cb` only for a non-NULL op, but the member invocation
clause cannot be guarded. Rule 74j therefore requires the op to be
non-null at each call, as it would for a nullable owned actual. A caller
that passes a possibly NULL op (such as `rd_kafka_op_req`'s result) is
refused, never admitted.

The measured route is the remaining control (§4):

- Every caller now depends on the declaration (23 of 23).
- No row was refused for a reason the contract could have introduced, other
  than the defining body itself.
- No Unsafe was added and no Safe was gained.

## 4. Measurement

[scripts/measure.sh](scripts/measure.sh) is FL-03's script, retargeted to
this report. It runs the opt-in `current --monkey-linked` route over Fluent
Bit 046accf6 through [scripts/opt-in-current.sh](scripts/opt-in-current.sh),
which is copied from FL-03 unchanged. That is the route on which the
follow-up's census was taken. Each revision is a `git archive` side tree:
base `b5b08dea4` and tip `930d9982c`, then the measured tip `f01e19909`
(its own side tree, same binary, same script). One release `quirin-audit`,
built in the `930d9982c` tree, runs every tree. `git diff --stat b5b08dea4
f01e19909 -- 'crates/*/src' compiler` is empty. Both routes exit 0 and both
`checkers.exit` are 0. Digests are in
[artifacts/digests.sha256](artifacts/digests.sha256).

| Route | Base `b5b08dea4` | `930d9982c` | Tip `f01e19909` |
|---|---|---|---|
| opt-in current (Safe / Pending / Unknown / Unsafe) | 1,142 / 7 / 3,570 / 21 | 1,141 / 7 / 3,571 / 21 | 1,141 / 7 / 3,571 / 21 |
| rows naming `rd_kafka_op_err_destroy` in a diagnostic / blocked by it alone | 23 / 8 | 23 / 8 | 23 / 8 |
| rows depending on the declaration | 0 | 23 | 23 |

`930d9982c` and `f01e19909` agree on every row's status and diagnostics.
They differ only in evidence fields. Every row's `hypothesis_context`
names its commit. The 24 rows' hypothesis dependencies on the
declaration narrow to the premise's legacy atom. `plugin_links` (55 rows)
and `reading_site_evidence` (23 rows) differ as well. The artifacts below
are base against `f01e19909`.

**Moved: one row** ([artifacts/optin-moved.jsonl](artifacts/optin-moved.jsonl)).
`rdkafka_op.c::rd_kafka_op_err_destroy` moved Safe → Unknown, with the new
leaf ``unresolved resource identity `rko` `` at `rd_kafka_op_destroy(rko);`.
At base the function was undeclared, so its body carried no custody
obligation: rows are Safe for the obligations they have. Declared, the
body must release its formal through `rd_kafka_op_destroy`. Every
formal-handed or loaded op given to that call is already refused this way.
At base there are 68 such leaves for `rko`, and 57 more for `rko_result`,
`rko_partial`, `rko_fanout`, `response_rko`, `rko_orig` and `msg_rko`. The
move is fail-closed and attributed. It is recorded as
RK-OP-DESTROY-FORMAL-IDENTITY.

**Changed without a status move** (24 rows in all, including the moved
row; [artifacts/optin-changed.txt](artifacts/optin-changed.txt)). The
other 23 rows gain `rd_kafka_op_err_destroy` among their contract
dependencies, and none of their diagnostics change. They are the
`rdkafka_mock.c` setters, `rd_kafka_broker_update` and the
`rdkafka_subscription.c` callers.

**Why the eight rows stay Unknown.** Each of the eight rows keeps exactly
`indirect memory access is outside the resource projection` at the
return, as at base. The rows are `rd_kafka_mock_broker_add`,
`_decommission`, `_remove_from_metadata`, `_set_down`, `_set_rtt`,
`_set_up`, `rd_kafka_mock_set_apiversion` and
`rd_kafka_mock_telemetry_set_push_interval`. The follow-up's DISCHARGE
assumed that rule 10y would read the nested return once the outer callee
was declared. It does not, for two reasons:

- The lexical gate refuses the statement first, for the inner call's
  member-path actual `mcluster->ops`, which sits at a Borrowed formal.
- Rule 10y is consulted only after the classifier's nested-call refusals,
  and rule 12k re-attributes only an uncontracted callee.

That remainder is a gateway reading with Lean parity, outside a contract
card's scope. It is registered as RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL.
Both callees name `rk_plugin_callback_closure`, so even a discharged row
would be at best Pending.

## 5. What stays open

- `RK-OP-ERR-DESTROY-CONTRACT` is **retired**: the declaration it asks
  for is in force, pinned and synced.
- **RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL** (new). The eight rows above
  need the nested whole-call return to read a Borrowed member-path
  actual, in place of the gate's indirect-access refusal.
- **RK-OP-DESTROY-FORMAL-IDENTITY** (new). `rd_kafka_op_destroy` on a
  formal or loaded op is `unresolved resource identity`, so a declared
  wrapper's own body cannot be Safe.

## 6. Findings

- The follow-up's stated discharge path (declaration, then rule 10y) was
  incomplete. The declaration was necessary but not sufficient. The
  measured blocker is the lexical gate's member-actual refusal.
- Declaring a function whose body hands its formal to
  `rd_kafka_op_destroy` costs that body's Safe row. This is the measured
  price of a faithful declaration under the current identity reading.

## 7. Files likely to conflict

- `providers/qcore-provider-librdkafka/contract-inventory.lock`,
  `contracts.json` and `contracts.lock` are generated by
  `providers/contracts.py sync` and `quirin-audit pin`. Any librdkafka
  contract card also edits them. On a conflict, rerun `sync` and re-pin
  `rd_kafka_op_err_destroy` at the three revisions.
- `client.qv` gains one block after `// END OP-CONSTRUCTOR-DECLARATIONS`.
  A later card that edits `client.qv` must also record its edit as
  `migration.json` does here.
- `tests/support/sp2_premise_checkpoint.rs` (one more edit layer),
  `crates/qcore-frontend/tests/premise_formula_librdkafka.rs` and
  `providers/qcore-provider-librdkafka/src/main.rs` (premise counts), and
  the two `qcore-c-gateway` shipped-shape tests (the shipped set).

## 8. Gates

Each log is under the card worktree's `private/`.

| Command | Exit | Counts / log |
|---|---|---|
| `env.sh python3 providers/contracts.py sync` (before each pin) | 1 | stale lock: `rd_kafka_op_err_destroy` not pinned (expected); `private/fq16/sync.log`, `sync3.log` |
| `env.sh quirin-audit pin --source-root <tree> --crate qcore-provider-librdkafka --function rd_kafka_op_err_destroy` at 046accf6, 1a9b0d532, 66910c10 (both commits) | 0 each | 257 pinned; `private/fq16/pin-*.log`, `repin-*.log` |
| `env.sh python3 providers/contracts.py sync` / `check` (final) | 0 / 0 | `private/fq16/{sync4,check2}.log` |
| `env.sh python3 scripts/gate_scope.py --base b5b08dea4 --out private/gate` at `930d9982c` (scoped; Lean: none) | 1 | rust suite 5,531 passed, 4 failed; provider test 1 failed: the five expectations of §3; python 922 OK; `private/gate/` |
| the four failing root targets and `qcore-provider-librdkafka` tests after the fix | 0 / 0 | 6 + 6 + 1 + 2 passed; 3 passed; `private/fq16/targeted2.log`, `provider-rk.log` |
| `env.sh python3 scripts/gate_scope.py --base b5b08dea4 --out private/gate2` at `f01e19909` (scoped; Lean: none) | 0 | 19 steps passed; rust suite 310 units, 5,535 passed, 0 failed, 15 ignored; provider test 224 passed, 0 failed, 1 ignored; python 922 tests; `private/gate2/gate.json` |
| `env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 656 Lean audits passed; `private/fq16/lean-audits.log` |
| Windows-target clippy (`x86_64-pc-windows-msvc`, `-D warnings`): the four changed root test targets; `qcore-provider-librdkafka` all targets | 0 / 0 | `private/fq16/win-clippy{,-provider}.log` |
| `scripts/measure.sh b5b08dea4 930d9982c`, then `opt-in-current.sh` at `f01e19909` | 0 / 0 | every route exits 0; `private/m/` |
| `python3 -m unittest discover -s scripts/tests` after the report commit | 0 | 922 OK; `private/fq16/python-after-report.log` |
| `apply_amendments.py --check`; `check_report_hygiene.py`; `build_docs_index.py` | 0 / 0 / 0 | |
