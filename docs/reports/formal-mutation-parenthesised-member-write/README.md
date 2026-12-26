# FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE

This card covers the matrix follow-up of the same name, registered by
[W43-INDIRECT-PROTECTED-FORMAL-INCREMENT](../w43-indirect-protected-formal-increment/README.md).
Base `376d81b6d`. Gateway rule **41** is amended; the Lean module is
`QCore.ProtectedPointeeStep`. It is a precision card for rows R08 and W01.

## 1. The defect

`((rko)->rko_prio = prio);` is what librdkafka's `rd_kafka_op_set_prio`
expands to. The formal-mutation gate takes any `=` inside parentheses in a
text that mentions a protected name for a write of that name, so it refused
the statement as "unmodeled expression may mutate a formal resource identity".
The statement writes the object `rko` points to. `(rko)->rko_prio = prio;` was
already read.

## 2. The change

After rule 41's statement forms, and only for the gate's refusal, a new hook
matches the whole statement to one Clang node. It reads the statement when:

- inside its parentheses it is exactly one plain assignment;
- the place is `P->F`, with `P` a protected name the function declares once;
- Clang types `F` as a non-pointer, non-`volatile` scalar;
- the value holds no assignment, step or statement expression.

The hook then drops the enclosing parentheses and lowers the statement through
every route of the unparenthesised spelling, the gate included. If that
lowering refuses, the parser state is handed back and the gate's own refusal
stays, byte for byte.

One spelling is refused on purpose. Rule 38c's cell step and the counted-user
pass read tokens and see `P->F` but not `(P)->F`. So `((P)->F = E)` keeps the
refusal when `F` is a declared user counter or a protocol cell.

| File (`crates/qcore-c-gateway/src/`) | Change |
|---|---|
| `protected_pointee_step.rs` | the decision (`statement_member_write`) |
| `legacy_parenthesised_member_write.rs` | new, the hook |
| `typed_access_path.rs` | `StatementIndex::in_parentheses`: matches the inner assignment, only during this lowering |
| `legacy_c.rs` | the module line and the call |
| `legacy_counted_users.rs` | `declared_counters` read out, no change of behaviour |
| `legacy_cast_semantics.rs` | `refuses` visible to the hook |
| `gateway_rule_registry.rs` | generated from `crates/gateway-rules/registry.toml` |

## 3. Moved rows

### Fixtures

`tests/parenthesised_member_write.rs` is new: 57 cases, locked. The base
answers come from the same sources with the hook switched off.
[The 21 cases that move](artifacts/moved-cases.txt):

- 15 go from `Unknown` to `Safe`;
- 2 go from `Unknown` to provisional `Unsafe`: a use after release and a leak
  written into the fixtures, which the refusal had hidden;
- 4 stay `Unknown` and trade the gate's diagnostic for the flow's, the
  counted-user pass's or the cell protocol's.

No existing lock or pinned expectation moves.

### Fluent Bit units

No function becomes `Safe`. [`scripts/unit-route.sh`](scripts/unit-route.sh) ran
the opt-in route (Fluent Bit `1a9b0d532`) at the base and at `de4334fba`, both
exit 0, over the five units that hold the nine leaves: `rdkafka.c`,
`rdkafka_broker.c`, `rdkafka_cgrp.c`, `rdkafka_op.c` and
`rdkafka_sasl_oauthbearer.c`. Each report has 864 functions: 210 `Safe`, 4
`Pending`, 644 `Unknown`, 6 provisional `Unsafe`, the same on both sides.

Seven of the nine leaves are gone. Twelve `Unknown` functions change their
diagnostics ([every row](artifacts/unit-moves.txt)):

| Function | Leaves | Why |
|---|---|---|
| `rd_kafka_log_buf` | 8 to 5 | the leaf and its two `rko` aliases |
| `rd_kafka_stats_emit_all` | 55 to 53 | the leaf and one alias |
| `rd_kafka_broker_purge_queues` | 3 to 1 | the leaf and one alias; `rko->rko_replyq = replyq` stays |
| `rd_kafka_op_throttle_time` | 6 to 3 | the leaf and two aliases |
| `rd_kafka_oauthbearer_enqueue_token_refresh` | 4 to 4 | the flow now names the base `rko`, already unresolved after line 194 |
| `rd_kafka_broker_wakeup`, `rd_kafka_broker_schedule_connection` | 1 to 1 | the leaf is replaced by `constructed-state-open` |
| `rd_kafka_all_brokers_wakeup`, `rd_kafka_broker_find_by_nodeid0_fl`, `rd_kafka_broker_persistent_connection_add`, `rd_kafka_broker_set_nodename`, `rd_kafka_connect_any` | one fewer each | the call to one of those two has a summary now |

**The two expected functions stay `Unknown`.** Read in the C source, each
allocates an op, sets its priority and hands it to `rd_kafka_q_enq`, which
consumes it on every exit; neither touches the op again. The function analysis
now decides both `Safe`. The run-wide fold then demotes them, because they call
`rd_kafka_op_new0`, whose contract states the initial value of `rko_op_cb`, and
the run's stores do not keep that state. Neither function reads `rko_op_cb`.
That is the open follow-up `OP-STATE-FOLD-PER-ROW-READS`. The older full audit
already demotes `rd_kafka_broker_start_reauth_cb` the same way, so the leaf does
not come from running only five units. The callers carry the same dependency, so
the fold reaches them too.

