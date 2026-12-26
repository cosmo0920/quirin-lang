# CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 5: integers of two pointer loads

Base `68ec4a45e`. Gateway rule **78a**, amending rule 78's refusal of pointer
differences. [PREDICTION.md](PREDICTION.md) was committed before the implementation.

MEASUREMENT PENDING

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
| `tests/vectors/pointer_pair_scalar.vectors.json` | the decision table |
| `proof/QCore/PointerPairScalar.lean`, `proof/AuditPointerPairScalar.lean`, `proof/QCore/Vectors/PointerPairScalarVectors.lean` | the model |
| `docs/agents/rules/78a.md`, `78.md` | the rule |

Generated, so regenerate on a conflict: `proof/QCore.lean`, `docs/agents/gateway.md`,
`docs/agents/README.md`, `docs/reports/INDEX.md`. The three sibling cards may touch
`typed_access_path.rs` and `lib.rs`.
