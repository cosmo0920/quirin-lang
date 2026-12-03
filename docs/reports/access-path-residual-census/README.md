# ACCESS-PATH-RESIDUAL-CENSUS: the access-path residual families, re-measured (INCOMPLETE)

Card ACCESS-PATH-RESIDUAL-CENSUS, 2026-12-03. Measurement only: no analyser,
rule, contract, provider or Lean change. Frozen forecast:
[PREDICTION.md](PREDICTION.md) (no move on any route).

**Status: frozen incomplete by user decision (FREEZE, r123 landing).** The
card branch was rebased from `6912ac342` onto origin/main `894306418`; the
coordinator then named `129cd0eb9`, and the freeze arrived before that
rebase or any measurement at either newer revision. What is finished and what
is not:

| Item | State |
|---|---|
| Census script ([scripts/residual_census.py](scripts/residual_census.py)) and renderer ([scripts/tables.py](scripts/tables.py)) | done |
| fluent-bit-system census | **done at `6912ac342` only** ([artifacts/census-system-6912ac342.txt](artifacts/census-system-6912ac342.txt)) |
| opt-in current (`--monkey-linked`) census | **not measured** (see §4) |
| Re-measurement at `894306418` / `129cd0eb9` | **not done** (runs stopped at the freeze) |
| Ranked cause list | system route only; no admissible cause has a sole-blocked function there |
| Per-entry re-check | system route only (§3); no entry retired |

## 1. Method

**Inputs.** Only a `quirin-audit current` report: its Unknown rows' leaves of
the families `indirect memory access …`, the statement families
(`unrecognized assignment destination`, ``store through `X` …``,
`unsupported assignment expression`, `unmodeled increment or decrement
expression`), and the condition and return families
(`unmodeled call, aggregate or indirect access in …`). A leaf is keyed on its
presented `origin` (`FILE:LINE`, rule 12a); the report's `line` is the
internal preprocessed coordinate and is not used.

**Typed AST.** W46-ACCESS-PATH-CENSUS read the analysed text from the
`indirect-census` build's unit stream, which belongs to the retired
compiler-example runner. This census gives each unit to Clang as its compile
database records it (output, dependency and `-c` arguments removed,
`-fsyntax-only -Wno-everything -Xclang -ast-dump=json` added), so locations
are the original file's. The construct walker is W46's own
(`access_census.py`, imported unchanged from its archive) with two
corrections applied in this script: its line function reads the original
file's offsets (a node whose expansion location is outside the unit's main
file binds to no line), and Clang's `T *const` is read as a pointer (W46's
reader took `*const` as one word and called the value a scalar). Limit: the
gateway's own preprocessing keeps only the `CFrontendFlag` set; the build
command is the superset whose extra flags the gateway argues leave the token
stream unchanged. 1,275 units of the Fluent Bit and Monkey databases were
extracted with no Clang error.

