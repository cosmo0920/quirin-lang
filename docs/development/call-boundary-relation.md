# The call-boundary relation (design)

Card CALL-BOUNDARY-RELATION-DESIGN, written at main `af33ab17f` (r108) on the
user's decision of 2026-12-01 to launch the ATS2-review first-wave cards.
Source: the [supplied review](../reviews/ats2-composable-contracts-2026-12-01/README.md),
"The component interface to implement" and "Acceptance cases for
quirin-corpus". The review is a declared input; every mechanism this page
cites was read in the code at `af33ab17f`.

**Standing.** This page is a design. No checker reads it, and it adds no rule.
The normative text stays where it is: the contract specification sections
and gateway rules cited below. A later card that implements part of this
design states its rule in its own `docs/agents/rules/<id>.md`, with Lean
parity, and cites this page as its design. The per-revision gap map and the
cards that close each gap are in the
[card report](../reports/call-boundary-relation-design/README.md).

## The account

For one admitted call site `s` (callee `f`, in the function `g` being
analysed), the **account** `A(s)` is one checked record of what the caller
owes after the call, on each way the call can return, and why.

```text
A(s) = (Frame, Exits, Evidence)
  Frame    = (binding: formal -> (place, identity, generation, nullness),
              entry:   formal -> requirement,
              alias:   relation over the bound identities,
              reach:   the names the call may write,
              kept:    the facts outside reach that stay valid, and the premise that keeps them)
  Exits    = [(guard, result relation, duties: identity -> disposition, slot effects)]
  Evidence = (property, callee contract identity and standing, source/build identity,
              link assumptions, premises, residual obligations, fact class of each)
```

Composition and publication are operations over accounts. The account is
the same object whether the caller tests the result in place, stores it,
wraps the call, or reaches `f` through another translation unit. Today
Quirin derives each of those cases by a separate mechanism, as the five
sections below record.

A **disposition** is one of: retained by the caller (`owned`), transferred
(`consumed`, `stored` under a named owner, retained by a named holder),
released, or held as a named residual. These are the C09 dispositions
("Exit-by-exit identity conservation"). Dropping and transferring both end
the caller's duty, but they are different dispositions because the object's
later state differs. An account never merges them.

## 1. Inputs and frame

**Information content.** Each formal is bound to the actual place and to the
tracked identity and generation that place holds at the call. Each formal has
an entry requirement (its C04.2 mode). The account records the alias relation
among the bound identities, the names the call may write, and which
unrelated facts survive the call and on what premise.

**Existing mechanisms.**

| Content | Where it is today |
|---|---|
| Formal → actual → identity | Route G's call classification over the abstract state (`legacy_transfer.rs`); admitted actual shapes by W44's call-argument access (rules 12i, 14a, 38b) |
| Generation | Rules 11a and 42 (generation shift on a cycle; earlier-generation leaks) |
| Entry requirement | C04.2 parameter modes, C04.13 *uniform entry custody* (invariant 3), loader `contract_loader.rs` |
| Alias relation | Slot moves: one identity held by no structure but names, every other name invalidated (rule 12x, `slot_move_borrow.rs`); co-actual refusal (rule 12x amended, `slot_move_forms.rs`); borrow families (rule 12y) |
| Reach and kept facts | Premise P-BORROW-FRAME, "a call reaches only what its actuals reach" (rule 12y): stated, not proved |
| Liveness at a borrowed position | C04.2 (4) caller-side refusal of an identity released on every reaching path (`QCore.BorrowLiveness`); `quant live #B` backed only by a `resource_owned` position (rule 14q, `deref_parts.rs`) |

**Missing.** No single record holds these together; each route reads its own
part. The reach is a premise, not a computed footprint, and it is not listed
in the row's evidence. Rule 12y names it in its own text only.

**Checker rule.**

- F1. Each formal binds exactly one actual place. An actual whose identity is
  unresolved, ambiguous or possibly another actual's is admitted only at a
  position whose mode requires nothing of it. Where the account must state a
  duty for that identity, the call is refused (`Unknown`).
- F2. An entry requirement is checked against the state that reaches the call,
  per reaching state, at the identity's current generation.
- F3. **A C `resource_borrowed` position alone supplies no lifetime-checked
  borrow.** It gives the callee no custody and gives the caller nothing beyond
  C04.2 (4)'s refusal of an identity already released on every reaching path,
  which is weaker than "live". A liveness claim at that position needs its own
  checked source: a `resource_owned` position (rule 14q), or a must-live
  obligation that custody does not yet read (follow-up
  QUANT-LIVE-CUSTODY-READING). A borrowed result's lifetime comes from rule
  12y's ending rules, never from the position's mode.
