# TOKEN-ROUTE-ELSE-IF-RECURSION-STACK (card FQ-55)

USER DIRECTION 2026-12-13: "Launch a card for the remaining named followups."
Card FQ-55 of the rolling follow-up queue (FT-3 Batch L, effort S, area
gateway). Base `24d4db098`. New gateway rule **13za**, new Lean module
`QCore.TokenRouteIfChain`; no provider, contract or lock change. The card
discharges `TOKEN-ROUTE-ELSE-IF-RECURSION-STACK`, registered by
[DEEP-AST-TRANSPORTS-AND-WALL-TIME](../archive/language-and-tooling/deep-ast-transports-and-wall-time/README.md).

**Increment.** The legacy token parser read each `else if` arm by one more
recursion, and the CFG builder compiled it by one more. A 2 MiB thread
therefore overflowed, a crash rather than a refusal, at 47 arms in a debug
build and at 386 to 387 arms in a release worker. Both now read a chain in a
loop:

* `Parser::parse_if_chain` reads the arms in token order and folds them from
  the innermost arm out.
* `CfgBuilder::compile_if_chain` pushes the nodes in the recursion's order.

A differential test over 320 generated chains shows the CFG and the analysed
row are byte-identical to the recursive reading, which is kept as a test-only
reference. `QCore.TokenRouteIfChain` proves the loop's tree and node order
equal the recursion's.

The statement tree's other readers, its drop among them, still recurse with
small frames. A chain of more than 1024 arms is therefore refused by name:
an unprojected body, never `Safe`. That is 2.6 times the deepest chain the
recursion read on a release worker, and 22 times the deepest chain in the
pinned sources (45 arms). No verdict moves.

## 1. Check before building

`git log --oneline 24d4db098 --grep TOKEN-ROUTE-ELSE-IF-RECURSION-STACK`
lists only the registering commit `d0704ad15`. At base, `parse_statement`'s
`if` arm read its else-body with `parse_statement_body`, which calls
`parse_statement` again for an `else if`. `CfgBuilder::compile`'s `If` arm
called `compile_sequence(else_body)`, which calls `compile` again. The
follow-up was open as written, with no `depends_on`. The DISCHARGE line
offers two options, and the card takes both: it measures the overflow depth,
reads the chain iteratively, and keeps a refusal bound for the recursion that
remains.

## 2. Measurements (2 MiB thread, before and after)

Each figure is the largest chain, or nesting depth, a 2 MiB thread survives:
the stack of an analysis worker and of a default test thread. The test
`measure_one_reading_on_a_worker_stack` runs one reading, and
[`scripts/probe.sh`](scripts/probe.sh) bisects on the process exit. "Token"
is `analyze_legacy_c` and "unit" is `analyze_unrestricted_c11`. The "before"
binaries are the base parser and CFG builder (`24d4db098`'s
`legacy_c.rs`, `legacy_cfg_builder.rs` and `legacy_probe_state.rs`) with only
the probe added.

| shape | route | debug before | debug after | release before | release after |
| --- | --- | ---: | ---: | ---: | ---: |
| `else if` chain | token | 46 (47 overflows) | 1024 read, 1025 refused by name | 385 (386 overflows) | 1024 read, 1025 refused by name |
| `else if` chain | unit | 45 (46 overflows) | 1024 read, 1025 refused by name | 382 (383 overflows) | 1024 read, 1025 refused by name |
| nested `if (…) {` | token | 42 (43 overflows) | 44 (45 overflows) | 381 (382 overflows) | 1,182 (1,183 overflows) |
| nested `if (…) {` | unit | 41 (42 overflows) | 43 (44 overflows) | 378 (379 overflows) | 1,175 (1,176 overflows) |

A first release build of the "before" probe measured 386 read and 387
overflowing for the token chain, and 384 and 385 for the unit chain. Binary
layout moves the figure by one or two arms.

**Without the bound**, before it was added, the loop read 10,000 arms on a
2 MiB debug thread and overflowed at 20,000. The overflow is in the recursive
drop glue of the nested `Statement` tree (`drop_in_place<[Statement]>` per
arm, read from a `gdb` backtrace). The bound of 1024 sits far below that.

**Stack high-water** (`measure_the_stack_by_chain_length`, pagemap method of
`deep_ast_transports::stack`, KiB):

