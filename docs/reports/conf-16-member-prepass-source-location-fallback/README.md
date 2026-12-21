# CONF-16: the pre-pass fallback text gets the source-location refusal

Card CONF-16 (row R10). It covers a soundness finding that
[CONF-11](../conf-11-conf-gateway-source-line-builtins/README.md) registered.
The base is main `ee7b6e8ae`. The card discharges
MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK in two ways. It gives the fallback the
same source-location refusal, which is the fail-closed arm. It also records the
measured statement that no production fallback text is affected. The tracker is
retired.

## Increment

The member-facts pre-pass (rule 12n) and the outer selection's record graph
(rule 31) can no longer read facts from a fallback text that names a deferred
source-location builtin. Both read a unit through the gateway's own
preprocessing, which applies rule 11ab's admission. When the gateway does not
read the unit, they fall back to the unit's own `-E -P` text and read it as an
anonymous text, without that admission. The frontend reads that text from
standard input. So it answers `__builtin_LINE` and `__builtin_COLUMN` from that
text's coordinates, and `__builtin_FILE` and `__builtin_FILE_NAME` with
`<stdin>`. None of these is the build's answer. The fallback now refuses any
text that names one of the four. The unit then stays unread: it opens every
member (rule 12n), and its loader reaches every record (rule 31). The pre-pass
never takes facts from a text with wrong coordinates.

## Check before building

The gap was still open at base. At `ee7b6e8ae`, `member_prepass::read_facts_in`
and `outer_selection::read_graph` both ended in the same steps:
`preprocess_own(entry, ["-E", "-P"])`, then a default (`AnonymousText`)
`C11TranslationUnit`, with no call to the admission. The tracker was still in
`named_followups`. Main had since added `-fno-file-reproducible` beside the
prefix map (FIX-WIN-BUILTIN-FILE). That flag affects only the gateway's
declared-file route, not this fallback.

The gap was measured on a probe unit with the refusal turned off, which gives
the base behaviour. The unit was
`enum conf16_at { CONF16_AT = __builtin_LINE() }; enum conf16_at conf16_where(void) { return CONF16_AT; }`.
Both routes into the fallback were tried:

* `-std=c11`: the gateway refuses the unit under rule 11ab, CONF-11.
* `-std=c89`: the gateway does not read this dialect.

On both routes, `read_facts` returned `Ok`, with the result type
`conf16_where -> enum conf16_at`, and the record graph was read. So the
pre-pass took facts from the text that rule 11ab refuses. The typed-constant
reader keeps only literal enumerators (`CONF16_AT` was absent, and so was
`1 + __builtin_LINE() * 0 + 3`), so no wrong coordinate reached a typed
constant in this probe. A record layout or an array bound built from the
builtin is still read from those coordinates. That is the unsound part.

### Measured: no production fallback text is affected

The following were searched for `__builtin_FILE`, `__builtin_LINE` and
`__builtin_COLUMN`:

* The pinned Fluent Bit tree at `66910c10a4d7eafa810b84229cf2dcf7b0f26f97`
  (`git grep` over `*.c`, `*.h`, `*.inc` and `*.def`): 0 hits. The tree has one
  token-pasting `LINE` site, nanopb's `PB_STATIC_ASSERT_MSG_`. It builds
  `pb_static_assertion_…` identifiers, never a builtin.
* `third_party/libevent` (`d82464a2`): 0 hits.
* Clang 21.1.8's resource headers: 0 hits.
* The host's `/usr/include`: only glibc `assert.h`'s `__ASSERT_FILE` and
  `__ASSERT_LINE`, under `#if defined __cplusplus`. The pre-pass reads only C
  units.

So no production unit's fallback text can name one of the four builtins. No
production fact read through the fallback is affected, so no production row
was Safe because of such a fact, and no production verdict moves. No
production audit was run. Any verdict that does move under the change can only
move toward refusal: the unit becomes unread, which opens every member and
reaches every record. A move toward Safe is impossible.

## What changed

