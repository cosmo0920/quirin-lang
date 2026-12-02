# K2-BUILTIN-BIT-COUNTS remainder: constant edges, xor after inequality, continue/break exits

Card of round 53, base `e1b96cd04` (r106; no card merged in). Follow-up
`K2-BUILTIN-BIT-COUNTS`, what
[K2-CALLER-NONZERO-PRECONDITION](../k2-caller-nonzero-precondition/README.md)
left. Gateway rule [94](../../agents/rules/94.md), amended in place (no new
id; 127 unused); Lean `QCore.BitCountBuiltins` amended, `QCore.BitCountPaths`
new.

**Staleness check.** The follow-up text is current: at base no provider,
rule or code reads a constant edge, an xor pair or a `continue`/`break` exit
for rule 94 (`always_returns` read `return` only), and the three rows it
names had their recorded base leaves.

## 1. Probe (commit `3e5142100`)

[probes/probe1.txt](probes/probe1.txt), one unit per line (entry `w`),
through the scratch harness [zz_probe.rs.txt](probes/zz_probe.rs.txt)
([build.sh](probes/build.sh), [probe.sh](probes/probe.sh)); the base binary
was built from a `git archive` of the base with the harness appended.
[probe1.base.out](probes/probe1.base.out): every unit's `w` is `Unknown` at
base, with ``call to uncontracted function `__builtin_c…` ``, the return
position's text or the unmet-premise text (only the premised callees `f` of
the earlier card, and the helpers `le`/`ld`, are `Safe`).
[probe1.tip.out](probes/probe1.tip.out): §4.

Production rows at base (opt-in current,
[artifacts/current-rows.json](artifacts/current-rows.json)):
`LZ4_NbCommonBytes` (`lz4.c`) `Unknown`, return leaves 451/453/457/459;
its callers `LZ4_count` (`lz4.c`; leaves 472, 477 ``call to uncontracted
function `LZ4_NbCommonBytes` `` among ten) and `LZ4HC_countPattern`
(`lz4hc.c`, which includes `lz4.c`; leaf 635 likewise) `Unknown`;
`find_match_length` (`snappy.c`) `Unknown` with leaf 20021 (the unmet
premise of `find_lsb_set_non_zero64`); `find_lsb_set_non_zero{,64}` `Safe`
conditioned on their premises; `log2_floor` `Safe`.

## 2. The readings (rule 94 amended)

`crates/qcore-c-gateway/src/bit_count_paths.rs` (new), read by rule 94's
guard reader in `bit_count_builtins.rs`, for a function's own sites and for
the actual at a premised formal alike.

1. **Constant edges.** A controlling expression that is an integer constant
   expression of the forms read (integer literals, `sizeof` of a standard
   integer type other than `_Bool` or of an object pointer, integer
   conversions, `!`, unary `-`, `+ - *`, the comparisons, `&&`, `||`) is
   evaluated exactly in `i128`, every intermediate value required to be
   representable in the type Clang gave its node, at the widths Clang's
   predefined macros state for the frontend flags the unit's AST is read with
   (`c_numeric::TargetIntegerModel::query`, cached by command). Under LP64
   `sizeof(long) == 8` is true, under LLP64 false (unit vectors with both
   models); a target Clang cannot state decides nothing. `Cond::Const(b)`
   enters the abstract condition; `refutes(cond, edge)` says an edge is
   never taken (a constant's other edge, `0`'s true edge, through `!`, `&&`,
   `||`). `decide` admits a site reached only by a refuted edge before any
   other test (statement guards on structured flow only: a label could
   enter a dead branch): it is unreachable, so it carries no obligation,
   whatever its operand. That is what admits lz4's `(U32)val` arms.
   Refused: a non-constant guard, an object read (a `const` object is no ICE
   in C), a call, a record/array/`_Bool` size, a value needing a wrap or an
   implementation-defined conversion (`-1 < sizeof(int)` decides nothing,
   although C makes it false).
