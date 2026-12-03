# CONTRACT-INHERIT extensions: census and decision (records only)

USER DECISION 2026-12-03: "record the decision" on CONTRACT-INHERIT-EXTENSION-CLAUSES
after the census below; extensions after `contract inherit PARENT` stay
refused (QI002). Measured on main `6912ac342` (integrate/r122) by
[scripts/census.py](scripts/census.py) over `providers/**/*.qv` and
`contract/**/*.qv`; output [artifacts/census-main-6912ac342.json](artifacts/census-main-6912ac342.json).

## Question

A sound extension rule (the entry's discharge) would admit a child contract
that is its parent's plus strengthening premises only, with a Lean theorem
that an admitted extension never weakens the inherited obligations. Would any
declared contract use it?

## Census

| Measure | Result |
|---|---|
| `contract inherit` uses | 11, every one a name-linked wrapper of a libc allocator, release or duplicator (`flb_strdup`, `flb_strndup`, `rd_malloc`, `rd_strndup`, `rd_free`, ...) |
| Declared contracts (not inherited) | 1,344 |
| Name-linked wrapper pairs (`flb_`/`rd_`/`mk_`/`cfl_`/`cio_`/`ctr_`/`cmt_` + a declared base name) declared in full | 20: 15 with a different signature, 5 with different clauses |
| ... parent plus extra premises only (what the rule would admit) | **0** |
| ... identical to the parent (plain `inherit` would do today) | **0** |
| Extra-clause sets made only of `resource_literal_argument`, the entry's example | **0** (the clause occurs once in any extra set) |

A structural count, one contract of the same signature being another's plus
`requires` clauses, finds 811 pairs. They are coincidences between unrelated
functions sharing a simple contract shape (for example a nullable owned
result), and the extra clauses are per-function facts (`resource_revision`
524, `resource_premise` 282, `resource_library_version` 166,
`resource_thread_sync` 73, `resource_body_checked` 14), not a strengthening
of a parent the child wraps.

## Decision

Extensions stay refused. On this tree the rule would admit no contract, so
its strengthening theorem, loader check and negative controls would be built
for nothing. Reopen when a declaration is genuinely its parent's contract plus
a premise: rerun `scripts/census.py ROOT` and look for a nonzero
"parent + extra premises only" figure.
