# K2-CALLER-NONZERO-PRECONDITION: prediction

Frozen before any tip measurement. Base `431700364` (r90).

**Disclosure.** The gateway code (the entry premise in
`bit_count_builtins.rs`, its call-site rewrite and the two hook lines in
`legacy_literal_premise.rs`), the Lean module `QCore.BitCountEntryPremise` and
the fixtures were drafted in the worktree before this file was committed. The
drafted code was run only on the card's fixtures (the probe units of
[probes/probe1.txt](probes/probe1.txt), whose base answers the probe commit
pins); nothing had been measured on a native route. The base side of the
opt-in current and system runs was in progress in an audit slot.

## The rule as drafted

A bit-count site rule 94 refuses only for want of a guard, whose operand is
the function's unwritten formal read through widening conversions, is
admitted under the entry premise `bit-count-entry-nonzero:F:K` when the
function has internal linkage and every other use of its name in the unit is
a direct call or a file-scope prototype. The premise is carried (ARM
obligations, as rule 90's) into every row whose derivation reaches `F`, its
own row included: such a row is Safe only conditioned on it, never
unconditionally. Every call of `F` whose actual at `K` is not a site rule 94
admits (stable named object through widening conversions, a guard proving it
nonzero) is refused, naming the premise. Narrowing conversions stay refused.

## Census at base

K2-BUILTIN-BIT-COUNTS's census stands: of the route's libraries only
librdkafka's `snappy.c` and `lz4.c` spell a bit-count builtin.

| Function | Shape | Expected at tip |
|---|---|---|
| `find_lsb_set_non_zero` (`snappy.c`) | `static inline RD_UNUSED int f(u32 n) { return rd_ctz(n); }` | **Unknown -> Safe**, conditioned on `bit-count-entry-nonzero:find_lsb_set_non_zero:0` (static; its only call, in the 32-bit `find_match_length`, is in a preprocessor arm the measured configuration may leave out) |
| `find_lsb_set_non_zero64` (`snappy.c`) | `... (u64 n) { return rd_ctz64(n); }` | **Unknown -> Safe**, conditioned on `bit-count-entry-nonzero:find_lsb_set_non_zero64:0` |
| `find_match_length` (`snappy.c`), the caller | `u64 x = LOAD(s2) ^ LOAD(s1 + matched); f64(x)` after a false `LOAD == LOAD` (or the 32-bit arm's `u32 x` likewise) | **stays Unknown**: no guard tests `x`; that call is refused naming the premise (its leaf text changes at most from ``call to uncontracted function `find_lsb_set_non_zero{,64}` `` to the unmet-premise text or the position's own text) |
| `LZ4_NbCommonBytes` (`lz4.c`) | 64-bit arms `__builtin_c{t,l}zll((U64)val)`, 32-bit arms `__builtin_c{t,l}z((U32)val)` | **unchanged Unknown**, four base leaves byte for byte: the 32-bit arms narrow `val` (a narrowing does not keep a nonzero value nonzero), so the body is refused whole |
| `LZ4_count` and other callers of `LZ4_NbCommonBytes` | | unchanged (the callee has no contract) |
| `compress_fragment` and callers of `find_match_length` | | unchanged |

## Predicted moves

* opt-in current (`--monkey-linked`): `find_lsb_set_non_zero64` Unknown ->
  Safe (premise-conditioned); `find_lsb_set_non_zero` Unknown -> Safe
  (premise-conditioned) if the row is analysed; at most one leaf change in
  `find_match_length`; no other move.
* system (eight Fluent Bit engine files, none spelling a bit count): none.
* No Safe -> Unknown; no Unsafe added or removed.

```measure-prediction
route corpus
move librdkafka::snappy.c::find_lsb_set_non_zero Unknown -> Safe
move librdkafka::snappy.c::find_lsb_set_non_zero64 Unknown -> Safe
route twelve-home
move librdkafka::snappy.c::find_lsb_set_non_zero Unknown -> Safe
move librdkafka::snappy.c::find_lsb_set_non_zero64 Unknown -> Safe
route system
none
route slice
none
```

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have (`build/cycle19`); the card records the refusal and measures
the opt-in current and system routes from `git archive` trees of base and
tip, each with its own release binary.
