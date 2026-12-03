Profile `call-boundary-fixtures`, source revision `fixtures-sha256:92ac517b1ac0bc8c80d856521c22353b75c53b8fe51d9e612943d81a2cd20472`.

| Measure | Value |
|---|---|
| Invalid controls | 24; false Safe: 0 |
| Positives | 11 Safe, 1 below Safe |
| Abstentions | 8 correct, 0 incorrect |
| Preserved assumptions | {'lost': 0, 'preserved': 34} |
| Postconditions | {'unavailable': 24} |
| Wrapper equivalence | {'unavailable': 2} |
| Row transitions | {'Safe -> Safe': 11, 'Unknown -> Unknown': 14, 'Unsafe -> Unknown': 12, 'Unsafe -> Unsafe': 7} |
| Failures | 0 |

Accounts: unavailable: no row of either report carries `call_boundaries`; no analyser route writes it until CALL-BOUNDARY-ACCOUNT-RECORD, so postconditions and wrapper equivalence are not measured, never matched.

| Case | Kind | Row | Base -> tip | Leaves (Unknown / Pending rows) |
|---|---|---|---|---|
| case1/discarded | positive | `fixtures/case1/discarded.c` `caller` | Safe -> Safe |  |
| case1/stored_back | positive | `fixtures/case1/stored_back.c` `caller` | Safe -> Safe |  |
| case1/stored_back_loop | positive | `fixtures/case1/stored_back_loop.c` `caller` | Safe -> Safe |  |
| case1/cfl_stored_back | positive | `fixtures/case1/cfl_stored_back.c` `caller` | Safe -> Safe |  |
| case1/cat_utf8_stored_back | positive | `fixtures/case1/cat_utf8_stored_back.c` `caller` | Safe -> Safe |  |
| case1/result_read | positive | `fixtures/case1/result_read.c` `caller` | Safe -> Safe |  |
| case1/disjoint_work | positive | `fixtures/case1/disjoint_work.c` `caller` | Safe -> Safe |  |
| case1/transfer_reversed | invalid-control | `fixtures/case1/transfer_reversed.c` `caller` | Unsafe -> Unsafe |  |
| case1/cleanup_removed | invalid-control | `fixtures/case1/cleanup_removed.c` `caller` | Unsafe -> Unsafe |  |
| case1/guard_spanning | invalid-control | `fixtures/case1/guard_spanning.c` `caller` | Unknown -> Unknown | unknown_alias: unresolved resource identity `s` |
| case1/reassigned | invalid-control | `fixtures/case1/reassigned.c` `caller` | Unsafe -> Unsafe |  |
| case1/equal_size_leak | invalid-control | `fixtures/case1/equal_size_leak.c` `caller` | Unsafe -> Unsafe |  |
| case1/stored_back_untested | invalid-control | `fixtures/case1/stored_back_untested.c` `caller` | Unknown -> Unknown | unknown_alias: unresolved resource identity `s` |
| case1/alias_after_release | invalid-control | `fixtures/case1/alias_after_release.c` `caller` | Unknown -> Unknown | unsupported: use of `tmp` after its object moved or its parent changed (interior-borrow-ended) |
| case1/result_nested | abstention | `fixtures/case1/result_nested.c` `caller` | Unknown -> Unknown | unknown_alias: unresolved resource identity `s`; unsupported: nested call `flb_sds_printf` inside a modeled call is outside the resource projection |
| case1/contract_absent | abstention | `fixtures/case1/contract_absent.c` `caller` | Unknown -> Unknown | unknown_alias: unresolved resource identity `s`; unknown_alias: unresolved resource identity `tmp`; unsupported: call to uncontracted function `sds_mutate_undeclared` |
| case2/direct | positive | `fixtures/case2/direct.c` `caller` | Safe -> Safe |  |
| case2/assigned | positive | `fixtures/case2/assigned.c` `caller` | Safe -> Safe |  |
| case2/declared | positive | `fixtures/case2/declared.c` `caller` | Safe -> Safe |  |
| case2/long_long_assigned | positive | `fixtures/case2/long_long_assigned.c` `caller` | Safe -> Safe |  |
| case2/disjoint_work | positive | `fixtures/case2/disjoint_work.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/transfer_reversed | invalid-control | `fixtures/case2/transfer_reversed.c` `caller` | Unsafe -> Unsafe |  |
| case2/cleanup_removed | invalid-control | `fixtures/case2/cleanup_removed.c` `caller` | Unsafe -> Unsafe |  |
| case2/test_removed | invalid-control | `fixtures/case2/test_removed.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/guard_spanning | invalid-control | `fixtures/case2/guard_spanning.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/guard_spanning_direct | invalid-control | `fixtures/case2/guard_spanning_direct.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/reassigned | invalid-control | `fixtures/case2/reassigned.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/reassigned_in_test | invalid-control | `fixtures/case2/reassigned_in_test.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/equal_size_leak | invalid-control | `fixtures/case2/equal_size_leak.c` `caller` | Unsafe -> Unsafe |  |
| case2/object_char | invalid-control | `fixtures/case2/object_char.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `char`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_signed_char | invalid-control | `fixtures/case2/object_signed_char.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `signed char`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_unsigned_char | invalid-control | `fixtures/case2/object_unsigned_char.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `unsigned char`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_short | invalid-control | `fixtures/case2/object_short.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `short`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_unsigned_short | invalid-control | `fixtures/case2/object_unsigned_short.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `unsigned short`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_char_declared | invalid-control | `fixtures/case2/object_char_declared.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/object_unsigned_release | invalid-control | `fixtures/case2/object_unsigned_release.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_release_on_error` is tested through `rc` of type `unsigned int`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_bool_release | invalid-control | `fixtures/case2/object_bool_release.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_release_on_error` is tested through `rc` of type `_Bool`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_unsigned_char_release | invalid-control | `fixtures/case2/object_unsigned_char_release.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_release_on_error` is tested through `rc` of type `unsigned char`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/lost_correlation | abstention | `fixtures/case2/lost_correlation.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/connective | abstention | `fixtures/case2/connective.c` `caller` | Unknown -> Unknown | unsupported: unmodeled call, aggregate or indirect access in branch condition |
| case2/typedef_declared | abstention | `fixtures/case2/typedef_declared.c` `caller` | Unknown -> Unknown | unsupported: call to `rp_take` whose return-code disposition needs its returned value tested against a constant where it stands (relational-untested) |
| case2/object_unsigned | abstention | `fixtures/case2/object_unsigned.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `unsigned int`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/object_bool | abstention | `fixtures/case2/object_bool.c` `caller` | Unsafe -> Unknown | unsupported: call to `rp_take` is tested through `rc` of type `_Bool`, which does not hold every value of its return type `int` unchanged (relational-untested) |
| case2/contract_absent | abstention | `fixtures/case2/contract_absent.c` `caller` | Unknown -> Unknown | unsupported: call to uncontracted function `rp_take_undeclared` in branch condition |