2. **Xor after inequality.** `xor_pair`: the operand object `x` is a stable
   local whose only declarator is initialized with `A ^ B` (through parens
   and widening conversions), `A`, `B` of one unsigned type with no
   conversion, each a stable named integer object or a load `*p` / `p[i]`
   through a stable pointer that is not itself volatile (stable index) of a
   non-volatile, non-atomic pointee. A comparison of the same two operands
   (either order) reads as `Cond::Unequal` (`!=`) or `!Unequal` (`==`),
   whose value is that of `x ≠ 0`. A load pair counts only on a statement
   guard whose condition can store nothing (no call, assignment, increment,
   decrement) and whose edge runs `x`'s declaration first. snappy's
   operands are calls (`get_unaligned64`) and stay refused.
3. **Early exits by `continue` / `break`.** `always_exits` replaces
   `always_returns`: `return`, `continue`, `break`, or a block whose last
   statement is one; a jump nested in a loop or `switch` of `S` is not
   descended.

**Kept refused:** everything the earlier cards refused, plus the near misses
above; premise forwarding through another formal, literal nonzero actuals,
`x == K` guards, written objects and per-site reading of mixed bodies stay
out (none fell out of this work soundly without a new obligation).

## 3. Lean

`proof/QCore/BitCountBuiltins.lean` (amended): `Cond.const`, `Cond.unequal`,
`refutes` with `refutes_sound` (a refuted edge is never taken, at any value),
`Guard.refutes`, `decide`'s unreachable clause, `a_refuted_guard_never_held`,
`an_unreachable_site_is_admitted`, `admitted_exactly_when` with the
unreachable disjunct, `an_admitted_site_has_a_nonzero_operand` still
unconditional (a refuted guard makes `Reached` vacuous), and the stability
and narrowing refusals now on a live path. `refuteVectors`, six new proof
vectors and six new decision vectors. `QCore.BitCountEntryPremise`: one
proof step adjusted. `proof/QCore/BitCountPaths.lean` (new, audit
`AuditBitCountPaths.lean`, 11 theorems): `Ice`/`eval` model the evaluator,
`cEval` C's value (unsigned wrap, signed out-of-range has none), and
`the_reader_computes_c_s_value` proves the reader's value is C's wherever it
gives one; `ice_vectors_hold` (LP64 and LLP64); `xor_eq_zero_iff`,
`unequal_is_the_xor_test`; a statement skeleton with C's completions
(`Runs`), `an_exit_never_completes`, `an_exit_skips_the_rest`,
`exit_vectors_hold`. `ICE_VECTORS`, `EXIT_VECTORS`, `REFUTE_VECTORS`,
`PROOF_VECTORS` and `DECISION_VECTORS` are compared line for line with Lean
by the unit tests (`tests/unit/bit_count_paths.rs`, `bit_count_builtins.rs`);
the ICE and exit vectors are also evaluated over real Clang ASTs. Axioms
`propext`, `Classical.choice`, `Quot.sound` at most; no `sorry`, no project
axiom (556 audits pass).

## 4. Fixtures

`crates/qcore-c-gateway/tests/k2_no_typed_access.rs` section (5), seven
tests matching [probe1.tip.out](probes/probe1.tip.out): the
`LZ4_NbCommonBytes` shape (callee and caller `Safe` under
`bit-count-entry-nonzero:f:0`), a dead then-branch, a dead `?:` arm, a dead
tail after a constant-true early exit; snappy's shape over stable formals,
the builtin's own site after `a == b` / under `a != b`, loads with no store
between; `LZ4_count`'s `continue` arm and the builtin after `continue` /
`break`. Near misses keep their base leaves: a live narrowed arm, a
non-constant guard, a record size, a `const` object, `-1 < sizeof`, a label
into the dead branch, a written operand, another pair, a narrowed or signed
xor, a store or call between the loads' test and the xor, loads through a
call, volatile loads, a `continue` in an inner loop, a label, a case label.
`(sizeof(v) == 4 && …) + …` keeps the return position's refusal (that route
does not read the expression). Section (4) is amended where this card
changes its answer: the snappy shape, the `continue` arm and lz4's narrowed
body moved to section (5), replaced by a nested-loop `continue` and a live
narrowed arm that stay refused. Integer types are `unsigned` and
`unsigned long long` only; the LLP64 fixture scan counts 0 (exit 0).