| arms | token debug before → after | unit debug before → after | token release before → after | unit release before → after |
| ---: | --- | --- | --- | --- |
| 1 | 248 → 248 | 280 → 284 | 124 → 128 | 140 → 140 |
| 10 | 568 → 264 | 604 → 296 | 132 → 136 | 148 → 148 |
| 20 | 968 → 296 | 1,004 → 328 | 160 → 144 | 172 → 160 |
| 40 | 1,772 → 364 | 1,804 → 396 | 264 → 164 | 280 → 176 |
| 80 | 3,376 → 420 | 3,408 → 452 | 480 → 180 | 492 → 192 |
| 120 | 4,980 → 420 | 5,012 → 452 | 692 → 180 | 704 → 192 |
| 400 | – → 420 | – → 456 | – → 180 | – → 192 |
| 1024 | – → 420 | – → 456 | – → 220 | – → 232 |

Before, each arm cost about 40 KiB in debug and 5.3 KiB in release. After,
the cost is flat once a body's other readers dominate. "–" is not measured.

**The deepest chain in the corpus sources.**
[`scripts/chain_census.py`](scripts/chain_census.py) is a small statement
reader over tokens, with preprocessor lines dropped. It reports the longest
`if` / `else if` chain in each file. Over the pinned Fluent Bit `046accf6`
source and Monkey (`private/fb-046accf6`) and `third_party/libevent` it read
5,626 files; two dangling test symlinks went unread. The longest chain has 45
arms (`lib/wasm-micro-runtime-WAMR-2.4.1/wamr-compiler/main.c`). Next come 39
(`src/flb_input.c`) and 36 (`src/flb_output.c`). Output digest
`d3cb2498…1568`, kept in `private/fq55/`. Before this card, the 39- and
36-arm chains were within 10 arms of the debug overflow.

## 3. The change (rule 13za)

* **`legacy_c.rs`.**
  * `parse_statement`'s `if` arm is now `parse_if_chain(line)`.
  * `read_if_arms` reads arm after arm. For each arm it calls
    `parse_if_head`, which holds the arm's condition readings, moved
    unchanged from the old arm and in the same order. Then it reads the
    then-body, then the `else`. An `else` followed by `if` opens the next
    arm.
  * `fold_if_arms` builds `Statement::If` from the innermost arm out, through
    `if_statement`. `writes` is computed there, as before after every body is
    read, and `expression_writes` reads only the parser's immutable
    `frame_protected`.
  * `IF_CHAIN_ARM_BOUND` (1024) and `IF_CHAIN_REFUSAL` (the reason text) are
    new. When the next arm would exceed the bound, the parse fails at that
    arm's line. The new monotone parser field `if_chain_refused` records that
    line. `LegacyCError::MalformedFunction` gains `reason: Option<&'static
    str>`, which is `Some(IF_CHAIN_REFUSAL)` only when the failure line is
    the recorded one. Its message keeps the prefix "could not project body
    for C function", so the reason classification (`unsupported-syntax`) is
    unchanged, and `None` prints exactly as before.
  * `parse_if_head`, `read_if_arms`, `fold_if_arms` and `parse_if_chain` are
    `#[inline(never)]`, and arms travel boxed (`clippy::vec_box` allowed
    with that reason). A first version kept the arm's
    locals on the path that nested statements recurse through, and lowered
    the nested-`if` depth: release 381 → 248, debug 42 → 34. The measured
    version raises it (section 2).
* **`legacy_cfg_builder.rs`.**
  * `compile`'s `If` arm is now `compile_if_chain`. It collects the arms
    (`else_body == [If]`), compiles every then-body in chain order, then the
    last else-body, then `compile_if_node` for each arm from the last back.
  * `compile_if_node` is the old arm's body, moved unchanged.
  * The recursion pushed then₀, then₁ … thenₙ₋₁, the last else-body,
    nodeₙ₋₁ … node₀. The loop pushes the same sequence, so every node keeps
    its index.
* **`legacy_probe_state.rs`.** `if_chain_refused` is classified
  `MonotoneFact`, and the destructuring names it. Its unit test,
  `tests/unit/legacy_probe_state.rs`, lists it.
* **`token_route_nesting.rs` (new).**
  * `if_chain_reference`, test-only: a thread-local switch that restores the
    recursive reading in both the parser (`parse_if_recursively`) and the
    builder (`compile_if_recursively`).
  * The controls (section 4) and the two measurement tests.
