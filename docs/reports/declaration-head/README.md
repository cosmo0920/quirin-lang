# FUNCTION-NAME-TAIL-IS-DISCARDED: nothing stands between a declared name and what opens the rest

Row R07. Base `c750883ee`. The rule was written by the card
[MUTEX-FACT-USE-AFTER-OPEN-WRITE](../mutex-fact-use-after-open-write/README.md)
(`9dbda6156`, `29a0149ff`), held there, and restored here unchanged.

**Increment.** `fn main 7 7 () -> i32 …`, `fn main<T>() -> i32 …` and
`unsafe extern fn f 7 (…) -> unit;` compiled, and the extra tokens were dropped.
Each is refused at its own span (`Q000`). Error types, resource types, type
aliases, constants and verifier scopes had the same defect and the same fix.
Contracts go through the same parser.

## The decision

The parser's `GOLDEN` test source declared `fn work[file_count: Idx<Count<File>>](…)`.
No route read that binder, and neither the spec nor the grammar page has the form.
On 2026-12-28 the user decided to drop it from the golden. The old head is now a
refused case of `compiler/tests/declaration_head.rs`. A binder list that is read
would be a feature of its own.

## Evidence

- `QCore.DeclarationHead` states the rule; the parser is compared with it on 291
  item lists.
- Mutations: `mutations.log`, 12 of 12 caught; the script is
  `../mutex-fact-use-after-open-write/scripts/head_mutations.py`. Run on
  `29a0149ff`, whose rule is this one.
- Census, in the same report: of 1,446 tracked source and contract files none
  moves. Of 81,285 texts the test suite compiles, seven do. One was accepted, the
  hidden-name probe `fn main#closure1()`, whose test allows either answer. `fn main<T>(`
  and `fn painter<T>(` on the task-mutex route go from `Q600` to `Q000`, the old
  golden from `Q038`, and two contract texts from `Q401`.

## Left open

`SOURCE-DECLARATION-BODY-TOKENS-UNREAD`: stray tokens inside some declarations and
before an `if` condition are still dropped.
