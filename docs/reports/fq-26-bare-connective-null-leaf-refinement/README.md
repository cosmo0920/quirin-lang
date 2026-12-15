# FQ-26: BARE-CONNECTIVE-NULL-LEAF-REFINEMENT

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-26, follow-up `BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`
(effort M, area gateway, triaged by FT-4). Base `7990ad584`, semantic
commit `7fbbf765e`. Fluent Bit 046accf6 (prepared tree
`private/fb-046accf6`, read only).

**Increment.** A call-free `if` connective with a null leaf now refines
that leaf's pointer on the edges rule 5h's desugaring gives it. At the base
the whole-condition route admitted `!p && n` as a custody-neutral operand
and kept both edges unrefined. So `if (!p && n) return; if (!p) return;
k_free(p);` over a nullable owned `p` accused a leak no path has, while the
same test under `unlikely()` was decided Safe. The new hook
(`legacy_bare_connective_null_leaf.rs`, `if` position only) hands such a
condition to rule 5h's existing desugaring unchanged.
(`legacy_condition_desugar.rs` is a pinned reading-site artifact and is
byte-identical to the base.) The hook keeps the plan only when every node is
a `BranchOnNull` or a `NoOp` and at least one is a `BranchOnNull`; otherwise
the neutral reading stands. The `return C ? p : 0;` half of the follow-up
was already decided at the base by rule 114 (R134-2, landed after the
follow-up was registered). Rule 5h is amended. The new
`QCore.BareConnectiveNullLeaf` (17 audited theorems) proves the plan
decides exactly the leaves C evaluates, with their values. It proves every
edge fact holds, so a null edge's refinement is true of the concrete
pointer and drops no execution. A new locked suite (13 cases) and a
wrapped/bare transparency test pin it. Measured on opt-in `current`: §5.

## 1. Check before building

- `git log --oneline 7990ad584 --grep BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`:
  only `1db8e7da1`, the registering card's records commit.
- The matrix entry is open and says what the triage row says.
- A probe at the base (a scratch suite, deleted) over the follow-up's three
  shapes and their variants:

| shape | base |
| --- | --- |
| `if (!p && n) { return; } if (!p) return; k_free(p);` | Unsafe, leak |
| `if (n && !p) return; if (!p) return; k_free(p);` | Unsafe, leak |
| `if (n ? !p : !p) return; k_free(p);` | Unsafe, leak |
| `if (p \|\| n) return;` (a real leak) | Unsafe, two leaks (exit and return) |
| `return (p != 0) ? p : 0;` | Safe (rule 114) |
| `return p ? p : 0;` | Safe (rule 114) |

So the `?:` return half was already discharged by rule 114
(`legacy_return_ternary.rs`, `58c606ead`, 2026-12-09), which carries the
condition's null refinement into each arm. The `if` connective half was
open.

## 2. What changed

- `crates/qcore-c-gateway/src/legacy_bare_connective_null_leaf.rs` (new):
  `Parser::bare_connective_null_plan`. It is asked from one thin hook in
  `legacy_c.rs`'s `if` arm, after the cell-guard step, and only where no
  older route produced a plan and no cell guard step exists. It checks the
  first three premises (supported, no whole test, lexically pure and
  call-free). Then it builds the plan with the existing
  `condition_plan(condition, Position::Branch)`, classifies the plan's
  nodes, and keeps the plan only if `admit` holds. Otherwise it restores the
  full probe state (rule 15x), so a declined condition keeps its site
  numbering and certificate identity.
- `crates/qcore-c-gateway/src/bare_connective_null_leaf.rs` (new): `admit`
  (the five-premise conjunction) and the lexical `pure` check: no brace,
  comma, `;`, `++`, `--`, or `=` other than in `==`, `!=`, `<=` and `>=`
  (`<<=`/`>>=` refuse). Unit tests bind `admit` to the Lean `vectors` (32
  rows) and pin `pure` on admitted and refused spellings.
- `crates/qcore-c-gateway/src/legacy_c.rs`: the module declaration and the
  hook (11 lines). `lib.rs`: the module declaration.
- `crates/qcore-c-gateway/tests/bare_connective_null_leaf.rs` (new) and its
  lock `tests/locks/bare_connective_null_leaf.verdicts.lock` (13 cases,
  synced with `--rule 5h`):
  - refined, Safe: `!p && n`, `n && !p`, `p == 0 && n`,
    `n ? !p : p == 0`, `!(p != 0 || n)`, and `!p && p != q` (a pointer
    comparison the may-alias rule does not relate, neutral in the plan);
  - controls: `p || n` and `!p && n` followed by a bare `return` keep their
    real leak (one leak now for `p || n`, at its `return`: the false exit of
    `p || n` has `p` null). `n > 1 && n < 9` (admitted as neutral with no
    null leaf) is declined and keeps its leak. `!p && (n = 1)` and
    `!p && n++` never reach the route (the whole-condition route refuses
    them) and keep their base decision (Safe, by the older routes).
    `!p && opaque()` keeps its uncontracted-call refusal. A single `!p`
    keeps its own route;
  - `the_bare_connective_decides_as_the_wrapped_one`: three wrapped/bare
    pairs (`unlikely(!p) && n`, `n && unlikely(p == 0)`,
    `unlikely(p != 0) || n`) give the same status and the same diagnostics
    on the same lines.