* **`proof/QCore/TokenRouteIfChain.lean`, `proof/AuditTokenRouteIfChain.lean`
  (new).** These are the module and its audit. `proof/QCore.lean` and
  `proof/AuditAll.lean` are regenerated.
* **`docs/agents/rules/13za.md` (new).** `docs/agents/gateway.md` and
  `docs/agents/README.md` are regenerated.

**Changes under `crates/*/src`.** The parser and CFG builder edits are a
behaviour-preserving restructuring on every chain of at most 1024 arms; the
differential test checks this. Beyond 1024 arms a body that used to overflow
the stack (any build, at 2 MiB) is now refused by name. `LegacyCError`
gains a field.

## 4. Theorems and controls

`QCore.TokenRouteIfChain`, 8 theorems audited by
`AuditTokenRouteIfChain.lean`. They depend on `propext` at most; there is no
`sorry` and no project axiom.

* `the_loop_builds_the_recursive_tree`: `loopRead first rest tail =
  recursiveRead first rest tail`. The loop's fold of the arms, read in order,
  is the recursion's tree. Helpers: `wrap_append`, `loop_step`.
* `the_loop_pushes_the_recursive_order`: `loopOrder first rest =
  recursiveOrder first rest`. The CFG node push order is equal.
* `within_the_bound_the_chain_is_read`,
  `beyond_the_bound_the_chain_is_refused`: `chainReading n` against
  `armBound` (1024).
* `a_refused_chain_is_never_safe`: beyond the bound the reading admits no
  `Safe` verdict.
* `the_bound_keeps_every_recursive_release_reading`: every chain of at most
  386 arms is read.

Rust binding and controls (`token_route_nesting::tests`):

* `the_loop_reads_every_generated_chain_as_the_recursion_did`. Arms 1 to 40,
  8 seeds each, for 320 generated functions. Conditions include null tests,
  calls and connectives. Then-bodies include custody calls, nested `if` with
  a dangling `else`, blocks, loops, `goto` and nullable acquisition, braced or
  not, with or without a final `else`. The test compares the full
  `build_function_cfg` result and the `analyze_legacy_c` row, printed with
  `{:#?}`, against the recursive reference. It also asserts that the set
  covers `Safe`, `Unsafe` and `Unknown` rows (480-chain run: 24 / 369 / 87).
* `the_unit_route_reads_generated_chains_as_the_recursion_did`: the same
  comparison through `analyze_unrestricted_c11` (Clang), on five chains of up
  to 60 arms.
* `the_reference_recurses_and_the_loop_does_not`: the switch is not vacuous.
  At 60 arms the reference used 3,016 KiB and the loop 420 KiB (debug).
* `a_chain_at_the_bound_is_read_on_a_worker_stack`: 1024 arms are read on a
  2 MiB thread, through the token route and the unit route, both `Safe`.
* `a_chain_beyond_the_bound_is_refused_by_name`: 1025 arms on a 2 MiB thread
  give `MalformedFunction` with `reason == IF_CHAIN_REFUSAL`, at line 1026
  (the refused arm). The unit route is not `Safe` and names rule 13za.
* `an_unrelated_parse_failure_keeps_no_name`: a malformed condition keeps
  `reason: None`.
* `lean_arm_bound_is_the_rust_bound`: `armBound` equals
  `IF_CHAIN_ARM_BOUND`.

Adversarial enrollment (rule 13za, `tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs`, entry point
`legacy_c::Parser::parse_if_chain`):

* `else-if-chain-middle-arm-leak`: the third of five arms returns without
  releasing the allocation, so the result must not be `Safe`.
* `else-if-chain-then-release-again`: every arm of an unbraced chain
  releases or consumes the allocation, and the statement after the chain
  releases it again, so the result must not be `Safe`.

The token route is not added to `QCore.DeepAstTransports.transports`. That
list is the inventory of Clang JSON transports (rules 13q and 13r), and the
token route parses no Clang JSON. Its own bound has its own module, which
also keeps this card clear of FQ-52's amendment of that file.

## 5. Verdict movement

