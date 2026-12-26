# CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 5: integers of two pointer loads

Base `68ec4a45e`. Gateway rule **78a**, amending rule 78's refusal of pointer
differences. [PREDICTION.md](PREDICTION.md) was committed before the implementation.

- **Two functions move, both `Unknown` to `Safe`**, as predicted:
  `cio_file_resize` (`lib/chunkio/src/cio_file.c:1593`) and `LZ4HC_init_internal`
  (`lib/librdkafka-2.15.0/src/lz4hc.c:102`). Nothing else changes verdict.
- 228 functions are blocked by this refusal alone in the 69 units rerun, 226 after.
- Most of the rest is not an access question. The classes that are access questions
  are small; the ranking below says who owns each class.

## Measurement

Fluent Bit `1a9b0d532`, the opt-in contract selection, 69 units: every unit outside
Monkey that held such a function in the saved audit. Same contracts and arguments;
only the binary differs. No full audit was run.

| | base | with rule 78a |
|---|---:|---:|
| Safe | 809 | 811 |
| Pending | 38 | 38 |
| Unknown | 2,744 | 2,742 |
| Unsafe | 13 | 13 |
| blocked by the refusal alone | 228 | 226 |

14 refusals go, in 13 functions. Seven of those functions now carry a narrower
reason at the same line (`unresolved resource identity`): the load's own
obligation, which the refusal hid. Three callers of `LZ4HC_init_internal` now say what it
retains instead of "uncontracted". Every change is in [moved.txt](moved.txt)
([scripts/compare.py](scripts/compare.py)).

Against the prediction: the rows, and no regression, held. The refusal count did not
(25 to 45 predicted, 14 seen): pointer variables were taken out of the rule.

The measured binary was built before a lint-only rewrite of `admitted` as `matches!`;
the exhaustive decision table and the controls pass on both forms.

## Ranking

The classes were read from the saved audit `private/two-cards-audit/after`: 244
functions, 16 of them in Monkey, which was not rerun. On the base the same 69 units
hold 228, as in the saved audit, with one function out
(`cio_chunk_get_content_end_pos`, now also blocked by a withdrawn contract) and one in
(`rd_kafka_message_set_headers`). So the ranking stands for the base.

| Class | Freed alone | Kind of question |
|---|---:|---|
| several classes at once | 60 | |
| a callee with no contract in force hides behind the refusal | 32 | contract |
| call reading `errno` (`cmt_errno()`, `ctr_errno()`) | 17 | contract; see below |
| pointer member handed to a call | 17 | the callee's mode |
| array elements released through a formal | 12 | refused by design (rule 5k) |
| owned result stored into a formal's member | 10 | custody; sibling W44 |
| owned result stored into a local's member | 9 | custody; sibling W44 |
| union member read | 9 | access (rule 10w) |
| indirect call | 9 | rule 11p |
| `rd_kafka_op_err_destroy` in a nested return | 8 | contract |
| log macro actuals | 8 | contract |
| member released, parent kept | 7 | custody summary |
| address of a sub-object handed to a call | 7 | the callee's mode |
| pointer name stored into a member | 6 | custody: who keeps it |
| other pointer store | 5 | custody (rule 10v) |
| pointer arithmetic stored | 4 | custody (rule 10v) |
| union member pointer store | 4 | access (rule 10w) |
| other classes, 4 or fewer each | 20 | |

Full tables: [by shape](census/audit-refined-sole-shapes.md),
[by premise](census/audit-premise-table.md),
[pointer pairs](census/audit-pointer-pairs.md). "Freed alone" is what the classifier
reads off the source, not a measured move.

**Why pairs were taken.** Pointer stores need an owner for the stored pointer, so
reading the access alone would hide a custody question. Union members are rule 10w's
deliberate refusal. Pairs are a smaller class by functions freed, but the refused
expression makes no pointer, so the access is the whole question.

**The `errno` rows are a contract question.** `ctr_errno_print` has a contract, yet its
rows are blocked: the opt-in run selects neither `quirin-provider-ctraces` nor
`quirin-provider-cmetrics`. The base binary was run again on the 16 ctraces and
cmetrics units with both packages selected:

| 46 functions blocked by the refusal alone | with both packages |
|---|---:|
| Pending, refusal gone (18 ctraces, 6 cmetrics) | 24 |
| Unknown for another reason (`otel_span_set_events`) | 1 |
| still blocked by the refusal alone | 21 |

The 12 functions whose only blocked line is `ctr_errno()` are all among the 24. The analysis
itself says Safe for all 24; they are Pending because the packages' checker answers
without a certificate (`QP016`). The selection is not free: over the 572 functions of those
units, 36 go from Safe to Pending and 7 from Safe to Unknown. `cmt_errno_print` has no
contract at all (`cmt_labels_create`, `cmt_labels_add_kv`).

## What stays open

- `CG10-R5-OPT-IN-PROVIDER-SELECTION`: decide whether the opt-in run selects the two packages.
- `CG10-R5-CMT-ERRNO-PRINT`: declare it, on the model of its ctraces twin.
- `CG10-R5-CAST-OF-ELEMENT-ADDRESS`: `buffer = (uint8_t *) &map[offset];` into a pointer
  local keeps the refusal (`get_header_u32`, `set_header_u32` in `cio_file.c`).