- F4. A fact on a name outside the reach survives the call only under a named
  premise, and that premise belongs to the account's evidence (section 4). A
  fact on a name inside the reach is killed, or the call is refused.

## 2. Per-exit result

**Information content.** Each feasible return class has a guard, the
result's relation to entry or exit identities, the disposition of every
bound identity, and the effect on every slot. The guards partition the
values that can reach the caller. A non-returning exit is its own class.

**Existing mechanisms.**

| Content | Where it is today |
|---|---|
| Integer classes, disjoint and total | C04.13 invariants 1–7; `RelationalContract::{disjoint, total, join}` checked by the loader (`contract_loader.rs`, the block after `finished.push`) |
| Edge selects a class only where C decides it; otherwise the join, which refuses | Rule 11r (`relational_post.rs` `read_test`, `legacy_relational_post.rs`), `relational-untested` |
| A stored return tested next | Rule 11r: `rc = f(...); if (rc ...)` (`tests/relational_postconditions.rs`, `a_stored_return_tested_next_is_the_tested_call`) |
| Result relations | C04.3 result modes: alias and interior (C04.3.1), borrowed (C04.3.4, rule 12y), removed (C04.3.5), slot pointee after the call (C04.3.6, rule 12x as amended by CFL-SDS-PRINTF-SLOT-MOVE-FORMS) |
| Slot effects | Slot moves (C04.15, rule 12x), derived out slots (C04.16, rule 12z), conditional out slots (C04.13 *Conditional out slots*) |
| Per-exit discipline in summaries | Rule 74l (an `Out` summary only when every reachable exit holds a fresh live site); C09 *Unmodeled exits fail closed* |
| A non-returning exit | C04.3.3 `resource_no_return` |

**Missing.**

- Classes keyed on a pointer result's nullness (follow-up
  CFL-RESULT-NULLNESS-HANDOFF; `fdopen` in W43-DESCRIPTOR-REFUSED-SHAPES).
- Test positions other than an `if` on the call or on the value stored in the
  statement just before it: loops, connectives, `switch`, an initialised
  declaration, a later test (follow-up CG23-DISPOSITION-TEST-POSITIONS; the
  initialised declaration is card RELATIONAL-INIT-DECLARATOR, in flight).
- A slot move inside a class (follow-up SLOT-MOVE-RETURN-CODE-SPLIT; no
  member needs it).
- A retention of one formal beside the return-dependent transfer of another:
  the loader rejects it (`contract_loader.rs`, the `is_relational ||` refusal;
  `tests/retained_by_clause.rs`, "Never beside a return-code disposition";
  follow-up CLASS1-UNDECLARABLE-RETAINERS, member `add_item_to_object`).

**Checker rule.**

- E1. The classes of an account are disjoint and cover every value of the
  result type that can reach the caller. A declaration whose classes do not
  is rejected whole (C04.13, total-or-reject).
- E2. On each class, every bound identity has exactly one disposition, and a
  result relation names the identity and generation it relates to. For
  example, a slot pointee is the slot's post-call generation, or NULL.
- E3. An edge takes a class only where C decides the returned value's class
  on that edge. The guard and its duties travel together: at a join of edges
  carrying different classes the account is their join, never one of them.
  A later test re-selects a class only when the tested value's identity with
  the call's result is tracked to the test. A reassigned result, a lost
  correlation, or a guard that reaches more than one disagreeing class cannot
  establish a transfer.
- E4. **An uncovered exit leaves the larger guarantee unresolved.** If any
  feasible exit has no class (an unstated class, an uncomposed backend path,
  an unmodeled exceptional exit), every guarantee quantified over all exits
  is `Unknown`: the function's row, a wrapper's derived class, a lifecycle
  leg. It is never derived from the covered exits. This is the rule W43's path
  completeness already applies to the ChunkIO close (follow-up
  CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED).

## 3. Composition

**Information content.** At the next call, the next account's frame is bound
against each reachable predecessor state. A wrapper's account is the
callee's account composed with the wrapper's own effects, class by class.
Two effects of one call, or of successive calls, compose only on agreement
or established disjointness.

**Existing mechanisms.**

