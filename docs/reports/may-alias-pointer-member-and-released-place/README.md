# MAY-ALIAS-POINTER-MEMBER-TEST and MAY-ALIAS-RELEASED-PLACE

This card discharges two soundness follow-ups registered by
[MAY-ALIAS-LOADED-POINTER](../may-alias-file-scope-and-loaded/README.md). Base
`243566b80`. Gateway rule **5f** is amended; `QCore.MayAlias` gains the relation.
Each fix has its own commits and its own Fluent Bit audit. Fix **T** can be kept
without fix **R**; R is stacked on T.

## 1. The defects

With every name a pointer to the same record, `h->m` too:

| C | At the base | Now | Fix |
|---|---|---|---|
| `k_free(q); if (p->next) { return 1; }` | `Safe` | `Unknown` | T |
| `k_free(q); return p->next == 0;` | `Safe` | `Unknown` | T |
| `k_free(h->m); return q->n;` | `Safe` | `Unknown` | R |
| `k_free(*pp)`, `k_free(get())`, `k_free((struct s *) v)`, then `q->n` | `Safe` | `Unknown` | R |

## 2. What decides now

**T.** `may_alias::source_read_obliges` answers true for two names of the body, so
the reader of Clang's tree (`legacy_source_record_reads.rs`) relates them at every
read, a test of a pointer member included. The two discharges of the typed rules
hold: the name was given a fresh object in this body (provenance), or a test
showed the two names unequal. A released file-scope name withholds no inequality
of another pair.

The nodes of the graph know their lines only, so a body on one line needs more
than lines to stay `Safe`. An operand of a call is placed at that call. Any other
read leaves out the nodes that follow a call which only comes after it, and those
the entry reaches without a call, or the arm of a test, that comes before it. When
the source and the graph do not match, every node of the lines is used.

**R.** At a call whose contract in force releases an argument, an argument with no
plain name is a released *place*. It has the records of its expression, through
its casts, and every later read of one of them is refused. Provenance discharges
it. An inequality does not, because the place can change between the test and the
read. A pointer handed to a call is a use of it, as in the typed rules. The
reads of a node are now asked before any transfer route, because a sub-object
store answers for its node itself.

R fails closed: a release the graph makes and no call of the tree shows is of an
unread record, which is related to every record, and so is every release of a body
whose tree is not read.

## 3. Fluent Bit

Full opt-in audit of Fluent Bit `1a9b0d532`, 187 units, one binary for each step.
T is `b233d9f64`; T and R is `ae16c071c`, whose sources are the final ones.

| | Functions | Safe | Unknown | Pending | Unsafe (provisional) |
|---|---:|---:|---:|---:|---:|
| base `243566b80` | 4,967 | 1,222 | 3,672 | 51 | 22 |
| T | 4,967 | 1,222 | 3,672 | 51 | 22 |
| T and R | 4,967 | 1,222 | 3,672 | 51 | 22 |

The base is a new run. The totals recorded at `6db2669db` were 3,671 `Unknown` and
23 `Unsafe`; the difference is not of this card.

**T moves no verdict**, so there is no lost row to sort and nothing for a discharge
to win back. 84 rows gain `unknown_alias` diagnostics and none loses one
([list](artifacts/fluent-bit-moved.txt)): 83 `Unknown` rows of librdkafka, and
Monkey's `mk_vhost_read`, which was a provisional `Unsafe` before. Many pairs join a
handle with an op (`rk/rko`): their typedefs are read as an unread record, which is
`MAY-ALIAS-REPEATED-TYPEDEF-UNREAD`.

**R moves no verdict either.** 102 `Unknown` rows gain diagnostics and none loses
one: 86 of librdkafka, eight of CMetrics, three of CTraces, three of Monkey and two
of Fluent Bit's own sources. Five of them gained one from T too, so 181 rows differ
from the base. In 37 rows every new pair is a place with itself: a loop that
destroys the elements of an array (`label_list[index]/label_list[index]`). That is
correct C where the elements are distinct, which only a caller can promise. The
others are mostly destructors that release several members of one type, and setters
that replace a member (`rkcg/rkcg->rkcg_member_id`). The pairs were read from the
audit; the flagged lines were not all read in the C, and no use of a released object
is claimed.

CPU time was 6,473 s (base), 4,198 s (T) and 4,219 s (T and R); wall time 3,003 s,
1,665 s and 1,695 s. The base shared the
host with another audit and builds, so it is no measure of the two fixes. R costs
0.5 % over T, which is within the noise of such runs. The audits were run one at a
time, but for ten minutes of the base run, when an earlier build of T was
running too; that run was stopped and is not used.

## 4. Movements in the tests

