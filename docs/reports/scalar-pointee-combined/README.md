# SCALAR-POINTEE-COMBINED

Main's `53f2dcf0b` (MAY-ALIAS-SCALAR-POINTEE) relates a read through a pointer to a
scalar to a release of another pointer that may denote the same object (C11 6.5p7).
That closed a real gap: `k_free(q); return *p;` with two `int *` was `Safe`. It asked
for no reason why two pointers may be two objects, so provable bodies and every
destructor of a record with two buffers left `Safe`, and main's own suites failed.

This card keeps main's relation. It adds the reasons, one stated premise, and it closes
one gap that it found. Gateway rule **5f** is amended.

## 1. What decides now

There is one classifier (`record_pointer_class::PointedRecord`). A *scalar pair* is two
related classes of which at least one is a scalar or a character type. Only the reader of
Clang's tree (`legacy_source_record_reads`) relates a scalar pair. It asks these, in this
order, and refuses the pair when none holds:

| Reason | What it asks |
|---|---|
| provenance, inequality, released-here | as for records |
| older | the read name only holds what the caller passed, null, a literal or a variable's address; the released one only holds acquisitions of this body |
| uncaptured | the released pointer, or the address of a variable released in place, is never copied |
| live | all that the read may go through was acquired here and is live |
| owned members | the premise of section 2 |

An expression that the walk does not know counts as a copy. So does a call whose
contract says more than its modes. A pair of records gets none of the last four and
keeps main's answer. So does a pair with an unread class (a `void *`).

## 2. The premise P-OWNED-MEMBERS

The user chose it. It is stated, not proved:

> a record owns what its members point to: each member, however deep, points to an
> object of its own, and none of them is the record

`legacy_owned_members.rs` holds the text and the checks. It tells `o->b` or `o` from a
released `o->a` only when

- both are member paths from one automatic name, declared once, that is not bound again
  between the two;
- the read is not at or under the released member;
- no member on either path is a member of a union;
- the body, and each function of the unit that it calls, stored nothing in a member on the
  paths before that but null or a new object. A store through a pointer, a copy of a whole
  record and an address taken of a pointer member count as such a store.

It keeps relating two formals, a formal and a member of another record, one member
released twice, and array elements.

**On a row.** The row lists it in `rule_obligations.premises`, as `P-BORROW-FRAME` is
listed: rule `5f`, name `P-OWNED-MEMBERS: a record owns ...`. A caller that reads the
summary of such a body lists it too. A row that does not rest on it does not list it
(`a_row_lists_the_premise_it_rests_on`).

**What it can miss.** `void w(struct t *o) { free(o->a); free(o->b); }` is `Safe` when a
caller made `o->a == o->b`. The row says so through the premise.

## 3. The gap: a call that takes an argument

`struct s *m = k_adopt(u); k_free(m); k_use(t);` was `Safe` on main. `k_adopt` consumes
`u` and returns an owned object, which may be `u`, and `t` may be `u` too. RELEASED-HERE,
the provenance answer and RELEASED-IN-CALLEE each took any owned result for a new object.

Now such a result is new only when every argument it took over was a plain name that was
itself new, and the names that may denote those arguments may denote the result
(`may_alias::takes_over`, `adopted_tainted`). An allocator that only borrows its arguments
is not touched. An argument is also taken over when a clause beside `resource_borrowed`
says that some return consumes or releases it (`resource_consumed_on_nonnull_result`,
`resource_released_on_return`).

9 of the 700 production contracts with an owned result take an argument:
`cfl_variant_create_from_array`, `cfl_variant_create_from_kvlist`,
`flb_upstream_node_create`, `map_object`, `otel_cfl_object`, `json_cfl_object`,
`flb_endpoint_provider_create`, `rd_kafka_op_req0` and `rd_kafka_op_req`. The cost on Fluent Bit is not measured here.

## 4. `read_uncompressed_length` (snappy.c)

Main lost this row with "indirect memory access is outside the resource projection" and
no pair. The cause is `void_view::view_has_alias_peers`, not the typed peers. It refuses a
view such as `*(const unsigned char *)(ip)` when the body declares any pointer that the
view is related to, because once no other reader related the view. With a character class
that is every pointer. The reader of the tree reads the view as its type and relates it to
each release, so this check now asks for records only, as it did before `53f2dcf0b`. The
function releases nothing and is `Safe` again
(`a_character_view_beside_other_pointers_is_read`). After a release of `q` the same views
are still refused, for `a/q`. A view also keeps the class of the name it is over
(`a_view_of_a_scalar_pointer_keeps_the_class_of_its_name`).

`53f2dcf0b` also counted a scalar base as a record base in `typed_field_access.rs`. That
is taken back: it changed no fixture, and other rules read that list as records.

## 5. Verdicts that moved against main

From fixtures run on both trees.

