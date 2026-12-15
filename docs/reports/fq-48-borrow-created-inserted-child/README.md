# FQ-48: BORROW-CREATED-INSERTED-CHILD

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-48, follow-up `BORROW-CREATED-INSERTED-CHILD` (effort S,
area gateway, triaged by FT-3). Base `24d4db098`. Fluent Bit 046accf6,
1a9b0d532 and 66910c10 (prepared checkouts under `private/`, read only).

**Increment.** Gateway rule 13a's body check for a
`resource_return_borrowed_from` declaration now admits two more
provenances of a returned child. A **fetched child** is the result of a
call whose own declaration in force returns a child borrowed from a
non-null actual reached from the parent (`cfl_kvlist_fetch`). A **created
and inserted child** is a local assigned from a call and handed to a
parent-reached container by a custody-taking insert (contract spec C04.14
shape (a), a C04.13 disposition) tested at once. On the edge that falls
through that test, the disposition must select one class that consumes the
child and borrows the container. Every failure statement must exit
returning NULL. The child may be named nowhere else except as a
declarator, an assignment target or a whole `return`. With the check in
place, `quirin-provider-cmetrics` declares
`get_or_create_external_metadata_kvlist` as
`resource_return_borrowed_from(root, nullable)`, pinned at the three
revisions. Lean: `QCore.BorrowInsertedChild` (14 theorems and 2 vector
tables, bound to Rust through one vectors file). Each borrowed-result check
of a unit now also runs against the environment with the unit's earlier
withdrawals applied, repeated to a fixpoint, so a body never rests on a
declaration its own unit withdrew.

## 1. Check before building

- `git log --oneline 24d4db098 --grep BORROW-CREATED-INSERTED-CHILD`: empty.
- The matrix entry's first half stands: `cfl_kvlist_fetch` is declared
  `resource_return_borrowed_from(list, nullable)` in quirin-provider-cfl
  `cfl/sds_lifetime.qv`, and `cfl_kvlist_insert_kvlist` carries the
  disposition `eq 0` consumed / `ne 0` owned for `value` (same module).
- Rule 13a (`legacy_slot_move_borrow.rs`, `valid_locals`,
  `borrowed_validated`) admitted only member reads and a call result stored
  into a member (`stored_into`). Neither covers the fetched variant's
  `data.as_kvlist` nor the inserted list. No provider declared
  `get_or_create_external_metadata_kvlist`. The follow-up was open as
  written.
- The follow-up text says "rule 12s" for the insert. The insert itself is a
  C04.13 return-code disposition (rule 11r's vocabulary), the custody-taking
  insert of C04.14 shape (a). Rule 12s is the forwarding rule over such
  dispositions. The check reads the disposition itself.

## 2. The rule (gateway rule 13a, amended)

`crates/qcore-c-gateway/src/legacy_slot_move_borrow.rs`:

- `borrowed_call`: a whole call whose callee's declaration in force (the
  function map, `ResourceContracts::contract`) has a `Derived { extent:
  Borrowed, parameter: i }` result, the arity equal and the `i`-th actual
  reached from the valid names and not a null constant. It is admitted both
  as an assignment site of a local and as a `return` expression.
- `inserted_child` / `inserted_child_regions`: for the assignment
  `name = CALL(...)` (a whole statement; `name` alone or a declarator
  `TYPE ... * name`):
  1. any null guards `if (!name)`, `if (name == NULL)` or
     `if (NULL == name)`, each governing a statement that `exits_null`;
  2. then either `R = INSERT(ARGS);` tested by the next statement
     `if (R OP K) S`, or `if (INSERT(ARGS) OP K) S`. `S` must exit NULL and
     no `else` may follow;
  3. `INSERT`'s disposition (`relational_contract`), through
     `select(!(R OP K))`, must give one contract with `Consumed` at the
     position where `name` is the whole actual and `Borrowed` at the one
     other actual reached from the valid names, the container. `name` is in
     no other actual, and a second reached actual refuses;
  4. `mentions_confined`: every mention of `name` outside the guard tests,
     the guard and failure statements and the insert call is its
     declarator (`declarator`), an assignment's left-hand side, or
     `return name ;`.
- `exits_null`: no `goto`, `break`, `continue`, `case`, `default` or `:`;
  every `return` returns a null constant; the last top-level statement is
  such a `return`, so a conditional last return refuses.
