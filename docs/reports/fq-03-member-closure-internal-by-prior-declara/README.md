# MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION (card FQ-03)

USER DIRECTION 2026-12-13: "Launch a card for the remaining named followups."
Card FQ-03 of the rolling follow-up queue (FT-4 Batch B, triage row 10, effort
S, area gateway). Base `56f0bf31b`. Gateway rule 12n is amended in place; no
new rule id, no provider change, no contract change. The card discharges
`MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION`, recorded by
[MEMBER-CLOSURE-DEFINITION-IDENTITY](../member-closure-definition-identity/README.md).

The implementation commit (`1270f18bf`) was written by an earlier headless
session that stopped on a quota limit before measuring or writing records.
This session reviewed it against the brief and the hard invariants, kept it
unchanged (section 2), measured it (section 3) and wrote these records.

## 1. Check before building

At base `56f0bf31b` the follow-up was still open and still said what the
triage said. `MemberFacts::collect` (`callback_member_closure.rs`,
`FunctionDecl`) inserted a definition into `MemberFacts::internal` only when
the definition's own `storageClass` was `static`. Nothing else in the
repository read Clang's `previousDecl` for this purpose. It has no
`depends_on`.

## 2. The change (rule 12n, amended)

C11 6.2.2p4–5: a function declared without a storage-class specifier, or with
`extern`, where a prior declaration of it is visible, takes that prior
declaration's linkage. So `static int f(void); int f(void) { … }` defines an
internal `f`.

* `decl_is_internal(prior_internal, is_static, previous_decl)`: a
  `FunctionDecl` is internal when its own storage class is `static`, or when
  its `previousDecl` is a declaration already known to be internal.
