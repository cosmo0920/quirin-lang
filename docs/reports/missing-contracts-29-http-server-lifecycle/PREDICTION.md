# MISSING-CONTRACTS-29-HTTP-SERVER-LIFECYCLE: prediction

Frozen before any route measurement. Base `53a2ad246`; no card merged.

The card adds one provider module,
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/http_server_lifecycle.qv`,
declaring seven functions in resource contract v1 (all parameters
`resource_borrowed`; one `resource_return_borrowed_from(response, nullable)`
result, the rest `resource_return_none()`), and omits two candidates fail-closed.
It changes no analyser, rule or Lean file.

**Probe.** At Fluent Bit `1a9b0d532` none of the nine candidates is called from
any of the eight units the fluent-bit-system selection
(`contract/profiles/fluent-bit/system-selection.json`) analyses
(`grep` over those eight files: exit 1, no match). Their callers sit in
`src/flb_http_common.c`, `src/http_server/`, `src/flb_http_client*.c`,
`src/wasm/` and the HTTP input/exporter plugins, outside that selection.

## Predicted moves

None on the fluent-bit-system route: no row changes status. The opt-in current
route is measured once per batch by the integrator, not by this card; rows whose
only blocker was one of the seven declared callees may move there
(Unknown -> Safe only where every other obligation already discharges).

```measure-prediction
route system
none
```