- `settle`: the borrowed-result checks run against the unit's environment
  with every withdrawal so far applied (the slot and out-slot withdrawals
  included). They repeat until no new withdrawal is added. The environment
  is cloned only when something is withdrawn. The out-slot check
  (`out_validated`) is unchanged (`valid_locals(.., None)`).

Fail-closed points: an uncontracted or withdrawn insert or fetch, a
disposition whose classes disagree on the fall-through edge (for example
`if (r < 0)` over `eq 0` / `ne 0`), a success class that leaves the child
with the caller, an unreached or ambiguous container, a failure statement
that may fall through, return the child, return conditionally or jump, a
null guard that may fall through, a statement between the creation and
the insert or between the insert and its test, and any other mention of
the child (a release, a copy, an actual) on the success path. Each of these
keeps the declaration withdrawn in its defining unit. Structural, like the
rest of rule 13a: the declarations it rests on stay declared assumptions.
A mutation of the parent through another path before the return is not
examined, as for member reads.

Rule text: `docs/agents/rules/13a.md` (amendment paragraph), regenerated
into `docs/agents/gateway.md`; contract spec C04.3.4 "Structural body
validation" gains one paragraph.

## 3. Lean parity

`proof/QCore/BorrowInsertedChild.lean`, audited by
`proof/AuditBorrowInsertedChild.lean` (18 `#print axioms`; standard axioms
only, no `sorry`, no project axiom):

| theorem | states |
| --- | --- |
| `borrowed_call_admitted_iff` | a fetched child is admitted iff borrowed from the base position, the base the parent or a member read |
| `a_call_not_borrowed_from_the_base_is_refused` | an owned, uncontracted or other-position result refuses |
| `an_unreached_or_null_base_is_refused` | an unreached or NULL base refuses |
| `a_withdrawn_callee_admits_nothing` | a callee withdrawn in the unit (uncontracted) admits nothing |
| `inserted_admitted_iff` | the inserted child is admitted iff consumed on success, unique container, failure exits NULL, guard not falling through, mentions confined |
| `a_failure_path_not_exiting_null_is_refused` | a failure statement returning the child, falling through, conditional or jumping refuses |
| `an_insert_not_consuming_on_success_is_refused` | owned on success, undecided or no disposition refuses |
| `an_unreached_or_ambiguous_container_is_refused` | no container or two refuse |
| `a_child_used_after_the_insert_is_refused` | a release or copy on the success path refuses |
| `a_null_guard_falling_through_is_refused` | a null guard that may fall through refuses |
| `a_site_with_no_admission_is_refused` | a site no admission covers refuses |
| `a_refused_site_withdraws_the_declaration` | one refused site withdraws the declaration |
| `a_body_without_return_withdraws_the_declaration` | no return withdraws |
| `the_measured_shape_stands` | the measured body's three sites stand |

Binding: `crates/qcore-c-gateway/tests/vectors/borrow_inserted_child.vectors.json`
(decision-vectors/1; `borrowed_call_admitted` 16 rows, the full product,
and `inserted_child_admitted` 16 rows, each fact varied from the measured
shape). `scripts/gen_decision_vectors.py` generates
`proof/QCore/Vectors/BorrowInsertedChildVectors.lean`, and
`tests/unit/borrow_inserted_child.rs` spells each row as a body and runs
it through the real `borrowed_validated`.

## 4. Controls

