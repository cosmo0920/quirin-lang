# W43-INDIRECT-PROTECTED-FORMAL-INCREMENT

This card covers the matrix follow-up of the same name, registered by
[W43-INDIRECT-ACCESS-GENERAL](../archive/waves-40-47/w43-indirect-access-general/README.md).
Base `68ec4a45e`. Gateway rule **41** is amended; the Lean module is
`QCore.ProtectedPointeeStep`. It is a precision card.

## 1. What was still open

Most of the follow-up had been fixed since it was written. Rule 10s (card CG02)
reads `(*n)++`, `++*n`, `p->count++` and the `--` forms after the
formal-mutation gate refuses. At the base they were already `Safe` in every
statement, condition, `return`, declaration and value position probed. The one
position left was a **`for` clause**, which has no fallback after the
classifier:

| Position | Base | Now |
|---|---|---|
| `p->count++;`, `while (p->count--)`, `return (*n)++;`, `c = (*n)++;` | Safe | Safe, same route |
| `for (...; ...; p->count++)`, `for (p->count++; ...)`, `k++, (*n)++` | Unknown | Safe |

The follow-up's other claim, that every `p++` on a protected formal refuses,
is not true as written: W43-INDEX-TRAVERSAL-FORMAL-STEP admits a formal that
the body only reads and steps. That is unchanged.

## 2. The change

The gate itself is unchanged. Its refusal is still the first answer for every
text that steps or nests a write and mentions a protected name. Rule 41's
clause hook, asked last, now also accepts that refusal when
`protected_pointee_step.rs` allows it:

- every operand of the clause names no protected name, or is a `++`/`--` whose
  place is exactly `*P` or `P->F`;
- at least one operand is such a step;
- `P` is declared once in the function;
- rule 10o's group reader (`written_in_parentheses`, extended by
  FQ75-OTHER-ADJACENCY-WRITE-READERS) finds no parenthesised write of a
  protected name.

This is decided on Clang's node, so precedence, parentheses and macros are
already resolved. Rule 41 then types the place and the flow checks the base,
as for any other clause.

Files, all under `crates/qcore-c-gateway/`: `src/protected_pointee_step.rs`
(new, the decision), `src/legacy_scalar_statement_forms.rs` (the hook, two
places), and one line each in `src/lib.rs` (module), `src/scalar_statement_forms.rs`
(`declarations_named` visible in the crate) and the generated
`src/gateway_rule_registry.rs` (Lean module name, from
`crates/gateway-rules/registry.toml`).

The group reader costs one spelling: it takes `--(p)->count` for a write of
`p`, so that clause keeps its refusal. `(p)->count--` is read. This is the
known over-refusal `GROUP-WRITE-READER-OVER-REFUSALS`.

## 3. Moved rows

All in `tests/protected_pointee_step.rs` (new, 41 cases, locked). Base results
come from the base sources under the same cases
([base rows](artifacts/base-rows.txt)).

| Row | Base | Tip |
|---|---|---|
| `:172` `(*n)++` | Unknown | Safe |
| `:178` `(*n)--` | Unknown | Safe |
| `:184` `++*n` | Unknown | Safe |
| `:190` `--(*n)` | Unknown | Safe |
| `:200` `p->count++` | Unknown | Safe |
| `:206` `p->count--` | Unknown | Safe |
| `:212` `++p->count` | Unknown | Safe |
| `:218` `--p->total` | Unknown | Safe |
| `:224` `(p)->count++` | Unknown | Safe |
| `:234` an init clause | Unknown | Safe |
| `:240` `k++, --p->count` | Unknown | Safe |
| `:246` two protected names | Unknown | Safe |
| `:256` the macro steps the pointee | Unknown | Safe |
| `:390` a live alias | Unknown | Safe |
| `:414` this body's own live object | Unknown | Safe |
| `:420` this body's own released object | Unknown | Unsafe |

The fifteen new approvals follow from rule 41's typing and the flow's checks of
the base. The one new provisional `Unsafe` (`:420`) is a real use after
release in the fixture, which the refusal had hidden. Three more rows (`:396`,
`:402`, `:408`, a released base) stay `Unknown` and lose only the gate's
diagnostic. The other 22 are unchanged.

No existing lock or pinned expectation moves.

**Corpus: no row moves.** The last opt-in audit (Fluent Bit `1a9b0d532`, older
than this base) has 122 formal-mutation leaves in 74 functions. Five are `for`
headers, in `cJSON.c` (145, 2864, 2877, 2893) and `rdstring.c` (229), and each
steps a pointer.

`scripts/unit-route.sh` ran the opt-in route over those two units at the base
and at `e2e14a711` (both exit 0). The route also audits Monkey, so each report
has 32 units and 500 functions: 187 `Safe`, 4 `Pending`, 303 `Unknown`, 6
provisional `Unsafe`. Every verdict and diagnostic is the same in both,
including the gate's eight leaves (the five above and three `mk_event_foreach`
loops, `mk_server.c` 362, 455 and 506). Only identity stamps and digests
differ. The base report is stamped `23ab665d9` because the build script reads
the enclosing worktree's `HEAD`; its crates equal `68ec4a45e` and lack this
card's module. No full Fluent Bit audit was run.

Gate: [gate.md](gate.md).

## 4. Controls

| Control | Result |
|---|---|
| `*n++`, `p++->count++` | gate's refusal |
| `(n)++`, `((p))--`, `n++, (*n)++`, `p->count++, (p) = q` | gate's refusal |
| a macro that expands to `(n)++` or `*(n)++` | gate's refusal |
| `p->next++`, `(*n)++` and `(**n)++` over `int **` | gate's refusal |
| `volatile` pointee, longer path, compound assignment, protected name as a value, cast | gate's refusal |
| base released before the loop, in its body, or through an alias | Unknown, from the flow |
| this body's own object, released before the step or never released | provisional Unsafe |

[`scripts/mutations.py`](scripts/mutations.py) removes each check in turn
([results](artifacts/mutations.txt)). Every check of this card is caught.
A pointer-typed place is refused twice, by rule 41's `scalar_class` and by the
typed reader, so removing one alone survives; removing both is caught.

## 5. Lean

`QCore.ProtectedPointeeStep` (14 audited theorems, no `sorry`, no project
axiom), bound to the Rust decision by
`tests/vectors/protected_pointee_step.vectors.json` (15 rows).

- The decision: `reconsidered_operands`, `a_name_operand_keeps_the_refusal`,
  `an_elsewhere_operand_keeps_the_refusal`,
  `a_clause_without_a_pointee_step_keeps_its_refusal`.
- Types: `a_pointer_place_is_never_admitted`, `a_volatile_place_is_never_admitted`.
- Identity: `a_pointee_step_refines_the_write`, `a_released_pointee_has_no_step`,
  `an_admitted_clause_keeps_identities`, and `a_name_step_moves_the_name`,
  which is why the gate stays.

This is a model of the decision and its lowering. It is not a refinement
theorem for the gateway: that Clang's node is the C text's meaning, and that
the Rust reader classifies a place correctly, stay premises (trust boundary 28).

## 6. Follow-ups

- `FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE` (new): `((rko)->rko_prio = prio);`,
  a pointee write the gate's nested-assignment test refuses. Nine leaves; the
  only leaf of `rd_kafka_broker_wakeup` and `rd_kafka_broker_schedule_connection`.
- `FORMAL-MUTATION-POINTER-TO-POINTER-STEP` (new): `(*pp)++` over `T **`,
  seven leaves.