- `CG10-INDIRECT-ACCESS-SOLE-RESIDUALS` stays open with the ranking above.
- Not rerun: 16 Monkey functions, and units that held no such function in the saved audit.
- `(off_t)(p->data + p->len)` and `P - (char *)0` make an address an integer: refused on purpose.

## The rule

`size_t n = (size_t)(h->end - h->start);` and `flag = (f->map != NULL);` kept the
refusal, although `return r->end - r->start;` and `if (r->end != r->start)` were
read. The typed reader admitted a binary operator over two integers only. Now, at
a statement and at a call actual, it also reads `P - Q`, comparisons and `!P` over
object pointers. The result is an integer. Each operand is read as the load
`p = P;` is, with that load's obligation at every step.

`K6-POINTER-DIFFERENCE-SCALAR` asked whether the integer may carry a tracked
identity. It does not. C defines `P - Q` inside one array only, so the integer is
the same wherever the array lies, and adding it to `Q` stays in `Q`'s own object.
`P - (char *)0` would be an address made an integer, so it stays refused.

| Operand | `P - Q` | comparison, `!P` |
|---|---|---|
| pointer read from a member, element or `*` place, also `± E` | read | read |
| null constant | refused | read, beside a load |
| pointer variable, call, address, decayed array, conditional, integer cast | refused | refused |

Pointer variables were admitted in a first draft when nothing rebinds them, and
the prediction describes that draft. They were taken out before the implementation
commit: the reader cannot see that such a formal was released, and a released
pointer's value is indeterminate (C11 6.2.4p2).

## Controls

In `tests/indirect_access_sole_residuals_r3.rs`, except the last.

| Base object | Before | Now |
|---|---|---|
| formal, or live and released later | Unknown (the refusal) | Safe |
| released before the read | Unknown | Unsafe, `UseAfterRelease` |
| released through an alias | Unknown | Unsafe |
| a formal released before the read, or custody handed to a callee | Unknown | Unknown, `UnknownAlias` |
| address taken, by a call or an alias that is released | Unknown | Unknown |
| never released | Unsafe, `Leak` | Unsafe, `Leak` |
| any refused operand of the table above | Unknown | Unknown, same refusal |
| a pair as a call's integer actual, live and released base | Unknown | Safe, and not Safe |

"Before" was observed by running the same shapes on the base source. A base stored
through an out pointer first (`*o = r`) and then read is Safe, as an integer member read there is: the read is of a live
object. Released after the escape, or handed to an unread callee, it is not Safe.

[mutations.log](mutations.log) (harness [scripts/mutate.py](scripts/mutate.py)):
seven mutations of the new checks, each caught.

## Lean

`QCore.PointerPairScalar`, audited by `AuditPointerPairScalar.lean`, 10 theorems and
the generated vector theorem. Main ones: `a_difference_names_no_object`,
`a_difference_rebuilds_the_subtrahends_object`,
`an_admitted_statement_reads_live_roots`, `a_released_root_is_never_admitted`,
`the_statement_changes_no_custody`. The operand table is all 18 rows of
`pointer_pair_scalar.vectors.json`, read by Rust and Lean.

Evidence kinds added: a model theorem and a source route. No native run and no CT
mapping. Faithful Clang extraction and the Rust-Lean correspondence stay premises
(trust boundary 28).

## Changes, by file

| File | Change |
|---|---|
| `qcore-c-gateway/src/pointer_pair_scalar.rs` | new: the rule |
| `src/typed_access_path.rs` | `Reader::pointer_pairs`, the hook at the head of `Reader::expression`, on in `statement_with` |
| `src/typed_access_positions.rs` | on in `StatementIndex::argument` |
| `src/lib.rs` | the module |
| `tests/indirect_access_sole_residuals_r3.rs` and its lock | controls; 30 new locked cases, no older one changed |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | four never-Safe cases, rule 78a enrolled |
| `tests/vectors/pointer_pair_scalar.vectors.json` | the decision table |
| `proof/QCore/PointerPairScalar.lean`, `proof/AuditPointerPairScalar.lean`, `proof/QCore/Vectors/PointerPairScalarVectors.lean` | the model |
| `docs/agents/rules/78a.md`, `78.md` | the rule |

Generated, so regenerate on a conflict: `proof/QCore.lean`, `docs/agents/gateway.md`,
`docs/agents/README.md`, `docs/reports/INDEX.md`. The three sibling cards may touch
`typed_access_path.rs` and `lib.rs`.

## Gate

Scoped card gate, `scripts/gate_scope.py --base 68ec4a45e`, at `f62f79633`:

| Step | Exit | Count |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy, all targets | 0 | |
| lean | 0 | 737 audits |
| python | 0 | 939 tests |
| rust suite | 0 | 12,509 passed, 0 failed, 27 ignored, 859 units |
| both reevaluation probes | 0 | |

An earlier attempt failed two Python tests (rule 78a was not enrolled in the
adversarial corpus) and was stopped before its rust suite. Also run: Clippy for
`x86_64-pc-windows-msvc` on the gateway and audit crates, exit 0, before the enrolment
commit; the LLP64 fixture scan, 0 counted. The report and amendments were committed
after the gate.
