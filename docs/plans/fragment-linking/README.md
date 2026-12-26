# Fragment linking: resolve undefined pointer definitions and uses before the full link

> **Status note:** All 6 cards in this plan are implemented; cards 1 and 2 and the target prerequisite also landed from their own cards:
> - Card 1 (`CROSS-MODULE-POINTER-CENSUS`): [scripts/cross_module_pointer_census.py](../../../scripts/cross_module_pointer_census.py) and [docs/reports/cross-module-pointer-census/README.md](../../reports/cross-module-pointer-census/README.md) count saved audit diagnostics; [the linked-unit census](../../reports/cross-module-pointer-census-linked/README.md) reads the units linked into `fluent-bit`.
> - Card 2 (`FRAGMENT-SYMBOL-TABLE`): `crates/qcore-c-gateway/src/fragment_symbols.rs`, `fragment_symbol_reader.rs` and `fragment_symbol_link.rs` ([report](../../reports/fragment-symbol-table/README.md)). They replace the earlier, unused `fragment_symbol_table.rs`. `proof/QCore/FragmentSymbolTable.lean` is a model written for that earlier module; no test ties it to the current code.
> - Cards 3–6 (`FRAGMENT-PARTIAL-LINK`, `CROSS-MODULE-POINTER-PLACE-IDENTITY`, `CROSS-MODULE-POINTER-USE-SUMMARY`, `CROSS-MODULE-POINTER-LINK`, and `proof/QCore/CrossModulePointerLink.lean`): documented in [docs/reports/cross-module-pointer-link/README.md](../../reports/cross-module-pointer-link/README.md).
> - Target & derived link-resolution prerequisite (`FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET`): `fragment_link_target.rs` and `fragment_link_facts.rs`, read by `link-audit` ([report](../../reports/function-linker-contracts-without-target/README.md)); `function_linker_target.rs` remains and is read by no route.
> - Opt-in live `link-audit` CLI wiring (`--list-undefined`, `--undefined-out`, `--partial-link`, `--cross-module-pointers`, `--cross-module-pointers-out`, `--link-resolution`): `crates/qcore-audit/src/cross_module_link_cli.rs` and `crates/qcore-audit/src/link_audit.rs`.
> All original design rules below are unchanged.

Plan, 2026-12-26. The cards are queued: nothing here is implemented, measured or launched.

User requests of 2026-12-26: link pointer usages across modules, as queued cards; and extract
function fragments able to link undefined definitions and usages before linking completely, as lld
resolves undefined symbols to definitions. "Module" is read as a C translation unit.

## What exists
- `quirin-audit extract` writes one `.qc` fragment per function: CFG, direct callee names, tokens and
  the typed audit result (`function_fragment.rs`, schema 14).
- `quirin-audit link-audit` plans callee-before-caller components and audits one at a time
  (`function_linker.rs`). A cross-unit call edge needs an explicit link premise; names never match
  by themselves. Rules 4c and 40 give the `current` route the same discipline.

## What is missing
1. A fragment lists callees, not its other undefined symbols: globals, record fields, callback slots.
2. It does not say which obligation waits for which symbol. The typed result is one verdict.
3. A relinked verdict is joined with that typed verdict (`QCore.FunctionLinkerParity`,
   `relink_never_promotes`). So resolving a symbol cannot improve a row. That is sound today; a plain
   removal of the join would not be.
4. No partial link: what is still undefined after a link is not recorded.
5. No rule follows a pointer stored in one unit and used in another.

## The model
| Linker | Here |
|---|---|
| object file | `.qc` function fragment |
| defined symbol | a function with its summary; a global; a store that defines a place |
| undefined symbol | a callee, global, record-field place or callback slot the fragment only uses |
| relocation | a use site: CFG node, operand, and the obligation that waits for the symbol |
| binding, visibility | internal, external, weak, common; default or hidden |
| `ld -r` | partial link: resolve what is known, keep the rest as named undefined symbols |
| duplicate symbol | refusal |
| `--no-undefined` | final link: every obligation still waiting is Unknown |
| shared object, dlopen | keeps every symbol it can define or use open |

Three differences from lld, each a rule:
- **A name is not enough.** lld matches names. Here a definition resolves a use only with link
  facts (rule 40), an equal type and record layout, the same target, and a verified digest.
- **A field is not one object.** `T.f` names a place in every `T`. Linking it relates uses of the
  field; it never proves that two objects are the same.
- **Linked means well defined, not Safe.** A resolved symbol supplies a fact. The waiting obligation
  is then decided again, and may still fail.

## States
`undefined` -> `resolved` (one definition, all identity checks pass) -> `discharged` (the waiting
obligation holds with that definition). A refused or conflicting definition stays Unknown with its
reason. A partial link never publishes Safe for a row that still waits.

The main theorem: a linked Safe requires every waiting obligation discharged, and every other part
of the row already Safe. It replaces the plain join for named waiting obligations only; everything
else keeps `relink_never_promotes`. Partial links must give the same final result in any order.

## Cards, in order
| # | Card | Delivers | Verdicts |
|---|---|---|---|
| 1 | CROSS-MODULE-POINTER-CENSUS | undefined symbols and crossing places on Fluent Bit 1a9b0d532, by kind, and the rows each blocks alone | none move |
| 2 | FRAGMENT-SYMBOL-TABLE | defined and undefined symbols and use sites in every fragment and manifest; `link-audit` lists what is undefined | none move |
| 3 | FRAGMENT-PARTIAL-LINK | the states above for function symbols; a mergeable, order-independent partial link; the main theorem | rows waiting only for a callee may move |
| 4 | CROSS-MODULE-POINTER-PLACE-IDENTITY | one identity for a global or record field across units | none move |
| 5 | CROSS-MODULE-POINTER-USE-SUMMARY | each fragment's stores, reads, borrows, releases and escapes per place, or an open mark | none move |
| 6 | CROSS-MODULE-POINTER-LINK | places linked over the closed set of units; first a field with one storing owner and one releasing unit | rows waiting for such a place may move |

Cards 1 and 2 can run together. 4 can start beside 3. 5 needs 2 and 4. 6 needs 3 and 5.
Card 3 needs FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET first: today the linker reads a component
without its target.

## Rules for every card
- Fail-closed and opt-in. Routes are byte-identical when the option is off.
- Lean parity and mutation controls from card 3 on. Predict moved rows before a semantic change.
- Refuse: duplicate, weak, common or interposed definitions; layout or macro-configuration
  differences; unions, bit-fields, record casts; a place written through an unread access.
- Mutually dependent fragments start as undefined, never as assumed Safe.
- Cross-unit accusations stay Unknown until one path and one object are shown.
- A place used on two threads stays with the race and mutex checks.

## Decisions
USER DECISION 2026-12-26, verbatim: "yes, extend the function linker and use the linked executable".
1. The cards extend the existing function linker (`extract` / `link-audit`), not the `current`
   route's rules 4c and 40.
2. Link facts come from the linked Fluent Bit executable through `prepare --link`
   (`quirin-link-resolution/1`), checked by rule 40's conditions; no hand-written link map. The
   function linker takes a stated `--link-map` today, so card 3 adds the derived source to it.
