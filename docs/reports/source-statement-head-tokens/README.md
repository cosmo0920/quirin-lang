# SOURCE-STATEMENT-HEAD-TOKENS-UNREAD: a statement head is read to its end

Row R07. Base `7745d77e0`. It continues
[SOURCE-DECLARATION-BODY-TOKENS-UNREAD](../source-declaration-body-tokens/README.md) and
uses the same reader, table and vector file.

**Increment.** `for i in 0..3 { print dec i; } 7 { print dec 5; }` compiled and lost its
first body, `for i in 0..7 3 { … }` looped to 7, and stray tokens in the heads of `drop`,
`move`, `discharge`, `thread scope`, `with lock` and `error region` were dropped. Each
head is now read to its end, a block ends its statement, and any other token is refused at
its own span. No program that compiled in the test suites or the tracked files moves.

## The cause

The parser took the *last* block before the next statement word as a statement's body,
and each route read the head up to the *first* `{`. What stood between was read by nobody.

## What was measured

Every case of the follow-up entry was reproduced at the base:

| case | base | now |
|---|---|---|
| `for i in 0..3 { … } 7 { … }` | first body dropped | `Q000` at `7` |
| `for i in 0..7 3 {` | loops to 7 | `Q000` at `3` |
| `drop r 7;`, `drop 7 r;`, `move r 7;`, `discharge pack 7;` | token dropped | `Q000` at the token |
| `thread scope s 7 {`, `error region R 7 {` | the same | the same |
| `with lock m 7 as g 7 {` | dropped on the task-mutex route; the mutex route refused it (`Q600`) | `Q000` at the first `7` |
| `let left 7 = spawn …?;`, `join move right? 7;` (disjoint-field route) | token dropped | `Q600` at `7` |

- **Census.** 29,533 programs that the 189 test binaries of `qcore-compiler` compile, and
  20,200 texts of the tracked files (sources, contracts, fenced blocks, string literals).
  All 17,093 that compiled still do, with identical C. None is newly refused, none newly
  accepted. 17 refused texts get another code, message or place (see Moves).
- **Sweep.** Each of 16 strays before each token of the accepted programs, one per distinct
  context: 780,160 programs. 12,353 compiled at the base and 8,287 do now. Contexts are
  sampled by a run's own order, so the union of both runs (12,356) was compiled again by both
  compilers: all compile at the base, 8,289 do now with the same C, 4,067 are refused. What
  still compiles is real syntax (`-7`, `a * -b`, a trailing comma, an empty block where a route admits blocks), an `effects`
  row, or the text of a contract.

The sweep found six things the entry does not list, all fixed here:

- `;;` on the reference-counted route (an empty statement);
- `let h = spawn …? 7;` on the task-mutex route;
- `drop r.b;` and `move r.b;` released `r` on the sequential route, in an error region, in
  a summarized loop and for a mutex borrow;
- `thread scope s under g {` on the entry's own scope of the mutex and task-mutex routes;
- a scope clause on an epoch's worker, on a row of an epoch plan and on the disjoint-field
  route's scope;
- `with lock m as g { } 7 with lock …` and the like, between any two statements.

## The rule

- `declaration_body.rs` gets the forms `STATEMENT`, `DROP`, `MOVE`, `DISCHARGE`, `BODY`,
  `REGION`, `SCOPE`, `LOCK`, `LOOP` and `TASK_LOCAL`. One `Body` item is a statement's
  whole block. `match` and `while` have an expression in their head; their body is the first
  block that is no closure's.
- What the parser reads and a route gives no meaning is refused by the route at its own
  span: a scope clause (`scope_clause`) and a field path (`released_path`).
- A statement that holds an operator of the pipe pass is left to that pass, which refuses
  it by name (`Q036`, `Q038`).
- `QCore.DeclarationBody` is the same table. The theorems of the declaration forms hold for
  the new ones unchanged (`reading_derives`, `other_is_never_read`,
  `refusal_ignores_what_follows`). New: `body_ends_the_head` (a statement with a body has
  exactly one, as its last item), `scope_shape`, `lock_shape`, `loop_shape`,
  `task_local_shape`.
- 2,723 shared item lists, 191 read; 1,047 are new. 2,676 are compared with the parser and
  47 with the disjoint-field route. Expected values come from the separate reader in
  [make_vectors.py](../source-declaration-body-tokens/scripts/make_vectors.py).
- Premises, not proved: the lexer, the delimiter matching, the readers of expressions, of
  task expressions and of `quant` types, and that the Rust function computes the Lean one.

## Controls

- `compiler/tests/statement_heads.rs`: 13 tests over nine routes. Each program compiles
  without the marked text and is refused with it where it stands.
- 32 mutations, one or more for each reader and route check (26 of the Rust code, 6 of
  the Lean table), all caught ([mutations.log](mutations.log)).

## Moves

No verdict, lock, pin or emitted C moves. Refusals that move, all refused before and now:

- `pipe_drop_stage.rs` pins two: `move returned |> drop;` `Q013` to `Q000`, and
  `returned |> move;` `Q500` to `Q000`. The parser refuses the token that was dropped.
- The other texts of the census, pinned by no test: a statement that begins with no word was reported as an
  unknown name or by a later reader, now `Q000` at its first token; `match` arms are read
  from the first block; `drop p.x;` with an unknown `p` is reported at the `.`.
- A child scope of the mutex route with one word too many: `Q600` at that word, not at the
  statement.

## Proposed text for row R07

Replace "statement heads are not covered (SOURCE-STATEMENT-HEAD-TOKENS-UNREAD)" by:

> Statement heads are read to their end by the same reader and a block ends its statement;
> a scope clause or a field path that a route gives no meaning is refused by that route
> (2,723 shared vectors with the declaration forms).

## Left open

- `SOURCE-CONTRACT-SIGNATURE-TYPES-UNREAD` (new): in a contract file,
  `module contract; extern fn f(p: 7 7) -> unit;` and `-> 7 unit` compile. A `.qr` source
  refuses the same type (`Q020`).
- `SOURCE-DECLARATION-CLAUSES-WITHOUT-A-READER` is unchanged and out of scope.
- On the task-mutex route a refused spawn statement is reported by the route tried next, at
  the statement's `spawn`, not at the stray token.

## Gate

Scoped gate at `66635992d` (`gate_scope.py --base 7745d77e0`), exit 0, 9 steps. Later commits
change records only.

| step | exit | result |
|---|---|---|
| submodules, fmt | 0 | |
| Clippy, 11 packages and 7 targets of the measure plugin | 0 | |
| Lean, 2 modules | 0 | 1 audit |
| Python suite | 0 | 939 tests |
| Rust suite, scoped | 0 | 11,514 passed, 0 failed, 27 ignored, 847 units |
| two probes | 0 | |

By hand: Clippy 1.100.0 with `-D warnings` on the three changed crates, for the host and for
`x86_64-pc-windows-msvc`, exit 0. All 776 Lean audits pass on 4.35.0. The two modules and the
audit also build on 4.37.1. Axioms on 4.35.0: `propext` and `Quot.sound` at most; on 4.37.1
the same statements also list `Classical.choice`. No placeholder on either. The full Lean build was killed twice by its memory limit, at 12 GB and
at 16 GB, while `QCore.ExecutionCoverage` (12.4 GB) built beside
`QCore.GuardCorrelatedCensus` (5 GB); neither is of this card. The third run, at 16 GB,
went on from the modules already built.

Not run: the full gate, the provider packages' own steps, native Windows and macOS.
