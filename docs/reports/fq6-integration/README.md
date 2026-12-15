# FQ6-INTEGRATION: five named follow-ups (FQ-21 to FQ-25)

This page records what the integrator did while assembling `integrate/fq6`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `24d4db098`:

| Card | Base | Follow-up | Outcome |
|---|---|---|---|
| [FQ-21](../fq-21-k1-typedef-root-bound-member-address/README.md) | `1e576b48c` | `K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS` | Rule 61b: W44 reads `&B->F` through a struct-alias base; integration fix below |
| [FQ-22](../fq-22-k4-typedef-pointer-formal-arithmetic/README.md) | `1e576b48c` | `K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC` | Rule 68a: a pointer-typedef formal has its spelling's element |
| [FQ-23](../fq-23-k6-switch-conditional-typedef-base/README.md) | `31a4bc13c` | `K6-SWITCH-CONDITIONAL-TYPEDEF-BASE` | Rule 10za: a switch's controlling `?:` is its fresh temporary |
| [FQ-24](../fq-24-k5-builtin-expect-root-closure/README.md) | `31a4bc13c` | `K5-BUILTIN-EXPECT-ROOT-CLOSURE` | Rule 5b reads a literal-hint `__builtin_expect(E, K)` as `E` in its closures |
| [FQ-25](../fq-25-owned-nullable-null-constant-actual/README.md) | `7990ad584` | `OWNED-NULLABLE-NULL-CONSTANT-ACTUAL` | Rule 122: a null pointer constant at an owned nullable position; onigmo suite moves to a verdict lock |

USER DECISIONS 2026-12-13/14: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up".

## Decisions

- **Hand-resolved merge conflicts** (by a delegated resolver, reviewed here):
  - `legacy_call_argument_access.rs`: FQ-12's rule 61a (on main, `B->F`
    through `AliasBases`) and FQ-21's rule 61b (`&B->F` through
    `AliasRecordBases`) compose. `recognise` is asked first with 61a's
    position-gated table; 61b's `alias_member_read` is a fallback only after a
    refusal at a position that admits a read. The two read disjoint shapes,
    apply the same base tests, and 61b is the stricter reader.
  - `lib.rs`: both `mod` lines kept.
  - `tests/support/rule_entry_points.rs`: entry points for 61a, 74aa, 61b,
    68a, 10za and 122 all kept.
  - `tests/fixtures/adversarial_never_safe.json`: union by case id (42
    cases).
  - `docs/reports/libc-reading-site-evidence/bindings.json`: FQ-22 and FQ-24
    both edit `typed_field_access.rs`; the merged file's digest is pinned
    (`bd49e51531af3adfab4c0bf4f4189b13be7305a30785570218e026f07e78f62f`).
- **Integration fix `d9fcdad65`.** Hook H-U (rule 12h (3)) lowers its uncast
  statement with no 61b table either, as FQ-3's fix `901401725` did for 61a.
  Measured before the fix, 61b did not reopen the union-pointee or punned
  case; the fix is defensive and moves no verdict. Ten locked controls in
  FQ-21's suite (30 → 40 cases, all Unknown) and two theorems in
  `QCore.TypedefAliasMemberAddress`.
- **Integration fix `364a26373`, `677b939ef`.** The first landing gate on
  `c4f0c4720` failed one test,
  `access_path_positions::an_identity_cast_of_a_returned_load_certifies`:
  FQ-11 (on main) pinned the `__builtin_expect`-guarded `rd_list_elem` returns
  Unknown, naming K5-BUILTIN-EXPECT-ROOT-CLOSURE as the reason, and FQ-24
  discharges it. Both guarded spellings are now Safe, exactly as their
  unguarded and `!!(...)` controls, under rule 5b's literal-hint reading
  (`a_literal_wrapper_reads_as_its_operand`). The suite first moved to a
  verdict lock at main's behaviour (52 cases), then the two rows `#07`/`#08`
  were re-synced Unknown → Safe; the other 50 are unchanged. FQ-24's report
  records the move.
- **Lean count.** 668 → 673; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `677b939ef`:

- Rust: 782 units, 11,300 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 673 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
