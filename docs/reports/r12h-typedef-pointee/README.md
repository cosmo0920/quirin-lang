# R12H-TYPEDEF-POINTEE: rule 12h reads a typedef pointee as the type it names

Gateway rule **12h** amended; base `abafca070`. Landing is not approved.

## 1. The cost this card removes

R12H-PLAIN-NAME-VIEW-AT-ACTUAL (`e60e5d783`) keeps a cast of a plain name at a
call actual only where rule 10k's FL-05 table admits it. The table reads the
pointee's spelling. Clang gives `BYTE *` no desugared spelling, so `(BYTE *)p` was
refused where `(unsigned char *)p` is admitted. On Fluent Bit (`1a9b0d532`, 4,967
functions, gateway `2bf5f0a96`) the refusal moved 46 functions from Safe to Unknown.
By reading the source, 45 of them come from a typedef of a builtin type or a tagged
struct, and one casts to a union.

## 2. The change

`typedef_view_pointee.rs` collects what every typedef declaration of a name in the
unit resolves to. The plain-name check replaces the name by that type on both sides
of every cast, and then asks the same table (`peel_pointer_actual_reading`). The
table, the composition rule and its other readers are unchanged.

A name is read only as a builtin scalar or as a `struct` whose tag the unit declares,
and only when all its declarations agree. Everything else stays refused: a union, an
untagged record or enumeration, a pointer, an array, a name with two meanings.

**One case becomes stricter.** With `typedef volatile int vint;` and `vint *v`, the
view `(const char *)v` was Safe: the table refuses a dropped `volatile` but did not
see it behind the name. It is now refused. `_Atomic` is treated the same.

## 3. Lean and tests

`QCore.UncastLaterLowerings`: `two_types_under_one_name_are_never_read`,
`a_name_that_is_not_read_is_refused`, `a_hidden_qualifier_survives_join`,
`a_hidden_qualifier_is_refused`, `an_undeclared_tag_is_refused`,
`a_named_type_is_read_as_written`. 80 shared vectors check the Rust reader.
`tests/r12h_plain_name_view_at_actual.rs` gains 16 refused and 10 admitted views; its
25 older cases keep their verdicts. Two cases join the never-Safe corpus.

## 4. Measured on Fluent Bit

Revision `1a9b0d532`, 4,967 functions, the same contracts (tree `cef05e1cd`) for both
binaries, 2027-01-02:

| Binary | Safe | Unknown | Pending | Unsafe |
| --- | ---: | ---: | ---: | ---: |
| base `61ad311b6` | 1,237 | 3,653 | 59 | 18 |
| this card | 1,283 | 3,607 | 59 | 18 |

46 functions move from Unknown to Safe and nothing else moves. 22 more keep their
verdict with at least one fewer or a different reason; none only gains reasons. The
logs are private (`private/r12h-audit3`).

## 5. What stays open

- `R12H-ARRAY-NAME-VIEW-AT-ACTUAL` (precision): `(void *)tls_builtin_cert`, an array
  name, is refused since `e60e5d783` because the table does not peel the decay.
- A member view (`(BYTE *)s->buf`) still asks the table with the typedef's name.
- Not from this card: a pointer used after a call that *consumes* it is Safe, with
  or without a cast (`d_consume(t); d_len(t);`). A use after a release is refused.
