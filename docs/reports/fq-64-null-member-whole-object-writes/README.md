# FQ-64: NULL-MEMBER-WHOLE-OBJECT-WRITES

Card **FQ-64**, follow-up `NULL-MEMBER-WHOLE-OBJECT-WRITES` (recorded by
NULL-MEMBER-INVARIANT-SCOPE; triage FT-3, effort S, gateway). Base
`04699617c`, branch `card/fq-64-null-member-whole-object-writes`. Commits:
implementation `e4fdd84d7`, prediction `c00c4b430`, records (this report).

## Increment paragraph

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).

## The gap, re-checked at base

The follow-up was still open at `04699617c`. `walk.rs` recorded a struct
assignment of a `struct TAG` lvalue and a typed `memset`/`memcpy`/
`memmove`/`bzero` only through `stable_fields_of`, so only for rule 14x's
stable members (`stable_stores`, kind `whole-object`). Rule 14t's
`member_store` was called only for assignments, compound updates and
initializer lists. A struct copy or fill of an existing object therefore
left a declared member's standing untouched, covered only by its
`construction` premise. The test
`every_store_to_a_stable_member_is_recorded_by_kind` asserted that
`member_stores` stayed empty for such writes. Writes through an untyped
pointer were recorded nowhere.

## What changed

Rule 14t's store check now records the whole-object writes it can attribute,
as rule 14x does:

- **Struct assignment.** `*s = *t`, `x = *t` and the like, where the lvalue
  is a `struct TAG` (through typedefs) carrying a declared member in force,
  record one `member_stores` entry per such member, kind `whole-object`.
- **Fill or copy.** The callee is one of `is_object_fill`'s names
  (`memset`, `memcpy`, `memmove`, `bzero`, `explicit_bzero` and the
  builtins). The destination is read along its whole cast chain: every
  pointer type of the chain whose pointee is such a record attributes the
  write. So `memcpy((struct S *)p, ...)` is attributed. At base, rule 14x
  stripped every cast and read only the innermost type, so it missed this
  form; it now reads the same chain (a fail-closed widening).
- **Never proved.** A whole-object store's outcome is always `candidate`
  (source `a whole-object write`). The fold counts any `whole-object` store
  as failed, whatever its recorded outcome. So one such store withdraws the
  declaration for the run, and every row resting on `member:TAG.FIELD` is
  demoted by the existing rule 14w cascade.
- **Untyped writes are sized.** A fill or copy is sized when its
  destination names no record at any cast and its innermost pointee is
  `void` or a character type (typedefs resolved). A member or element
  sub-object (`p->buf`, `a[i]`, `&p->m`) is not sized. Such writes are
  recorded only in units that complete a record carrying a declared or
  stable member in force. They go into the unit's
  `untyped_whole_object_writes` and the fold's section of the same name
  (count, units, by callee, by destination type, 50 sites). They decide
  nothing, and the declaration stays premised (`construction` for 14t,
  `whole-object` for 14x).
- **Bytes kept.** A `MemberStore`'s new `kind` is serialised only for
  `whole-object`. The member record's `whole_object_stores` is written only
  when non-zero. The fold's `untyped_whole_object_writes` section is written
  only when some unit sized a write. The unit report's field is skipped when
  empty. A run with no such write writes the bytes it wrote before.

### File by file

- `crates/qcore-c-gateway/src/null_deref/walk.rs`
  - `MemberStore.kind`; `member_store` takes a kind and forces `candidate`
    for `whole-object`.
  - `declared_fields_of`, the rule 14t counterpart of `stable_fields_of`.
  - The struct-assignment branch of `store`.
  - The fill handler reads the cast chain and records stable, declared and
    untyped writes.
  - `UntypedWrite`, `sizes_untyped_writes`, the `WHOLE_OBJECT` constant.
  - `strip` is now `pub(super)`.
- `crates/qcore-c-gateway/src/null_deref/scope.rs`: `is_untyped_pointee`
  and `is_sub_object`.
- `crates/qcore-c-gateway/src/null_deref.rs`: `NullUnitReport.untyped_whole_object_writes`
  (skipped when empty) and its plumbing through `Analysed` and `Pass`.
- `crates/qcore-audit/src/null_member_scope_fold.rs`
  - `store_counts` extracts the per-store count from `tally`. It preserves
    behaviour for the kinds at base. The one change is that a `whole-object`
    store fails whatever its outcome; at base the walk already recorded
    every one as a `candidate`.
  - A declared member's failure record names `kind` for a whole-object
    write.
  - `untyped_writes` builds the sized section.
  - Three tests: the vector binding, the withdrawal and demotion, and the
    sizing that moves nothing.
- `crates/qcore-audit/src/null_fold.rs`: `whole_object_stores` on a member
  record (when non-zero) and the `untyped_whole_object_writes` section
  (when present).
- `crates/qcore-audit/src/linker_parity.rs`: its `decision_vectors` test
  module is now `pub(crate)`, so the new binding reuses it (clippy's
  `duplicate_mod`). This is a visibility change only.
- `crates/qcore-audit/tests/vectors/null_member_whole_object.vectors.json`
  (new, 60 rows): every clause, kind, outcome and reliance, single-sourced.
- `crates/qcore-c-gateway/tests/null_member_whole_object.rs` (new, 5 tests;
  see Controls).
- `proof/QCore/NullMemberWholeObject.lean`,
  `proof/AuditNullMemberWholeObject.lean` (new), and the generated
  `proof/QCore/Vectors/NullMemberWholeObjectVectors.lean`, `proof/QCore.lean`.