| Shape | main | now | Why |
|---|---|---|---|
| `m = new(); free(m); use(o->v)`; the same with a file-scope `g`, with `if (c) t = u;`, with `s[1]`, with `return m` on another path; the loop that fills and frees a collection | Unknown | Safe | uncaptured |
| `free((char *) q); p[0]` with `double *p`, `int *q` | Unknown | Safe | a cast says nothing new of a name that has a class |
| `a = new(); b = new(); free(a); use(b);` and two new elements of an array | Unknown | Safe | live |
| destructors that release one or more scalar members of `o`, then `o` | Unknown | Safe | P-OWNED-MEMBERS |
| `read_uncompressed_length`, and a character view beside other pointers | Unknown | Safe | section 4 |
| `m = k_adopt(u); free(m); use(t)` | Safe | Unknown | section 3 |

`void w(struct s *t) { struct s *m = k_new(); k_free(m); k_use(t); }` and the reader of
`&o->v[1]` stay `Safe`. No `Unsafe` became `Safe`.

## 6. `neighbours`

Its expected vectors are unchanged; none was pinned again. Main reported extra
`.../cio_chunk_open()` pairs. That function fills `ch->name` with its own allocation and on
a failure releases it and then `ch`. No caller has a pointer to that name. A member that a
callee acquired for a record that it made, never copied, and released just before that
record now relates to no scalar of the caller. The pairs at lines 214 and 259 stay: they
are of records.

A callee that releases a member of its formal is read as releasing that member of the
caller's argument, so the premise can tell another member apart.

## 7. Tests

- `tests/scalar_pointee_alias.rs`: main's cases and those of the older branch in one
  suite, with a verdict lock.
- Seven cases of the never-Safe corpus. Three break the premise by a store.
- `member_effect_component_scope`, `member_effect_summary`, `member_release_untyped_base`:
  the positive expectations are main's. One member released twice gains its own pair
  (`opts->ns/opts->ns`). A callee that releases a member of each of two formals has no
  summary now, because one may be the other.
- `released_in_callee_alias` and `void_release_alias`: one shape each was `Safe` while a
  string related to no record. It is `Unknown`: a formal against a member of another
  record.
- Seven inline suites and eight locks gain `READ/RELEASED` diagnostics. Each verdict is the
  one it had. `retry_lifetime` loses two (`src/sds`, `dup/sds`): `sds` is the result of a
  call that main's contract says is new. The unit's own body contradicts that contract, so
  the call itself is refused and the row stays `Unknown`.
- [Mutations](artifacts/mutations.txt), made by [mutate.py](artifacts/mutate.py).
  61 of 62 are caught. One survives: `an-element-that-took-an-argument-is-new`. The check asks that a live array
  element was not made by a call that took an argument. Such a call is not lowered as an
  element store today, so no body reaches the check. It stays as a guard.

## 8. Lean

`QCore.MayAlias` states the premise (`Members.Owned`) and proves that two paths of one
record reach two objects (`two_paths_reach_two_objects`), that null and a new object keep
it, and that another pointer may break it (`storing_another_pointer_may_break_it`). It
proves each reason (`a_live_read_reads_no_released_object`,
`an_older_read_reads_no_acquired_object`, `an_uncaptured_object_has_no_other_reader`), that
a pair of one released object with no reason is refused, that a pair of records rests on
none of them, and that an adopted result never discharges. Shared vectors check the Rust
functions against these. That the walk finds every read, write and copy is tested, not
proved.

## 9. What stays open

- `MAY-ALIAS-SCALAR-MEMBER-ADDRESS`, on main too: `int w(int *p, struct s *q) { k_free(q);
  return *p; }` is `Safe`, though `p` may be `&q->n`.
- The premise does not reach a record named at file scope, array elements, or a list loop
  that binds its name again (`l = x`). They stay `Unknown`.

## 10. Checks

Base `7db839a22` (branch `fix/main-build-and-tests`, on main `7757c4477`).

- Rust suite: 14121 passed, 43 failed, 28 ignored, in 28 failing units. The same 28 units
  on the base fail 54 tests. No test fails here that passes there, and 11 tests that fail
  there pass here. `member_effect_component_scope`, `member_effect_summary`,
  `member_release_untyped_base` and `neighbours` pass.
- After that run two suites were pinned to diagnostics of the scalar relation:
  `indirect_access_sole_residuals_r3` (three cases) and `out_slot_call_write_aliasing`
  (three tests). No verdict moved. Both pass, run alone. The digest of the binding
  manifest in `formal-leaves.json` was corrected too. The full suite was not run again, so
  39 failures in 26 units are expected.
- Lean: 822 audits pass on 4.35. Clippy, `fmt`, the rule, vector, root and index checks
  and the verdict locks pass.
- Python: 940 of 943 pass. The three that fail do so on main too: unenrolled hand-copied
  vectors, directory literals and tree walks.
- Not measured here: Fluent Bit.
