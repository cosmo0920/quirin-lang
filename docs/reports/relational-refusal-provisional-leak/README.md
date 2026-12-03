# RELATIONAL-REFUSAL-PROVISIONAL-LEAK

USER DECISION 2026-12-03: "land r122 and r123, clean up, and launch the leak
card". Registered by
[CALL-BOUNDARY-ACCEPTANCE-HARNESS](../call-boundary-acceptance-harness/README.md).
Base main `28c7684c6` (r121) merged with that card's tip `bbe816e84`
(fast-forward; the harness changes no analyser source, so the merged base's
analyser is `28c7684c6`'s).

## 1. Probe

[probe.json](probe.json): the 28 case-2 fixture rows through `quirin-audit
contracts` and 20 gateway rows (`tests/relational_postconditions.rs`), each
statement on its own line, at the merged base.

**The ten rows.** Every refused assignment-form `object_*` fixture reads
provisional `Unsafe` with two leaves, the rule 11r(11) refusal and `leak: live
obligation acquired at <the q_alloc line>`: `object_char`,
`object_signed_char`, `object_unsigned_char`, `object_short`,
`object_unsigned_short`, `object_unsigned`, `object_bool` (against `!= 0`) and
`object_unsigned_release`, `object_bool_release`,
`object_unsigned_char_release` (against `< 0`). `object_unsigned` and
`object_bool` are valid programs (abstentions); the other eight are invalid
controls whose leak happens to sit on a wrong path but is computed from an
effect the refusal declined to decide.

**Why.** Rule 11r(2)'s `if` plan (`relational_condition_plan`) ends a test it
cannot decide as one `Unknown` node branching to both exits. A refused
statement never touches a resource status; the refused hand-on rule
(W44-LEAK-PIN-AUDIT, `legacy_refused_operands.rs`) then marks what the
statement handed on as carrying an unresolved effect, so no exit accuses it.
It finds what a node handed on in a per-line table and reads the node's
position from its **text** (`refuses_a_condition`: ` condition`, `switch
expression`, `case expression`): a condition's refusal reads the line's
condition table, every other refusal its statement table. Rule 11r's refusal
texts (`relational-untested`, `relational-withdrawn`, the object-type text, a
refused class call's own text) name no condition, so they read the statement
table. The stored-return rewrite moves `rc = rp_take(p);` into the test, so
the line holds only the rewritten `if` and its statement table names nothing:
`p` keeps `LIVE` past the refused call, and the `rc == 0` exit (or the
`return` arm) accuses it. Rule 11r's other refusals end Unknown for the same
reason in reverse: a statement refusal (`int rc = rp_take(p);` not split by
(10), a reassigned or untested store, `return rp_take(p);`) reads a statement
table that names `p`, and is withdrawn.

**Scope of the defect.** The text, not rule 11r(11), decides it:

| Refusal | Shape | Base |
|---|---|---|
| 11r(11) object type | stored or written, own line | `Unsafe` (leak) |
| 11r(2) spanning guard | stored (`case2/guard_spanning`), direct (`guard_spanning_direct`), direct split over lines | `Unsafe` (leak) |
| 11r(2) statement | test removed, reassigned, lost correlation, disjoint work | `Unknown` |
| 11r(10) declaration split | `char rc = rp_take(p);` (`object_char_declared`), typedef | `Unknown` |
| 12m hand-off object check (r119) | `unsigned char`/`int` object stored, own line | `Unsafe` (leak) |
| 12m without a reading | `hx_res_t rc` against `>= 0`, direct `>= 0` | `Unknown` (`... in branch condition`) |
| 12s forwarding | `return rp_take(p);` not forwarded | `Unknown`; a leak on another path stays |

The gateway tests never showed it: their sources are one line, so the
brace-less `q_free(p)` sits on the test's line and the statement table names
`p` (written on one line, every refused-test row of the probe reads
`Unknown`; only the genuine violations elsewhere stay `Unsafe`). The harness's own report listed the
two spanning guards as plain invalid controls; they read `Unsafe` by the same
mechanism.

**Census** ([census.py](scripts/census.py): every row whose leaves hold a
relational refusal, `relational-untested`, `relational-withdrawn` or
`callback-handoff-direct`, and also a violation leaf), over the base reports
of §4: fluent-bit-system has no row with a relational refusal; opt-in
current has 9 ([refused-opt-in-base.jsonl](run/refused-opt-in-base.jsonl):
five CTraces `unpack_*` rows refusing `ctr_mpack_consume_string_or_nil_tag`,
three librdkafka cJSON rows refusing `add_item_to_array`, and
`rd_kafka_push_telemetry_payload_compress` refusing the three compressors),
all `Unknown`, none with a violation leaf ([census](run/census-opt-in-base.jsonl),
[system](run/census-system-base.jsonl)). The harness census holds on both
routes: no corpus row carries the defect. The probe's
[PREDICTION](PREDICTION.md) (`39da781fd`) was written from it.

## 2. The change: rule 11r(12), rule 12m amended

A refused test is a condition's refusal by position, not by text. The parser
records the line of each `if` whose rule 11r or 12m plan is its one-node
named refusal branching to both exits
(`crates/qcore-c-gateway/src/legacy_relational_refusal.rs`,
`note_refused_test`, `is_refused_test`), `carry` marks that line's hand-on
table (`LineHandOns::refused_test`, serialised only when set) before the CFG
is built, and a refused node on a marked line reads both its condition and
its statement table (`legacy_refused_operands.rs`, `handed_sites`). So the
refused call's actuals carry an unresolved effect after it, no exit accuses
them, and the row is `Unknown` with the refusal as its leaf.

* **Fail-closed.** The rule only adds to `unresolved_effect_sites`: it
  withdraws accusations and discharges nothing, and it fires only at a node
  whose transfer reported `Unsupported`, so nothing becomes `Safe`. A refused
  node reads at least what it read before (`reads_at_least_before`), so no
  row loses a withdrawal. The parser field is a monotone fact
  (`legacy_probe_state.rs`): a discarded probe can only leave a withdrawal.
* **Elsewhere kept.** A violation that does not rest on the call's effect
  stays: a second release after the test (`double-release-after`), another
  object's leak (`other-object-leaks`), a leak on a path that does not pass
  the refused call (`untested-return-beside-a-leak`), also where that path
  rejoins the refused one before the exit
  (`clean-path-rejoining-keeps-its-leak`).
* **Rules.** Rule 11r amended in place as (12); rule 12m amended in place
  (its `if` plan shares the path). Reserved id 136 is not used.
* **Rules 11r(10) and 12s.** Their refusals are statement refusals (the
  declaration not split, `return rp_take(p);` not forwarded), which already
  read the statement table naming the call: `Unknown`, unchanged.

**Tests.** `crates/qcore-c-gateway/tests/relational_postconditions.rs`,
`a_refused_test_withholds_the_calls_custody_effect`: 19 vectors
(`REFUSAL_VECTORS`), every statement on its own line; leaks compared by
distance from the refusal's line, found by marker comments, never by a
written line number. Unit tests in the new module and the probe-state field
pin. The vector sources use `char`, `signed`/`unsigned char`, `unsigned`,
`int`, `_Bool` objects and pointers only: each has one width on LP64 and
LLP64, and plain `char`'s signedness decides no expectation (every refused
row is refused for either signedness); no `long`, no size type, no hosted
header.

## 3. Lean

`proof/QCore/RelationalRefusalLeak.lean`, audited by
`proof/AuditRelationalRefusalLeak.lean`, built on
`QCore.RefusedHandOnCustody` (the hand-on rule) and `QCore.VerdictSemigroup`
(the four-value join): `reads_at_least_before`, `an_unmarked_line_is_unchanged`,
`a_refused_test_reads_its_condition`, `refused_edges_carry_no_leak`,
`withdraws_at_least_before`, `an_unhanded_site_keeps_its_report`,
`a_refused_row_is_at_least_unknown`, `a_refused_row_is_never_safe`,
`the_harness_row_is_unknown`, `the_old_reading_accuses`, and
`refusal_vectors_hold` / `refusal_vectors_before` / `refusal_vector_count`:
the 19 Rust vectors label for label, with verdict and leaked sites after the
card, and the probe's verdict before it. No `sorry`, no project axiom.

## 4. Measurement

Commits: probe `2f20e15e9`, prediction `39da781fd`, semantic `654ec70aa`
(measured tip), rustfmt `bf8df9124` (one signature reflowed), records after.
Each side from its own `git archive` tree and its own release
`quirin-audit` ([sha256](run/sha256.txt)): base `28c7684c6`; tip from the
temporary commit `a9bdd060c`, whose `crates/`, `proof/` and `docs/agents/`
trees equal `654ec70aa`'s (`git diff a9bdd060c 654ec70aa -- crates proof
docs/agents` is empty), so the measured analyser is the semantic commit's.
The merged base `bbe816e84` changes no analyser source (only a qcore-audit
test), so its analyser is `28c7684c6`'s and the base run stands for it.
Scripts: [scripts/](scripts/) (the harness's and fb-retry-or6-element-identity's
with this worktree's paths). Fluent Bit `046accf6`, prepared inputs
read-only.

| Route | Base | Tip | Moved | Changed leaves |
|---|---|---|---|---|
| opt-in current (`current --monkey-linked`) | 1,223 / 2 / 3,571 / 8 | 1,223 / 2 / 3,571 / 8 | 0 | 0 |
| fluent-bit-system | 128 / 0 / 316 / 4 | 128 / 0 / 316 / 4 | 0 | 0 |

(Safe / Pending / Unknown / Unsafe; [moved](run/opt-in-moved.jsonl),
[totals](run/opt-in-totals-tip.json), [system moved](run/system-moved.jsonl);
`changed_rows.py` empty on both.) The nine refused opt-in rows are byte-for-byte
the same at the tip. **Prediction against measured: none / none predicted,
none / none measured.** No Unsafe → Unknown move happened in the corpus; the
only moves are the fixtures'. The pinned routes (`quirin-audit measure
--declared`) cannot run on this host; nothing is recorded for them.

**Harness re-record** (the harness's `run/`, its README notes it):
`fixtures-tip.json` recorded with the tip binary; `fixtures-base.json` kept
(recorded at the same `28c7684c6` analyser; a fresh base record here has
identical units). Comparison exit 0:

| Measure | Harness tip `7e918a07e` | This tip |
|---|---|---|
| Invalid controls | 24, 0 false Safe | 24, 0 false Safe |
| Positives | 11 Safe, `case2/disjoint_work` below | the same |
| Abstentions | 6 correct, 2 incorrect | **8 correct**, 0 incorrect |
| Transitions | Safe→Safe 11, Unknown→Unknown 14, Unsafe→Unsafe 19 | Safe→Safe 11, Unknown→Unknown 14, **Unsafe→Unknown 12**, Unsafe→Unsafe 7 |

The 12 moved rows: `object_char`, `object_signed_char`,
`object_unsigned_char`, `object_short`, `object_unsigned_short`,
`object_unsigned`, `object_bool`, `object_unsigned_release`,
`object_bool_release`, `object_unsigned_char_release`, `guard_spanning`,
`guard_spanning_direct`; each loses its `leak` leaf and keeps its refusal.
The 7 that stay `Unsafe` carry violations that do not rest on a refused call
(`cleanup_removed`, `transfer_reversed` and `equal_size_leak` in both cases,
and case 1's `reassigned`). Recorded with
Clang targeting `x86_64-pc-windows-msvc`, all 44 rows equal LP64's. The
corpus extracts (`fluent-bit-system-*`, `opt-in-current-*`) were re-extracted
from these runs: no row moves. The manifest needed no edit: it already
states `object_unsigned` and `object_bool` as abstentions (reason
`relational-untested`) and the narrow objects as invalid controls; the
Python records test and the live `no_build_cli` check now pin `Unknown` for
them through the re-recorded tip.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 28c7684c6
--out private/gate`, on `1d4e2760d` (the measurement records and the report
index came after; Python re-read them): **exit 1**, from one test that fails
at the base too. Submodules, fmt, Clippy, both reevaluation probes exit 0;
Lean exit 0 (575 audits; scope "all": a proof root changed); Python exit 0
(852 tests). Rust suite exit 101: 731 units, 10,740 passed, **1 failed**, 25
ignored, 152 filtered ([gate.json](gate/gate.json), logs `private/gate/`).
The failure is `qcore-audit::test::libcurl_user_crate_versions`,
`the_libcurl_ranges_follow_the_audited_curlver_header` (line 335: with the
fixture's `curl/curlver.h` removed it expects `Unknown`, reads `Safe`, every
record `audited_version 8.18.0`): it fails identically in the base archive
tree `28c7684c6` (`private/libcurl-base.log`) and this host has
`/usr/include/x86_64-linux-gnu/curl/curlver.h` (libcurl 8.18.0), which the
fixture's "unreadable" case can reach. Not this card's; not fixed here.
`relational_postconditions` (19 passed), the gateway unit suite (1,679) and
`no_build_cli` (9, the live fixture check against the re-recorded tip) pass.

Also run: Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo
clippy --workspace --all-targets --target x86_64-pc-windows-msvc
--keep-going -- -D warnings`, through `gate_slot.py build`) **exit 0**
(`private/win-clippy.log`; on the tree before the rustfmt reflow); the
Windows simulation ([winsim.sh](scripts/winsim.sh): `QCORE_CLANG` adding
`--target=x86_64-pc-windows-msvc`, `Model::HOST` forced to `Llp64` as an
uncommitted mutation, bytes restored and checked) over
`relational_postconditions`: **19 passed**, exit 0, file restored; the
fixture record under the same Clang wrapper: 44 rows equal LP64's. LLP64
fixture scan over the changed tests: exit 0 (0 counted, 9 found).
`check_report_hygiene.py` passed; `gen_rule_docs.py`, `gen_lean_roots.py`
committed; `lake build QCore.RelationalRefusalLeak` exit 0, no warnings.
`apply_amendments.py --check --profiles-base 28c7684c6`: exit 1, refused
only because RELATIONAL-REFUSAL-PROVISIONAL-LEAK is registered by the
harness's amendments, which apply at r123. No provider change, so no
provider gate.

## 6. Files likely to conflict

Hook points, each small:

* `crates/qcore-c-gateway/src/legacy_c.rs`: the module declaration after
  `handoff_direct_route`; the `refused_tests` parser field (after
  `shadow_guard_refused`) and its initialiser; one line after the
  `relational_plan` computation in `parse_statement`'s `if` arm
  (`self.note_refused_test(line, …)`); one line before `CfgBuilder::build`
  (`relational_refusal::carry`).
* `crates/qcore-c-gateway/src/legacy_refused_operands.rs`:
  `LineHandOns::refused_test`, `absorb`, one arm in `handed_sites`.
* `crates/qcore-c-gateway/src/legacy_probe_state.rs` and
  `tests/unit/legacy_probe_state.rs`: the field's class and pin.
* `crates/qcore-c-gateway/tests/relational_postconditions.rs`: `Outcome::located`
  and a section appended at the end.
* `docs/agents/rules/11r.md`, `12m.md` (appended amendments); generated
  `docs/agents/gateway.md`, `proof/QCore.lean`, `docs/reports/{INDEX,README}.md`.
* The harness's `run/` files and README note (r123's).

## 7. Follow-ups

[integration-amendments.json](integration-amendments.json) retires
RELATIONAL-REFUSAL-PROVISIONAL-LEAK. Its `apply_amendments.py --check`
refuses only because that id is registered by the harness's own amendments,
which apply at r123. Observed, not registered: other branching refusals whose
text names no condition read the statement table too (rule 12c's `va_arg`
condition plan, "a `va_arg` in a controlling expression"); none was seen
holding a leak, and this card keeps to rules 11r and 12m.