| Content | Where it is today |
|---|---|
| Per-state checking of the next call | Route G's transfer over the CFG; each edge carries its own class (rule 11r) |
| Wrapper = callee's classes, each validated on the body restricted to that class | Rule 12s (`legacy_relational_forwarding.rs`, `QCore.RelationalForwarding`), whole-call `return f(ARGS);` only |
| In-unit wrapper summaries | W4 (`legacy_summary.rs`), validated on the premises its row reads (rule 4b) |
| Cross-unit wrapper summaries | Rule 4c (`legacy_cross_unit.rs`, `QCore.CrossUnitSummary`), rule 40 link resolution; rule 14v null travel |
| A caller obligation carried into the body and discharged by callers | Rule 91 (`legacy_carried_link.rs`, `QCore.CarriedLinkObligation`) |
| Agreement or disjointness of two effects | Slot move's "held by no structure but names" and co-actual refusal (rule 12x); the loader's refusal of retention beside a disposition |
| Identity-grained accounting | C09 *Exit-by-exit identity conservation* ("never scalar `net == 0`"); generations (rules 11a, 42) |

**Missing.**

- One account reused across the four contexts. Rule 11r applies classes at a
  test, rule 12s re-derives them for a forwarding wrapper, W4 re-derives a
  wrapper summary, and rule 4c imports a plain custody contract. They are
  four derivations, each sound alone, and nothing checks that they agree.
- Rule 4c's export carries a plain `ResourceFunctionContract` (`contract`)
  and the lifetime effects (`legacy_cross_unit.rs`, `CrossUnitExport`). It
  has no field for a forwarded return-code disposition. A forwarding wrapper
  therefore reaches another unit's callers only through a separate pinned
  declaration (for example `ctr_attributes_set_array` in
  `qcore-provider-ctraces/contracts/ctraces/context_lifetime.qv`), never
  through the import.
- A wrapper that adds cleanup on one class (the review's json-c
  `put2_idx` shape: drop on the failure class, so the caller relinquishes on
  both) is reached only by ordinary W4 over a body that `if`-tests the call.
  No test pins its account. It is a harness probe below.

**Checker rule.**

- C1. The preconditions of the next call are checked against each reachable
  predecessor state separately. Identities are substituted once, at the
  binding. A summary that joined the predecessor states is never checked in
  their place.
- C2. A wrapper's account is the composition, class by class, of the callee's
  account and the wrapper's own effects on that class. Each composed class
  is validated on the wrapper body restricted to it (rule 12s's device, in
  general form). A class that does not validate publishes nothing.
- C3. Two effects compose only when they agree on every shared identity, or
  when the checker establishes the disjointness of their identities. Accepting
  the clause syntax for both does not establish either.
- C4. **Equal live counts cannot substitute for identity agreement.** A duty
  is discharged per (identity, generation). A count (counted users, a counter
  decrement, a ring membership, a live total) is an obligation of its own,
  never a witness for an identity's disposition. Releasing one allocation and
  leaking another of equal size is not balanced.

## 4. Evidence

**Information content.** The property; the callee's contract identity (the
declaration's file and pin, an inferred summary and its unit, or an imported
home and its link identity) and its standing; the source and build identity;
link assumptions; premises; residual obligations. Each fact is labelled by
how it was obtained.

**Existing mechanisms.**

| Content | Where it is today |
|---|---|
| Per-row consulted contracts | `contract_dependencies` (rule 13f, C06.5): `declarations`, `held`, `withdrawn`, `summaries` (in-unit W4), `null_premises` |
| Per-clause standing | `body_standing` (rule 13i, `contract_clause_standing.rs`, `QCore.BodyClauseStanding`): validated, partly validated, held, declared assumption |
| Rule-package premises and open obligations | ARM-OBLIGATIONS (`arm_obligations.rs`, rules 13f and 37, `QCore.ArmObligations`): the row's `rule_obligations`, folded into its verdict assumptions |
| Refuted declarations | Rule 10g (two-phase refutation table, cross-unit) |
| Import identities | Rule 4c: home raw/marked/preprocessed source, request and environment digests as independently expected identities; link-map digest as `cross-unit-link-resolution:` assumption (`report_components.rs`) |
| Runtime observations | C07.2 *Fact provenance*: model-derived, recorded runtime and caller-supplied facts are distinct; an observation `Checked` is never a static `Safe` |
| Pins | C06.2 revision modes; provider `contract-inventory.lock` |

**Missing.**

- The import has no slot for a rule-package obligation, so a home row that
  carries one is not exported (`legacy_cross_unit.rs`, the
  `rule_obligations.is_empty()` test; follow-up
  ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS; card CROSS-UNIT-OBLIGATION-CARRY,
  in flight).