* `MemberFacts::note_function_decl` applies it to every `FunctionDecl` the
  facts meet, in source order, and keeps the internal declarations' Clang
  node ids (`internal_decls`, build state, not serialised). It runs for
  top-level declarations (`collect`) and for block-scope declarations
  (`walk`'s new `FunctionDecl` arm), so a chain through
  `void g(void) { extern int f(void); }` is followed.
* `collect` records a definition in `MemberFacts::internal` when
  `note_function_decl` says it is internal, instead of only when it spells
  `static`.

Everything downstream reads `MemberFacts::internal` unchanged:
`member_definition_identity::candidate` (a designator of such a definition is
now its unit's static, `name@ID`, not `name@external`),
`member_definition_identity::resolve` (the deciding unit reads it by name
only in its own unit) and `member_erased_formal::internal_units` (a `Formal`
of such a helper is scoped to its own unit).

**Fail-closed review.** A function is made internal only through Clang's own
redeclaration chain: `previousDecl` links redeclarations of one entity, and
every redeclaration of an entity has one linkage. A declaration the walk does
not meet (one Clang did not dump, or one under a node `walk` does not
descend) is not in `internal_decls`, so its successors keep the base reading
(external). The change therefore never makes a function internal that C does
not; it can only leave one external as before. `internal_decls` is per
`MemberFacts`, which is per unit (`RetainedDeclarations`,
`StateDeclarations`), and Clang node ids are unique within one dump, so an id
from another unit is never matched.

**Lean.** `QCore.MemberDefinitionIdentity` (audited by
`proof/AuditMemberDefinitionIdentity.lean`) gains `declIsInternal`, the
`DeclNode` sequence model `finalDeclInternal`, and five theorems:

* `static_decl_is_internal`: a declaration spelling `static` is internal;
* `prior_static_makes_redecl_internal`: a redeclaration whose `previousDecl`
  is internal is internal, whatever its own storage class;
* `external_without_prior_static_is_not_internal`: a non-static declaration
  whose `previousDecl` is absent or not internal is not internal;
* `prior_internal_never_read_by_name_in_other_unit`: a definition made
  internal by a prior static declaration is qualified as its unit's static,
  and is never read by name in another unit (through
  `another_units_static_is_never_read_by_name`);
* `linkage_vectors_hold`: the model agrees with the Rust `LINKAGE_VECTORS`
  (seven rows: static alone, plain alone, static then plain, a three-link
  chain, plain then plain, a static and an unlinked plain declaration, and a
  dangling `previousDecl`).

Axioms: none, or `propext` for the two `simp` proofs. The module has 14
theorems (9 before).

**Rust binding and controls.**

* Unit tests in `callback_member_closure`: `linkage_vectors_hold` replays
  `LINKAGE_VECTORS` through `decl_is_internal`;
  `prior_static_declaration_makes_definition_internal` drives
  `MemberFacts::collect` over synthetic Clang JSON: a static prototype, a
  plain redeclaration and a plain definition (internal); an external
  prototype and definition (not internal, the negative control); and a
  static prototype redeclared `extern` at block scope before the definition
  (internal).
* `tests/log_print_member_contracts.rs` (Clang, the text as the pre-pass
  reads it):
  * `a_prior_static_declaration_records_internal_linkage_for_definition_identity`:
    three units define `log_cb` without `static` after a `static`
    prototype (directly, through a file-scope `extern` redeclaration, and
    through a block-scope `extern` redeclaration). All three are internal,
    `cio_options.log_cb` closes over `log_cb@ID` for each, never
    `log_cb@external`, and a deciding unit with an external `log_cb`
    contract refuses the call (`callback-uncontracted`). Negative control:
    a non-static prototype and definition stays `log_cb@external` and is
    decided Safe by that contract.
  * `a_prior_static_declaration_narrows_formal_scoping_to_its_unit`: a setter
    helper made internal by a prior `static` prototype collects only its
    own unit's actual (`quiet`); the same helper without the prior `static`
    collects both units' actuals (`foreign_cb`, `quiet`), the control.

The fixtures spell no `size_t`, `long` or enumeration; the LLP64 scan over
the changed tests counts 0 (section 5).

## 3. Measurement

The follow-up asks for a measurement because the `Formal` scope narrows. It
was measured twice: a census of the definitions whose reading moves (3.1),
and the two Fluent Bit routes at base and tip (3.2).

### 3.1 Census of the moved definitions

[scripts/census.py](scripts/census.py) runs Clang 21 (`-fsyntax-only -Xclang
-ast-dump`) over every unit of a compile database with the unit's own
command, replays both readings over the dump in source order (base: the
definition's own `static`; tip: `decl_is_internal` over top-level and
block-scope `FunctionDecl` nodes, as `note_function_decl` does), and lists
every `(unit, name)` whose reading differs. It ran through
`gate_slot.py audit --memory-budget 4G` over Fluent Bit 046accf6's production
compile database and the Monkey compile database (`private/fb-046accf6`).
Its self-test (a scratch unit with `f`, `w`, `z` internal by prior
declaration, `x` external and `y` spelling `static`) listed exactly
`f`, `w`, `z`; a second scratch unit checked the two relevance columns
(below). [census.json](census.json) is the compact result
([scripts/summarise_census.py](scripts/summarise_census.py)); the full
per-unit lists are in the private run directory.

Each moved `(unit, name)` also carries two relevance columns: whether the
unit names the function other than as a direct callee (a designator, which
can become a 12n candidate), and whether a parameter is a function or
`void *` pointer (a formal that 12n can follow into a member).

| Compile database | Units | Clang refused | Units with a moved definition | Pairs | Names | Moved back to external |
|---|---|---|---|---|---|---|
| Fluent Bit production | 1,412 | 2 (`lj_vm.S`, `huf_decompress_amd64.S`: assembly) | 615 | 29,768 | 71 | 0 |
| Monkey | 142 | 0 | 44 | 660 | 15 | 0 |

The premise is load-bearing, far more than the source report expected:

* **msgpack-c** (`lib/msgpack-c/include/msgpack/pack.h`, included by 607
  units): 49 functions are declared `static` (`static void
  msgpack_packer_init(msgpack_packer* pk, void* data, msgpack_packer_write
  callback);`, line 43) and defined `inline` without `static` (line 130).
  They were all read as external. Nine of them take a function or `void *`
  pointer, among them `msgpack_packer_init`, which stores its `callback`
  formal into `msgpack_packer.callback`, a 12n `Formal`.
* **`flb_proxy_custom_cb_exit`** (`src/flb_plugin_proxy.c`, 2 units, the
  only moved designator): declared `static` at line 431, stored into
  `custom->cb_exit` at line 462, defined without `static` at line 697.
* **Monkey's libevent `minheap-internal.h`** (44 units): 15 `min_heap_*`
  helpers, `static inline` prototypes defined without `static`. None is a
  designator or takes a pointer to a function.
* The other 21 names, file-local helpers (cmetrics' Prometheus
  remote-write encoder, nanopb, onigmo, librdkafka's mock cluster and a few
  more), each in one to three units: none is a designator or takes a
  function or `void *` pointer.

So the route runs (3.2) are needed: the msgpack packer's callback member and
the proxy's `cb_exit` member can change reading.

### 3.2 Routes

Each side was built from its own `git archive` tree with its own release
binary ([scripts/run.sh](scripts/run.sh), copied from
MEMBER-CLOSURE-DEFINITION-IDENTITY with paths changed; the build went
through `gate_slot.py build`, each route through `gate_slot.py audit`). Base
`56f0bf31b`, tip `1270f18bf`, Fluent Bit 046accf6. Totals, exits and digests
are in [measurement.json](measurement.json)
([scripts/totals.py](scripts/totals.py)); the row comparisons are
[system-changed.json](system-changed.json) and
[optin-changed.json](optin-changed.json)
([scripts/changed.py](scripts/changed.py)).

| Route | Base (Safe / Pending / Unknown / Unsafe) | Tip | Status moves | Rows with a changed leaf |
|---|---|---|---|---|
| system | 165 / 8 / 271 / 4 | 165 / 8 / 271 / 4 | none | 0 |
| opt-in current | 1,163 / 7 / 3,613 / 21 | 1,163 / 7 / 3,613 / 21 | none | 0 |

No row of either route changed status or any diagnostic. The system route's
null-property rows (454) are also equal by file, function and verdict; its
outer projection differs only in the side trees' absolute paths. The report
digests differ for the same reason (the binaries and tree paths differ).

So on these routes the moved definitions change no row: whatever the
msgpack packer's `callback` member and the proxy's `cb_exit` member now
read, no row's verdict or diagnostic depended on the difference. The change is a soundness repair of the reading
(a designator of such a function is no longer read as an external one), not
a precision gain on these routes. `quirin-audit measure --declared` was not
run: this host has no pinned inputs for it.

## 4. What stays open

Nothing of this follow-up. No new follow-up is registered.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b
--out private/gate-2` at `1270f18bf` (the implementation commit; the records
commit after it changes only this report directory and the generated report
index): exit 0, "8 steps passed" (`private/gate-2/gate.json`).

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | libevent at `d82464a27` |
| fmt | 0 | |
| Clippy | 0 | |
| Rust suite | 0 | 760 units, 11,074 passed, 0 failed, 25 ignored (3,967 s) |
| probes `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| Lean (scoped) | 0 | 1 audit (`AuditMemberDefinitionIdentity.lean`) |
| Python | 0 | 922 tests |
| provider gate | not selected | `providers/` unchanged |

Also run:

| Command | Exit | Result |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 audits (`private/lean-audits.log`) |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` (through `gate_slot.py build`) | 0 | `private/winclippy.log` |
| LLP64 scan over the changed tests (`llp64_fixture_scan.py --stdin`) | 0 | 0 counted, 1 found (pre-existing, below) |
| `python3 scripts/gen_rule_docs.py` | 0 | no drift |
| `python3 scripts/check_report_hygiene.py` | 0 | passed |
| `python3 scripts/apply_amendments.py --check` | 0 | retires the follow-up; would write the wave-48 increment page and the matrix |
| census (`gate_slot.py audit --memory-budget 4G`) | 0 | 52 min 54 s wall, mostly slot wait |
| routes, base and tip (`run.sh`) | 0 ×4 | section 3.2 |

The earlier session's own gate directory, `private/gate`, holds a complete
set of step logs for the same commit (Rust suite 760 units, 11,074 passed,
0 failed; Python 922 OK) but no `gate.json`: that session stopped before
`gate_scope.py` wrote it, so it is not cited as the gate.

## Findings

* The premise is much wider than the source report expected: msgpack-c's
  `pack.h` declares 49 functions `static` and defines them `inline` without
  `static`, in 607 Fluent Bit units, and Monkey's libevent `minheap` does the
  same in 44. All were read as external functions before this card. No
  route row moved (section 3).
* `flb_proxy_custom_cb_exit` (`src/flb_plugin_proxy.c`) is the one moved
  designator: a `static` prototype, a store into `custom->cb_exit`, and a
  definition without `static`.
* The strict LLP64 scan (`--strict`) counts one `plain-long` hit in
  `tests/log_print_member_contracts.rs:79` (`malloc`'s `unsigned long`). It
  predates this card (`fdb08b8c2`), is not in this card's diff, and the
  default scan does not count it.

## Files likely to conflict

* `crates/qcore-c-gateway/src/callback_member_closure.rs` (`MemberFacts`,
  `collect`, `walk`, tests module tail);
* `crates/qcore-c-gateway/tests/log_print_member_contracts.rs` (tail);
* `proof/QCore/MemberDefinitionIdentity.lean`,
  `proof/AuditMemberDefinitionIdentity.lean` (tails);
* `docs/agents/rules/12n.md` and the generated `docs/agents/gateway.md`;
* the generated `docs/reports/INDEX.md`.

## Increment paragraph

In [integration-amendments.json](integration-amendments.json)
(`increment_paragraph`).

## Follow-ups

None registered.
