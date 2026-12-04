# MISSING-CONTRACTS-30-HTTP-CLIENT-EXT prediction

Committed after the probe and before the semantic commit. Base `53a2ad246`
(main). Inputs: the prepared Fluent Bit `1a9b0d532ff37` checkout and its
production compile database.

**What changes.** One new module, `fluent_bit/http_client_ext.qv`, declaring
the six queue row #30 candidates in resource contract v1: five plain
declarations (`flb_http_retry_after_parse_headers`, `flb_http_bearer_auth`,
`flb_http_allow_duplicated_headers` borrow every argument;
`flb_http_server_get_config_map` and
`flb_http_server_convert_string_to_lowercase` return owned nullable) and one
retaining declaration (`flb_http_client_debug`:
`resource_retained_by(cb_ctx, c)`, C04.14). No gateway rule, schema or route
changes.

**Probe.** A static census of the call sites at `1a9b0d532` (definition
excluded): 9/5, 7/6, 6/3, 6/6, 6/6 and 5/1 calls/files. The
fluent-bit-system selection (`contract/profiles/fluent-bit/system-selection.json`)
holds eight files; the only call site of any candidate in them is
`src/flb_output.c:1951`, in `flb_output_http_server_property_check`
(`flb_http_server_get_config_map(config)`). The other callers sit in
`src/flb_input.c`, `src/flb_help.c`, `src/flb_http_client.c`,
`src/flb_http_common.c`, `src/wasm/http_client.c` and plugins, none of which
the system route audits. The first base run of the route (2 h 4 min) was stopped
by `gate_slot`'s stall detector while the audit was still computing, so it
produced no report. This prediction therefore rests on the static census, not
on base leaves.

**Predicted leaves.** In `flb_output_http_server_property_check` (each
compilation variant of `flb_output.c`), the `call to uncontracted function
`flb_http_server_get_config_map`` leaf goes away. The owned nullable result is
stored straight into `ins->http_server_config_map`, a member of the borrowed
formal `ins`, so we expect a refusal at the same line in its place (a store of
owned custody into a caller-visible member). We do not predict that leaf's
exact text.

**Predicted statuses: no move.** The row stays Unknown. No other system row
calls a candidate.

```measure-prediction
route system
none
```