- `contract_dependencies` has no partition for an imported summary. The
  import is visible only as the run-level link digest and the trust
  context's home identities.
- Declared-contract premises are not per row (follow-up
  AUDIT-ROW-ASSUMPTIONS-UNRECORDED).
- Imported-home chains (multi-hop) are refused (rule 4c, S3 text).

**Checker rule.**

- V1. Every account names its property, its callee's contract identity and
  standing, its premises (named premises, rule-package premises,
  P-BORROW-FRAME where F4 used it, trust boundary 28's faithful extraction)
  and its residual obligations.
- V2. **Body-derived facts, imported assumptions and runtime observations
  stay distinct.** The classes are: validated in this run by a named rule;
  declared assumption; imported (carrying its home and link identity);
  runtime-observed (C07). No fact changes class on the way through an
  account. A runtime observation never discharges a static obligation, and
  an imported summary is never reported as validated in the caller's run.
- V3. **At import, each premise is replayed or explicitly carried.** Rule 4c
  replays the home's W4 summary at certificate issue and check. Any premise
  the replay does not re-establish is carried into the caller's row as that
  row's premise. A premise that is neither replayed nor carried withholds
  the import. A stale home, a mismatched link identity, a refuted body or a
  changed refutation table withholds or withdraws the caller's result (rules
  4c, 10g, 40).

## 5. Publication

**Information content.** Per-property, per-call evidence, published even
where the containing function stays `Unknown`.

**Existing mechanisms.** The row is the §L21.2 join over provenance-keyed
components (`qcore-schemas/src/composition.rs`, `Contribution::derive`;
`QCore.VerdictSemigroup`; C11.3 keeps every contributor record). Partial
evidence is already published in three places without changing a verdict:
`contract_dependencies` and `body_standing` (C06.5: "stripping them leaves
verdicts byte-for-byte unchanged"), and the W43 lifecycle legs (outstanding
legs per row).

**Missing.** No route publishes the account itself. The report join operates
on rows. It cannot produce the intermediate state needed to compose two C
calls, and it should not: composition happens in the analysis (section 3).

**Checker rule.**

- P1. A published account is evidence. Publishing it, or removing it, leaves
  every verdict byte-for-byte unchanged.
- P2. Accounts of calls inside an `Unknown` function are published per
  property and per call. They never raise the containing row.
- P3. A row's verdict stays the §L21.2 join of its components. No reader
  derives a row from accounts.

## Acceptance harness

The review's acceptance cases (the [report](../reports/call-boundary-relation-design/README.md#gap-map)
maps each to its state) are measured by comparing two audit reports. Both
reports come from one evaluation profile at one source revision: the base
analyser and the tip analyser.

**Populations.**

1. *Corpus rows.* Named rows of a live profile's report
   (`contract/evaluations/<profile>/`: `eight-home`, `fluent-bit-system`, or
   the opt-in current route at Fluent Bit `046accf6`). For example,
   `flb_task_running_print` (`src/flb_task.c`), the CTraces span setters and
   the cJSON `add_item_to_object` callers.
2. *Synthetic controls.* Small C fixtures analysed by the same binary under
   the same contracts, written to the same row shape. They carry the
   one-change negative controls the review ran in ATS: transfer reversed,
   cleanup removed, guard spanning both classes, result reassigned before the
   test, equal-size leak beside a release.

**Fixture layout** (created by card CALL-BOUNDARY-ACCEPTANCE-HARNESS for
cases 1 and 2; [report](../reports/call-boundary-acceptance-harness/README.md)):

```text
contract/acceptance/call-boundary/
  manifest.json                    quirin-call-boundary-acceptance/1, the fixture population;
                                   source_revision is the fixtures' digest (below)
  corpus/<profile>.json            the named corpus rows of one live profile
  fixtures/<case>/<variant>.c      synthetic controls, one `caller` each; LLP64 rules
                                   (docs/development/windows-types.md): __SIZE_TYPE__,
                                   no hosted header, no plain long, no pinned line numbers
  fixtures/<case>/*.h              the prototypes the variants share
  fixtures/<case>/contracts.qv     the declarations under test: copies of the production
                                   or test declarations bound by name (revision flexible),
                                   checked against their sources by the Python test
  fixtures/<case>/route.json       the contracts-only route's selection (providers and/or
                                   contract_manifest)
  fixtures/<case>/link-map.json    cross-unit variants only (rule 4c / 40 inputs; none yet)
```