## 5. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route over
`private/fb-046accf6`, base `e1b96cd04` against tip `77afbc712` (the
semantic commit), each from its own `git archive` tree and release binary
([artifacts/binaries.sha256](artifacts/binaries.sha256)), scripts in
[scripts/](scripts/) ([run.sh](scripts/run.sh) runs every build and route in
a gate slot); raw reports in `private/k2r/m/{run,sys}-{base,tip}/`, digests
in [artifacts/raw-sha256.txt](artifacts/raw-sha256.txt). Pinned routes
(`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs); nothing is recorded for them.

| Route | Safe | Pending | Unknown | Unsafe |
|---|---:|---:|---:|---:|
| opt-in current, base | 1,217 | 2 | 3,578 | 7 |
| opt-in current, tip | **1,218** | 2 | **3,577** | 7 |
| system, base and tip | 120 | 0 | 324 | 4 |

**Every moved and changed row**
([artifacts/current-moved.jsonl](artifacts/current-moved.jsonl),
[artifacts/current-changed.txt](artifacts/current-changed.txt)):

* **`LZ4_NbCommonBytes`** (`lz4.c`) **Unknown → Safe, conditioned on
  `bit-count-entry-nonzero:LZ4_NbCommonBytes:0`** (listed in its
  `rule_obligations`). Justification: its four sites are
  `__builtin_ctzll((U64)val)` / `__builtin_clzll((U64)val)` (lines 451, 457:
  `reg_t` is `U64`, a no-op widening of the unwritten, never address-taken
  formal; no guard, `assert` is `((void)0)`; the function is `static` and
  its name occurs only in direct calls, so they are premised on the formal)
  and `__builtin_c{t,l}z((U32)val)` (453, 459) in the `else` of
  `if (sizeof(val) == 8)`, which Clang's target (x86_64 Linux, LP64:
  `__SIZEOF_LONG_LONG__` 8) evaluates to 1, so those arms never execute.
  The function has no label or `goto`. Every call of it in the analysed
  units discharges the premise (below). Not an unconditional `Safe`.
* `LZ4_count` (`lz4.c`) Unknown → Unknown: leaves 472 and 477 (``call to
  uncontracted function `LZ4_NbCommonBytes` ``) go: 472 is in the `else` of
  `if (!diff)`, 477 follows `if (!diff) { …; continue; }`, `diff` a
  never-written `const` local. Line 477 gains ``resource call with a formal
  embedded in an unmodeled expression`` (`pIn += LZ4_NbCommonBytes(diff)`:
  the formal `pIn` is updated by the call's result, which the route does
  not read); the row lists the premise.
* `LZ4HC_countPattern` (`lz4hc.c`) Unknown → Unknown: the same `continue`
  shape; leaf 635 traded the same way (not in the prediction, which missed
  that `lz4hc.c` includes `lz4.c`; a leaf change, not a move).
* Unchanged: `find_match_length` (leaf 20021 kept: its operands are calls),
  `find_lsb_set_non_zero{,64}`, `log2_floor`, `compress_fragment`.

System: no moved or changed row ([artifacts/system-moved.jsonl](artifacts/system-moved.jsonl), [artifacts/system-changed.txt](artifacts/system-changed.txt) empty), as predicted: its eight files spell no bit count. All four runs exit 0.

Prediction against measured: the one predicted move, the predicted
`LZ4_count` leaf removals; unpredicted: the two traded leaves at 477/635
(a different refusal at the same call). No Safe → Unknown, no Unsafe change.

## 6. Tests and gate

Scoped card gate on the semantic commit `77afbc712` (`sh
private/toolchain/env.sh python3 scripts/gate_scope.py --base e1b96cd04
--out private/gate`), exit 0, 8 steps passed: submodules 0; fmt 0; Clippy 0;
Rust suite 0 (731 units, 10,614 passed, 0 failed, 24 ignored); both
reevaluation probes 0; Lean audits 0 (556 audits); Python suite 0 (834
tests). No base failure was seen. Raw `private/gate/gate.json` (SHA-256
`32fbeb76…14eb2c`), summary [integration/gate.json](integration/gate.json);
[Clang](integration/clang-version.txt) `Ubuntu clang version 21.1.8`. The
provider gate was not selected (no `providers/` change). LLP64 fixture scan:
0 counted, exit 0.

## 7. Shared-file hook points

| File | Hook |
|---|---|
| `crates/qcore-c-gateway/src/typed_access_path.rs` | `with_analysed_unit`, between `// K2-BUILTIN-BIT-COUNTS remainder hook (rule 94): begin` / `end` (before `with_indirect_call_unit`) |
| `crates/qcore-c-gateway/src/lib.rs` | `mod bit_count_paths;` and its unit-test module, after `bit_count_builtins_tests` |
| `crates/qcore-c-gateway/src/bit_count_builtins.rs` | rule 94's own module: `Cond` variants, `refutes`, `decide`'s first clause, `read_cond_with`, `guards` (pair reader, `always_exits`), `operand_facts`; six helpers made `pub(crate)` |
| `crates/qcore-c-gateway/tests/k2_no_typed_access.rs` | section (4) three cases amended, section (5) appended |
| `proof/QCore/BitCountBuiltins.lean`, `BitCountEntryPremise.lean` | amended in place |
| generated | `docs/agents/gateway.md`, `docs/agents/README.md` (rule 94), `proof/QCore.lean` |

## 8. Follow-ons

Amended in [integration-amendments.json](integration-amendments.json)
(`K2-BUILTIN-BIT-COUNTS`): `find_match_length` remains (its xor operands are
calls of `get_unaligned64`, a `memcpy` into a local: a pure-reader premise
for a callee, or reading the call as a load, would be needed; its guard is
also under `__builtin_expect`, which the guard reader does not strip), as do
premise forwarding, literal actuals, `x == K` guards, written objects and
per-site reading of mixed bodies. `LZ4_count` and `LZ4HC_countPattern` now
stop at `ptr += call(...)` on a formal (another route's refusal).

## Increment paragraph

**K2-BUILTIN-BIT-COUNTS remainder** (gateway rule 94 amended, Lean `QCore.BitCountBuiltins` amended and `QCore.BitCountPaths` new; [report](../../reports/k2-bit-count-remainder/README.md)). Three path readings feed rule 94's guards: an integer constant expression (literals, `sizeof` of a standard integer or object-pointer type at Clang's predefined target widths, integer conversions, `!`, unary `-`, `+ - *`, comparisons, `&&`, `||`; every value exact in its node's type) decides its edge, and a site reached only by the edge never taken is unreachable and admitted whatever its operand (statement forms on structured flow only); `x = A ^ B` is nonzero on an edge proving `A != B` for stable named objects, or for loads through stable pointers with no store between the test and the declaration; `continue` and `break` end an early exit as `return` does. Lean proves the evaluator's value is C's wherever it gives one, `a ^ b = 0` exactly when `a = b`, and that an exit skips the rest of its block. Measured base `e1b96cd04` against tip `77afbc712` over this host's 046accf6 preparation: opt-in current 1,217/2/3,578/7 → 1,218/2/3,577/7 (`LZ4_NbCommonBytes` Unknown → Safe conditioned on `bit-count-entry-nonzero:LZ4_NbCommonBytes:0`: its `(U32)val` arms are in the dead `else` of `sizeof(val) == 8`; `LZ4_count` and `LZ4HC_countPattern` discharge the premise through the `else` of `if (!diff)` and the `continue` exit and stay Unknown); system 120/0/324/4 unchanged.