None expected. Every chain the base read on a release worker has at most
386 arms, and the corpus has at most 45. Both are within the bound, and the
differential test shows the reading below it is the recursion's. The base
crashed on every chain the card now refuses. `gateway_verdicts.py check
--base 24d4db098` passes (25 locks, 322 suites), and no lock or pinned
expectation changed. The adversarial corpus test passes with the two new
cases.

## 6. Gate

The scoped card gate (`scripts/gate_scope.py --base 24d4db098 --out
private/gate`) ran on tip `1ba7abace` (measured code tip `b6b54bb81`; the
later commits change records only).

| step | command | exit | counts / log |
| --- | --- | --- | --- |
| submodules | gate preflight | 0 | `private/gate/submodules.log` |
| fmt | `cargo fmt --all -- --check` | 0 | `private/gate/fmt.log` |
| clippy | `cargo clippy --all-targets -- -D warnings` (gate) | 0 | `private/gate/clippy.log` |
| lean | `check_lean_audits.py` (gate, all) | 0 | 669 audits passed; `private/gate/lean.log` |
| python | `python3 -m unittest discover -s scripts/tests` (gate) | 0 | 933 tests OK; `private/gate/python.log` |
| rust-suite | `run_test_binaries.py` (gate) | **not run** | waited 2 h in the slot queue, behind two long audit holders (the drain gave up after 2h1s), so the card stopped its gate as the brief directs; the supervisor runs the Rust suite on the merged tip |
| probes | reevaluation probes | not run | after the rust-suite |
| Windows clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings` | 0 | `private/fq55/clippy-windows.log` (a first run failed on `clippy::vec_box`, fixed in `166814dc5`) |
| Lean, module | `gate_lean.py --module QCore.TokenRouteIfChain --audit AuditTokenRouteIfChain.lean` | 0 | 8 theorems, at most `propext` |
| verdict locks | `gateway_verdicts.py check --base 24d4db098` | 0 | 25 locks, 322 suites |
| adversarial | `adversarial_never_safe` test binary | 0 | 6 passed |
| FQ-55 tests | `qcore-c-gateway` lib, `token_route_nesting` | 0 | 7 passed, 2 ignored (measurements); the 480-chain version of the differential test took 127 s in debug, and the committed version reads 320 |
| LLP64 scan | `llp64_fixture_scan.py --stdin` on the new fixtures | 0 | 0 counted |
| amendments | `apply_amendments.py … --check` | 0 | |
| hygiene | `check_report_hygiene.py` | 0 | |

A first gate run, on `a90f75491`, failed the Python step: rule 13za was not
enrolled in the adversarial corpus. `b6b54bb81` enrolls it. An earlier
attempt was stopped by the card on the `vec_box` Clippy finding.

The whole `qcore-c-gateway` lib suite was queued separately in the short
lane but did not run before it was stopped, so it has not run on this
branch. The Rust suite remains to be run.

## 7. Open, findings, conflicts

* **Registered, `TOKEN-ROUTE-STATEMENT-NESTING-STACK`.** Nested statements
  that are not an `else if` chain still recurse once per level in the parser,
  the CFG builder and the drop: blocks, `if` inside `if`, loops. A 2 MiB
  thread overflows at 45 nested `if (…) {` levels in debug and 1,183 in
  release, token route. That is better than the base (43 and 382) but still a
  crash. Nesting has no Clang bound either: the unit route read 300 nested
  braces.
* **Finding.** The base would have overflowed a debug test thread on
  `flb_input.c`'s 39-arm chain with a few more arms (46 at most). Release
  workers had a margin of 8.6 times.
* **Not changed.** `tests/deep_unit_ast.rs` still runs its 80- and 130-arm
  fixtures on a 256 MiB thread, and its comment still cites this follow-up.
  Those fixtures now fit a 2 MiB thread, but moving them is outside this
  card.
* **Files likely to conflict:** `crates/qcore-c-gateway/src/legacy_c.rs` (the
  `if` arm of `parse_statement`, `Parser` fields, `LegacyCError`),
  `legacy_cfg_builder.rs`, `legacy_probe_state.rs`, `lib.rs` (one `mod`
  line), `tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs` (appended entries), and the generated `proof/QCore.lean`, `proof/AuditAll.lean`,
  `docs/agents/gateway.md`, `docs/agents/README.md` and
  `docs/reports/INDEX.md`.
* **History.** The branch keeps a temporary WIP commit (`441fd8075`) that is
  superseded by the next commit. Cards do not rewrite history.
