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

**Census (to be filled from the measured reports).**