The fixtures run through `quirin-audit contracts` (no build), one route call
per case directory, with the manifest's directory as the source root, so a
fixture row's `file` is `fixtures/<case>/<variant>.c`.
`call_boundary_acceptance.py record` merges the rows into one compact report
whose `source_revision` is `fixtures-sha256:<digest>`, a digest of every
fixture file, so a recorded report is bound to the bytes it was taken from,
and whose `acceptance_root` names the manifest's directory. `call_boundary_acceptance.py extract` keeps a full live
report's named rows (every occurrence of a named function, so occurrence
numbers hold) with the report's own `source_revision`. A row's `occurrence`
counts that function's rows of that file in report order across every unit,
since a file two compile tasks build is two units of one report
(fluent-bit-system's `src/flb_task.c`).

**Manifest** (`quirin-call-boundary-acceptance/1`). Top-level keys are
exactly `schema`, `profile`, `source_revision`, `cases` and
`equivalence_groups`. A case has `id`, `case` (`1`–`4` or `holdout`), `kind`
and `row` (`{file, function, occurrence}`, the key the existing `moved.py`
scripts use), plus optional `reason`, `postconditions` and `assumptions`.
`kind` is one of:

- `positive`: expected `Safe`;
- `invalid-control`: must not be `Safe`;
- `abstention`: expected `Unknown` or `Pending`, with `reason` a substring
  of one of its leaves.

A postcondition is `{callee, line?, class, result?, duties}`, with `duties`
mapping a callee formal to its disposition. An equivalence group lists at
least two members, each `{case, callee, formal_map}`. `formal_map` renames
each member's callee formals to shared labels, so a direct call, a local
wrapper and a cross-unit wrapper compare at identity level.

**Row field the harness reads** (`call_boundaries`, proposed; written by
follow-up CALL-BOUNDARY-ACCOUNT-RECORD under P1): a list of
`{callee, line, exits: [{class, result, duties}], evidence: {...}}` per row.
The existing fields `status`, `diagnostics`, `rule_obligations`,
`contract_dependencies` and `null_premises` are read as they are.

**Measures** (`scripts/call_boundary_acceptance.py --manifest M --base B
--tip T`, result `quirin-call-boundary-acceptance-result/1`):

| Measure | Definition |
|---|---|
| Matched postconditions | Per stated postcondition, `matched` (an account of that callee has an exit of that class with exactly those duties), `unmatched`, or `unavailable` (the row carries no accounts). Unavailable is never counted as matched |
| Preserved assumptions | For a tip-`Safe` case row, the stated assumptions plus every premise the base-`Safe` row carried (`rule:`, `declaration:`, `null:`). A missing one is `lost` and fails the run. A card that discharges a premise says so in its report, and the integrator reviews the loss |
| False Safe on invalid controls | An `invalid-control` row that is `Safe` at the tip. Any one fails the run |
| Correct abstentions | An `abstention` row that is `Unknown` or `Pending` with its stated reason. A provisional `Unsafe` there is incorrect, not a finding |
| Row transitions | `base -> tip` status moves over the case rows, at the manifest's profile and source revision. Both reports must state that revision (`source_revision` or `fluent_bit_revision`), or the run fails |
| Wrapper equivalence | Per group, `equivalent` only when every member has the same tip status, the same canonical per-class duties for its callee, and no member drops a premise another carries. A group of two `Safe` rows with different duties or evidence `differs`. A group with any member lacking accounts is `unavailable` |

Exit 0 means no false Safe, no lost assumption, no missing row and a fixed
revision. Exit 1 means one of those failed. Exit 2 means ill-formed input.
The run reports every `Unknown` and `Pending` case row in its population.
Positives that stay below `Safe` are measured, not failures. The run lists
every `Unknown` and `Pending` case row with its leaves (`unresolved`), and
says why postconditions and equivalence are not measured while no row
carries `call_boundaries` (`accounts`).

The recorded base/tip runs (fixtures, opt-in current, fluent-bit-system) are
committed under the harness card's report (`run/`), and
`scripts/tests/test_call_boundary_acceptance.py` re-reads them in the Python
suite: each comparison must exit 0 and reproduce its committed result and
table, and the fixture manifest must name the fixtures' current digest. The
test does not rerun the analyser; a card that can move a case row records a
new run (`record`, `extract`, then the comparison). The account record is
follow-up CALL-BOUNDARY-ACCOUNT-RECORD.