- Unit (`tests/unit/borrow_inserted_child.rs`, in the crate's lib tests):
  the vector binding; the measured body with `NULL` raw and expanded
  (validates), without the declarations it rests on, or with another
  formal as parent (refused); `result == -1` as the failure test (the
  fall-through edge `!= -1` meets both classes: refused); the insert tested
  in its own condition (validates) and the negated test (refused); a
  release on a later branch, a statement between creation and insert,
  between insert and test, and an `else` on the failure test (each
  refused). The existing 13a unit tests are unchanged in meaning (they pass
  an empty environment).
- Route G (`tests/slot_move_interior_borrow/external_metadata_kvlist.rs`,
  a module of the existing suite so no new test target): the production
  cmetrics and CFL modules over the pinned body and its callers, 14 cases
  joined to the suite's one verdict-lock session
  (`locks/slot_move_interior_borrow.verdicts.lock`), plus a
  contract-loader structure test. Results in §5.

## 5. Verdict movement

Route G, `locks/slot_move_interior_borrow.verdicts.lock` (9 → 23 cases; the
9 existing cases unchanged byte for byte). Base = the cmetrics module
before this card's block, tip = with it; both over the production
`cfl/sds_lifetime.qv`.

| case | entry | verdict | leaves |
| --- | --- | --- | --- |
| `external_metadata_caller_read_base` | caller | Unknown | uncontracted `get_or_create_external_metadata_kvlist` |
| `external_metadata_caller_read_tip` | caller | **Safe** | none |
| `external_metadata_pinned_body_keeps_declaration` | caller (pinned body in the unit) | **Safe** | none: rule 13a keeps the declaration |
| `external_metadata_failure_returns_child_withdraws` | caller | Unknown | uncontracted (withdrawn) |
| `external_metadata_failure_falls_through_withdraws` | caller | Unknown | uncontracted (withdrawn) |
| `external_metadata_not_inserted_withdraws` | caller | Unknown | uncontracted (withdrawn) |
| `external_metadata_released_after_insert_withdraws` | caller | Unknown | uncontracted (withdrawn) |
| `external_metadata_release_borrowed_child_refused` | caller | Unknown | `UnknownAlias otlp` (refused, never accused) |
| `external_metadata_use_after_root_release_refused` | caller | Unknown | `interior-borrow-ended` |
| `external_metadata_owned_root_released_last` | caller | Unknown | `interior-borrow-ended` on `otlp` and `ok` |
| `external_metadata_chain_base` | chain | Unknown | uncontracted |
| `external_metadata_chain_tip` | chain | Unknown | `interior-borrow-ended` on `otlp`; nested whole-call return |
| `external_metadata_pinned_body_chain` | chain | Unknown | the same |
| `external_metadata_pinned_body_itself` | the body | Unknown | `UnknownAlias entry_kvlist`, nullable resource at a non-null position |

Every mutant of the body withdraws the declaration in its unit, and no
case is accused. The chain shape, which is
`get_or_create_metric_metadata_context`'s, stays Unknown. A borrowed-result
call whose parent actual is itself a borrow ends that borrow (rule 12y reads
the call as a mutation of `otlp`'s parent), and a whole-call return of a
borrowed result is unmodelled. These are caller-side (rule 12y) precision
gaps, registered as `BORROW-NESTED-CHILD-CALL` (§7). So is the owned-root
case, where `cfl_kvlist_fetch(otlp, …)` ends `otlp`.

Corpus and system routes were not measured: the brief named the audit
queue busy and asked for a unit-level reproduction. A defining unit whose
borrowed-result declaration was withdrawn only because the check could not
read a forwarded borrowed call may now keep it. A static census over
046accf6 (`private/fq48/census*.log`, a temporary test not committed, raw
sources, so macros unexpanded) is recorded in §7.

## 6. Pins and provider records

- `providers/quirin-provider-cmetrics/contracts/cmetrics/context_lifetime.qv`:
  the declaration, with the body read and the NOT CLAIMED list.
- `quirin-plugin.json`: the function bound to `checkers/cmetrics-check`
  (`contracts.py sync` refuses an unbound declaration).
- `quirin-audit pin --source-root <tree> --load-path
  providers/user-crates-load-path.json --crate quirin-provider-cmetrics
  --function get_or_create_external_metadata_kvlist` at 046accf6,
  1a9b0d532 and 66910c10 (exit 0 each; 102 pinned, 0 flexible). One
  entry is added, reviewed at the three revisions. Its sites are the three
  definitions: `cmt_decode_opentelemetry.c` and `ctraces/tests/decoding.c`
  (same declaration digest) and the `static` one in
  `flb_opentelemetry_metrics.c`. All three have the same body digest
  `dfe23b23…`. 26af7778, the lock set's tie, has no checkout on this host,
  so no identity is recorded at it, as for FQ-15 and FQ-16.
- `providers/contracts.py sync` regenerated `contracts.json`,
  `quirin-provider-settings.json` and
  `contract/profiles/cmetrics-counter/source-contracts.json` (the crate
  manifest digest). `providers/contracts.py check` exits 0.

## 7. Open

- `BORROW-NESTED-CHILD-CALL` (registered): a borrowed-result call whose
  parent actual is itself a live borrow (`get_or_create_…(otlp, …)`,
  `cfl_kvlist_fetch(otlp, …)`) ends that borrow at the call, and
  `return get_or_create_…(metrics, name);` is an unmodelled return. Both
  keep the measured chain (`get_or_create_metric_metadata_context`,
  `get_or_create_data_point_metadata_context` and the two
  `flb_opentelemetry_metrics.c` twins) Unknown although every declaration
  stands.
- Route measurement of the declaration and the widened check (corpus,
  system, opt-in current) is left to the integrator's landing gate. Its
  expected effect, from the census: of the 58 borrowed-result declarations in force, 57
  bodies are defined in tracked 046accf6 sources (raw sources, each unit
  through `settle`, so with the withdrawal fixpoint). 15 kept their
  declaration before and after and 34 lose it both times. None that kept
  it now loses it. 8 that lost it now keep it:
  `flb_config_prop_get`, `flb_filter_get_property`,
  `flb_input_get_property`, `flb_output_get_property` and
  `flb_processor_instance_get_property` (each a `return` of a declared
  borrowed lookup over the parent or `&parent->m`), and
  `copy_msgpack_array_to_mutable`, `copy_msgpack_map_to_mutable` and
  `flb_json_mut_strncpy` (over borrowed constructors). Without the fixpoint
  `flb_kv_item_create` would be a ninth, but its callee
  `flb_kv_item_create_len` is withdrawn in `flb_kv.c`. Each of the eight
  declarations already stands in every other unit, so the move only makes
  the defining unit agree with the rest. Rows of those eight units may move,
  and the landing route measurement attributes them.

## 8. Findings

- The `static` definition in `flb_opentelemetry_metrics.c` shares the
  external name, so the name-keyed declaration also reaches it in that
  unit. Rule 13a validates it there too, and the pin lists it as a site.
- The structural check, old and new, does not examine a mutation of the
  parent through another path between the provenance and the return. The
  new admission confines the child's own mentions only. This is the same
  boundary as the member-read admission; no new follow-up is registered
  for it, since the caller side (rule 12y) ends a borrow at such a
  mutation.

## 9. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_slot_move_borrow.rs`,
`crates/qcore-c-gateway/tests/locks/slot_move_interior_borrow.verdicts.lock`,
`crates/qcore-c-gateway/tests/slot_move_interior_borrow.rs`,
`providers/quirin-provider-cmetrics/{contracts.lock,contracts.json,quirin-plugin.json,quirin-provider-settings.json}`,
`contract/profiles/cmetrics-counter/source-contracts.json`,
`docs/agents/rules/13a.md` (generated `docs/agents/gateway.md`),
`docs/QCORE_CONTRACT_SPEC_r0_3.md`, and the generated `proof/QCore.lean`.
On a conflict in the cmetrics locks, rerun `contracts.py sync` and re-pin.

## 10. Gates

Scoped card gate at `7e287011d` (`gate_scope.py --base 24d4db098 --out
private/gate`), 14 steps, exit 0; record `private/gate/gate.json`.

| step / command | exit | counts / log |
| --- | --- | --- |
| submodules, fmt, clippy | 0 | `private/gate/{submodules,fmt,clippy}.log` |
| rust-suite (scoped packages) | 0 | 777 units, 11,260 passed, 0 failed, 25 ignored; `private/gate/rust-suite.log` |
| lean (all, includes `check_lean_audits.py`) | 0 | 669 audits passed; `private/gate/lean.log` |
| python (incl. `gateway_verdicts check`) | 0 | 933 tests OK; 25 locks, 322 suites; `private/gate/python.log` |
| provider build / verify / verify-all / test / fmt / clippy | 0 | `private/gate/provider-*.log` |
| probes reevaluation_probe, reevaluation_followup | 0 | `private/fq48/gate.log` |
| targeted: `gate_lean.py --audit AuditBorrowInsertedChild.lean` | 0 | 18 axioms printed, standard only |
| targeted: lib tests `slot_move_route` | 0 | 9 passed |
| targeted: `slot_move_interior_borrow` (emission) | 0 | 43 passed; `private/fq48/smib-emit2.log` |
| `providers/contracts.py sync` / `check` | 0 / 0 | `private/fq48/sync3.log`, `check.log` |
| `quirin-audit pin` at 046accf6, 1a9b0d532, 66910c10 | 0 each | `private/fq48/pin-*.log` |
| Clippy, Linux and `x86_64-pc-windows-msvc` (`-p qcore-c-gateway --all-targets`) | 0 / 0 | `private/fq48/clippy*.log` |
| LLP64 fixture scan (four touched test files) | 0 | 0 counted |
| `apply_amendments.py --check`, `check_report_hygiene.py` | 0 / 0 | |

Census (temporary test, not committed): `private/fq48/census2.log`.