- `crates/qcore-c-gateway/tests/builtin_expect_null_test.rs`: one comment
  updated (the bare forms are now decided); no assertion changed.
- `proof/QCore/BareConnectiveNullLeaf.lean`,
  `proof/AuditBareConnectiveNullLeaf.lean` (new); `proof/QCore.lean`
  regenerated.
- `docs/agents/rules/5h.md`: amendment; `docs/agents/gateway.md`
  regenerated.

No change under `compiler/src`. The changes under `crates/*/src` are the
two new files and the two module/hook insertions above. They are a semantic
change: a precision fix, gated as below.

## 3. Lean

`QCore.BareConnectiveNullLeaf` (imports `QCore.ConditionCallDesugar`;
audited by `AuditBareConnectiveNullLeaf.lean`; axioms at most `propext`,
`Quot.sound`; no `sorry`, no project axiom):

- `vectors_match`: `admit` over all 32 inputs equals `vectors`, the list
  the Rust unit test reads;
- `the_admitted_vector`: `admit true false true true true`;
- `an_unsupported_expression_refuses`, `a_whole_test_keeps_its_route`,
  `an_impure_expression_refuses`, `another_node_refuses`,
  `no_null_leaf_refuses`: each premise false refuses, whatever the others;
- `facts_calls`, `facts_assemble`: helpers (calls record no fact; the
  assembled structure records C's evaluated leaves, then its continuation's);
- `the_plan_decides_exactly_the_leaves_c_evaluates`: the facts a path
  through `desugar c` records (each decision node's leaf and the edge
  taken) are exactly C's short-circuit evaluation's leaves, in order, each
  with its value;
- `the_plan_exit_is_c_value`: the plan leaves by C's exit;
- `facts_hold`, `every_edge_fact_holds`: every recorded edge is the leaf's
  value on the execution;
- `a_null_edge_refinement_is_true`: for a null leaf `null p t` and any
  concrete state, the edge taken refines `p` to null exactly when it is
  null. The refinement drops no execution; it drops only the infeasible
  pairing of a null edge with a live pointer, which is what removes the
  false leak;
- `a_neutral_edge_refines_only_itself`: a neutral leaf's edge records only
  its own value;
- `the_true_exit_of_not_p_and_n_has_p_null`: the follow-up's witness. On
  the true exit of `!p && n`, `p` is null;
- `the_witness_paths`: non-vacuity, both paths of the witness computed.

The C reader, the node classification and the Rust-to-Lean correspondence
remain review premises (constraint 28).

## 4. Soundness argument

The plan is rule 5h's, built by unchanged code, and its nodes are restricted
to the two instructions the whole-condition route and the single null test
already compile in an `if`. A `NoOp` node is the neutral reading of one
leaf. A `BranchOnNull` node is the single null test's own instruction,
applied on the edges C takes (`the_plan_decides_exactly_the_leaves_c_evaluates`).
The leaves are pure and call-free, so no leaf changes a pointer another leaf
tests. No `Unknown` becomes `Safe` without this proof: the only change is a
refinement of a pointer's nullness on an edge where C's evaluation gives it
that nullness (`a_null_edge_refinement_is_true`). Every declined case keeps
the neutral reading byte for byte (probe state restored). An unresolved
name the plan now null-tests can report `unknown_alias` where the neutral
reading did not, as rule 5h already states for its own desugaring. That is
a move towards Unknown, measured in §5.

## 5. Census and measurement

Scripts: [`scripts/measure.sh`](scripts/measure.sh) builds one release
`quirin-audit` per revision, each in its own `git archive` side tree, and
runs opt-in `current` over the pinned Fluent Bit 046accf6 checkout with
[`scripts/opt-in-current.sh`](scripts/opt-in-current.sh) (copied
unchanged from FQ-16). [`scripts/moved.py`](scripts/moved.py) (copied
unchanged) lists status moves. [`scripts/census.py`](scripts/census.py)
lists every call-free, pure `if` connective with a pointer-test-shaped leaf
in the analysed bodies, read from each unit's own preprocessed text
(BUILTIN-EXPECT-NULL-TEST's preprocessing, identity check and tokenizer,
imported unchanged), with each route report's status and diagnostics on its
line.

Both runs exit 0 (checkers exit 0; base 12:55-14:48Z, tip 12:55-14:48Z;
binaries `b609eef9…` base, `9776952b…` tip). Rows in
[`measurement.json`](measurement.json).

**Status: no move.** Safe / Pending / Unknown / Unsafe is 1,171 / 7 /
3,605 / 21 at base and at tip; `moved.py` lists no row. No Safe row is
added, so no per-function justification is owed.

