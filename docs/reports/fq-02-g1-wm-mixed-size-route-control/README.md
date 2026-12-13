# FQ-02: G1-WM-MIXED-SIZE-ROUTE-CONTROL

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `56f0bf31b`, branch `card/fq-02-g1-wm-mixed-size-route-control`.
Follow-up `G1-WM-MIXED-SIZE-ROUTE-CONTROL` (source
[g1-closure-record](../g1-closure-record/README.md); triage FT-4 Batch B,
effort S, area gateway, no `depends_on`).

## Increment paragraph

**FQ-02 G1-WM-MIXED-SIZE-ROUTE-CONTROL** (2026-12-13; base `56f0bf31b`).
The atomic source route (gateway rule 11i) now classifies each atomic
access's object operand (`classify_object_shape`: direct, union arm,
bit-field, pointer cast) and routes only a direct same-size lvalue
(`route_object_shape`). A union member, a member whose base type Clang does
not spell as `struct` (fail-closed: a typedef name the node cannot tell from a
union), a bit-field and an explicit or `BitCast` pointer reinterpretation are
refused by name as `MixedSizeOrOverlapping`, so `Unknown`, never a
represented `MemoryEventKind`. The check covers `classify_builtin` (object,
compare-exchange `expected`, by-pointer `value`) and `classify_qualified`
(`_Atomic` lvalue loads and stores), and `atomic_publication_source` maps the
refusal to its named-refusal arm. Before this card, a
`__c11_atomic_load(&u->a, ...)` through a union arm, an
`__atomic_load_n((char *)a, ...)` on an `_Atomic int` and a
`*(_Atomic char *)a` access were admitted as represented events.
`QCore.AtomicSourceRoute` gains `ObjectAccessShape`, `routeObject`,
`routeWithObject` and six audited theorems, bound to Rust by
`g1_lean_object_shape_vectors_match_classify_builtin`. Executed Clang
C-source controls cover each shape through routes G and T, with a direct
struct-member positive control. No pinned verdict, lock or expectation moves.
The follow-up is retired; the typedef-record over-refusal is registered as
`G1-WM-TYPEDEF-RECORD-MEMBER-PRECISION`.

## 1. Check before building

At base `56f0bf31b` the entry was open in
`docs/reviews/r0_3/acceptance_matrix.json` `named_followups` with the
triage's text. `classify_builtin` checked the operation, orders, strength and
scalar value type, but never the shape of the object operand, and
`classify_qualified` checked only the `_Atomic` qualifier and the scalar
value type. By code reading at base, an atomic access through a union arm or
a cast pointer (`(char *)a`, `(_Atomic char *)a`, `(unsigned *)s`) with a
scalar value type was routed as a represented load, store or
read-modify-write: the DISCHARGE line's "fix where one is admitted" applies,
not only controls. A bit-field cannot itself be an atomic object in C (it
has no address and C11 6.7.2.1 admits no `_Atomic` bit-field), so the
bit-field arm is defensive; the executed bit-field controls reach the atomic
object through an overlapping union arm or a cast.

## 2. Review of the earlier session's commit `107b89dc0`

An earlier headless session committed the implementation, the Lean model,
the binding and the controls, then stopped on a quota limit without a report
or amendments. Its partial scoped gate (fmt, clippy, Lean, Python and the
Rust suite passed; the post-suite probes never wrote `gate.json`) ran on that
commit.

**Kept.** All of it: the refusal variant and its mapping, the classifier and
router, the Lean definitions, theorems and vectors, the vector binding test,
the executed controls, and the rule 11i text. Its order of checks agrees with
Lean: `classify_builtin` routes the orders before the object shape, and
`routeWithObject` runs `route` before `routeObject`.

**Fixed.** Clang gives `typedef struct { _Atomic int a; } S; S *s; s->a` a
base type `S *` with no `desugaredQualType`, so the classifier's
"base type does not contain `struct `" arm refuses it as a union arm. That is
fail-closed and was intended for typedefs of anonymous unions, but the
refusal text named only "a union arm". The variant's doc comment and reason
now say "a union arm (or a member of a record not spelt as a struct)", and an
executed control pins the boundary. The precision gap is registered as a
follow-up rather than fixed here (resolving the base needs the translation
unit's typedefs, outside this card's scope).

**Added.** A control that a plain (non-atomic) char-pointer read or write of
an atomic object (`*(char *)a`, `((unsigned char *)a)[1] = 1`) is no atomic
node, so the route emits no represented event: the gateway produces no
non-atomic weak-memory events from source.

## 3. What changed, file by file

- `crates/qcore-c-gateway/src/atomic_source_route.rs`: `ObjectAccessShape`,
  `classify_object_shape`, `route_object_shape`,
  `AtomicRouteRefusal::MixedSizeOrOverlapping` and its reason; the check in
  `classify_builtin` (object, `expected`, by-pointer `value`) and in
  `classify_qualified`.
- `crates/qcore-c-gateway/src/atomic_publication_source.rs`: the new refusal
  joins the named-refusal arm.
- `crates/qcore-c-gateway/tests/unit/atomic_source_route.rs`: Lean refusal
  mapping `.mixedSizeOrOverlapping`; `g1_lean_object_shape_vectors_match_classify_builtin`.
- `crates/qcore-c-gateway/tests/atomic_source_route.rs`:
  `g1_mixed_size_union_char_pointer_and_bitfield_controls_refuse`.
- `proof/QCore/AtomicSourceRoute.lean`, `proof/AuditAtomicSourceRoute.lean`:
  the Lean model and its audit lines.
