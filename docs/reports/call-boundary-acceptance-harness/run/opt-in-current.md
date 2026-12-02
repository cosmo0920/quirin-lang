Profile `opt-in-current`, source revision `046accf6aded7906f66a1baf0202da349e521736`.

| Measure | Value |
|---|---|
| Invalid controls | 0; false Safe: 0 |
| Positives | 6 Safe, 0 below Safe |
| Abstentions | 0 correct, 0 incorrect |
| Preserved assumptions | {'lost': 0, 'preserved': 8} |
| Postconditions | none stated |
| Wrapper equivalence | {'unavailable': 1} |
| Row transitions | {'Safe -> Safe': 6} |
| Failures | 0 |

Accounts: unavailable: no row of either report carries `call_boundaries`; no analyser route writes it until CALL-BOUNDARY-ACCOUNT-RECORD, so postconditions and wrapper equivalence are not measured, never matched.

| Case | Kind | Row | Base -> tip | Leaves (Unknown / Pending rows) |
|---|---|---|---|---|
| ctr_span_set_attribute_array | positive | `lib/ctraces/src/ctr_span.c` `ctr_span_set_attribute_array` | Safe -> Safe |  |
| ctr_span_set_attribute_kvlist | positive | `lib/ctraces/src/ctr_span.c` `ctr_span_set_attribute_kvlist` | Safe -> Safe |  |
| ctr_span_event_set_attribute_array | positive | `lib/ctraces/src/ctr_span.c` `ctr_span_event_set_attribute_array` | Safe -> Safe |  |
| ctr_span_event_set_attribute_kvlist | positive | `lib/ctraces/src/ctr_span.c` `ctr_span_event_set_attribute_kvlist` | Safe -> Safe |  |
| ctr_attributes_set_array | positive | `lib/ctraces/src/ctr_attributes.c` `ctr_attributes_set_array` | Safe -> Safe |  |
| ctr_attributes_set_kvlist | positive | `lib/ctraces/src/ctr_attributes.c` `ctr_attributes_set_kvlist` | Safe -> Safe |  |
