# K2-CALLER-NONZERO-PRECONDITION: a bit-count operand's nonzero premise carried to callers

Card of round 43, base `431700364` (r90). Follow-up `K2-BUILTIN-BIT-COUNTS`
(what [K2-BUILTIN-BIT-COUNTS](../k2-builtin-bit-counts/README.md) left).
Gateway rule [94](../../agents/rules/94.md), amended in place; Lean
`QCore.BitCountEntryPremise` (new, beside `QCore.BitCountBuiltins`).

**Decision (verbatim from the brief).** "USER DECISION 2026-11-28: \"Carry
it to callers\". A nonzero-argument precondition goes to callers, which must
discharge it, with Lean parity. A caller that cannot prove it stays Unknown."

## 1. Probe (commit `04cd5eeab`)

[probes/probe1.txt](probes/probe1.txt): one unit per line, entry `w`, every
analysed row printed with its status, keys and carried rule premises, through
the scratch harness [zz_probe.rs.txt](probes/zz_probe.rs.txt)
([build.sh](probes/build.sh), [probe.sh](probes/probe.sh)) appended to
`k2_no_typed_access.rs`. Each callee shape is run with a caller that guards
the actual and one that does not.

* [probe1.base.out](probes/probe1.base.out) (base binary): every callee row
  `f` is `Unknown` (``call to uncontracted function `__builtin_ctz` `` or the
  return position's text), and every caller `w` is `Unknown` with ``call to
  uncontracted function `f` `` or the return position's text, guarded or not.
  The one `Safe` is `w` of a unit whose static callee is never called.
* [probe1.tip.out](probes/probe1.tip.out) (tip): §4.

Production rows at base (opt-in current, [artifacts/current-rows.json](artifacts/current-rows.json)):
`find_lsb_set_non_zero` (``19673: call to uncontracted function
`__builtin_ctz` ``), `find_lsb_set_non_zero64` (`` 19677: … `__builtin_ctzll` ``),
`LZ4_NbCommonBytes` (four return-position leaves at 451/453/457/459), all
`Unknown`. Their callers: `find_match_length` (`snappy.c`, the
`__LITTLE_ENDIAN__ && BITS_PER_LONG == 64` arm, calling
`find_lsb_set_non_zero64(x)` with `u64 x = LOAD64(s2) ^ LOAD64(s1 +
matched)` after a false `LOAD64(s2) == LOAD64(s1 + matched)`) and `LZ4_count`
(`lz4.c`, `else` of `if (!diff)`, and after `if (!diff) { …; continue; }`),
both `Unknown`. `find_lsb_set_non_zero`'s only call is in the 32-bit arm of
`find_match_length`, which the configuration leaves out. The brief's
"their in-unit callers test the value first" holds for `LZ4_count` only:
`find_match_length` tests the two loads, not `x`.

## 2. The rule (amendment of rule 94)

`crates/qcore-c-gateway/src/bit_count_builtins.rs`.

**Entry premise.** A site rule 94 refuses only for want of a guard
(`bit-count-operand-not-proved-nonzero`) whose object is the function's own
parameter at index `K`, stable as rule 94 already requires (never written,
never address-taken, read through widening conversions only), is admitted
under the premise `bit-count-entry-nonzero:F:K` (`decide_entry`) when every
invocation of `F` is a direct call of the unit (`closed`): `F` has internal
linkage, and every other occurrence of its name in the token stream is a
direct call (never after `.`, `->`, `&`) or a file-scope prototype. An
address taken, a parenthesised name or a block-scope declarator refuses, so
no indirect call can reach the body without the check. `F` is admitted when
every site is admitted or premised and the sites match, exactly as rule 94
admits a function.

**How the callee's row is reported.** Each premise is carried with
`arm_obligations::carry_declaration_premise` (as rule 90's
`static-call-sites-closed`) into every row whose derivation reaches `F`, its
own included: the row's `rule_obligations.premises` lists
`{rule: "94", name: "bit-count-entry-nonzero:F:K"}`, folded into its verdict
contract's assumptions. Such a row is `Safe` only conditioned on the premise,
never unconditionally. A caller whose calls discharge the premise lists it
too, since attribution is by declaration: an over-statement of the caller's
assumptions, never an omission.

**Discharge at every call.** Every CFG build (`caller_tokens`, through the
rule 94 hook) reads, for each name the body calls, the formals a premise
would name from that callee's AST alone (`premised_formals`): closure-blind
and blind to the callee's other sites, a superset of what is admitted, so a
premised contract is never applied without the check. For each such callee
with a contract in force, each call's actual at `K` discharges the premise
exactly when it is a site rule 94 admits (`discharges`: a stable named object
through widening conversions to the parameter's type, a guard on the call's
path proving it nonzero, the same forms). A call that does not, or a line
whose token and AST calls of the callee disagree in number, or every call
when the body's AST is not read, is refused: its callee spelling becomes
`qcore_premise_unmet__bit_count_nonzero_K__F` (the literal premises'
reserved prefix, read everywhere as an undeclared callee), and the refusal is
``call to `F` outside its entry premise `bit-count-entry-nonzero:F:K` (the
actual is not proved nonzero)``, or the position's own text where a route
words its refusals (a return expression). The parity stream records it as
position `bit-count-entry-premise`. The reading is per call: a guarded call
beside an unguarded one applies the summary at the first and refuses the
second.

**Kept refused** (rule 94's fail-closed rules stand): a local, a written or
narrowed formal, an external or address-taken function, a premise carried
through another formal (a callee passing its formal on unguarded is refused
at that call; it gets no premise of its own), `continue`/`break` as early
exits, and narrowing conversions. **Narrowing:** `LZ4_NbCommonBytes`'s
32-bit arms read `__builtin_c{t,l}z((U32)val)` with a 64-bit `val`; `(U32)`
keeps `val mod 2^32`, which is zero for a nonzero multiple of `2^32`, so
nothing proves the operand nonzero and those arms stay refused. Under
rule 94's per-function reading that keeps the whole body at base. The arms
sit in the `else` of `if (sizeof(val) == 8)`, dead under this LP64 target;
reading a constant-false edge as unreachable is a separate follow-up.

**Hooks** (§7): the existing rule 94 block in
`legacy_c::build_function_cfg_with` now takes a `Reading` (tokens and
environment) and shadows both; `literal_premise::unmet_callee` /
`unmet_description` each gain two lines that defer to the module for its
mark.

## 3. Lean

`proof/QCore/BitCountEntryPremise.lean`, audit
`proof/AuditBitCountEntryPremise.lean` (15 theorems; axioms `propext`,
`Classical.choice`, `Quot.sound` at most; no `sorry`, no project axiom).
`decideEntry` is the Rust `decide_entry`: it agrees with rule 94's `decide`
everywhere except an unguarded site (`entry_agrees_with_rule_94`) and takes a
premise only for a closed, stable, named formal
(`a_premise_needs_a_closed_stable_formal`, `an_open_function_takes_no_premise`,
`a_local_takes_no_premise`). `functionReading` refuses a function with any
refused site (`a_refused_site_refuses_the_function`) and a premised one's row
is `conditioned`, never `unconditional` (`a_premised_row_is_conditioned`).
`callReading` refuses the first undischarged premise by name
(`an_undischarged_call_is_refused_naming_the_premise`) and applies a call only
when every actual is a rule 94 site (`an_applied_call_discharges_every_premise`);
composition: with every invocation discharged, every actual is nonzero
(`every_invocation_meets_the_premise`), stays nonzero through the widening
into the formal (`the_formal_is_nonzero`), and the premised builtin is
defined at every invocation (`the_premised_builtin_is_defined`).
`entryVectors` and `callVectors` are compared line for line with
`ENTRY_VECTORS` / `CALL_VECTORS` by `tests/unit/bit_count_builtins.rs`.

## 4. Fixtures

`crates/qcore-c-gateway/tests/k2_no_typed_access.rs` section (4), three
tests asserting every row's status, complete keys and carried premises (a
`Safe` result's certificate rechecks), matching
[probe1.tip.out](probes/probe1.tip.out):

* guarded callers (`?:`, `if` branch, early return, statement call, a
  widening actual, LZ4_count's `else` of `if (!diff)`): `f` and `w` both
  `Safe` with `94:bit-count-entry-nonzero:f:0`; a never-called static `f` is
  `Safe` with its premise;
* unguarded callers (`f(x)`, `f(x + 1)`, `f(8)`, a written actual): `w`
  `Unknown` with the unmet-premise refusal; the wrong arm, a narrowed actual
  and snappy's `x = a ^ b` keep the return position's text; a mixed caller is
  refused at its unguarded call only; LZ4_count's `continue` arm and a
  formal passed on through `g` are refused naming the premise;
* no premise: external linkage, an address taken, a written formal, a local,
  LZ4_NbCommonBytes's narrowed arm (base leaves byte for byte).

The rule 94 fixtures of section (3) are unchanged (their units have external
linkage). Unit tests: 11 (4 new: entry and call vectors against Lean, the
premise never taken where rule 94 decides otherwise, the unmet spelling).

## 5. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route over this
host's preparation `private/fb-046accf6`, base `431700364` against tip
`bca765c9c` (the semantic commit), each from its own `git archive` tree and
release binary ([artifacts/binaries.sha256](artifacts/binaries.sha256));
scripts [scripts/run.sh](scripts/run.sh),
[scripts/opt-in-current.sh](scripts/opt-in-current.sh) (K2-BUILTIN-BIT-COUNTS's),
FB-RETRY-OR6-ELEMENT-IDENTITY's `system.sh`,
[scripts/compare.sh](scripts/compare.sh), [scripts/rows.py](scripts/rows.py);
raw reports in `private/k2cn/m/{run,sys}-{base,tip}/`, digests in
[artifacts/raw-sha256.txt](artifacts/raw-sha256.txt). All runs exit 0.
Pinned routes (`quirin-audit measure --declared`) cannot run on this host (no
`build/cycle19` inputs); nothing is recorded for them.

| Route | Safe | Pending | Unknown | Unsafe |
|---|---:|---:|---:|---:|
| opt-in current, base | 1,221 | 2 | 3,574 | 7 |
| opt-in current, tip | **1,223** | 2 | **3,572** | 7 |
| system, base and tip | 124 | 0 | 320 | 4 |

**Every moved and changed row** ([artifacts/current-moved.jsonl](artifacts/current-moved.jsonl),
[artifacts/current-changed.txt](artifacts/current-changed.txt),
[artifacts/current-rows.json](artifacts/current-rows.json)):

* **`find_lsb_set_non_zero`** (`snappy.c`) **Unknown → Safe, conditioned on
  `bit-count-entry-nonzero:find_lsb_set_non_zero:0`**. Base leaf ``19673:
  call to uncontracted function `__builtin_ctz` ``. Justification: its one
  site `rd_ctz(n)` reads the `u32` formal `n`, never written or
  address-taken; the function is `static inline` and its name occurs
  nowhere else in the analysed unit (its one call is preprocessed out), so
  every invocation is a checked direct call; the builtin is then the
  identity on custody under the premise, which the row lists
  (`rule_obligations`). Not an unconditional `Safe`.
* **`find_lsb_set_non_zero64`** (`snappy.c`) **Unknown → Safe, conditioned on
  `bit-count-entry-nonzero:find_lsb_set_non_zero64:0`**. Base leaf ``19677:
  call to uncontracted function `__builtin_ctzll` ``. Same justification
  (`u64 n`, `rd_ctz64`); its one call (below) is refused.
* **`find_match_length`** (`snappy.c`) Unknown → Unknown: its leaf ``20021:
  call to uncontracted function `find_lsb_set_non_zero64` `` becomes ``call
  to `find_lsb_set_non_zero64` outside its entry premise
  `bit-count-entry-nonzero:find_lsb_set_non_zero64:0` (the actual is not
  proved nonzero)``; every other leaf is unchanged. Its actual `x` is tested
  nowhere (only the two loads are compared), so the caller stays `Unknown`,
  as the decision says.
* Unchanged with their base leaves: `LZ4_NbCommonBytes` (narrowed arms),
  `LZ4_count`, `compress_fragment`, `log2_floor` (Safe, no premise).

No other row moved or changed. Prediction against measured: exactly the two
predicted moves and the one predicted leaf change; nothing unpredicted.
Runtime: base 68m54s, tip 66m38s, run in overlapping audit slots (no
slowdown attributable to the per-build call reading).

## 6. Tests and gate

Scoped card gate on the semantic commit `bca765c9c` (`sh private/toolchain/env.sh
python3 scripts/gate_scope.py --base 431700364 --out private/gate`), mode
full (the diff reaches `qcore-c-gateway` and a proof root), exit 0, 8 steps
passed: submodules 0; fmt 0; Clippy 0; Rust suite 0 (728 units, 10,477
passed, 0 failed, 24 ignored); both reevaluation probes 0; Lean audits 0
(542 audits); Python suite 0 (834 tests, 0 skipped). No base failure was
seen. Raw `private/gate/gate.json` (SHA-256 `2c0756bb…09bb8`), compact
summary [integration/gate.json](integration/gate.json); Clang
`Ubuntu clang version 21.1.8`. LLP64 fixture scan over the card's test
paths: 0 counted, exit 0. The records commit after the gate adds only this
report's files; its checks are listed in the hand-back.

## 7. Shared-file hook points

| File | Hook |
|---|---|
| `crates/qcore-c-gateway/src/legacy_c.rs` | `build_function_cfg_with`: the existing `// K2-BUILTIN-BIT-COUNTS hook (rule 94): begin` / `end` block, now `reading(...)` shadowing `tokens` and `contracts` (5 lines) |
| `crates/qcore-c-gateway/src/legacy_literal_premise.rs` | `unmet_callee` and `unmet_description`: one delimited `if let` each deferring to `bit_count_builtins` (`// K2-CALLER-NONZERO-PRECONDITION hook (rule 94)`) |
| `crates/qcore-c-gateway/tests/k2_no_typed_access.rs` | section (4) appended; one import; one doc sentence |
| generated | `docs/agents/gateway.md`, `docs/agents/README.md` (rule 94), `proof/QCore.lean` |

## 8. Follow-ons

Amended in [integration-amendments.json](integration-amendments.json)
(`K2-BUILTIN-BIT-COUNTS`, what remains): `LZ4_NbCommonBytes` (its 32-bit
narrowed arms, dead under `sizeof(val) == 8` on LP64: a constant-false-edge
reading), `LZ4_count`'s `continue` arm (an early exit by `continue`/`break`),
`find_match_length` (its actual is `a ^ b` after a false `a == b`: an
xor-of-unequal reading, over two loads with no write between), a premise
carried through another formal, a literal nonzero actual (`f(8)`), and the
earlier remainder (a written object, `x == K`, a per-site reading of a mixed
body). A discharging caller still lists the callee's premise (attribution by
declaration).

## Increment paragraph

**K2-CALLER-NONZERO-PRECONDITION** (user decision 2026-11-28, "Carry it to callers"; gateway rule 94 amended, Lean `QCore.BitCountEntryPremise`; [report](README.md)). A bit-count site that rule 94 refuses only for want of a guard, whose operand is the function's own unwritten formal `K` read through widening conversions, is admitted under the entry premise `bit-count-entry-nonzero:F:K` when every invocation of `F` is a direct call of the unit (internal linkage, no other use of the name); the premise is carried as an ARM obligation into every row reaching `F`, so `F`'s own `Safe` is premise-conditioned (listed in `rule_obligations` and the verdict's assumptions), never unconditional. Every CFG build reads the premised formals of each callee from its AST and refuses each call whose actual is not a site rule 94 admits (same guard forms): the callee spelling becomes an unmet-premise callee whose refusal names the premise. Narrowing stays refused, so `LZ4_NbCommonBytes` (its `(U32)val` arms) stays at base. Measured base `431700364` against tip `bca765c9c` over this host's 046accf6 preparation: opt-in current 1,221/2/3,574/7 → 1,223/2/3,572/7 (`find_lsb_set_non_zero{,64}` Unknown → Safe conditioned on their premises, exactly the prediction; `find_match_length` stays Unknown, its call now refused naming `bit-count-entry-nonzero:find_lsb_set_non_zero64:0`); system 124/0/320/4 unchanged.
