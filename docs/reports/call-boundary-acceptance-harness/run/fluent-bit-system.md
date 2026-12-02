Profile `fluent-bit-system`, source revision `046accf6aded7906f66a1baf0202da349e521736`.

| Measure | Value |
|---|---|
| Invalid controls | 0; false Safe: 0 |
| Positives | 0 Safe, 2 below Safe |
| Abstentions | 0 correct, 0 incorrect |
| Preserved assumptions | none required |
| Postconditions | none stated |
| Wrapper equivalence | no group |
| Row transitions | {'Unknown -> Unknown': 2} |
| Failures | 0 |

Accounts: unavailable: no row of either report carries `call_boundaries`; no analyser route writes it until CALL-BOUNDARY-ACCOUNT-RECORD, so postconditions and wrapper equivalence are not measured, never matched.

| Case | Kind | Row | Base -> tip | Leaves (Unknown / Pending rows) |
|---|---|---|---|---|
| flb_task_running_print#1 | positive | `src/flb_task.c` `flb_task_running_print` | Unknown -> Unknown | unknown_alias: unresolved resource identity `routes`; unknown_alias: unresolved resource identity `tmp`; unsupported: call to uncontracted function `mk_list_size`; unsupported: indirect memory access is outside the resource projection |
| flb_task_running_print#2 | positive | `src/flb_task.c` `flb_task_running_print` #2 | Unknown -> Unknown | unknown_alias: unresolved resource identity `routes`; unknown_alias: unresolved resource identity `tmp`; unsupported: call to uncontracted function `mk_list_size`; unsupported: indirect memory access is outside the resource projection |