**Two leaves remain**, both in `rd_kafka_cgrp_propagate_commit_result`
(`rdkafka_cgrp.c` 4357 and 4376). The function declares `rko_reply` in two
blocks, and the projection names objects by spelling, so the declared-once
check refuses. The function has 15 other leaves.

## 4. Controls

| Control | Result |
|---|---|
| `((p) = q)`, `(p = q)`, a macro that hides `(p) = q` | gate's refusal |
| the value hides `(p) = q`, `p = q` in a comma, or `p++` | gate's refusal |
| `(p->next = q)`, `(p->data = q)`, `(p->next = 0)` | gate's refusal |
| `volatile` member, `p->next->count`, `p->in.a`, `p->cells[1]`, `*n`, a cast base, a name declared twice | gate's refusal |
| `((p)->count = (q->count = 1))`, `((p->count = 1), (p->len = 2))` | gate's refusal |
| a `for` clause `(p->count = 1)` | its present refusal |
| a declared counter or protocol cell behind a macro's `(p)` | gate's refusal |
| base released before the write, or through an alias | `Unknown`, from the flow |
| this body's own object, released first or leaked | provisional `Unsafe` |

The brief expected an assignment used as a value to keep refusing. Rule 10s
already read `c = (p->count = 1)`, `if ((p->count = 1))`,
`((p->count = 1) + 1)`, `(void) (p->count = 1)` and `(p->count += 1)` at the
base, all `Safe`. This card does not change them.

[`scripts/mutations.py`](scripts/mutations.py) removes each check in turn
([results](artifacts/mutations.txt)): 10 of 11 are caught. The survivor is
expected: whether the node is a plain assignment is checked twice.

## 5. Lean

`QCore.ProtectedPointeeStep` gains nine theorems and the vector table
`statement` (9 rows, shared with the Rust decision): ten new audits, no
`sorry`, no project axiom.

- The decision: `a_reconsidered_statement_is_a_member_assignment`,
  `a_name_assignment_keeps_the_refusal`, `a_pointer_member_keeps_the_refusal`,
  `a_writing_value_keeps_the_refusal`.
- The meaning: `parentheses_change_nothing`,
  `a_member_write_refines_the_path_write`,
  `a_reconsidered_member_write_keeps_identities`,
  `a_released_base_has_no_member_write`, `a_name_assignment_rebinds_the_name`.

This is a model of the decision and its lowering, not a refinement theorem for
the gateway. That Clang's node is the C text's meaning, and that the Rust
reader classifies a place correctly, stay premises (trust boundary 28). The
counter and cell check is Rust only, held by fixtures and mutations.

## 6. Finding: two approvals at the base that should not stand

The hook is never asked for these statements, since the gate does not refuse
them. The first and third rows were measured with the hook on and off, with the
same result; the second with it on. The fixtures are not committed, because a
lock would pin a wrong `Safe`:

| Statement | `t->F` | `(t)->F` |
|---|---|---|
| `t->users = 5;`, a declared user counter | `Unknown` | **`Safe`** |
| `t->users++;`, under a `restored` clause | `Unsafe` | **`Safe`** |
| `s->on = 1;`, a protocol guard | `Unknown` | **`Safe`** |

A macro that parenthesises its argument spells the right-hand column. This
card does not widen the gap (section 2), and does not fix it. It is registered
as `PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE`.

## 7. Proposed row sentences

- **R08**: no change. No contract or consumer changes.
- **W01**, appended to `remaining_boundary`: "A statement that is one
  parenthesised plain write of a protected name's scalar member
  (`((p)->f = v);`) is read as its unparenthesised statement (rule 41,
  FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE); a pointer member, a longer path
  and `*p` in that spelling keep the formal-mutation refusal."

`full_conformance` stays false.

## 8. Follow-ups

- `PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE` (new, soundness): section 6.
- `FORMAL-MUTATION-MEMBER-WRITE-REDECLARED-NAME` (new, precision): the two
  remaining leaves.
- `OP-STATE-FOLD-PER-ROW-READS` (open, extended): now the only blocker of the
  two expected functions.

## 9. Gate

`scripts/gate_scope.py --base 376d81b6d --out private/gate` at `dd936988e`; later
commits change only records.

| Step | Exit | Counts |
|---|---:|---|
| submodules, fmt, clippy (`-D warnings`) | 0 | |
| lean (scoped) | 0 | 1 audit file, 24 theorems |
| python | 0 | 939 tests |
| rust-suite | 0 | 871 units; 12,777 passed, 0 failed, 28 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0, 0 | |

Also run: `cargo clippy -p qcore-c-gateway --all-targets --target
x86_64-pc-windows-msvc -- -D warnings`, exit 0, and the LLP64 fixture scan, 0
hits. No Windows or macOS test was run, and no full Fluent Bit audit.
