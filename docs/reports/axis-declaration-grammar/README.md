# AXIS-DECLARATION-GRAMMAR: the token grammar of the axis declarations

Row R05, second of two cards, after
[AXIS-DECLARATION-VECTORS](../axis-declaration-vectors/README.md). Base `93f777dc8`.

**Increment.** Lean now has a parser from tokens to declarations for the
`dimension` and `quant axis` forms of `crates/qcore-frontend/src/parser.rs`. It
is proved to accept exactly the printed declarations. A text is proved to be
accepted exactly when it parses and `collectErrors` is empty on its parse. Each
error index is proved to name the slice it came from in the buffer that
`frontend.rs` rebuilds. The Rust parser agrees with it on 1,953 token lists. No
compiler source or verdict changed. One defect was found next to this grammar and
is registered, not fixed.

## What was proved

`proof/QCore/AxisDeclarationGrammar.lean`, for all token lists:

| Theorem | Statement |
| --- | --- |
| `parse_iff_print` | `parse tokens` gives `ps` exactly when `tokens` is the printed form of `ps` and `ps` is printable. |
| `parse_print`, `printAll_injective` | The parser inverts the printer, and two lists with one spelling are equal. |
| `named_count_is_not_read` | The only unprintable declaration is an axis over a dimension *named* `Count`: there `Count` always opens `Count<...>`. The parser refuses its spelling. |
| `accepted_iff_parses_without_errors` | A token list is accepted exactly when it parses and `collectErrors` is empty on its parse. |
| `accepted_iff` | The same without the parser: the accepted token lists are the spellings of the lists that satisfy `declarationsValid`. |
| `error_index_is_its_slice` | If the buffer's tokens are those of its cut slices and it parses, there is one slice per declaration, slice `i` alone parses to declaration `i`, and an error at index `i` names a name in that declaration. |
| `rebuild_slice` | For arbitrary texts, the offsets recorded for slice `i` cut text `i` out of the rebuilt buffer. |
| `locate_slice` | An offset inside slice `i` is looked up in slice `i`, at the same byte of text `i`. |

Declarations carry their mode here; `toDecl` drops it for `collectErrors`.

## Premises

- **The lexer.** The theorems start at tokens. In particular the tokens of the
  rebuilt buffer are taken to be the tokens of its slices in order.
- **The source parser's cut.** `Cut` says that a slice ends at its first
  semicolon outside brackets. That was read from `SourceParser::semicolon`.
- **Rust and Lean correspond.** This is compared below, not proved.

## How it is bound to Rust

`axis_declaration_grammar.vectors.json` has 1,953 token lists: 93 accepted, 247
with declaration errors and 1,613 that do not parse. They are the nine printed
forms and the empty text; four forms with every single deletion, cut, replacement
and insertion of a lexeme; every list of at most two declarations over one pool
of at most three names; and every three-declaration case of the first card. Lists with two or more
edits of one form are not in the family.

`compiler/tests/axis_declaration_grammar_vectors.rs`:

- `parser_reads_every_token_row_as_lean_does` compares the parsed declarations
  with their modes, the collected errors, or the token at which the parser stops.
  Each row is spelled with three kinds of whitespace and comment, and a token
  outside the grammar with 14 spellings.
- `rebuilt_slices_report_lean_errors_at_the_original_bytes` sends the rows through
  `parse_source_program` and `elaborate_source`, between two other dimensions and
  between constants. 3,885 runs
  reach the slice buffer (2,865 refused by the parser). Each reports its `Q016`
  at the original byte of the token or declaration that Lean names.

Parser messages are not modelled, only the position. Mutations of the parser, the
slice buffer and the Lean grammar are in the
[first card's log](../axis-declaration-vectors/mutations.log); all were caught.

## Findings

1. **Rust and Lean agree** on every row. There was no disagreement to report.
2. **A function's first block can be discarded** (follow-up
   `FUNCTION-TAIL-BLOCK-IS-DISCARDED`). `SourceParser::function_body` takes a
   brace group as the body only when a declaration or the end of the file
   follows. Otherwise it reads on, and the earlier group becomes part of the
   signature. After an `effects` clause nothing refuses the leftover. Measured with
   `compile_files` on the base:

   ```text
   fn main() -> i32 effects { } { return undefined_name; } 7 7 { return 0; }
   ```

   This compiles, and the emitted C returns 0. The first block, its unknown name
   and the stray `7 7` get no diagnostic. Without `effects` the driver refuses
   such a function with `Q020`, although `parse_source_program` and
   `elaborate_source` accept it. It is outside this card, so nothing was changed.
3. **The quant shorthand reports a second `Q016`** beside the parser's when an
   axis mode is spelled `quant`. The test reads the parser's one.

## Files

- `proof/QCore/AxisDeclarationGrammar.lean`, `proof/AuditAxisDeclarationGrammar.lean`.
- `proof/QCore/Vectors/AxisDeclarationGrammarVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-frontend/tests/vectors/axis_declaration_grammar.vectors.json`, from
  `scripts/make_grammar_vectors.py` in this directory.
- `compiler/tests/axis_declaration_grammar_vectors.rs`.

The proposed text for row R05 is in the
[first report](../axis-declaration-vectors/README.md#proposed-row-text-not-applied).

## Gate

One scoped gate covers both cards: see the
[first report](../axis-declaration-vectors/README.md#gate).
