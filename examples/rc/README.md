# Reference Counting — `source.rc.v1`

Single-threaded, Rust-style reference-counted shared ownership (`Rc<T>`) with
local bidirectional type inference, deterministic scope-exit release (RAII),
and C11 lowering. Activated by `#import std.rc;`.

| Program | What it shows |
|---|---|
| [`shared_counter.qr`](shared_counter.qr) | Local bidirectional inference (`rc_new(42)` inferred as `Rc<i32>`, `let wide: Rc<u64> = rc_new(100)` checked against its annotation), explicit `rc_clone`, automatic LIFO release when leaving a nested `{ ... }` block, and automatic release on `return;` without returning the `Rc` values |
| [`shared_packet.qr`](shared_packet.qr) | `Rc<Packet>` wrapping a nominal record with an owned `bytes(16)` leaf, nested `Rc<Wrapper>` holding a cloned `Rc<Packet>` in a nested block scope, shared read-only field reads (`rw.seq`, `r1.tag`), and cascading depth-first destruction (`qcore_bytes_drop`) when the last strong count reaches zero on scope exit |
| [`calls_and_branches.qr`](calls_and_branches.qr) | Cross-function `Rc<T>` return handoff (returning `Rc<i32>` while unwinding non-returned locals), by-move helper calls, and `if`/`else` branching with automatic branch-local release and strict outer custody join |

## The form

```ebnf
import  = "#import", "std.rc", ";" ;
type    = "Rc", "<", TYPE, ">" ;
stmt    = "let", NAME, [ ":", TYPE ], "=", "rc_new", "(", EXPR, ")", ";"
        | "let", NAME, [ ":", TYPE ], "=", "rc_clone", "(", NAME, ")", ";"
        | "let", NAME, [ ":", TYPE ], "=", "rc_get", "(", NAME, ")", ";"
        | "let", NAME, [ ":", TYPE ], "=", NAME, ".", NAME, ";"
        | "drop", NAME, ";"
        | "{", { stmt }, "}" ;
```

## Rules

1. **Local bidirectional type inference.** `let r = rc_new(42);` synthesizes
   `Rc<i32>` from the integer literal default; `let wide: Rc<u64> = rc_new(100);`
   checks the literal against the annotated inner type `u64`.
2. **Scoped deterministic release (RAII) and linear handle custody.** Every
   `Rc<T>` handle is tracked by the custody checker (`QCore.RcCustody`):
   - `rc_new` allocates a heap control block with `strong = 1` and moves its
     payload in.
   - `rc_clone` creates a distinct handle and increments `strong` (with
     `SIZE_MAX` overflow abort in C11). Bare `let c = r;` refuses at `Q054`.
   - Leaving a `{ ... }` block or returning from a function without returning
     the `Rc` value automatically drops all live `Rc`-allocated bindings in
     reverse declaration order (LIFO). When `strong` reaches `0`, owned leaves
     (such as `bytes` or nested `Rc<U>`) are destroyed depth-first before `free`.
   - Explicit early `drop r;` is also permitted; double-dropping or using a
     handle after explicit `drop` refuses at `Q054`.
3. **Shared immutability.** `rc_get(r)` and `r.field` read copyable scalar
   values out of a shared `Rc<T>`. Mutating through `Rc<T>` or moving an owned
   field (`bytes` or nested `Rc<U>`) out of `Rc<T>` refuses at `Q052`.
4. **Acyclic and single-threaded (`!Send`).** Nominal record graphs containing
   `Rc<T>` must be acyclic (`Q051`), so reference counting cannot form leaks via
   cycles. `Rc<T>` uses non-atomic `size_t` counts and is `!Send`.

## Transcripts

`shared_counter.qr` prints the `i32` read inside the nested block, the `i32`
read from `original` after the block exited, and the `u64` read from `wide`:

<!-- transcript: shared_counter stdout -->
```text
42
42
100
```

`shared_packet.qr` prints `rw.seq` (`i32`) inside the nested block and `r1.tag`
(`u32`) after the nested block released `Wrapper`:

<!-- transcript: shared_packet stdout -->
```text
99
7
```

`calls_and_branches.qr` prints `77` from `print_if_positive(a_clone)`, `77`
from the surviving `a` in `main`, and `0` from the `else` branch on `-5`:

<!-- transcript: calls_and_branches stdout -->
```text
77
77
0
```

## A refused program

Copying an owned `Rc<T>` handle without `rc_clone` is refused at `Q054`:

<!-- refusal: Q054 -->
```qcore
#import std.rc;

fn main() -> unit effects { alloc } {
    let r = rc_new(42);
    let c = r;
    return;
}
```

## Running it

```sh
cargo test -p qcore-compiler --test examples_suite
cargo test -p qcore-compiler --test std_rc
```

`examples_suite` compiles both programs through the real pipeline, asserts they
take `source.rc.v1`, builds the emitted C11 under
`-std=c11 -Wall -Wextra -Werror -pedantic`, runs it under ASan/UBSan (and LSan
on Linux), and compares stdout against the transcripts above. Both programs
rely on automatic scope-exit release (no manual `drop` statements), so LSan is
a positive leak control for both block-scope and function-scope reclamation.
