# K2-BUILTIN-BIT-COUNTS remainder: prediction

Frozen before any tip measurement. Base `e1b96cd04` (r106); no card merged.

**Disclosure.** The gateway code (`bit_count_paths.rs`, the guard-reader
changes in `bit_count_builtins.rs`, the `typed_access_path` hook), the Lean
(`QCore.BitCountBuiltins` amended, `QCore.BitCountPaths` new) and the
fixtures were drafted in the worktree before this file was committed. The
drafted code was run only on the card's fixtures: the probe units of
[probes/probe1.txt](probes/probe1.txt), whose base answers the probe commit
pins ([probe1.base.out](probes/probe1.base.out)) and whose tip answers are
[probe1.tip.out](probes/probe1.tip.out). Nothing was measured on a native
route; the base side of the opt-in current and system runs was in an audit
slot.

## The readings as drafted

1. An integer constant expression (literals, `sizeof` of a standard integer
   or object-pointer type at Clang's target widths, integer conversions,
   `!`, unary `-`, `+ - *`, comparisons, `&&`, `||`; every value exact in its
   node's type) decides its edge; a site reached only by the edge never
   taken is unreachable and admitted whatever its operand (statement forms
   on structured flow only).
2. `x = A ^ B` (stable local, unsigned, no operand conversion; stable named
   objects, or loads through stable pointers with no store between the test
   and the declaration) is nonzero on an edge proving `A != B`.
3. `continue` / `break` end an early exit as `return` does.

## Census

Of the route's libraries only librdkafka's `snappy.c` and `lz4.c` spell a
bit-count builtin (K2-BUILTIN-BIT-COUNTS's census).

| Function | Shape (preprocessed) | Expected at tip |
|---|---|---|
| `LZ4_NbCommonBytes` (`lz4.c`) | `if (LZ4_isLittleEndian()) { if (sizeof(val) == 8) ctzll((U64)val) else ctz((U32)val) } else { same with clz }`, `reg_t` = `U64` | **Unknown -> Safe, conditioned on `bit-count-entry-nonzero:LZ4_NbCommonBytes:0`**: the 64-bit arms are premised on the formal (static, only direct calls), the `(U32)val` arms are in the dead `else` of `sizeof(val) == 8` (8 on this LP64 target); the four return leaves 451/453/457/459 go |
| `LZ4_count` (`lz4.c`), its only caller | line 472 in the `else` of `if (!diff)`; line 477 after `if (!diff) { …; continue; }` | **stays Unknown** (leaves 466, 467, 468, 470, 474, 475, 476, 482 remain); both calls discharge the premise, so leaves 472 and 477 (``call to uncontracted function `LZ4_NbCommonBytes` ``) go, and the row lists the premise (attribution by declaration) |
| `find_match_length` (`snappy.c`) | `u64 x = get_unaligned64(…) ^ get_unaligned64(…)` after a false `get_unaligned64(…) == get_unaligned64(…)` under `__builtin_expect` | **unchanged**: the operands are calls, not stable objects or loads; its leaf 20021 keeps the unmet-premise text |
| `find_lsb_set_non_zero{,64}`, `log2_floor` | | unchanged Safe |
| callers of `LZ4_count`, `compress_fragment` | | unchanged (their callees stay Unknown) |

## Predicted moves

* opt-in current (`--monkey-linked`): `LZ4_NbCommonBytes` Unknown -> Safe
  (premise-conditioned); `LZ4_count` leaf changes only; no other move or
  leaf change.
* system (eight Fluent Bit engine files, none spelling a bit count): none.
* No Safe -> Unknown; no Unsafe added or removed.

```measure-prediction
route corpus
move librdkafka::lz4.c::LZ4_NbCommonBytes Unknown -> Safe
route twelve-home
move librdkafka::lz4.c::LZ4_NbCommonBytes Unknown -> Safe
route system
none
route slice
none
```

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have (`build/cycle19`); the card records the refusal and measures
the opt-in current and system routes from `git archive` trees of base and
tip, each with its own release binary.