**Corrected classifiers** (W44-CHAIN-CLASS-NOT-A-CHAIN's correction): a
declarator with an initializer is not a place (a declaration's leaf is
classified by the paths of its initializer); a condition chain is one access
path (`a->b && c->d` is two single paths). A leaf's shape is its hardest
path's: `chain` (two or more selections), `single`, or `no-typed-access`.
The pre-correction reading (declaration with an access in its initializer, or
a condition with two or more paths, counted as `chain`) is reproduced only to
re-home W44-CHAIN-CLASS-NOT-A-CHAIN's leaves.

**Groups.** Each path is decided in this order, and a leaf takes its most
blocking path's group (deliberate < admissible < shape-admitted < closed):
- **deliberate** — a refusal a rule states on purpose: pointer-valued store
  (rule 10v), union outside rule 10w's scalar read, aggregate value (11f),
  call through a member (11p), call in the path (10y/10u), cast (10m),
  static/file-scope root, `volatile`/`_Atomic`, statement expression,
  pointer arithmetic/stepping (W43-INDEX-TRAVERSAL), a pointer loaded from a
  pointee or element (`T **`) or from deeper than `R->F` (10t), a
  record-object root with a hop (10t), an address value outside 10n(1);
- **admissible** — typedef'd record root of a chain, a `.` record link outside
  10t's reach, a link through a typedef of an anonymous aggregate, an opaque
  scalar typedef value;
- **shape-admitted** — the shape is one a landed route reads, and the leaf is
  held by a premise: a pointer/address actual (the call's contract or a
  custody position, W44-CALL-ARGUMENT-CUSTODY-POSITION), a call in the
  construct (rule 12k / the P4 callee closure), a null store whose owner may
  be tracked (10v), a root declared twice or address-taken (10t), or the flow
  (one known live identity, W44-CHAIN-BOUND-ROOT);
- **closed** — admitted by a rule landed after W46: the enum arm (W47), the
  inline anonymous enum member (10n(3)), a scalar union read (10w), a decayed
  scalar-array member actual (35).

**Sole-blocked** counts Unknown functions every one of whose diagnostics is a
bound leaf of the class (or, for a ranked cause, admissible by that cause
alone or closed).

## 2. fluent-bit-system at `6912ac342`

Run: base `6912ac342`'s release `quirin-audit` from its own `git archive`,
`docs/reports/fb-retry-or6-element-identity/scripts/system.sh` over
`private/fb-046accf6`; exit 0, 128 Safe / 0 Pending / 316 Unknown / 4
provisional Unsafe (the CROSS-UNIT-RELATIONAL-IMPORT figure). Digests:
[artifacts/digests.txt](artifacts/digests.txt). Full tables:
[artifacts/census-system-6912ac342.txt](artifacts/census-system-6912ac342.txt),
[artifacts/summary-system-6912ac342.json](artifacts/summary-system-6912ac342.json).

798 leaves in 171 of the 316 Unknown functions, all bound (0 unbound).
Shapes: 568 single, 220 chain, 10 no typed access.

| Group / cause | Leaves | Functions |
|---|---:|---:|
| shape-admitted / pointer actual | 238 | 83 |
| deliberate / pointer-valued store (10v) | 169 | 59 |
| shape-admitted / call in construct | 96 | 43 |
| shape-admitted / null store, owner premise (10v) | 62 | 14 |
| shape-admitted / call + pointer actual | 60 | 45 |
| closed / decayed scalar-array member (35) | 38 | 14 |
| deliberate / call through a member (11p) | 24 | 14 |
| deliberate / deeper than `R->F` (10t) | 21 | 12 |
| deliberate / address value (10n(1)) | 16 | 12 |
| shape-admitted / flow premise | 16 | 12 |
| deliberate / `T **` pointee (10t) | 10 | 10 |
| deliberate / record-object hop (10t) | 10 | 2 |
| no typed access (W46-LEXICAL-GATE-NON-ACCESS) | 10 | 10 |
| others (cast 8, call 4, root premise 4, pointer value read 4, statement expression 2, three mixed causes 6) | 28 | — |

**No leaf on this route is admissible by a reader cause.** The four
admissible leaves of the first extraction (`flb_input_chunk_write_header_v2`,
`routes[i].label`) were W46's `char *const` misreading, corrected above.

## 3. Per-entry re-check (system route, `6912ac342`)

| Entry | Re-measured | Closed | Remains | Stale? |
|---|---|---|---|---|
| W43-INDIRECT-UNTYPED-SINGLE-ACCESS | 568 / 141 / 12 | 34 leaves (12 functions) by rule 35's decay arm | 159 pointer-valued stores, 20 member calls, 16 addresses, 10 `T **`, 4 calls (deliberate); 162 pointer actuals, 86 call-held, 19 both, 40 null-store owner premise, 18 flow/root premise; 0 reader-admissible | yes: its causes (readers) do not occur here |
| W44-CHAIN-NESTED-AGGREGATE | 62 / 24 / 4 | — | 10 pointer stores, 4 casts (deliberate); 48 shape-admitted (20 pointer actual, 14 null store, 8 call + actual, 2 flow, 2 pointer value read, 2 call); 0 admissible (the 4 deeper-than-`R->F` dot paths sit in leaves a deliberate or shape-admitted path already holds) | yes: no dot-link leaf here waits on a reader |
| W44-CHAIN-TYPEDEF-ROOT | 0 | — | nothing | not measurable on this route (Fluent Bit core spells `struct T *` roots); needs the opt-in route |
| W44-CHAIN-CLASS-NOT-A-CHAIN | 53 / 25 / 2 re-homed | — | all 53 re-homed to `single` (condition leaves with separate arrows; all shape-admitted, call- or actual-held) | correction confirmed on this route; retirement waits for the opt-in route |

Sizes are leaves / Unknown functions / sole-blocked functions. Not
comparable with the entries' figures, which are the pinned corpus arbiter's
(W43/W44 AFTER census, W46 baseline) — a different population.

## 4. Not done

- **opt-in current.** The first attempt (`6912ac342`) failed before analysis:
  `fb-retry-or6-element-identity/scripts/opt-in-current.sh` names
  `opt_in_providers.py` at its pre-archive path, so the provider list was
  empty (`current audit rejected (Unknown): a contract load path is given but
  no provider is selected`). A corrected copy (path
  `docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py`)
  was queued, then stopped by the rebase instruction before admission.
- **Newer bases.** The `894306418` system and opt-in runs were admitted and
  stopped by the freeze before finishing; the `129cd0eb9` build was stopped.
  No figure here is at either revision.
- **Ranking.** No admissible cause has a sole-blocked function on the system
  route; the ranking the brief asks for needs the opt-in route (librdkafka-free
  but with cmetrics/ctraces/cfl/monkey, where typedef'd roots occur).
- Pinned routes (`quirin-audit measure --declared`) cannot run on this host;
  nothing is recorded for them.

## 5. Follow-up

The amendments ([integration-amendments.json](integration-amendments.json))
only append this system-route re-measurement to the four entries; none is
retired and no cause is registered. Finishing the card means: the opt-in
current run at the landed base, `residual_census.py classify` on it, the
ranking, and then the retirement of W44-CHAIN-CLASS-NOT-A-CHAIN if every
leaf re-homes as it does here.
