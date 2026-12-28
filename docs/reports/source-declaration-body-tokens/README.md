# SOURCE-DECLARATION-BODY-TOKENS-UNREAD: a declaration is read to its end

Row R07. Base `6db2669db`. It continues
[FUNCTION-NAME-TAIL-IS-DISCARDED](../declaration-head/README.md), which covers the
token after a declared name.

**Increment.** `const C: i32 7 7 = 0;`, `type R = 7 7 fn;`, `error E { A 7 7; }`,
stray tokens in a resource type and `if 7 7 (true)` compiled, and the extra tokens
were dropped. One reader now reads each form to its end and refuses any other token
at its own span (`Q000`). The same holds for the clauses of an `extern fn` and for
commas that follow no parameter. No tracked source, contract or golden program moves.

## What was measured before the change

- **Census.** None of the 1,446 tracked `.qr`, `.qv`, `.qrlib` and `.qcore` files
  relies on a dropped token, and neither does the parser's golden source. Of 17,549
  other texts (string literals of the tracked Rust and Python files, fenced blocks of
  the Markdown), 63 get another message or position. All 63 were refused by the compiler
  before and are refused now. Ten of them were accepted by the parser alone: six
  `format!` templates with `{{` and four Rust constants.
- **Sweep.** One of six stray tokens (`7`, `zz`, `,`, `;`, `<`, `fn`) was put before
  every token of each of the 438 texts that compile: 256,548 programs. 3,519 of them
  still compiled before the change and 2,130 do after it. With the extern fixtures and
  their contracts it is 208 before and 49 after, of 7,316. What still compiles outside
  a body is a comma after the last parameter or field, one more error variant, and the
  text of a contract clause; the first two are no dropped tokens. No text that
  compiles holds a constant or a resource type, so the sweep says nothing about these
  two; they were measured by hand-written programs and by the shared vectors.

| form | was accepted | now refused at |
|---|---|---|
| constant type, value | `const C: i32 7 7 = 0;`, `const C: i32 = 0 7 7;`, `const C: = 0;` | the first `7`; the `=` |
| type alias | `type R = 7 7 fn;`, `type R = i32 7;`, `type R = own<7 7>;` | the first unread token |
| error body | `error E { A 7 7; }`, `error E { A B; }`, `error E { A(7 7); }` | the same |
| resource type body | `… 7 7 footprint = x; …`, a repeated member, an unknown member | the same |
| `if` head | `if 7 7 (true) { … }`, also after `else` | the first `7` |
| extern clauses (new) | `extern fn f() -> i32 effects { io } 7 7;`, `effects { } effects { }`, `effects 7 7`, `effects { 7 7 }` | the same |
| parameters (new) | `fn main(,)`, `extern fn f(a: i32,,b: i32)` | the comma |

Already refused before the change, each measured with a stray `7`: the `dimension`,
`quant axis`, `module` and `#import` headers, `struct!`, and the fields of a record
(`Q051`, by its own route). `quant variant` stops earlier in the program tried (`Q020`),
so its head was not measured; `verify scope` was not tried.

## The rule

- `crates/qcore-frontend/src/declaration_body.rs` is a table: what is wanted next, and
  what an item does to it. An item that is not wanted is refused. The parser calls it
  for the six forms, the extern clauses and the parameter list.
- `proof/QCore/DeclarationBody.lean` is the same table. `reading_derives`: the items of
  a form that is read are derived from its grammar, one step each.
  `other_is_never_read`: a token with no part in these forms is in no form read.
  `refusal_ignores_what_follows`: later text cannot change a refusal or its index.
  `constant_shape`, `alias_shape`, `condition_shape`: the exact parts of these forms.
  `repeated_member_is_refused`, `incomplete_resource_is_refused`,
  `repeated_clause_is_refused`.
- 1,676 shared item lists, 103 of them read, are decided by Lean and compared with the
  parser in `compiler/tests/declaration_body.rs`. The expected values come from a
  third, separately written reader in `scripts/make_vectors.py`.
- Premises: the lexer, the delimiter matching, the readers of `quant` types, contract
  blocks and single parameters, and that the Rust function computes the Lean one. This
  is no refinement proof.

What a constant's value may be was nowhere stated. It is a literal or name, with
parentheses, `-`, `!` and binary operators. No route reads a constant, so this gives it
no meaning.

## Controls

- 40 whole programs with a dropped token, each refused at `Q000` at the marked place in
  the parser and the driver; 15 without it compile.
- 18 mutations, 12 of the Rust reader and 6 of the Lean table, all caught
  (`mutations.log`). In a first run two Lean mutants survived, a missing `repr` and a
  repeated clause, because no shared vector left out or repeated a whole member or
  clause. 73 vectors were added for this.

## Moves

No verdict, lock, pin, contract count or emitted C moves. Refusals that move: a missing
member of a resource type is reported at its `}`, not at `resource`; an `extern fn`
with a clause and no `;` before the end of the file is reported where the clauses stop,
not at the declaration.

## Proposed text for row R07

> A constant, a type alias, an error type, a resource type and the clauses of an extern
> function are read to their end by one reader, and any other token is refused at its own
> span (`QCore.DeclarationBody`, 1,676 shared vectors). Statement heads are not covered
> (SOURCE-STATEMENT-HEAD-TOKENS-UNREAD).

## Left open

- `SOURCE-STATEMENT-HEAD-TOKENS-UNREAD`: the sweep finds the same defect in statements.
  Two of these change the program. In `for i in 0..3 { print dec i; } 7 { print dec 5; }`
  the first body is dropped, and the C is that of `{ print dec 5; }`. `for i in 0..7 3`
  loops to 7. The others lose only the token: `drop a 7;`, `drop 7 a;`, `move`,
  `discharge`, `thread scope s 7 {`, `error region R 7 {`, `with lock m 7 as g 7 {`, and
  the statements of the disjoint-field task route.
- `SOURCE-DECLARATION-CLAUSES-WITHOUT-A-READER`: `fn main() -> i32 effects { 7 7 } { return 0; }`
  and `effects { banana }` compile on the route that models no effect. Every other route
  reads the row and refuses with its own code, so the parser leaves it to them. Likewise
  nobody reads the clause text of an `extern fn` contract inside a `.qr` file.
- The grammar page shows `error NAME;` in five examples. The parser never read that form.

## Gate

`scripts/gate_scope.py --base 6db2669db` at `4c818b76c`, exit 0, nine steps. The commit
after it changes only this report.

| step | exit | count |
|---|---|---|
| fmt, Clippy (2) | 0 | |
| Lean 4.35.0 | 0 | 770 audits |
| Python | 0 | 939 tests |
| Rust | 0 | 11,388 passed, 0 failed, 27 ignored |
| probes (2) | 0 | |

Two earlier runs were killed at the 16 GB memory cap, where Lean modules of other cards
were built beside Clippy; the six modules not yet built were then built one at a time.
Outside the gate: Clippy 1.100.0 on the host and `x86_64-pc-windows-msvc`, and the model,
vectors and audit on Lean 4.37.1, all exit 0. The provider gate was not in scope.