- `tests/pointer_member_test_alias.rs` (new): 313 locked cases.
- `tests/released_place_alias.rs` (new): 180 locked cases.
- Six cases join the never-Safe corpus.
- T: four earlier `Unknown` cases stay `Unknown` and name one more pair: two in
  `fq70_uncast_later_lowerings`, one each in `untracked_null_test` and
  `typedef_alias_actual`.
- R: three do so: two in `indirect_access_sole_residuals_r3`, one in
  `borrow_residuals_boundary`.
- R: in `sr5_soundness`, a destructor that releases `n->next` and then `n` has no
  summary any more, because `n` may be its own `next`. Its caller moves from `Safe`
  to `Unknown`, and the caller that released `n->next` first moves from `Unsafe` to
  `Unknown`. Both expectations are kept on a member of another record, and a new
  test states the answer for `n->next`.
- Every mutation of the new checks is caught by a named test
  ([results](artifacts/mutations.txt)).

## 5. Lean

`QCore.MayAlias.sourceReadObliges` is total over the scopes now, and `Scope.place`
is the scope of a released place. New statements:
`a_read_through_a_name_of_a_released_object_is_refused`,
`a_source_read_of_a_name_is_refused_as_the_rule_over_names`,
`a_test_of_a_pointer_member_is_refused`,
`a_node_after_a_call_has_a_run_through_it` and
`a_node_reached_around_the_cut_has_a_run_around_it` for T;
`a_released_place_obliges`, `a_read_after_a_release_of_a_place_is_refused`,
`provenance_discharges_a_released_place` and
`the_rule_over_names_missed_a_released_place` for R. The table `source_read` of the
shared vectors has 12 rows, one for each pair of scopes. Lean 4.35.0 and 4.37.1
both check it, with no axiom beyond `propext`, `Classical.choice` and `Quot.sound`.
That the reader finds every read and release, and places them at the right nodes,
is tested and not proved.

## 6. What stays open

- `MAY-ALIAS-VOID-RELEASE` (soundness, pre-existing, new entry):
  `void *v; k_free(v); return q->n;` is `Safe`. A `void *` has no record.
- `MAY-ALIAS-RELEASED-IN-CALLEE` (soundness, pre-existing, new entry): a callee of
  the unit that releases `p->m` is summarised without that release, so
  `drop(h); return q->n;` is `Safe`.
- `MAY-ALIAS-ONE-LINE-PLACEMENT` (precision, new entry): two calls spelled alike on
  one line, one of them in a returning block, are not told apart, so a read
  between them is refused although provenance covers it.
- `MAY-ALIAS-SCALAR-POINTEE`, `MAY-ALIAS-ELEMENT-INEQUALITY`,
  `MAY-ALIAS-RELEASED-HERE` and `MAY-ALIAS-REPEATED-TYPEDEF-UNREAD` are untouched.

`full_conformance` stays false. Proposed text for the last sentence of row W01's
`remaining_boundary`, for the integrator:

> Two names whose types point to one record are related however the type is
> spelled (MAY-ALIAS-TYPEDEF-RECORD), and so are a file-scope name, a pointer with
> no name, a test of a pointer member and a release of a pointer with no name
> (MAY-ALIAS-FILE-SCOPE-NAME, MAY-ALIAS-LOADED-POINTER,
> MAY-ALIAS-POINTER-MEMBER-TEST, MAY-ALIAS-RELEASED-PLACE); a release of a
> `void *` and one inside a callee of the unit are not (MAY-ALIAS-VOID-RELEASE,
> MAY-ALIAS-RELEASED-IN-CALLEE).

## 7. Gate and files

Scoped gate `scripts/gate_scope.py --base 243566b80` on `3bb6bf2a3`, all eight
steps with exit 0:

| Step | Result |
|---|---|
| submodules, fmt, clippy | passed |
| Lean | 4 modules, 3 audits |
| Python | 939 tests |
| Rust suite | 13,213 passed, 0 failed, 28 ignored, in 899 units |
| `reevaluation_probe`, `reevaluation_followup` | passed |

A first run on `09ad89df9` failed in three verdict locks, the diagnostics-only ones
of section 4; they were read and accepted, and the gate was run again in full.
Besides the gate: Clippy of `qcore-c-gateway` for the host and for
`x86_64-pc-windows-msvc`, and all 776 Lean audits (4.35.0). A build of every Lean
module from nothing passed the 16 GiB limit in `QCore.ExecutionCoverage`, which this
card does not touch; its build output was taken from another worktree with the same
source and toolchain.

Files likely to conflict: `docs/agents/rules/5f.md` and the generated
`docs/agents/gateway.md`, `tests/fixtures/adversarial_never_safe.json`,
`legacy_transfer.rs`, `proof/AuditRecordAccessObligation.lean` and the report index.