- `docs/agents/rules/14t.md` and `14x.md` (amended in place), the generated
  `docs/agents/gateway.md` and `README.md`, and
  `docs/QCORE_CONTRACT_SPEC_r0_3.md`'s rule 14t row.

## Lean

`QCore.NullMemberWholeObject` models `store_counts` (`count`: clause, kind,
outcome, reliance ↦ not examined, kept or failed) over `QCore.NullTriage`'s
member trace model and `QCore.NullMemberScope`'s standing. It has 14
theorems and `store_vectors_hold`, audited by
`proof/AuditNullMemberWholeObject.lean`. Every theorem depends on
`propext`, or on `propext` and `Quot.sound`; there is no placeholder and no
project axiom.

- `a_whole_object_write_fails`, `a_whole_object_write_is_never_kept`: for
  either clause, whatever the outcome or reliance.
- `a_member_store_is_examined`, `a_member_initializer_is_examined`,
  `a_stable_initializer_is_not_examined`: rule 14t keeps checking
  initializer lists; only rule 14x exempts them.
- `a_kept_store_is_discharged`: a kept store is not whole-object, is
  discharged and relies on nothing withdrawn.
- `failed_count_pos_of_whole_object`,
  `a_whole_object_write_withdraws_a_member` (through
  `NullTriage.memberStanding`), `..._a_stable_member` (through
  `NullMemberScope.stableStanding`).
- `more_stores_never_unwithdraw`: recording more stores never lowers the
  failed count.
- `a_whole_object_write_is_an_unproved_store`,
  `a_whole_object_write_can_null_the_member`: in the member trace model a
  whole-object write is `.store false`, and a later read may see NULL.
- `kept_events_are_proved`, `kept_stores_give_the_invariant`: a list of
  recorded stores none of which fails is a trace for which
  `NullTriage.member_invariant_holds` gives every read non-null.

The demotion of a row resting on a withdrawn declaration is the existing
`QCore.NullTriage.a_withdrawn_dependency_is_never_safe`.

## Controls

`crates/qcore-c-gateway/tests/null_member_whole_object.rs`, each on a real
Clang AST:

| Test | Shape | Result |
| --- | --- | --- |
| `attributable_whole_object_writes_are_examined_and_never_proved` | `*s = *t` after a test of `t->next`; `memset` of an `S_t *`; `memcpy((struct S *)p, ...)`; `x = *t` into a local | each a `member_stores` entry, `whole-object`, `candidate`; serialised `kind`; nothing sized |
| `other_writes_are_not_whole_object_stores` | `s->next = s`; `memset` of a `struct Other *`; of `s->name`; of `&s->a`; a pointer store | only the assignment (`proved`, no `kind` in its JSON); nothing sized |
| `without_a_declaration_nothing_is_recorded` | a struct copy and a `void *` fill, no declaration | no store, nothing sized |
| `untyped_writes_are_sized_and_decide_nothing` | `memset(void *)`, `memcpy(unsigned char *)` | sized (callee and type), no store; the reader keeps `member:S.next` |
| `a_cast_destination_is_attributed_for_a_stable_member` | rule 14x: `memset((struct S *)p, ...)` vs `memset(p, ...)` | the cast is a stable `whole-object` store; the uncast fill is sized |

The fold tests are in `null_member_scope_fold.rs`.
`a_whole_object_write_withdraws_a_declared_member_and_demotes_its_row`
checks that a proved assignment plus one whole-object write give the
standing `withdrawn`, 2 examined, 1 not proved, `whole_object_stores` 1, a
failure of kind `whole-object`, and a Safe row on `member:T.owner` moved to
Unknown. Without the write the record is `partly-validated`, it has no
`whole_object_stores` key, and the row stays Safe.
`untyped_writes_are_sized_and_move_nothing` and
`null_member_whole_object_decision_vectors_hold` bind all 60 rows to both
`store_counts` and `tally`.

Existing suites run unchanged: `null_member_invariant_scope` (8),
`null_candidate_triage` (15), `null_member_premise` (3) and
`null_triage_unresolved_paths`. `an_initializer_omitting_a_declared_member_stores_null`
now also records the `*out = s` copy as a whole-object store, and its
assertion (some unproved store) still holds.

**Adversarial enrolment.** None. `adversarial_never_safe.json` drives
custody verdicts of one unit. This card's never-Safe shape is a null
property row demoted by the run fold, so the corpus cannot state it. Rule
14t is in the legacy baseline, and no new rule id is added. The fold test
above is that shape's control.

## Measurement

MEASUREMENT

## What stays open

- **Enclosing objects** (registered, `NULL-MEMBER-ENCLOSING-OBJECT-WRITES`).
  A struct copy or fill of a record that holds a `struct TAG` by value, such
  as `struct outer { struct TAG inner; }` written whole, is neither
  attributed nor sized. The walk's `Unit.records` keeps each record's field
  names but not their types, so it cannot see the nesting. Both
  declarations stay premised for it (`construction`, `whole-object`).
- **Untyped writes** stay a premise, as the follow-up's discharge allows
  ("sized"). Attributing them needs an alias reading of the destination,
  which this walk does not have.

## Files likely to conflict

`crates/qcore-c-gateway/src/null_deref/walk.rs`, `null_deref.rs`,
`null_deref/scope.rs`, `crates/qcore-audit/src/null_member_scope_fold.rs`,
`null_fold.rs` and `linker_parity.rs` (one word). The generated
`proof/QCore.lean`, `docs/agents/gateway.md`, `docs/agents/README.md` and
`docs/reports/INDEX.md`. `docs/QCORE_CONTRACT_SPEC_r0_3.md` (one table
row).

## Gate

GATE