- `docs/agents/rules/11i.md` and the generated `docs/agents/gateway.md`.
- This report and `integration-amendments.json`.

This card changes `crates/qcore-c-gateway/src`: it is a soundness fix that
can only move a previously routed atomic access to a named refusal
(`Unknown`), never the reverse.

## 4. Theorems (`QCore.AtomicSourceRoute`)

- `union_arm_refused`, `bitfield_refused`, `pointer_cast_refused`:
  `routeObject` refuses each non-direct shape as `mixedSizeOrOverlapping`.
- `non_direct_object_never_routed`: for every builtin name, order and
  non-direct shape, `routeWithObject` never returns a routed operation.
- `routed_with_object_is_direct`: any routed result has a direct object.
- `object_shape_vectors_hold`: the seven `objectShapeVectors` rows evaluate
  to their stated outcomes.

All six are listed in `proof/AuditAtomicSourceRoute.lean`; they depend on
`propext` at most, with no project axioms and no `sorry`.

## 5. Rust binding and controls

- `g1_lean_object_shape_vectors_match_classify_builtin` parses
  `objectShapeVectors` from the Lean source and, per row, checks
  `classify_object_shape` on a synthetic operand of that shape,
  `route_object_shape`, and the full `classify_builtin` outcome; it also
  checks `classify_qualified` refuses union, bit-field and cast lvalues and
  admits a direct struct member.
- `g1_mixed_size_union_char_pointer_and_bitfield_controls_refuse` (real
  Clang ASTs): union arm (named and typedef'd anonymous union, builtin and
  qualified forms), char-pointer and differently sized casts
  (`__atomic_load_n`, `__atomic_store_n`, `__c11_atomic_load`, qualified
  store and load), a bit-field overlapping an atomic object; each yields only
  `MixedSizeOrOverlapping` from `atomic_nodes` and `Unknown` in route G and a
  refusal in route T. Negative-event controls: a non-atomic bit-field arm and
  a plain char-pointer access emit no atomic event. Positive control: a
  direct `struct` member is routed to a represented event. Boundary control:
  a typedef-named anonymous-struct base is refused.

## 6. Verdict movement

No pinned verdict, lock, vector or expected outcome moved: the scoped Rust
suite (every crate depending on `qcore-c-gateway`) passed without re-pinning.
No corpus shape in the pinned tests reaches an atomic through a union, cast
or bit-field. The landing gate's corpus runs are the integrator's check for
typedef-named struct bases (`G1-WM-TYPEDEF-RECORD-MEMBER-PRECISION`), which
would show as a move from routed to `Unknown`.

## 7. What stays open

- `G1-WM-TYPEDEF-RECORD-MEMBER-PRECISION` (new): an atomic member reached
  through a typedef-named struct base is refused as a union arm. Sound, not
  precise; resolving it needs the TU's typedef or `FieldDecl` parent.

## 8. Findings

- Two shapes were admitted at base (union arm, pointer cast): fixed. The
  bit-field arm is defensive (no addressable or `_Atomic` bit-field in C).
- None outside the card's scope beyond the follow-up above.

## 9. Files likely to conflict

`crates/qcore-c-gateway/src/atomic_source_route.rs`,
`proof/QCore/AtomicSourceRoute.lean`, `docs/agents/rules/11i.md`, and the
generated `docs/agents/gateway.md`, `docs/reports/INDEX.md`,
`docs/reports/README.md`.

## 10. Gate

Scoped gate on `53a6300eb` (base `56f0bf31b`, mode full because the diff
reaches `qcore-c-gateway`; never `--full` or `--landing`), logs under the
card worktree's `private/gate-2/`:

| Step | Command | Exit | Counts |
| --- | --- | --- | --- |
| submodules | `git submodule status --recursive` | 0 | 1 submodule |
| fmt | `cargo fmt --all -- --check` | 0 | |
| clippy | `cargo clippy --all-targets -- -D warnings` | 0 | |
| lean | `gate_lean.py --module QCore.AtomicSourceRoute --audit AuditAtomicSourceRoute.lean` | 0 | 1 audit |
| python | `python3 -m unittest discover -s scripts/tests` | 1 | 922 tests, 1 failure: `docs/reports/INDEX.md` stale because this report was an uncommitted draft in the tree; rerun after the records commit below |
| rust-suite | `run_test_binaries.py` (25 packages) | 0 | 760 units, 11072 passed, 0 failed, 25 ignored, 152 filtered |
| probes | `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |

Gate `ok: false` solely from the python step; `python3 -m unittest discover
-s scripts/tests` after the records commit: see the records-commit line
below.

Also run:

| Command | Exit | Counts |
| --- | --- | --- |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 Lean audits |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` | 0 | |
| `cargo test -p qcore-c-gateway --test atomic_source_route --lib` (short lane) | 0 | lib 1773 passed, 2 ignored; integration 7 passed; Clang present, no skip |
| LLP64 fixture scan over the card's test files | 0 | 0 counted |
| `apply_amendments.py --check` | 0 | 1 retired, 1 registered |
| `check_report_hygiene.py` | 0 | |

The earlier session's partial scoped gate on `107b89dc0` (fmt, clippy, Lean,
Python 922 OK, Rust suite 11072 passed) wrote no `gate.json`; it is
superseded by the run above.

Records commit: with this report, its amendments and the regenerated index in the tree, `python3 -m unittest discover -s scripts/tests` exits 0 (922 tests OK; log `private/fq02-python-rerun.log` in the card worktree).