* `crates/qcore-audit/src/member_prepass.rs`
  * Added `read_unit_text`, the one reading both pre-passes now share. It tries
    the gateway route first, unchanged. Otherwise it reads the own `-E -P`
    text, but only when `fallback_route` allows it. A refusal is an `Err` that
    names the gateway's reason, the builtins and the card.
  * Added `fallback_route` and `FallbackRoute { Gateway, OwnText, Refused }`.
    This is the pure decision, bound to Lean by vectors.
  * Added `names_source_location_builtin`, a substring test for
    `__builtin_FILE` (which also matches `__builtin_FILE_NAME`),
    `__builtin_LINE` and `__builtin_COLUMN`. The fallback text is anonymous,
    and for anonymous text the gateway's `decide` refuses every occurrence. The
    gateway's admission skips its scan only for a text that contains none of
    these three strings. This test is true of every text in which the
    gateway's identifier scan finds an occurrence, so the fallback refuses at
    least what the gateway refuses. It can refuse more: a string literal or a
    longer identifier also matches, which is fail-closed.
  * `read_facts_in` now calls `read_unit_text`.
  * The module doc gains a CONF-16 paragraph.
  * Added four unit tests (see Controls below).
* `crates/qcore-audit/src/outer_selection.rs`: `read_graph` is now
  `read_unit_text(entry, outer_record_graph::read_unit)`. The caller already
  maps an `Err` to `Reach::All`.
* `crates/qcore-audit/tests/vectors/member_prepass_source_location.vectors.json`:
  new, 4 rows. `proof/QCore/Vectors/MemberPrepassSourceLocationVectors.lean`
  is generated from it by `gen_decision_vectors.py`.
* `proof/QCore/MemberPrepassSourceLocation.lean` and
  `proof/AuditMemberPrepassSourceLocation.lean`: new (see Lean below).
* `docs/agents/rules/12n.md` and `docs/agents/rules/31.md`: one clause each
  states the refusal. `docs/agents/gateway.md` was regenerated from them.
* `proof/QCore.lean` was regenerated.

The gateway itself does not change. The card reuses the gateway's decision for
anonymous text (`QCore.SourceLocationBuiltins.admission` and
`anonymous_text_is_refused`) and does not edit
`legacy_source_location.rs`, which CONF-17 edits. A non-gateway change under
`crates/*/src`: `crates/qcore-audit/src/member_prepass.rs` and
`outer_selection.rs`, a fail-closed behaviour change. The successful
gateway-route path and the fallback for a text naming none of the builtins are
unchanged.

## Lean

`QCore.MemberPrepassSourceLocation` imports `QCore.SourceLocationBuiltins` and
`QCore.OpCallbacks`. It models `Route`, `route`, a unit's `reading` into the
run set, and `graphReach`. The theorems:

* `own_text_route_iff`: the fallback text is read exactly when the gateway did
  not read the unit and the text names no builtin.
* `a_named_builtin_is_refused`: `route false true = .refused`.
* `own_text_is_admitted_by_the_gateway`: suppose the scan premise holds
  (`f.occurs → names`). Then a text the fallback reads gets `noOccurrence` from
  the gateway's own admission, and is admitted. So the fallback reads only what
  the gateway would admit.
* `fallback_never_reads_what_the_gateway_refuses`: under the same premise, if
  the gateway's admission refuses the text, the fallback route is `refused`.
* `an_anonymous_occurrence_is_refused_on_both`: an anonymous text that holds an
  occurrence is refused by the gateway (`anonymous_text_is_refused`) and by
  the fallback.
* `a_refused_fallback_keeps_the_member_open`: a refused unit adds `none` to the
  run set, so `runClosure` is `.opened` whatever the other units read
  (`an_unread_unit_keeps_the_member_open`).
* `a_refused_fallback_reaches_every_record`: `graphReach` of a refused unit is
  `.all`.
* `the_gateway_route_is_unchanged`: whenever the gateway read the unit, the
  route is `gateway`.
* `route_vectors_hold` (generated): the 4 vector rows.

The audit lists 9 entries. Each depends on no axiom or only on `propext`.
There is no `sorry` and no project axiom.

## Controls

The tests run with `cargo test -p qcore-audit --lib` under the dylib wrapper
(4 passed, with the Clang controls):

