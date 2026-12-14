# FQ-29: a nested abstract declarator is a type group (TYPE-GROUP-NESTED-DECLARATOR)

Card **FQ-29** (rolling follow-up queue, Batch G, triaged by FT-4), branch
`card/fq-29-type-group-nested-declarator`, base `7990ad584`. Discharges
`TYPE-GROUP-NESTED-DECLARATOR` (registered by TYPE-GROUP-QUALIFIED-POINTER).
Adds gateway rule [74ua](../../agents/gateway.md#constraint-74ua), amending
rule 74u's `type_group_open`, and the Lean module
`QCore.TypeGroupNestedDeclarator` with its audit.

## Increment paragraph

**FQ-29 TYPE-GROUP-NESTED-DECLARATOR** (rolling queue Batch G, base
`7990ad584`; gateway rule 74ua, amending rule 74u's `type_group_open`;
`QCore.TypeGroupNestedDeclarator`;
[report](../../reports/fq-29-type-group-nested-declarator/README.md)).
`cast_semantics::type_group_open` took the nearest `(` before a `)`, so a
cast group holding parentheses or brackets (`( T * ( * ) [ 4 ] )`,
`( void ( * ) ( void ) )`, `_Atomic ( T )`, `__typeof__ ( x )`, an
attribute) found its inner group, which is no type name, and family S's
readers stopped there: `* * ( T * ( * ) [ 4 ] ) p` made no base of an
untracked `p`, and `* ( T * ( * ) [ 4 ] ) q - > f` admitted a may-bind `q`
with a count of zero, the admitting direction rule 74u closed for qualifiers.
The detector now takes the matching `(`, and a group holding a parenthesis,
bracket or brace is read by `nested_type_name`: C11 6.7.7's specifier list
(words, `_Atomic ( type-name )`, a `typeof` specifier, GNU attributes) and
abstract declarator (a `pointer` with qualifiers and attributes, then a
direct declarator headed by a parenthesised non-empty declarator or, after a
`pointer`, a `[ … ]`, with balanced suffixes). A flat group keeps rule 74u's
reading, and a group that is also an expression (`( f ( x ) )`,
`( a [ 0 ] )`, `( a * ( b ) )`, `( f ( ) )`) is none. Rule 12h(4)'s count,
rule 74m's count, rule 74r's base, rule 74t's walk and the widening walks of
rules 74w, 74x and 74y only refuse more through more groups; rule 74x's cast
arm, the one reading that admits more, reads only through rule 74u's groups
(`the_arm_reads_as_before`). Unit pins move as designed
(`tests/unit/cast_semantics_nested_declarator.rs`, and two of rule 74u's gap
pins flip); end to end no verdict moves (new locked suite
`return_family_nested_declarator`, 20 cases, identical at base and tip),
because family S reads a nested group's own words as roots and refuses
them. A census of Fluent Bit 046accf6 found no such cast in a `return` of
`src/` or `plugins/`. Follow-up registered: CAST-TYPE-WORD-NESTED-DECLARATOR.

## Check before building

`git log --oneline 7990ad584 --grep TYPE-GROUP-NESTED-DECLARATOR` is empty,
the follow-up is in the acceptance matrix's `named_followups` with the text
the triage quoted, and `type_group_open` at the base still took the nearest
`(` (`crates/qcore-c-gateway/src/cast_semantics.rs`). No queue entry depends
on it. The follow-up was open.

Since the source card, four more readers call `type_group_open`, all in
`legacy_return_family.rs`: rule 74t's `accessed_through_groups`, rule 74w's
`accessed_through_arithmetic`, rule 74x's `conditional_group_access` and
`arm_roots`, and rule 74y's `subscript_index`. The source card's direction
argument covered only rules 12h(4), 74m and 74r, so each new reader is
classified in §3.

## 1. What changed, file by file

* `crates/qcore-c-gateway/src/cast_semantics.rs`.
  * `type_group_open` finds the `(` by a balanced scan back. For a group with
    no parenthesis inside, that is the nearest `(`, so every group the base
    read is read at the same `(`.
  * `type_group` dispatches. A group for which the new `nested_group` holds
    (it has a `(`, `)`, `[`, `]`, `{` or `}`) goes to the new
    `nested_type_name`. Any other group goes to `qualified_pointer_group`,
    which is rule 74u's body, moved out unchanged.
  * New: the `TYPEOF_SPECIFIERS` and `ATTRIBUTE_KEYWORDS` tables, and the
    prefix readers `after_group`, `after_attribute`, `after_specifiers`,
    `after_pointer` and `after_declarator`. They mirror the Lean functions
    one for one.
* `crates/qcore-c-gateway/src/legacy_return_family.rs`. `arm_roots` (rule
  74x) reads a cast arm only when `!nested_group(..)`, so it reads exactly
  rule 74u's groups. This is the one behavioural change outside
  `cast_semantics`, and it only keeps the base's reading.
* `proof/QCore/TypeGroupNestedDeclarator.lean` and
  `proof/AuditTypeGroupNestedDeclarator.lean` (§4). The generated
  `proof/QCore/Vectors/TypeGroupNestedDeclaratorVectors.lean` and
  `proof/QCore.lean` were regenerated.
* `crates/qcore-c-gateway/tests/vectors/type_group_nested_declarator.vectors.json`:
  the single-source vectors, 37 rows.
* `crates/qcore-c-gateway/tests/unit/cast_semantics_nested_declarator.rs`:
  the unit pins, a new module of `cast_semantics`.
* `crates/qcore-c-gateway/tests/unit/cast_semantics_type_group.rs`: rule
  74u's gap pins moved (§5).
* `crates/qcore-c-gateway/tests/return_family_nested_declarator.rs` and
  `tests/locks/return_family_nested_declarator.verdicts.lock`: the new
  end-to-end suite, locked.
* `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs`: rule 74ua is enrolled in the
  must-never-be-Safe corpus. The two cases are `nested-declarator-cast-null-root`
  and `nested-declarator-cast-conditional-arm`, and the entry point is
  `cast_semantics::type_group_open`.
* Rules: the new `docs/agents/rules/74ua.md`, and `74u.md`, whose list of
  non-groups now points to 74ua. The generated `docs/agents/gateway.md` and
  `README.md` were regenerated.

## 2. The grammar

`nested_type_name(group)` holds when the group's first token is a word and
`after_specifiers` then `after_declarator` read the whole group. The two
readers cover:

* **Specifiers.** Any number of these, in any order:
  * a word (an identifier, read as before);
  * `_Atomic ( type-name )`, whose inner type name starts with a word;
  * a `typeof` specifier over a non-empty balanced group;
  * `__attribute__ ( ( … ) )`.

  A plain word followed by `(` ends the list, and the `(` starts the
  declarator.
* **Abstract declarator.** The declarator may be empty. Its parts:
  * an optional `pointer`: `*`s, each followed by `POINTER_QUALIFIERS` and
    attributes;
  * an optional direct declarator. Its head is `( declarator )` with a
    non-empty declarator, or a `[ … ]` after a `pointer`. Any number of
    balanced `[ … ]` and `( … )` suffixes follow the head.

A brace, a mismatched closer or an unclosed group makes no group.

**No expression is read as a type.** Taking any C expression for a type name
would be unsound for rule 74x's arm (§3), and would overstate the other
readers. The grammar never reads these:

* a word directly followed by `[` or `(` (`( a [ 0 ] )`, `( f ( x ) )`,
  `( f ( ) )`);
* a `*` followed by a `( … )` that is no declarator (`( a * ( b ) )`);
* a head `( x )` whose content is no declarator, so `( a ( b ) )` and
  `( a ( ( b ) ) )` stay calls.

A group the grammar newly reads therefore holds one of these, and C reads
none of them as an expression:

* a keyword-led group (`_Atomic (`, `typeof (`, `__attribute__ (`);
* a parenthesised declarator `( * … )` or `( ( … ) )` with no operand
  inside (`*` followed only by qualifiers, `*`s and declarator groups);
* `* [`.

This is argued here, not proved (trust boundary 28). Since §3 keeps rule
74x's arm at rule 74u's groups, no reader relies on it for soundness. It
bounds only how much the other readers over-refuse.

Function types, array types and arrays of pointers (`long * [ 4 ]`) are read
too. C forbids them as cast targets, but they are type names, and reading one
only refuses more.

## 3. Each reader's direction

Each reader in family S, with what reading more groups does to it:

| reader | rule | reading more groups | Lean |
|---|---|---|---|
| `stars_before` (member/subscript count) | 12h(4) | count grows; admitted only at 0 | `count_mono`, `the_fix_only_refuses_more` |
| `stars_before` (starred count) | 74m | through count grows; admitted only at 1 with and without | as above |
| `dereferenced_through_groups` | 74r | more bases | `through_mono` |
| `accessed_through_groups` | 74t | opens more `(`; an access that followed fewer `)` follows the same ones | `opened_mono`, `accessed_mono` (over rule 74t's `closeRun_stable`) |
| `accessed_through_arithmetic` | 74w | a stop at an unread group has no access (a `)` precedes the span, and `->`/`[` after the span blocks widening), so reading on never lowers `none < base < refuse` | `walk_mono` |
| `conditional_group_access` | 74x | as 74w | `walk_mono` |
| `subscript_index` | 74y | an unread group returned `None`; reading on gives `None`, `Base` or `Unclassified` | `walk_mono` |
| `arm_roots` (cast arm) | 74x | **would admit more**: an unread cast arm is unclassified and refuses the expression | kept at rule 74u's groups: `the_arm_reads_as_before` |

Family S's admission composes these. A base only adds an obligation that the
flow check must discharge, a refusal only refuses, and no reader admits a
group's root that it refused at the base. So no `Unknown` moves to `Safe`.

## 4. Lean (`QCore.TypeGroupNestedDeclarator`)

The module imports `QCore.TypeGroupQualifiedPointer` and
`QCore.ReturnFamilyUntrackedMemberCast`. It has no placeholders and no
project axioms; the audit reports only `propext` and `Quot.sound`.

* **Model.**
  * `NTok` is the token alphabet; `proj` maps it onto rule 74u's alphabet.
  * The fuel-based prefix parser is `closeGroup`, `attrGroup`,
    `afterStars`, `pointer`, `suffixes`, `declarator`, `specs` and `nested`.
    Each is structural on its fuel.
  * `accepts` is rule 74u's `accepts` over `proj` for a `flat` group, and
    `nested` otherwise. `oldAccepts` is rule 74u's reading.
* **Theorems.**
  * `ptrs_no_other`, `specs_no_other` and `accepts_no_other` say rule 74u's
    grammar holds no other-class token. `old_is_flat` follows: a group the
    base read is flat.
  * `flat_reads_as_before`: a flat group is read exactly as rule 74u read
    it.
  * `old_le_new`: every group the base read is read.
  * Witnesses, by `decide`: `the_pointer_to_an_array_is_new`,
    `the_other_forms_are_read` (function pointer, `_Atomic ( T )`, `typeof`,
    attribute) and `an_expression_is_no_group` (call, subscript, product,
    empty call).
  * Readers, each over any alphabet and recogniser:
    * `count_mono`, `through_mono` and `the_fix_only_refuses_more` restate
      rule 74u's for rules 12h(4), 74m and 74r;
    * `opened_mono` and `accessed_mono` cover rule 74t;
    * `result_star_mono`, `stop_le_walk` and `walk_mono` cover the widening
      walks. The walk is a list of `Step`s. A `group` step continues when
      the recogniser accepts it and otherwise stops with no `*` before the
      span. A `widen` step carries its classification and the new
      follower's access. A `finish` step carries the `*` test. The token
      premise `Wf` says no widening happens after an access.
    * `armAccepts_eq_old` and `the_arm_reads_as_before`: rule 74x's arm,
      which reads through `flat && accepts`, reads exactly as at the base.
  * Instances: `nested_only_refuses_more`, `nested_keeps_74t_accesses` and
    `nested_raises_widening_walks`.
  * Readings, by `decide`: `old_misses_the_nested_group` (rule 74r's base)
    and `a_member_root_through_the_nested_group_refuses` (rule 12h(4)'s
    count, 0 at the base and 1 at the tip).
  * `no_group_is_dropped`: no vector row can read `dropped`.
* **Vectors.** `reading` gives each vector row's base and tip reading (`both`,
  `added`, `neither` or `dropped`). The generated
  `QCore.Vectors.TypeGroupNestedDeclaratorVectors` proves
  `type_group_nested_declarator_vectors_hold` and `…_vectors_count` (37 rows)
  by `decide`.

## 5. Rust binding and controls

* **Vectors.** `rule_74ua_type_group_vectors_hold` reads the JSON. For each
  row it checks two things: each token's class (`class`, mirroring `NTok`)
  equals the row's `tokens`, and the base and tip readings equal its
  `Reading`. The base reading uses a copy of the base's nearest-`(`
  `type_group_open` over `qualified_pointer_group`; the tip reading uses
  `type_group_open` over `( group )`. The test also asserts that no row
  reads `dropped`.

  The 37 rows: 3 read by both, 16 newly read, and 18 read by neither. The
  newly read rows are pointer to array, function pointer, nested pointer,
  qualified inner pointer, array of pointers, `_Atomic ( T )`, `typeof` and
  attributes. The rows read by neither are rule 74u's product and empty group, a
  call, a subscript, a product with a group,
  an empty call, a named declarator, a leading `(`, an empty `_Atomic` or
  `typeof`, unbalanced and mismatched groups, braces, a bare attribute
  keyword, a leading `*`, `a ( [ 3 ] )` and `long * ( void )`.
* **Flat groups.** `a_flat_group_reads_as_before` runs every qualifier and
  sample word against six tails. `type_group` equals
  `qualified_pointer_group`, and `type_group_open` equals the base's.
* **Matching `(`.** `the_matching_parenthesis_opens_the_group`.
* **Readers**, over rule 74r's name oracle:
  * `an_untracked_root_through_a_nested_group_is_a_base`: seven spellings
    through rules 74r, 74t, 74w and 74y, where `p` becomes a base.
  * `a_may_bind_root_counts_through_a_nested_group`: two rule 12h(4)
    spellings that now refuse.
  * `the_base_readings_are_kept`:
    * a value cast stays no dereference;
    * `* ( long * ) p` still makes `p` a base;
    * `* * ( T * ( * ) [ 4 ] ) ( char * ) p` is refused as a call at the
      base and at the tip;
    * a rule 74x arm through a nested group stays refused, while one
      through `( T * )` still yields `p`;
    * five expression-shaped groups are still no type group.
* **Checked at the base.** I restored the base reading in a scratch edit:
  `type_group` gave `false` for a nested group, and `type_group_open` took
  the nearest `(`. Logs are in the worktree's `private/base-check/`.
  * Five unit tests failed (`unit.log`): the vectors at row `r06_int_4`
    (`neither` for `added`), the matching-`(` test, the readers test, the
    member-count test, and rule 74u's flipped pin.
  * The readers test lists every row (`unit-readers.log`):
    * rule 74r's rows gave `["T"]` and `["T", "const"]`;
    * rules 74t, 74w and 74y gave `[]`;
    * the member count gave `["T", "q"]`, which the tip refuses.
  * The end-to-end suite passed unchanged (`e2e.log`).

  The source was then restored byte for byte (`cmp` clean).
* **Changed deliberately.** Rule 74u's
  `a_qualifier_list_after_each_star_is_a_type_group` held two of its card's
  registered gaps as non-groups: `long ( * )` and `_Atomic ( long ) *`. It
  also held `type_group_open` of `( _Atomic ( long ) * )` at `None`. These
  now assert the groups are read (`Some(0)`). This is a unit pin of the
  detector, not a verdict pin. The `typeGroupVectors` rows of
  `QCore.TypeGroupQualifiedPointer` are all flat and unchanged.

## 6. Measured movement

* **Verdict locks.** `python3 scripts/gateway_verdicts.py check --base
  7990ad584`: OK (16 locks, 315 top-level gateway tests). No existing lock
  moved.
* **New locked suite.** `return_family_nested_declarator` has 20 cases:
  * 15 nested-declarator, `_Atomic`, `typeof` and attribute casts, each
    `Unknown` with the return refusal;
  * 5 controls: two null untracked roots through a pointer cast
    (`Unknown`, `unknown_alias:p`), an unbound formal (`Safe`), a tracked
    root (`Unsafe`, `leak`), and a typedef pointer-to-array (`Unknown`, the
    return refusal).

  The suite passed with the base reading restored, so every row is the same
  at base and tip. **No end-to-end verdict moves.** Family S reads a nested
  group's own words (`T`, `long`) as roots, because rule 74r's
  `cast_type_word` reads no nested group, and the route refuses them. A word
  or `)` followed by `(` is read as a call. The fix closes the gap at the
  reader (unit) level, where the base admitted.
* **Fluent Bit census** (pinned tree 046accf6,
  `private/fb-046accf6/fluent-bit-clang-source`, by `grep -E` on `*.c`).
  * Under `src/` and `plugins/`, no cast with a nested declarator exists at
    all. No `return` holds one, nor a cast to `_Atomic (`, `typeof (` or a
    type with `__attribute__`.
  * The same pattern finds 79 such casts under `lib/`, so the pattern works.
    One of them is in a `return`: sqlite3's `return (void(*)(void))proc;`,
    a function-pointer value cast, which family S refuses as a call.
* **Routes.** The opt-in `current --monkey-linked` and pinned routes were
  not run. The audit slot queue held eight jobs, each waiting over 2.5 h,
  when this card measured. The census and the locked suite predict no row
  moves.

## What stays open

* **CAST-TYPE-WORD-NESTED-DECLARATOR** (registered). Rule 74r's
  `cast_type_word` reads only groups of names and `*`s, so the words of a
  nested declarator group are roots of the expression. That only refuses,
  so it is precision only. It is why no end-to-end verdict moves.
* Rule 74x's cast arm through a nested group keeps the base's refusal. That
  is deliberate (§3), and it is part of the follow-up above, since the arm
  cannot be classified while the group's words are roots anyway.

## Findings

* Four readers of `type_group_open` (rules 74t, 74w, 74x and 74y) were added
  after rule 74u's direction argument. Their own modules proved each one's
  direction only for a fixed set of type groups. This card proves them
  monotone in the recogniser (§3). It also finds that rule 74x's
  `arm_roots` is not monotone: reading more groups admits more, so its
  reading is pinned to rule 74u's groups.
* The follow-up's examples `_Atomic ( T )`, `__typeof__ ( x )` and
  `__attribute__ ( ( … ) )` never reach family S as admissible spellings: a
  word followed by `(` refuses the whole `return` as a call. Only
  `T * ( * ) [ N ]`-shaped groups (no word or `)` directly before a `(`)
  reach the readers.

## Files likely to conflict

* `crates/qcore-c-gateway/src/cast_semantics.rs`:
  * `type_group_open`'s body and doc;
  * the `type_group`, `nested_group` and `qualified_pointer_group` split;
  * the new readers after `qualified_pointer_group`;
  * one test `mod` at the end.
* `crates/qcore-c-gateway/src/legacy_return_family.rs`: one condition in
  `arm_roots`.
* Generated files: `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean`, `proof/AuditAll.lean` and `docs/reports/INDEX.md`.
  Rerun `gen_rule_docs.py`, `gen_lean_roots.py`, `gen_decision_vectors.py`
  and `build_docs_index.py`.

## Gate

Logs are in the worktree's `private/`; the scoped gate's are in
`private/gate/`.

| command | exit | result |
|---|---:|---|
| `gate_lean.py --module QCore.TypeGroupNestedDeclarator --module QCore.Vectors.TypeGroupNestedDeclaratorVectors --audit AuditTypeGroupNestedDeclarator.lean` | 0 | 2 targets built, 1 audit passed |
| `cargo test -p qcore-c-gateway --lib -- cast_semantics return_family` | 0 | 75 passed |
| `cargo test -p qcore-c-gateway --test return_family_nested_declarator --test return_family_type_group` | 0 | 4 + 2 passed |
| `gateway_verdicts.py check --base 7990ad584` | 0 | 16 locks, 315 tests |
| `gen_decision_vectors.py --check` | 0 | 28 files |
| `llp64_fixture_scan.py` over the touched tests | 0 | 0 counted |
| Windows-target `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| `cargo test -p qcore-c-gateway --test adversarial_never_safe` | 0 | 6 passed |
| scoped gate `gate_scope.py --base 7990ad584` at `8e696241a` | 0 | 8 steps passed |

The scoped gate's steps, through `private/toolchain/env.sh`:

| step | exit | result |
|---|---:|---|
| submodules | 0 | 1 submodule |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| `check_lean_audits.py` | 0 | 661 audits |
| `python3 -m unittest discover -s scripts/tests` | 0 | 933 tests |
| `run_test_binaries.py` | 0 | 771 units, 817 summaries; 11,188 passed, 0 failed, 25 ignored, 152 filtered |
| `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | |

A first run at `43b4d11a1` was stopped before its Rust suite: its Python step
failed (2 of 933). `test_adversarial_enrollment` requires every new gateway rule
to be enrolled in the must-never-be-Safe corpus, and `8e696241a` enrols rule
74ua (logs in `private/gate-1-aborted/`). Later commits change only this
report.