**Diagnostics: 65 added, none removed**, in 40 functions, every one already
Unknown except `mk_vhost_read` (Unsafe at both, its leaves unchanged).
`unknown_alias` 9,485 to 9,559 (+74 with repeats; 64 distinct
function/line rows) and `unsupported` 24,177 to 24,178. The added
`unknown_alias` rows sit on census sites where a leaf now null-tests a name
with no resolved resource identity (`result`, `offsets`, `ep_file`, …), the
exchange rule 5h already states for its own desugaring. The one added
`unsupported` is `cmt_encode_opentelemetry.c:1875`
(`initialize_scope_metrics`, `!error_detection_flag && metadata != NULL`):
the null leaf is now a use of `metadata`, a pointer derived from
`scope_metrics_root`, and meets the existing interior-borrow-ended refusal,
as the single test `if (metadata != NULL)` would. Both kinds move towards
Unknown, inside rows already non-Safe. No leak, double release or summary
conflict changes (27 / 1 / 5): the follow-up's false-leak shape does not
occur on this route, so the card's precision gain is on the fixtures and on
any future code with that shape.

**Census** (current route, from each unit's own preprocessed text; all 180
configured units' identities equal the recorded digest, and one Monkey unit
has no compile task identity): 22,477 `if` conditions in analysed bodies.
18,763 are not connectives. 527 are call-bearing connectives (rule 5h's
territory, unchanged), 2 are impure connectives, 678 are call-free
connectives with no pointer-test-shaped leaf, and 2,507 sites in 104 units
are call-free, pure connectives with such a leaf. A lexical place leaf may
be an integer: the analyser decides which leaves are pointer null tests.
On 65 of the 2,507 sites the base-to-tip diagnostics on the site's line
differ; those are exactly the 65 added rows above, and the 40 changed
functions are exactly the census sites' functions. At base, 2,435 of the
2,507 sites are in Unknown functions, 69 in Safe ones and 3 in Unsafe ones.

**Not measured:** the pinned corpus route (its compile databases name
`/media/Data/GitHub/quirin-lang/build/cycle19/c-gateway-wave-pin`, absent
on this host), and the system and slice routes (the integrator's landing
measurement covers them).

## 6. What stays open

- `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS` (registered): `while`, `for`
  and `do`-`while` conditions are unchanged. A probe shows `while (p && n)
  { k_free(p); p = 0; } k_free(p);` reports a double release at base and
  tip. That is LOOP-NULL-STORE-AFTER-RELEASE's mechanism (the null store
  does not reach the back edge), which the single test `while (p != 0)`
  shares, so a loop-position lowering shows no benefit until that
  follow-up lands.

## 7. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (the `if` arm, after
`cell_test_step`; a module declaration before rule 63's),
`crates/qcore-c-gateway/src/lib.rs` (after `call_free_condition_reads`),
`docs/agents/rules/5h.md` (appended amendment), and the generated
`proof/QCore.lean`, `docs/agents/gateway.md` and `docs/reports/INDEX.md`.

## 8. Gate

Scoped gate (`gate_scope.py`, no `--full`/`--landing`; it chose full Rust
scope because the diff reaches `qcore-c-gateway`), run at `484d78fbb`:

| command | exit | counts | log |
| --- | ---: | --- | --- |
| `env.sh python3 scripts/gate_scope.py --base 7990ad584 --out private/gate` | 0 | 8 steps passed: submodules, fmt, clippy 0; Lean 661 audits 0; Python 933 tests 0; Rust suite 771 units, 11,183 passed, 0 failed, 25 ignored; both reevaluation probes 0 | `private/gate/gate.json` |
| `env.sh gate_slot.py lean -- gate_lean.py --module QCore.BareConnectiveNullLeaf --audit AuditBareConnectiveNullLeaf.lean` | 0 | 1 module, 17 theorems audited | scratch log |
| `cargo test -p qcore-c-gateway --lib bare_connective_null_leaf` | 0 | 2 passed | scratch log |
| `cargo test -p qcore-c-gateway --test builtin_expect_null_test --test cg06_value_connectives` | 0 | 5 passed (1 ignored), 3 passed | scratch log |
| `gateway_verdicts.py sync --suite bare_connective_null_leaf --rule 5h` | 0 | 13 cases, 3 tests passed | `private/gate-slot/` |
| `gateway_verdicts.py check --base 7990ad584` | 0 | 17 locks, 316 top-level gateway tests | console |
| `CARGO_TARGET_DIR=private/win-target cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | | `private/win-clippy.log` |
| LLP64 fixture scan over the card's tests | 0 | 0 counted | console |
| `apply_amendments.py … --check`, `check_report_hygiene.py` | 0, 0 | | console |
| `measure.sh 7990ad584 7fbbf765e` (two audit-slot runs) | 0, 0 | §5 | `private/m/` |