| test | checks |
|---|---|
| `member_prepass_source_location_decision_vectors_hold` | the 4 rows, from the same source as Lean |
| `the_source_location_scan_names_every_spelling` | the four builtins, a literal and a longer identifier are named; `__LINE__`, `__builtin_expect` and empty text are not |
| `a_fallback_text_naming_a_source_location_builtin_is_not_read` (negative) | the `__builtin_LINE` probe unit under `-std=c11` (gateway refuses under rule 11ab) and under `-std=c89` (gateway does not read the dialect): `read_facts` and the record-graph reading both return `Err`, naming CONF-16 |
| `a_fallback_text_naming_no_source_location_builtin_is_read` (positive) | the same unit with `CONF16_AT = 7`, on the gateway route (`c11`) and on the fallback route (`c89`): both are read, and the typed constant is 7 |

Before the change, the negative control read the unit on both routes (see
Check before building).

### No adversarial enrolment

The refusal is an `Err` inside the pre-pass. It makes a unit unread and never
reaches a row by itself. Rules 12n and 31 are already in the enrolment
baseline. The card adds no rule and no never-Safe row shape.

## Pinned verdicts and production

No pinned verdict, lock, vector outcome, digest or stage moves. No tracked
fixture names one of the four builtins, apart from the gateway's own
source-location unit tests, which do not run the pre-pass. Production verdicts
cannot move (measured above).

## What stays open

Nothing for this tracker. No new follow-up is registered.

## Findings

* The typed-constant reader keeps only enumerators with literal initializers
  (measured: `1 + __builtin_LINE() * 0 + 3` is not recorded). This is
  fail-closed: a hand-off guard that needs a missing constant does not
  resolve. It is recorded here only as an observation.

## Row edits for the integrator

`docs/reviews/r0_3/acceptance.json` is outside the amendments schema. In R10's
second `remaining_boundary` (the source-identity row), after
`… (rule 11ab, CONF-11; answering __builtin_LINE from line-marked coordinates is CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND).`
insert:
`The member and record-graph pre-passes read a unit's own -E -P text, when the gateway does not read it, only if that text names none of the four source-location builtins; otherwise the unit is unread (rule 12n, CONF-16).`

## Files likely to conflict

* `crates/qcore-audit/src/member_prepass.rs` (new functions after
  `read_facts_in`, new tests at the head of `mod tests`) and
  `crates/qcore-audit/src/outer_selection.rs` (`read_graph`).
* `docs/agents/rules/12n.md` and `docs/agents/rules/31.md`, and the generated
  files `docs/agents/gateway.md`, `proof/QCore.lean` and
  `docs/reports/INDEX.md`.
* CONF-17 edits `crates/qcore-c-gateway/src/legacy_source_location.rs`, which
  this card does not touch. If CONF-17 changes the anonymous-text arm of
  `decide`, recheck `own_text_is_admitted_by_the_gateway`, which quantifies
  over `admission`.

## Gate

The scoped card gate is `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base ee7b6e8ae`.
It ran on tip `9e08177eb`, with logs in `private/gate/` (`gate.json`). All 10
steps passed (`GATE_EXIT=0`).

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (Linux, workspace) | 0 | |
| clippy `qcore-verification` and `quirin-audit-plugin-measure` test targets | 0 | |
| Lean (proof root changed, so the full `check_lean_audits.py` in the lean slot) | 0 | 712 audits |
| Python suite | 0 | 938 tests |
| rust suite (`run_test_binaries.py`, 5 packages and 8 targets) | 0 | 252 units, 3,015 passed, 0 failed, 9 ignored |
| `reevaluation_probe` | 0 | |
| `reevaluation_followup` | 0 | |

Also run:

| check | exit | log |
|---|---|---|
| Windows-target Clippy (`--target x86_64-pc-windows-msvc -p qcore-audit --all-targets -D warnings`) | 0 | `private/clippy-win.log` |
| scoped Lean build and audit of the new module (`gate_lean.py`) | 0 | 1 audit, 9 entries |
| LLP64 fixture scan over the changed files | 0 (0 counted) | |
| `gen_decision_vectors.py --check` | 0 | 71 vector files |
| `apply_amendments.py --check` | 0 | |
| `check_report_hygiene.py` | 0 | |
